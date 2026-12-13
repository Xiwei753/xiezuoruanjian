// WritingWorkflowCoordinator — 写作页真正的编辑流程协调器（Issue #920 A）。
//
// 为什么需要它：
// WritingScreen 之前把「加载章节 → 打开编辑会话 → 保存 → 幂等关闭 → 离开 → 切章节」的
// 先后顺序和异步事务都写在页面里，页面同时承担 UI 渲染和业务流程，边界混在一起。
// 本类把这些流程的**顺序与异步事务**收进来，页面只把按钮 / 系统返回 / 生命周期事件
// 交给它，并把本类产出的显示状态映射到 @State。
//
// 边界：
// - 正文真值仍在 EditorSessionCoordinator（Core snapshot），本类**不重造编辑内核**，
//   也不持有第二套可编辑正文状态；`content` 只是回流给 UI 的显示投影。
// - 所有编辑命令入口仍是唯一的 EditorSessionCoordinator。
// - 平台文案（资源字符串）、接续 / 分享 payload、滚动 viewport 等
//   仍由页面处理；本类通过 WritingTextKey 文案键与会话打开回调与其协作。
//
// Issue #629 评论6/7/8/9/11/14 的各项 close / save / leave 语义原样迁移到这里。

import hilog from '@ohos.hilog'
import emitter from '@ohos.events.emitter'
import { util } from '@kit.ArkTS'
import { IWriterCoreBridge } from '../../../corebridge/IWriterCoreBridge'
import { SYNC_DURABLE_COMMIT_EVENT_ID } from '../../settings/presentation/SyncRunTypes'
import { HarmonyDiagnosticEvents } from '../../../platform/diagnostics/HarmonyDiagnosticEvents'
import { CHAPTER_SAVED_EVENT_ID } from '../../../app/ChapterSavedEvent'
import { EditorSessionSnapshot, EditorEditResult, EditorTransactionCause, EditorOperationKind,
  EditorChangeStatsInput } from '../../../corebridge/dto/EditorDtos'
import { ResultEnvelope } from '../../../corebridge/dto/ResultEnvelope'
import { ChapterVersion, ChapterSaveReceipt } from '../../../corebridge/dto/ProjectDtos'
import { EditorSessionCoordinator, EditorStateUpdate } from './EditorSessionCoordinator'
import { EditorStatsQueue } from '../stats/EditorStatsQueue'
import { WritingSessionTracker } from '../stats/WritingSessionTracker'
import { NavigationTransactionCoordinator } from '../../../app/navigation/NavigationTransactionCoordinator'
import { TextOffsetMapper } from '../input/TextOffsetMapper'
import { Routes, WritingRouteParams } from '../../../app/navigation/Routes'
import { ActiveWritingSession, SyncBarrierBeginResult } from './ActiveWritingSessionRegistry'
import { ImeSettlementError } from '../input/ime_settlement_barrier'
import { EditorConflictPayload } from '../input/NativeRichEditorBridge'
import {
  EditorConflictMaterialRequest,
  EditorConflictMaterialReceipt
} from '../../../corebridge/dto/EditorConflictDtos'
import {
  ConflictRecoveryResult,
  isConflictRecoverySatisfied
} from './editor_reconcile_logic'

// 协调器需要页面展示的文案键（翻译成资源字符串由页面负责，协调器不 import UI 上下文）。
export enum WritingTextKey {
  Saved = 'Saved',
  AutoSaved = 'AutoSaved',
  SaveFailed = 'SaveFailed',
  SaveError = 'SaveError',
  LoadChapterFailed = 'LoadChapterFailed',
  LoadChapterDetailFailed = 'LoadChapterDetailFailed',
  ClearFailed = 'ClearFailed',
  Cleared = 'Cleared',
  LeaveRejected = 'LeaveRejected'
}

export type WritingTextProvider = (key: WritingTextKey) => string

// 协调器产出的显示状态。页面把这些字段原样映射到 @State（自定义 interface 避免对象字面量类型）。
export interface WritingWorkflowState {
  readonly chapterId: string
  readonly content: string
  readonly wordCount: number
  readonly hasUnsavedChanges: boolean
  readonly lastSavedContent: string
  readonly lastSavedContentHash: string | null
  readonly isLoading: boolean
  readonly errorMessage: string
  readonly isSaving: boolean
  readonly isAutoSaving: boolean
  readonly lastSaveFailed: boolean
  readonly saveMessage: string
  // Issue #1063 复审评论第 4 条：最近一次成功落盘的冲突材料目录；无材料时为空串。
  readonly conflictMaterialDir: string
}

// 一次回流：显示状态 + （编辑会话驱动的）快照 / 编辑结果。
// snapshot 只在编辑会话状态变化（open / 编辑命令 / 恢复）时非空，页面据此重建排版快照。
export interface WritingWorkflowUpdate {
  readonly state: WritingWorkflowState
  readonly snapshot: EditorSessionSnapshot | null
  readonly editResult: EditorEditResult | null
  // Issue #981：本条编辑事务固定下来的统计事件身份与发生时刻。
  // 页面据此用同一时刻启动真实写作计时，避免异步写盘补时刻把首笔字数漏掉。
  readonly statsEventId: string
  readonly statsOccurredAtMs: number
}

export type WritingWorkflowListener = (update: WritingWorkflowUpdate) => void

// 页面在 aboutToAppear 里把路由上下文交给协调器（正文 id / 作品 id / 卷 id / 导航栈）。
export interface WritingWorkflowConfig {
  chapterId: string
  projectId: string
  volumeId: string
  navPathStack: NavPathStack
}

// Issue #629 评论 5308748920 问题3：保存事务记录（命名 interface，避免对象字面量类型）。
// Issue #1054 复审：不可变保存请求。授权在入队前按这份快照的 session/revision
// 精确计算，执行时不再读取保存期间更新的最新快照来判断旧请求。
// Issue #1059：入队即冻结 chapter/session/revision/text/baseVersion/baseContent/证明上界，
// 等待期间不得用 this.lastSavedVersion / this.lastSavedContent 重写这里的 base。
// Issue #1069：正文请求自带 Core 生成的显式证明批次，正文与证明一次提交；
// 统计发送成功与否不是正文保存的前置条件。
interface SaveRequest {
  // 本次队列请求身份；直接前序（predecessorId）与日志都按它关联。
  requestId: number
  projectId: string
  volumeId: string
  chapterId: string
  sessionId: number
  // 会话/持久化基线代次：切章、重新加载正文、同步回填后递增。
  // 旧代次的回执只能失败，不能改写新会话的 lastSavedVersion / content。
  sessionEpoch: number
  revision: number
  text: string
  allowEmptyOverwrite: boolean
  isAutoSave: boolean
  // 入队即冻结的持久化基线。只有同章节、同会话、同代次的直接前序本地保存回执
  // 才允许推进（advanceSuccessors）；外部同步/切章/删除产生的版本不会替换它。
  baseVersion: ChapterVersion | null
  baseContent: string
  // 与快照同一次结算冻结的证明事实上界：这份正文定型前入队的最后一条事件 seq。
  // 只用于冻结证明事实，不等待统计发送完成。
  proofBarrier: number
  // 直接前序本地保存请求 ID；-1 表示这条请求没有可继承的回执。
  predecessorId: number
}

// 调用方已结算的快照身份。缺省时只用于非空保存；空保存必须带精确来源。
// proofBarrier 必须与 snapshot 一起固定，不能等到真正写盘时才读证明上界。
interface SaveSnapshotSource {
  sessionId: number
  revision: number
  proofBarrier: number
}

// 单一保存 actor 的队列项：等待者只拿自己请求的 promise，
// 不能各自启动 doSaveChapter 覆盖别人正在提交的正文。
interface SaveQueueEntry {
  request: SaveRequest
  promise: Promise<boolean>
  resolve: (ok: boolean) => void
}

// Issue #1063 复审评论第 2 条：原生编辑屏障的失败结果。
// 普通保存（committed revision）与退出/同步屏障（真实 IME 结算）都返回这种明确失败，
// 不再用同一个 resolve 表示「可关闭/可继续」。
interface EditorBarrierFailure {
  readonly stage: string
  readonly errorCode: string
  readonly detail: string
}

// Issue #1069 D：删除章节/卷的结果。
// deleted 表示 Core 确实删除（success && data === true）；activeChapterClosed 表示
// 被删目标就是当前活动章节（或包含它的卷），协调器已结束输入→冻结保存→关闭会话，
// 页面据此切到有效章节或离开写作页；失败时会话已恢复，页面留在本页。
export interface WritingDeletionResult {
  readonly deleted: boolean
  readonly activeChapterClosed: boolean
}

// Core `ChapterProofProjection` 线格式里只读取事件身份（`event.event_id`）：
// 正文回执只能确认本次实际提交的批次，不能按累计 revision 清场。
interface ProofBatchWireEvent {
  event_id?: string
}

interface ProofBatchWireItem {
  event?: ProofBatchWireEvent
}

export class WritingWorkflowCoordinator implements ActiveWritingSession {
  private bridge: IWriterCoreBridge
  private editorCoordinator: EditorSessionCoordinator
  private statsQueue: EditorStatsQueue
  private writingSessionTracker: WritingSessionTracker
  private navigation: NavigationTransactionCoordinator
  private textProvider: WritingTextProvider

  // 页面监听器（显示状态回流）。
  private listener: WritingWorkflowListener | null = null
  // 页面在会话打开后恢复平台侧编辑器状态（接续选区 / viewport）的回调。
  private sessionOpenedHook: ((snap: EditorSessionSnapshot) => Promise<void>) | null = null
  // Issue #1034 评论 #7：RichEditor 桥接的 whenIdle，保存/同步/关闭前先 await 桥接队列空闲，
  // 再 await coordinator.whenIdle，确保用户最后几字已进入 Core。
  // Issue #1034 评论 #13：拆为两个入口：
  // - bridgeWhenIdle：普通保存，只等已提交队列事务，不调用 stopEditing()
  // - bridgeFinishEditingAndWhenIdle：退出/同步，先 stopEditing() 结束预编辑再等队列稳定
  private bridgeWhenIdle: (() => Promise<void>) | null = null
  private bridgeFinishEditingAndWhenIdle: (() => Promise<void>) | null = null
  // Issue #1063 复审评论第 2 条：会话内冲突重试入口（NativeRichEditorBridge.retryReconcile）。
  // 冲突不再是只能 beginSession 解锁的终态：保存/同步/关闭前先尝试一次可验证 rebase，
  // 失败就按既有失败状态收尾，原生正文与 pendingEdits 一条不丢。
  private bridgeRetryReconcile: (() => Promise<ConflictRecoveryResult>) | null = null
  // Issue #1054：合法空文档意图由原生编辑事务记录（精确 sessionId/revision）。
  // 保存路径只凭这个事实决定是否允许空覆盖，不用 UI 的初始 content='' 推断。
  private emptyDocumentIntentCheck: ((sessionId: number, revision: number) => boolean) | null = null

  // 路由上下文：chapterId/projectId/volumeId/navPathStack。
  // chapterId 公开：同步事务（ActiveWritingSession）需要按当前章节复核 Core 落盘内容。
  chapterId: string = ''
  private projectId: string = ''
  private volumeId: string = ''
  private navPathStack: NavPathStack = new NavPathStack()

  // ── 显示状态（页面映射到 @State；正文投影自 Core snapshot，不是第二套编辑状态）──
  private content: string = ''
  private wordCount: number = 0
  private hasUnsavedChanges: boolean = false
  private lastSavedContent: string = ''
  // 证明链起点只上报一次：本次打开章节时的完整正文；之后由 Core 链式 hash 承接。
  private proofBaselineSent: boolean = false
  private lastSavedContentHash: string | null = null
  private lastSavedVersion: ChapterVersion | null = null
  private isLoading: boolean = false
  private errorMessage: string = ''
  private isSaving: boolean = false
  private isAutoSaving: boolean = false
  private lastSaveFailed: boolean = false
  private saveMessageText: string = ''
  private saveMessageTimer: number = -1

  private get saveMessage(): string {
    return this.saveMessageText
  }

  private set saveMessage(message: string) {
    if (this.saveMessageTimer !== -1) {
      clearTimeout(this.saveMessageTimer)
      this.saveMessageTimer = -1
    }
    this.saveMessageText = message
  }
  // Issue #1063 复审评论第 4 条：最近一次 Core 成功回执的冲突材料目录/事务身份。
  // 保存失败时随状态回流给页面；成功保存或切换会话时清空，避免旧章材料串到新章。
  private lastConflictMaterialDir: string = ''
  private lastConflictTransactionId: string = ''

  // ── 异步事务 ──
  // Issue #629 评论7 第5项：幂等关闭事务 Promise；失败后重置允许重试。
  private closeTask: Promise<boolean> | null = null
  // Issue #629 评论 5308748920 问题2：离开事务（close + pop）整体幂等。
  private leaveTask: Promise<boolean> | null = null
  // Issue #629 评论 5308748920 问题3：保存事务复用 + 精确目标文本。
  // Issue #1059：改为单一 actor —— 队列按入队顺序串行出队，同一时刻只有一条在飞保存；
  // 不再有“多个等待者各自启动 doSaveChapter、后启动者覆盖 activeSave”的路径。
  private saveQueue: SaveQueueEntry[] = []
  private activeSaveEntry: SaveQueueEntry | null = null
  private saveDrainRunning: boolean = false
  // 最后一个入队请求（不随出队清空）：后继请求据此建立“直接前序”关系。
  private saveChainTail: SaveRequest | null = null
  private nextSaveRequestId: number = 1
  // 会话/持久化基线代次：loadChapter 与 reconcileAfterSync 改写正文时递增。
  private sessionEpoch: number = 0
  // Issue #923：同步屏障状态（与 endSyncBarrier 成对）。
  // held=本次同步持有本会话屏障；sealed=传输期间封锁输入（防止往将被替换的 live 章节写旧内存内容）。
  private syncBarrierHeld: boolean = false

  constructor(
    bridge: IWriterCoreBridge,
    editorCoordinator: EditorSessionCoordinator,
    statsQueue: EditorStatsQueue,
    writingSessionTracker: WritingSessionTracker,
    navigation: NavigationTransactionCoordinator,
    textProvider: WritingTextProvider
  ) {
    this.bridge = bridge
    this.editorCoordinator = editorCoordinator
    this.statsQueue = statsQueue
    this.writingSessionTracker = writingSessionTracker
    this.navigation = navigation
    this.textProvider = textProvider
    // Issue #629 评论9 第4项：listener 改 typed EditorStateUpdate；本类消费后回流显示状态。
    this.editorCoordinator.setStateListener((update: EditorStateUpdate): void => {
      this.onEditorStateUpdate(update)
    })
  }

  configure(config: WritingWorkflowConfig): void {
    this.chapterId = config.chapterId
    this.projectId = config.projectId
    this.volumeId = config.volumeId
    this.navPathStack = config.navPathStack
  }

  setListener(listener: WritingWorkflowListener | null): void {
    this.listener = listener
  }

  // Issue #1056：Core 编辑会话的唯一 target 身份。
  // `correction_session_identity()` 要求拆分后是 4 段 `chapter-body:projectId:volumeId:chapterId`，
  // 与 Android 端保持同一协议；裸 chapterId 会令校对请求被 Core 拒绝。
  // 只有编辑 session target 使用复合标识，业务 loadChapter/saveChapter 仍按真正章节 UUID 工作。
  // 公开给页面核对 Core snapshot.chapter_id（Core 原样回传 target_id）。
  chapterSessionTargetId(): string {
    return `chapter-body:${this.projectId}:${this.volumeId}:${this.chapterId}`
  }

  // 会话 open 成功后，页面恢复接续选区 / viewport（平台侧状态）用。
  setSessionOpenedHook(hook: ((snap: EditorSessionSnapshot) => Promise<void>) | null): void {
    this.sessionOpenedHook = hook
  }

  setBridgeWhenIdle(fn: (() => Promise<void>) | null): void {
    this.bridgeWhenIdle = fn
  }

  setBridgeFinishEditingAndWhenIdle(fn: (() => Promise<void>) | null): void {
    this.bridgeFinishEditingAndWhenIdle = fn
  }

  // Issue #1063 复审评论第 2 条：会话内冲突重试（可验证 rebase）注入。
  // 页面把 NativeRichEditorBridge.retryReconcile 接进来；不注入时保存/同步/关闭保持原行为。
  setBridgeRetryReconcile(fn: (() => Promise<ConflictRecoveryResult>) | null): void {
    this.bridgeRetryReconcile = fn
  }

  /**
   * Issue #1063 复审评论第 4 条：把桥接的冲突双方正文交给 Core 专用冲突材料入口。
   *
   * 只写材料（base/core/native 三方与双方会话/revision/变更序号身份），
   * 不发布正文、不做版本 CAS、不碰 proof batch，也不新增第二套保存流程。
   * - 成功回执：记录实际目录与事务身份，更新既有保存失败状态并回流；
   * - 失败/null：保留最近一次成功材料，返回 null 让桥接维持 failed 状态并可重试。
   */
  async persistEditorConflict(
    payload: EditorConflictPayload): Promise<EditorConflictMaterialReceipt | null> {
    if (this.chapterId.length === 0) {
      return null
    }
    const request: EditorConflictMaterialRequest = {
      chapterId: this.chapterId,
      // Core 约定：null = 无共同基线（不写 base.md）；'' = 合法空基线。
      baseContent: payload.confirmedText,
      coreContent: payload.coreText,
      nativeContent: payload.nativeText,
      coreVersion: null,
      localVersion: null,
      coreSessionId: payload.coreSessionId >= 0 ? payload.coreSessionId : null,
      localSessionId: payload.localSessionId,
      coreRevision: payload.coreRevision,
      baseRevision: payload.confirmedRevision,
      changeSequence: payload.changeSequence,
      detail: payload.detail
    }
    try {
      const result = await this.bridge.writeEditorConflictMaterial(request)
      if (!result.success || result.data === undefined) {
        hilog.error(0x0000, 'WritingWorkflowCoordinator',
          `conflict material not persisted chapter=${this.chapterId}`
            + ` errorCode=${result.errorCode !== undefined ? result.errorCode : 'UNKNOWN'}`)
        return null
      }
      const receipt: EditorConflictMaterialReceipt = result.data
      this.lastConflictMaterialDir = receipt.conflictDir
      this.lastConflictTransactionId = receipt.transactionId
      this.lastSaveFailed = true
      this.saveMessage = this.textProvider(WritingTextKey.SaveFailed)
      this.emit(null, null)
      return receipt
    } catch (err) {
      const detail = err instanceof Error ? err.message : String(err)
      hilog.error(0x0000, 'WritingWorkflowCoordinator',
        `conflict material persistence failed chapter=${this.chapterId}: ${detail}`)
      return null
    }
  }

  // Issue #1054：由页面把原生桥接的“合法清空意图”校验注入保存链路。
  setEmptyDocumentIntentCheck(fn: ((sessionId: number, revision: number) => boolean) | null): void {
    this.emptyDocumentIntentCheck = fn
  }

  // 目标正文为空时，授权只认入队时冻结的 session/revision：
  // - clearDocument 等显式清空指令直接 allowEmptyOverwrite=true；
  // - 普通输入法删除到空必须匹配原生编辑事务记录的精确清空意图。
  // 保存期间用户又输入了新字，不会改写已入队旧请求的授权。
  private resolveEmptyOverwriteAuthorization(targetText: string, allowEmptyOverwrite: boolean,
    sessionId: number, revision: number): boolean {
    if (targetText.length > 0) {
      return false
    }
    if (allowEmptyOverwrite) {
      return true
    }
    if (sessionId < 0 || revision < 0 || this.emptyDocumentIntentCheck === null) {
      return false
    }
    return this.emptyDocumentIntentCheck(sessionId, revision)
  }

  private sameVersion(a: ChapterVersion | null, b: ChapterVersion | null): boolean {
    if (a === null || b === null) {
      return a === null && b === null
    }
    return a.objectGeneration === b.objectGeneration &&
      a.revision === b.revision && a.contentSha256 === b.contentSha256
  }

  // 可复用的保存请求必须连冻结基线和显示语义都完全一致；
  // 只比较文本会让“同文本但基线已前进”的请求共用一次旧写入。
  // 证明批次不再随请求冻结：同一请求重试时由执行阶段按 proofBarrier 重建。
  private sameSaveRequest(a: SaveRequest, b: SaveRequest): boolean {
    return a.projectId === b.projectId && a.volumeId === b.volumeId &&
      a.chapterId === b.chapterId && a.sessionId === b.sessionId &&
      a.sessionEpoch === b.sessionEpoch && a.revision === b.revision &&
      a.text === b.text && a.allowEmptyOverwrite === b.allowEmptyOverwrite &&
      a.isAutoSave === b.isAutoSave && this.sameVersion(a.baseVersion, b.baseVersion) &&
      a.baseContent === b.baseContent && a.proofBarrier === b.proofBarrier
  }

  // 从调用方已结算的 Core 快照冻结保存身份；session 必须仍属于同一编辑会话。
  // 证明事实的冻结上界与这份快照在同一次结算里固定，避免保存前才读
  // proofCurrentSeq 把后到的输入算进本批。
  private snapshotSaveSource(snap: EditorSessionSnapshot | null): SaveSnapshotSource | null {
    const sessionId = this.editorCoordinator.getSessionId()
    if (snap === null || sessionId === null) {
      return null
    }
    return {
      sessionId: sessionId,
      revision: snap.revision,
      proofBarrier: this.statsQueue.proofCurrentSeq()
    }
  }

  // 切章 / 重新加载正文 / 同步回填：递增代次后，旧队列请求的回执一律不能回写新会话。
  private beginSessionBoundary(): number {
    this.sessionEpoch += 1
    this.saveChainTail = null
    // Issue #1063 复审评论第 4 条：会话边界（切章/重新加载/同步回填）丢弃旧材料身份。
    this.lastConflictMaterialDir = ''
    this.lastConflictTransactionId = ''
    return this.sessionEpoch
  }

  // 直接前序只认同章节、同会话、同代次的最后一个入队请求。
  private resolvePredecessorId(projectId: string, volumeId: string, chapterId: string,
    sessionId: number, sessionEpoch: number): number {
    const tail = this.saveChainTail
    if (tail === null || tail.projectId !== projectId || tail.volumeId !== volumeId ||
      tail.chapterId !== chapterId || tail.sessionId !== sessionId ||
      tail.sessionEpoch !== sessionEpoch) {
      return -1
    }
    return tail.requestId
  }

  // 请求是否仍属于当前工作区/章节/会话/代次。回执写状态前必须通过它：
  // 旧会话的结果不得改写新会话的 lastSavedVersion/content。
  private isRequestCurrent(request: SaveRequest): boolean {
    if (request.projectId !== this.projectId || request.volumeId !== this.volumeId ||
      request.chapterId !== this.chapterId) {
      return false
    }
    if (request.sessionId < 0 || request.sessionEpoch !== this.sessionEpoch) {
      return false
    }
    if (this.editorCoordinator.getSessionId() !== request.sessionId) {
      return false
    }
    // 同一会话内 revision 单调前进；快照比请求还旧说明会话已被替换。
    const latest = this.editorCoordinator.getSnapshot()
    if (latest !== null && latest.revision < request.revision) {
      return false
    }
    return true
  }

  // Issue #1053 评论 7098652618：屏障结果决定保存/同步/关闭能否继续。
  // 原生正文、本地镜像与 Core 正文未对齐时 bridge 会 reject，这里必须返回明确失败，
  // 不能把「回调已调用」当成「正文已结算」继续落盘旧 Core 正文。
  // Issue #1063 复审评论第 2 条：返回带错误码的失败而不是布尔，普通保存与退出/同步
  // 屏障分别由各自调用点复用既有失败状态（lastSaveFailed/saveMessage、sync ok:false、
  // 离开被拒绝），不新增第二套保存流程。
  private async awaitBridgeIdle(): Promise<EditorBarrierFailure | null> {
    const bridgeWhenIdle = this.bridgeWhenIdle
    if (bridgeWhenIdle === null) {
      return null
    }
    try {
      await bridgeWhenIdle()
      return null
    } catch (err) {
      return this.barrierFailure('idle', err)
    }
  }

  private async awaitBridgeFinishEditing(): Promise<EditorBarrierFailure | null> {
    const bridgeFinishEditingAndWhenIdle = this.bridgeFinishEditingAndWhenIdle
    if (bridgeFinishEditingAndWhenIdle === null) {
      return null
    }
    try {
      await bridgeFinishEditingAndWhenIdle()
      return null
    } catch (err) {
      return this.barrierFailure('finishEditing', err)
    }
  }

  private barrierFailure(stage: string, err: Object): EditorBarrierFailure {
    const detail = err instanceof Error ? err.message : String(err)
    const errorCode = err instanceof ImeSettlementError ? err.errorCode : 'EDITOR_BARRIER_FAILED'
    hilog.error(0x0000, 'WritingWorkflowCoordinator',
      `editor barrier failed stage=${stage} code=${errorCode}: ${detail}`)
    return { stage: stage, errorCode: errorCode, detail: detail }
  }

  // Issue #1063 复审评论第 2 条：保存/同步/关闭前先在当前会话内重试一次冲突恢复。
  // - 没有注入回调：返回 null（保持原行为）；
  // - 已恢复，或本来就不在冲突中（reconciling 的等待交给后面的屏障与超时）：继续原屏障；
  // - 其余结果：按既有形状返回失败，调用方复用既有失败状态；原生正文与 pendingEdits
  //   仍保留在 bridge（绝不 beginSession 清事件）。
  private async recoverConflictForBarrier(stage: string): Promise<EditorBarrierFailure | null> {
    const retryReconcile = this.bridgeRetryReconcile
    if (retryReconcile === null) {
      return null
    }
    let result: ConflictRecoveryResult
    try {
      result = await retryReconcile()
    } catch (err) {
      return this.barrierFailure(stage, err)
    }
    if (isConflictRecoverySatisfied(result)) {
      return null
    }
    hilog.error(0x0000, 'WritingWorkflowCoordinator',
      `conflict recovery failed stage=${stage} code=${result.errorCode}: ${result.detail}`)
    return { stage: stage, errorCode: result.errorCode, detail: result.detail }
  }

  // HiLog 的进程内环形缓存可能随清后台消失；这里只把阶段与稳定错误码写入诊断包。
  private recordSaveFailure(stage: string, errorCode: string): void {
    HarmonyDiagnosticEvents.record('Error', 'App', 'editor.save.failed', 'WritingWorkflowCoordinator',
      [{ key: 'stage', value: stage }, { key: 'errorCode', value: errorCode }])
  }

  // 编辑屏障失败：保留原生编辑状态，返回保存失败（不落盘旧 Core 正文）。
  // 会话、正文、pendingEdits 由 NativeRichEditorBridge 保留，这里只更新既有保存状态。
  private failSaveAfterBarrierFailure(failure: EditorBarrierFailure): boolean {
    hilog.error(0x0000, 'WritingWorkflowCoordinator',
      `save blocked by editor barrier failure stage=${failure.stage} code=${failure.errorCode}`)
    this.recordSaveFailure(failure.stage, failure.errorCode)
    this.lastSaveFailed = true
    this.saveMessage = this.textProvider(WritingTextKey.SaveFailed)
    this.emit(null, null)
    return false
  }

  // 页面离开时调用：停止编辑会话状态回流，避免 close 后仍有回调。
  dispose(): void {
    this.editorCoordinator.setStateListener(null)
    this.listener = null
  }

  // ── 显示状态回流 ──

  private emit(snapshot: EditorSessionSnapshot | null, editResult: EditorEditResult | null,
    statsEventId: string = '', statsOccurredAtMs: number = 0): void {
    const listener = this.listener
    if (listener === null) {
      return
    }
    const state: WritingWorkflowState = {
      chapterId: this.chapterId,
      content: this.content,
      wordCount: this.wordCount,
      hasUnsavedChanges: this.hasUnsavedChanges,
      lastSavedContent: this.lastSavedContent,
      lastSavedContentHash: this.lastSavedContentHash,
      isLoading: this.isLoading,
      errorMessage: this.errorMessage,
      isSaving: this.isSaving,
      isAutoSaving: this.isAutoSaving,
      lastSaveFailed: this.lastSaveFailed,
      saveMessage: this.saveMessage,
      conflictMaterialDir: this.lastConflictMaterialDir
    }
    const update: WritingWorkflowUpdate = {
      state: state,
      snapshot: snapshot,
      editResult: editResult,
      statsEventId: statsEventId,
      statsOccurredAtMs: statsOccurredAtMs
    }
    listener(update)
  }

  // 编辑会话状态回流：更新正文投影 / 未保存标记 / 实时字数，并把编辑事务入统计队列。
  // Issue #629 评论9 第4项：wordCount 来自 editResult.contentDelta（Core 非空白字符增量），
  // 不用 snap.text.length（JS UTF-16 code unit 数）。
  private onEditorStateUpdate(update: EditorStateUpdate): void {
    const snap = update.snapshot
    this.content = snap.text
    this.hasUnsavedChanges = snap.text !== this.lastSavedContent
    if (update.editResult !== null) {
      // Issue #1034 评论 #18：CursorOnly（选区上报）跳过 stats UUID/enqueueChange 等仅供正文内容变更的路径
      if (update.editResult.operationKind === EditorOperationKind.CursorOnly) {
        this.emit(snap, update.editResult)
        return
      }
      const delta = update.editResult.contentDelta
      this.wordCount = Math.max(0, this.wordCount + delta.insertedNonWhitespaceChars - delta.deletedNonWhitespaceChars)
      // Issue #981：统计事件身份和发生时刻在编辑事务当场固定，异步队列不再补时刻；
      // 页面用同一时刻锚定真实写作计时，首笔输入不会落在片段起点之前。
      const statsOccurredAtMs: number = Date.now()
      const statsEventId: string = util.generateRandomUUID(false)
      const proofBaseline: string = this.proofBaselineSent ? '' : this.lastSavedContent
      // Issue #981 / #1008：真实会话在编辑发生时先建立，再让同一事务事件携带 sessionId，
      // 保证证明事件与前台计时切片指向同一会话。
      if ((update.editResult.cause === EditorTransactionCause.Typing
        || update.editResult.cause === EditorTransactionCause.TypingCommit
        || update.editResult.cause === EditorTransactionCause.ImeComposition
        || update.editResult.cause === EditorTransactionCause.Delete)
        && (delta.insertedChars > 0 || delta.deletedChars > 0)) {
        this.writingSessionTracker.onHumanEdit(
          this.projectId, this.volumeId, this.chapterId, statsOccurredAtMs)
      }
      // Issue #829 评论 #5995146525：正文每次真实变化就在这里产出统计事件，
      // 不再等保存后比较整章。enqueueChange 只入内存队列，不跨 NAPI、不 await。
      this.statsQueue.enqueueChange(
        this.projectId, this.volumeId, this.chapterId,
        update.editResult.cause, delta.insertedChars, delta.deletedChars,
        statsEventId, statsOccurredAtMs,
        update.editResult.changes ?? [],
        this.writingSessionTracker.currentSessionId(),
        update.editResult.baseRevision,
        update.editResult.newRevision,
        update.editResult.oldSelectionAnchor,
        update.editResult.oldSelectionHead,
        update.editResult.newSelectionAnchor,
        update.editResult.newSelectionHead,
        proofBaseline,
        update.editResult.beforeTextSha256 ?? '',
        update.editResult.afterTextSha256 ?? ''
      )
      if (delta.insertedChars > 0 || delta.deletedChars > 0) {
        this.proofBaselineSent = true
      }
      this.emit(snap, update.editResult, statsEventId, statsOccurredAtMs)
      return
    }
    this.emit(snap, update.editResult)
  }

  // ── 加载 ──

  /** 手写证明回放：原样取 Core 计算结果，页面只渲染。 */
  async replayChapterProof(requestJson: string): Promise<ResultEnvelope<Object>> {
    return this.bridge.replayChapterProof(requestJson)
  }

  /** 导出证明包（包含历史正文，展示前需明确提示）。 */
  async exportChapterProof(chapterId: string, deviceId: string): Promise<ResultEnvelope<Object>> {
    return this.bridge.exportChapterProof(chapterId, deviceId)
  }

  // Issue #768 评论5838296806：先加载排版设置，再打开章节会话（由页面在外面先 loadSettings 再调本方法）。
  // Issue #1059：加载开始即开启新代次；在途保存/旧加载的结果不得回写新会话基线。
  async loadChapter(): Promise<void> {
    this.isLoading = true
    this.errorMessage = ''
    const chapterAtLoad: string = this.chapterId
    const loadEpoch: number = this.beginSessionBoundary()
    this.emit(null, null)

    try {
      const result = await this.bridge.loadChapter(chapterAtLoad)
      if (!this.isLoadCurrent(loadEpoch, chapterAtLoad)) {
        return
      }
      if (result.success && result.data) {
        this.content = result.data.content
        this.lastSavedContent = result.data.content
        this.proofBaselineSent = false
        // Issue #1059：内容身份来自 open 返回的实际正文版本摘要，而不是可能
        // 滞后的 meta.hash；清空/删除等场景也不会把旧 hash 当成已保存。
        this.lastSavedContentHash = result.data.version.contentSha256
        this.lastSavedVersion = result.data.version
        this.wordCount = result.data.meta.wordCount
        this.hasUnsavedChanges = false
        // 打开编辑会话，用 Core 管理正文。open 成功后 listener 自动回流显示状态。
        // Issue #653 评论 5608056955：close 在离开时统一做，open 不接收 isPersistent。
        // Issue #1056：编辑会话 target 使用与 Core/Android 统一的复合章节身份。
        const snapResult = await this.editorCoordinator.open(this.chapterSessionTargetId(), result.data.content)
        if (!this.isLoadCurrent(loadEpoch, chapterAtLoad)) {
          return
        }
        if (!snapResult.success) {
          this.errorMessage = this.textProvider(WritingTextKey.LoadChapterFailed)
        } else if (snapResult.data) {
          // 页面恢复接续选区 / viewport（在 coordinator.open 成功后调用）。
          const hook = this.sessionOpenedHook
          if (hook !== null) {
            await hook(snapResult.data)
          }
        }
      } else {
        this.errorMessage = this.textProvider(WritingTextKey.LoadChapterFailed)
      }
    } catch (err) {
      this.errorMessage = this.textProvider(WritingTextKey.LoadChapterDetailFailed)
    } finally {
      if (this.isLoadCurrent(loadEpoch, chapterAtLoad)) {
        this.isLoading = false
        this.emit(null, null)
      }
    }
  }

  private isLoadCurrent(loadEpoch: number, chapterId: string): boolean {
    return this.sessionEpoch === loadEpoch && this.chapterId === chapterId
  }

  // ── 保存 ──

  // Issue #1059 保存 actor（单一队列，串行 drain）：
  //   ensureSnapshotSaved 冻结合成 SaveRequest（身份/正文/基线/证明上界）→ 入队；
  //   drainSaveQueue 一次只取队首 → executeSaveRequest 落盘 → 回执身份校验 → 结算；
  //   只有成功回执能经由 advanceSuccessors 推进“直接后继”的冻结 base。
  // 等待者共享请求自己的 promise，不再有第二个保存入口能覆盖在飞请求。
  //
  // Issue #1069：正文与证明一次提交。
  // 版本化正文保存接受 Core 生成的显式证明批次（`ChapterProofProjection` JSON）；
  // 保存前不再 flush 统计队列 —— 统计发送失败或积压只影响统计页读数，不会让正文
  // 不落盘。批次在请求真正执行、前驱回执已推进 base 之后才生成：冻结队列会扣掉
  // 前驱已 ack 的事件，重试时按同一上界重取（eventId 稳定）。
  // 只有确实没有编辑事实的保存才允许传空批次。

  // Issue #629 评论 5308748920 问题3：手动/自动保存入口。
  // 先取得稳定 snapshot（flush + whenIdle），再调 ensureSnapshotSaved 精确保存这份文本。
  async saveChapter(isAutoSave: boolean = false): Promise<boolean> {
    const idleFailure = await this.awaitBridgeIdle()
    if (idleFailure !== null) {
      return this.failSaveAfterBarrierFailure(idleFailure)
    }
    await this.editorCoordinator.whenIdle()
    const snap = this.editorCoordinator.getSnapshot()
    const targetText: string = snap ? snap.text : this.content
    return this.ensureSnapshotSaved(targetText, isAutoSave, false, this.snapshotSaveSource(snap))
  }

  // Issue #629 评论 5308748920 问题3：统一保存接口，保证指定 targetText 落盘。
  // Issue #1054 复审：入队时把章节/session/revision/文本/空覆盖授权冻结成不可变请求；
  // 等待旧保存期间即使正文继续前进，也不会重新解释旧请求的删除意图。
  // Issue #1059：调用方只负责把已结算快照放进单一 actor 队列，绝不在等待后重写 base。
  // Issue #1069：入队时只冻结证明事实上界（proofBarrier）；证明批次在请求真正执行、
  // 前驱回执已推进 base 之后再生成，避免把前驱已 ack 的事件重复放进后继批次。
  ensureSnapshotSaved(targetText: string, isAutoSave: boolean,
    allowEmptyOverwrite: boolean = false, source: SaveSnapshotSource | null = null): Promise<boolean> {
    const projectId: string = this.projectId
    const volumeId: string = this.volumeId
    const chapterId: string = this.chapterId
    const sessionEpoch: number = this.sessionEpoch
    const sessionId: number = source !== null ? source.sessionId
      : (this.editorCoordinator.getSessionId() ?? -1)
    const revision: number = source !== null ? source.revision
      : (this.editorCoordinator.getSnapshot()?.revision ?? -1)
    // 证明事实上界必须与快照同批冻结；缺省时用入队瞬间的证明上界（与统计水位无关）。
    const proofBarrier: number = source !== null ? source.proofBarrier
      : this.statsQueue.proofCurrentSeq()
    const predecessorId: number = this.resolvePredecessorId(
      projectId, volumeId, chapterId, sessionId, sessionEpoch)
    const request: SaveRequest = {
      requestId: this.nextSaveRequestId,
      projectId: projectId,
      volumeId: volumeId,
      chapterId: chapterId,
      sessionId: sessionId,
      sessionEpoch: sessionEpoch,
      revision: revision,
      text: targetText,
      allowEmptyOverwrite: this.resolveEmptyOverwriteAuthorization(
        targetText, allowEmptyOverwrite, sessionId, revision),
      isAutoSave: isAutoSave,
      baseVersion: this.lastSavedVersion,
      baseContent: this.lastSavedContent,
      proofBarrier: proofBarrier,
      predecessorId: predecessorId
    }
    this.nextSaveRequestId += 1
    return this.enqueueSaveRequest(request)
  }

  // 让 Core 把冻结的编辑事实投影成显式证明批次。空输入表示这次保存确实没有编辑事实；
  // 其余失败返回 null，由调用方保留事实并让本次保存失败（绝不传空批次绕过）。
  private async buildProofBatch(inputs: EditorChangeStatsInput[]): Promise<string | null> {
    if (inputs.length === 0) {
      return ''
    }
    try {
      const result = await this.bridge.buildEditorProofBatch(inputs)
      if (!result.success || result.data === undefined) {
        hilog.error(0x0000, 'WritingWorkflowCoordinator',
          `build proof batch failed events=${inputs.length}`
            + ` errorCode=${result.errorCode !== undefined ? result.errorCode : 'UNKNOWN'}`)
        return null
      }
      return result.data
    } catch (err) {
      const detail = err instanceof Error ? err.message : String(err)
      hilog.error(0x0000, 'WritingWorkflowCoordinator',
        `build proof batch failed events=${inputs.length}: ${detail}`)
      return null
    }
  }

  // 本次提交的证明事件身份：只从冻结批次里读 `event.event_id`，不构造证明。
  // 回执确认后按它释放对应事实，未提交/未确认的事件继续保留。
  private proofEventIdsOfBatch(proofBatchJson: string): string[] {
    const ids: string[] = []
    if (proofBatchJson.length === 0) {
      return ids
    }
    try {
      const items: ProofBatchWireItem[] = JSON.parse(proofBatchJson) as ProofBatchWireItem[]
      for (let i = 0; i < items.length; i++) {
        const event = items[i].event
        const eventId: string = event !== undefined && event.event_id !== undefined
          ? event.event_id : ''
        if (eventId.length > 0) {
          ids.push(eventId)
        }
      }
    } catch (err) {
      hilog.error(0x0000, 'WritingWorkflowCoordinator', 'proof batch json parse failed')
    }
    return ids
  }

  // 队列是唯一保存入口：同一份请求（同文本、同 revision、同冻结基线、同证明批次）
  // 由多个等待者共享同一个 promise，绝不各自启动 doSaveChapter 覆盖在飞保存。
  private enqueueSaveRequest(request: SaveRequest): Promise<boolean> {
    const reusable = this.findReusableSaveEntry(request)
    if (reusable !== null) {
      return reusable.promise
    }
    let resolveEntry: (ok: boolean) => void = (): void => {}
    const promise: Promise<boolean> = new Promise<boolean>((resolve: (ok: boolean) => void): void => {
      resolveEntry = resolve
    })
    const entry: SaveQueueEntry = { request: request, promise: promise, resolve: resolveEntry }
    this.saveQueue.push(entry)
    this.saveChainTail = request
    this.refreshSaveIndicators()
    this.emit(null, null)
    this.startSaveDrain()
    return promise
  }

  private findReusableSaveEntry(request: SaveRequest): SaveQueueEntry | null {
    const active = this.activeSaveEntry
    if (active !== null && this.sameSaveRequest(active.request, request)) {
      return active
    }
    for (const entry of this.saveQueue) {
      if (this.sameSaveRequest(entry.request, request)) {
        return entry
      }
    }
    return null
  }

  private refreshSaveIndicators(): void {
    this.isSaving = this.activeSaveEntry !== null || this.saveQueue.length > 0
    const active = this.activeSaveEntry
    this.isAutoSaving = active !== null && active.request.isAutoSave
  }

  private startSaveDrain(): void {
    if (this.saveDrainRunning) {
      return
    }
    this.saveDrainRunning = true
    this.drainSaveQueue().then(
      () => {
        this.finishSaveDrain()
      },
      () => {
        this.finishSaveDrain()
      }
    )
  }

  private finishSaveDrain(): void {
    this.saveDrainRunning = false
    // 极端情况下完成回调里又发生入队：继续排空，不再另起第二条 drain 链。
    if (this.saveQueue.length > 0) {
      this.startSaveDrain()
    }
  }

  // 串行 drain：每轮只取队首一条，完成（成功/失败/异常）后才出队下一条。
  // 任何等待者都不能绕过这里直接调 bridge，也不能覆盖别人的 active 保存。
  private async drainSaveQueue(): Promise<void> {
    while (true) {
      const entry = this.saveQueue.shift()
      if (entry === undefined) {
        break
      }
      this.activeSaveEntry = entry
      this.refreshSaveIndicators()
      this.emit(null, null)
      let ok: boolean = false
      try {
        ok = await this.executeSaveRequest(entry.request)
      } catch (err) {
        ok = false
      }
      this.activeSaveEntry = null
      this.refreshSaveIndicators()
      entry.resolve(ok)
      this.emit(null, null)
    }
  }

  // 真实持久化：只接受已冻结的请求。
  // - 证明批次在请求真正执行时按冻结 proofBarrier 重建：前驱回执已经 ack 的
  //   事件由冻结队列扣除，本次只提交尚未确认的 suffix；统计发送失败/积压不参与
  //   这里的成败判定（Issue #1069）；
  // - 回执必须对应本请求的章节路径/版本基线与正文长度，否则不得据此推进状态；
  // - 只有仍属于当前 session/epoch/chapter 的回执才能写 lastSavedVersion/content。
  private async executeSaveRequest(request: SaveRequest): Promise<boolean> {
    // 切章/重载/同步回填后，旧请求不得再用任何“最新”基线写盘。
    if (!this.isRequestCurrent(request)) {
      hilog.warn(0x0000, 'WritingWorkflowCoordinator',
        `drop stale save request=${request.requestId} chapter=${request.chapterId} epoch=${request.sessionEpoch}`)
      return false
    }
    if (request.baseVersion === null) {
      this.recordSaveFailure('prepare', 'MISSING_BASE_VERSION')
      this.lastSaveFailed = true
      this.saveMessage = this.textProvider(WritingTextKey.SaveError)
      this.emit(null, null)
      return false
    }
    // Issue #1069 复审：批次必须在执行时生成。入队时预生成的批次会包含前驱
    // 已经提交并 ack 的事件，而 baseContent 已推进到前驱回执，Core 的批次校验
    // 会判成 PROOF_BATCH_MISMATCH。这里冻结“上界之前的未确认事实”，重试时
    // 重取同一批（eventId 稳定），成功后只 ack 本次实际提交的 eventId。
    const proofInputs: EditorChangeStatsInput[] = this.statsQueue.freezeProofBatchThrough(
      request.proofBarrier, request.projectId, request.volumeId, request.chapterId)
    const proofBatchJson: string | null = await this.buildProofBatch(proofInputs)
    if (proofBatchJson === null) {
      this.recordSaveFailure('proof_batch', 'PROOF_BATCH_BUILD_FAILED')
      // 批次生成失败：本次保存不提交正文，冻结事实保留，下次保存重取同一批。
      if (this.isRequestCurrent(request)) {
        this.lastSaveFailed = true
        this.saveMessage = this.textProvider(WritingTextKey.SaveError)
      }
      return false
    }
    // 生成批次期间可能切章/重载：这份请求已不属于当前章节，不能再写盘。
    if (!this.isRequestCurrent(request)) {
      hilog.warn(0x0000, 'WritingWorkflowCoordinator',
        `drop save request=${request.requestId} built across session boundary chapter=${request.chapterId}`)
      return false
    }
    this.saveMessage = ''
    this.emit(null, null)

    try {
      // 空正文只有在入队时已确认的授权下才走显式 clear 入口；
      // 保存/清空都携带同一份 Core 生成的证明批次。
      const result = request.allowEmptyOverwrite
        ? await this.bridge.clearChapterVersioned(
            request.chapterId, request.baseVersion, request.baseContent,
            request.revision, proofBatchJson)
        : await this.bridge.saveChapterVersioned(
            request.chapterId, request.text, request.baseVersion, request.baseContent, false,
            request.revision, proofBatchJson)
      if (!result.success || !result.data) {
        this.recordSaveFailure('commit', result.errorCode ?? 'MISSING_SAVE_RECEIPT')
        hilog.error(0x0000, 'WritingWorkflowCoordinator',
          'chapter commit failed code=%{public}s', result.errorCode ?? 'MISSING_SAVE_RECEIPT')
        if (this.isRequestCurrent(request)) {
          this.lastSaveFailed = true
          // 空覆盖被 Core 安全机制拒绝时给出可区分的原因，不把合法清空和存储错误混在一起。
          this.saveMessage = result.errorCode === 'EMPTY_OVERWRITE_BLOCKED'
            ? '正文为空但未确认清空意图，本次未覆盖磁盘内容'
            : this.textProvider(WritingTextKey.SaveFailed)
        }
        return false
      }
      const receipt: ChapterSaveReceipt = result.data
      if (!this.receiptMatchesRequest(request, receipt)) {
        this.recordSaveFailure('receipt', 'SAVE_RECEIPT_MISMATCH')
        // 回执不是这份请求的提交（章节路径/版本基线/正文长度任一不符）：
        // 不能拿它推进 lastSavedVersion，也不能报成功。
        hilog.error(0x0000, 'WritingWorkflowCoordinator',
          `save receipt identity mismatch request=${request.requestId} chapter=${request.chapterId}`)
        if (this.isRequestCurrent(request)) {
          this.lastSaveFailed = true
          this.saveMessage = this.textProvider(WritingTextKey.SaveError)
        }
        return false
      }
      if (!this.isRequestCurrent(request)) {
        // 写盘期间会话已被替换：回执属于旧会话，不得改写新会话基线。
        return false
      }
      this.applySaveReceipt(request, receipt)
      // Issue #1065：只有真正产生 durable 提交的回执才算业务变更（同内容保存
      // 的 no-op 回执 transaction_id 为空）。调度器按用户间隔把多次提交合并成
      // 一次同步，这里不直接发起同步。
      if (receipt.transactionId.length > 0) {
        emitter.emit({ eventId: SYNC_DURABLE_COMMIT_EVENT_ID })
        emitter.emit({ eventId: CHAPTER_SAVED_EVENT_ID }, { data: {
          projectId: request.projectId,
          volumeId: request.volumeId,
          chapterId: request.chapterId,
          wordCount: receipt.wordCount,
          updatedAt: receipt.updatedAt
        } })
      }
      // 正文已 durable：只释放本次执行时实际提交的证明事实；不能按累计 revision
      // 清空，否则并发新编辑会丢失，也不能把前驱已确认的事件重复带走。
      this.statsQueue.acknowledgeProofEvents(this.proofEventIdsOfBatch(proofBatchJson))
      // 只有这次回执能推进直接后继的冻结 base；外部同步/切章/删除不会走到这里。
      this.advanceSuccessors(request, receipt.version)
      return true
    } catch (err) {
      this.recordSaveFailure('commit', 'SAVE_COMMIT_EXCEPTION')
      if (this.isRequestCurrent(request)) {
        this.lastSaveFailed = true
        this.saveMessage = this.textProvider(WritingTextKey.SaveError)
      }
      return false
    } finally {
      this.refreshSaveIndicators()
      this.emit(null, null)
    }
  }

  // 回执身份校验：章节路径、持久化版本基线、正文长度都必须对应这份冻结请求。
  // revision 不进反退 / generation 被替换 / 跳跃多格都视为别人的提交。
  private receiptMatchesRequest(request: SaveRequest, receipt: ChapterSaveReceipt): boolean {
    const base = request.baseVersion
    if (base === null) {
      return false
    }
    const expectedPath = `volumes/${request.volumeId}/chapters/${request.chapterId}/chapter.md`
    if (receipt.chapterRelativePath !== expectedPath) {
      return false
    }
    const version = receipt.version
    if (version.objectGeneration !== base.objectGeneration) {
      return false
    }
    if (version.revision === base.revision) {
      // no-op 保存：正文没有变化，摘要必须与 base 一致。
      if (version.contentSha256 !== base.contentSha256) {
        return false
      }
    } else if (version.revision !== base.revision + 1) {
      return false
    }
    // 正文长度证明回执对应 request.text（UTF-8 字节数，不是 UTF-16 长度）。
    const expectedLen: number = TextOffsetMapper.utf16ToUtf8(request.text, request.text.length)
    return receipt.contentLen === expectedLen
  }

  // 结算显示状态：lastSavedContent 按 request.text；再取 latestSnapshot 结算
  // hasUnsavedChanges / wordCount，保存期间的新输入仍保持未保存。
  private applySaveReceipt(request: SaveRequest, receipt: ChapterSaveReceipt): void {
    // Issue #829 评论 #5995146525：这里不再上报写作统计（改由编辑事务同源上报）。
    this.lastSavedContent = request.text
    // Issue #1059：保存成功后以 receipt.version.contentSha256 作为内容身份。
    this.lastSavedContentHash = receipt.version.contentSha256
    this.lastSavedVersion = receipt.version
    this.hasUnsavedChanges = false
    this.lastSaveFailed = false
    // Issue #1063 复审评论第 4 条：保存成功即退出冲突失败态，旧材料身份不再展示。
    this.lastConflictMaterialDir = ''
    this.lastConflictTransactionId = ''
    const latest = this.editorCoordinator.getSnapshot()
    if (latest) {
      this.content = latest.text
      this.hasUnsavedChanges = latest.text !== request.text
      // Issue #629 评论9 第4项：只有保存期间无新输入时才用 receipt.wordCount 校正实时字数。
      if (latest.text === request.text) {
        this.wordCount = receipt.wordCount
      }
    } else {
      this.wordCount = receipt.wordCount
    }
    this.saveMessage = request.isAutoSave
      ? this.textProvider(WritingTextKey.AutoSaved)
      : this.textProvider(WritingTextKey.Saved)
    this.scheduleSaveMessageClear()
    // 保存成功后回流（contentHash 前进，此时 hasUnsavedChanges=false，页面据此更新接续状态）。
    this.emit(null, null)
  }

  // 只推进“直接前序 = 本次成功请求”且冻结在同一个 base 上的后继请求。
  // 前序失败/外部同步/切章/删除都不会调用这里，旧请求只能带自己的冻结 base 去 CAS/失败。
  private advanceSuccessors(completed: SaveRequest, version: ChapterVersion): void {
    for (const entry of this.saveQueue) {
      const pending = entry.request
      if (pending.predecessorId !== completed.requestId ||
        pending.projectId !== completed.projectId ||
        pending.volumeId !== completed.volumeId ||
        pending.chapterId !== completed.chapterId ||
        pending.sessionId !== completed.sessionId ||
        pending.sessionEpoch !== completed.sessionEpoch) {
        continue
      }
      if (!this.sameVersion(pending.baseVersion, completed.baseVersion)) {
        continue
      }
      pending.baseVersion = version
      pending.baseContent = completed.text
    }
  }

  // Issue #629 评论6 Part G：退后台保存事务。
  // flush input → await coordinator idle → save latest snapshot；不 detach IME、不 close session。
  // Issue #927：返回真实成功/失败结果（只开一次保存事务），失败时保留 hasUnsavedChanges，
  // 调用方不得把「回调已调用」当成「已经落盘」。
  async performBackgroundSave(): Promise<boolean> {
    // 没有打开的编辑会话：没有正文可保存，也没有可结算的原生输入。
    // （不能因此进入 whenIdle：Core 快照不可用绝不代表“已空闲”。）
    if (this.editorCoordinator.getSessionId() === null) {
      return true
    }
    // Issue #1063 复审评论第 2 条：先尝试会话内冲突恢复；失败保留编辑并走既有保存失败状态。
    const conflictFailure = await this.recoverConflictForBarrier('background-save')
    if (conflictFailure !== null) {
      return this.failSaveAfterBarrierFailure(conflictFailure)
    }
    const idleFailure = await this.awaitBridgeIdle()
    if (idleFailure !== null) {
      return this.failSaveAfterBarrierFailure(idleFailure)
    }
    await this.editorCoordinator.whenIdle()
    // 无待保存变化：本次后台事务直接成功，不产生多余 Core 写入。
    if (!this.hasUnsavedChanges) {
      return true
    }
    const snap = this.editorCoordinator.getSnapshot()
    const targetText: string = snap ? snap.text : this.content
    return this.ensureSnapshotSaved(targetText, true, false, this.snapshotSaveSource(snap))
  }

  // ── 同步保存屏障（Issue #923）──

  // 同步事务（手动 / 自动 / 顶栏 / 设置页）的唯一入口是 ActiveWritingSessionRegistry.withSyncBarrier：
  // beginSyncBarrier 结算当前输入并落盘 → Core 全量同步 → reconcileAfterSync 按落盘身份回填本会话
  // → endSyncBarrier 释放。三个方法必须在同一笔同步事务内配对使用。

  // 同步前保存屏障：封输入 → finish composition → drain 输入 → 稳定 snapshot → 精确落盘。
  // 与 performGracefulClose 的区别：**不** close session、不 detach IME、不换章节。
  // 保存失败返回 ok:false 并恢复编辑输入；只有确实完成当前 snapshot 落盘才放行 Core 全量同步。
  async beginSyncBarrier(): Promise<SyncBarrierBeginResult> {
    // Issue #1063 复审评论第 2 条：同步前先在当前会话内重试一次冲突恢复；
    // 失败释放屏障并返回 ok:false，会话/正文/pendingEdits 原样保留，调用方可重试。
    const conflictFailure = await this.recoverConflictForBarrier('sync-barrier')
    if (conflictFailure !== null) {
      this.recordSaveFailure('sync_conflict', conflictFailure.errorCode)
      this.endSyncBarrier()
      return { ok: false }
    }
    // 无编辑会话（零章节工作台 / 尚未打开正文）：无正文可被同步替换，直接放行。
    if (this.editorCoordinator.getSessionId() === null) {
      return { ok: true }
    }
    this.syncBarrierHeld = true
    try {
      // 同一会话边界：先提交 IME composition，再等输入队列空闲，再取稳定 snapshot。
      const finishResult = await this.finishActiveComposition()
      const finishFailure = await this.awaitBridgeFinishEditing()
      if (finishFailure !== null) {
        this.recordSaveFailure('sync_input', finishFailure.errorCode)
        // 原生正文与 Core 未对齐/IME 未真实结算：不放行同步，也不从 Core 覆盖原生正文。
        // 会话、正文与 pendingEdits 仍保留在 bridge，调用方可重试。
        hilog.error(0x0000, 'WritingWorkflowCoordinator',
          `sync blocked by editor barrier failure stage=${finishFailure.stage} code=${finishFailure.errorCode}`)
        this.endSyncBarrier()
        return { ok: false }
      }
      await this.editorCoordinator.whenIdle()
      const snap = this.editorCoordinator.getSnapshot()
      if (finishResult.success === false || snap === null ||
        (snap.composition !== null && snap.composition !== undefined)) {
        this.recordSaveFailure('sync_input', finishResult.errorCode ?? 'UNSETTLED_EDITOR_SNAPSHOT')
        // composition 未结算 / snapshot 丢失：不放行同步（不静默用旧文本覆盖）。
        this.endSyncBarrier()
        return { ok: false }
      }
      const saved: boolean = await this.ensureSnapshotSaved(
        snap.text, false, false, this.snapshotSaveSource(snap))
      if (!saved) {
        // 保存失败：不进入同步，恢复编辑输入。
        this.endSyncBarrier()
        return { ok: false }
      }
      const hash: string | null = this.lastSavedContentHash
      if (hash === null) {
        return { ok: true }
      }
      return { ok: true, contentHash: hash }
    } catch (err) {
      this.recordSaveFailure('sync_preflight', 'SAVE_PREFLIGHT_EXCEPTION')
      this.lastSaveFailed = true
      this.saveMessage = this.textProvider(WritingTextKey.SaveError)
      this.emit(null, null)
      this.endSyncBarrier()
      return { ok: false }
    }
  }

  // 同步后复核当前章节的 Core 落盘身份：
  // - 未变：直接返回 true（endSyncBarrier 统一释放输入封锁）。
  // - 变化：在已无待提交编辑命令前提下，用同一现存 EditorSessionCoordinator 与新内容重新对齐
  //   （close → open 新内容，不新增第二份正文源），更新 lastSavedContent/hash、字数与排版快照。
  // - 发现未提交本地变化 / 无法确认落盘身份：返回 false（明确冲突），
  //   不把远端内容悄悄覆盖成旧文本，也不丢本地输入。
  async reconcileAfterSync(): Promise<boolean> {
    if (!this.syncBarrierHeld) {
      return true
    }
    const chapterAtReconcile: string = this.chapterId
    const result = await this.bridge.loadChapter(chapterAtReconcile)
    if (this.chapterId !== chapterAtReconcile) {
      return false
    }
    if (!result.success || !result.data) {
      // 无法确认 Core 落盘身份：不放行，交由上层按冲突处理。
      return false
    }
    const diskContent: string = result.data.content
    const diskHash: string = result.data.version.contentSha256
    if (this.lastSavedVersion !== null
        && diskHash === this.lastSavedVersion.contentSha256
        && result.data.version.revision === this.lastSavedVersion.revision
        && result.data.version.objectGeneration === this.lastSavedVersion.objectGeneration) {
      // Core 落盘完整版本与屏障放行时一致：本次同步未改动本章。
      return true
    }
    // 磁盘被外部改写（同步下载/其他端提交）：开启新代次。
    // 同步前冻结的保存请求与回执只能失败，不能把同步后的版本当成旧请求的新 base。
    const reconcileEpoch: number = this.beginSessionBoundary()
    // 磁盘已变化：确认没有仍在排队的编辑命令，再决定能否回填。
    const idleFailure = await this.awaitBridgeIdle()
    if (idleFailure !== null) {
      // 原生编辑事实未能结算：不放行回填，交由上层按冲突处理。
      return false
    }
    await this.editorCoordinator.whenIdle()
    if (!this.isReconcileCurrent(reconcileEpoch, chapterAtReconcile)) {
      return false
    }
    const snap = this.editorCoordinator.getSnapshot()
    if (snap === null) {
      // 会话已不存在（页面正在关闭）：只更新投影基线，正文以 Core 落盘为准。
      this.content = diskContent
      this.lastSavedContent = diskContent
      this.lastSavedContentHash = diskHash
      this.lastSavedVersion = result.data.version
      this.hasUnsavedChanges = false
      this.wordCount = result.data.meta.wordCount
      this.emit(null, null)
      return true
    }
    if (snap.text !== this.lastSavedContent) {
      // 屏障之后又出现了未提交的本地变化：明确冲突，由上层提示用户处理。
      return false
    }
    // 同一现存 EditorSessionCoordinator 与新内容重新对齐：close → open 下载后的正文。
    const closed = await this.editorCoordinator.closeAsync()
    if (!closed.success || closed.data !== true) {
      return false
    }
    if (!this.isReconcileCurrent(reconcileEpoch, chapterAtReconcile)) {
      return false
    }
    const reopened = await this.editorCoordinator.open(this.chapterSessionTargetId(), diskContent)
    if (!reopened.success || !reopened.data) {
      return false
    }
    if (!this.isReconcileCurrent(reconcileEpoch, chapterAtReconcile)) {
      return false
    }
    this.content = diskContent
    this.lastSavedContent = diskContent
    this.lastSavedContentHash = diskHash
    this.lastSavedVersion = result.data.version
    this.hasUnsavedChanges = false
    this.wordCount = result.data.meta.wordCount
    // 页面恢复接续选区 / viewport（与 loadChapter 同一 hook），再统一回流重绘。
    const hook = this.sessionOpenedHook
    if (hook !== null) {
      await hook(reopened.data)
    }
    this.emit(reopened.data, null)
    return true
  }

  private isReconcileCurrent(reconcileEpoch: number, chapterId: string): boolean {
    return this.sessionEpoch === reconcileEpoch && this.chapterId === chapterId
  }

  // 释放同步屏障（同步成功 / 失败 / 冲突都必须调用；与 beginSyncBarrier 成对且幂等）。
  endSyncBarrier(): void {
    this.syncBarrierHeld = false
  }

  // ── 清空正文 ──

  // Issue #629 评论 5 第 4 节 + 评论9 第4项 + 评论11 第1项：
  // 清空正文：先等已有输入命令完成，再 replace 整个文本为空。
  async clearDocument(): Promise<void> {
    this.isSaving = true
    this.emit(null, null)
    const finishFailure = await this.awaitBridgeFinishEditing()
    if (finishFailure !== null) {
      // 原生预编辑没有真实结算：保留会话与正文，按既有清空失败状态收尾。
      this.isSaving = false
      this.lastSaveFailed = true
      this.saveMessage = this.textProvider(WritingTextKey.ClearFailed)
      this.emit(null, null)
      return
    }
    await this.editorCoordinator.whenIdle()
    const snap = this.editorCoordinator.getSnapshot()
    if (!snap) {
      this.isSaving = false
      this.lastSaveFailed = true
      this.saveMessage = this.textProvider(WritingTextKey.ClearFailed)
      this.emit(null, null)
      return
    }
    // 若有活跃 composition，先取消再清空。
    if (snap.composition !== null && snap.composition !== undefined) {
      const cancelResult = await this.editorCoordinator.cancelComposition(
        snap.composition.sessionId, snap.composition.generation)
      if (!cancelResult.success) {
        this.isSaving = false
        this.lastSaveFailed = true
        this.saveMessage = this.textProvider(WritingTextKey.ClearFailed)
        this.emit(null, null)
        return
      }
    }
    const fullText: string = snap.text
    const utf8EndByte: number = TextOffsetMapper.utf16ToUtf8(fullText, fullText.length)
    const result = await this.editorCoordinator.replace(
      0, utf8EndByte, '', fullText, EditorTransactionCause.Programmatic)
    this.isSaving = false
    this.emit(null, null)
    if (!result.success) {
      this.lastSaveFailed = true
      this.saveMessage = this.textProvider(WritingTextKey.ClearFailed)
      this.emit(null, null)
      return
    }
    // clear 之后用户立刻打的新字允许继续进入 Dispatcher；ensureSnapshotSaved('') 只保存空基线。
    // 显式“清空章节”是独立用户指令，允许空覆盖；普通输入法删除仍依赖编辑事务意图。
    const afterClear = this.editorCoordinator.getSnapshot()
    const saved: boolean = await this.ensureSnapshotSaved(
      '', false, true, this.snapshotSaveSource(afterClear))
    if (saved) {
      this.saveMessage = this.textProvider(WritingTextKey.Cleared)
      this.scheduleSaveMessageClear()
      this.emit(null, null)
    } else {
      this.lastSaveFailed = true
      this.saveMessage = this.textProvider(WritingTextKey.ClearFailed)
      this.emit(null, null)
    }
  }

  // ── 关闭 / 离开 ──

  // Issue #629 评论6 Part G + 评论7 第5项 + 评论8 第2/3项：统一幂等关闭事务。
  // finishActiveComposition → whenIdle → save → closeAsync。
  // 幂等：closeTask 复用同一 Promise；失败后重置允许重试。
  async performGracefulClose(backup?: (text: string) => Promise<boolean>): Promise<boolean> {
    // 没有打开的编辑会话（零章节工作台 / 加载失败 / 删除活动章节后已关闭）：
    // 没有正文或预编辑需要结算，直接允许离开/切章。
    if (this.editorCoordinator.getSessionId() === null) {
      return true
    }
    if (this.closeTask !== null) {
      return this.closeTask
    }
    const task: Promise<boolean> = this.closeWithConflictRecovery(backup)
    this.closeTask = task
    task.then(
      (closed: boolean) => {
        // 成功关闭：页面即将销毁，保留缓存（不重跑）。失败：重置，允许下次返回重试。
        if (!closed && this.closeTask === task) {
          this.closeTask = null
        }
      },
      () => {
        if (this.closeTask === task) {
          this.closeTask = null
        }
      }
    )
    return task
  }

  // Issue #1063 复审评论第 2 条：关闭前先在当前会话内重试一次冲突恢复。
  // 不可合并冲突返回 false 并保留会话（页面留在本页，可再次尝试），
  // 绝不用 beginSession 清 pendingEdits 来“解锁”关闭。
  private async closeWithConflictRecovery(backup?: (text: string) => Promise<boolean>): Promise<boolean> {
    const conflictFailure = await this.recoverConflictForBarrier('graceful-close')
    if (conflictFailure !== null) {
      this.recordSaveFailure('close_conflict', conflictFailure.errorCode)
      hilog.error(0x0000, 'WritingWorkflowCoordinator',
        `close blocked by unresolved conflict stage=${conflictFailure.stage}`
          + ` code=${conflictFailure.errorCode}`)
      return false
    }
    return this.doGracefulClose(backup)
  }

  // Issue #629 评论7 第5项：真实关闭逻辑（拆出，由 performGracefulClose 幂等包装）。
  // 顺序：finishActiveComposition → whenIdle → save → closeAsync。
  private async doGracefulClose(backup?: (text: string) => Promise<boolean>): Promise<boolean> {
    try {
      // 1. finish 当前 composition：最后的中文 preedit 提交进 committed 正文。
      const finishResult = await this.finishActiveComposition()
      // 2. 等真实 IME commit/cancel 与输入队列稳定；失败保留会话，不 close、不覆盖原生正文。
      const finishFailure = await this.awaitBridgeFinishEditing()
      if (finishFailure !== null) {
        this.recordSaveFailure('close_input', finishFailure.errorCode)
        // 原生正文未能与 Core 对齐：保留原生编辑状态，拒绝关闭。
        hilog.error(0x0000, 'WritingWorkflowCoordinator',
          `close blocked by editor barrier failure stage=${finishFailure.stage}`
            + ` code=${finishFailure.errorCode}`)
        return false
      }
      await this.editorCoordinator.whenIdle()
      // 3. composition 唯一真源是 Core snapshot。finish 失败 / snapshot 丢失 / composition 仍在 → 拒绝关闭。
      const afterFinish = this.editorCoordinator.getSnapshot()
      if (finishResult.success === false || afterFinish === null ||
        (afterFinish.composition !== null && afterFinish.composition !== undefined)) {
        this.recordSaveFailure('close_input', finishResult.errorCode ?? 'UNSETTLED_EDITOR_SNAPSHOT')
        return false
      }
      // 4. 保存稳定 snapshot。正文与随快照冻结的证明批次一次提交（Issue #1069）：
      //    统计发送成功与否不影响这里，证明事实会在回执确认后释放。
      //    即使全文与上次相同也要调用：输入后还原会留下尚未 durable 的证明批次，
      //    Core 需要建仅事件 journal。
      const savedText: string = afterFinish.text
      const sessionId = this.editorCoordinator.getSessionId()
      const epoch = this.sessionEpoch
      const settled: boolean = await this.ensureSnapshotSaved(
        savedText, false, false, this.snapshotSaveSource(afterFinish))
      if (!settled) {
        // 用户显式选择「复制正文并返回」时才能走这条退路。只复制刚刚结算的正文，
        // 复制前后都确认仍是同一会话和内容；复制失败不关闭，且绝不标记正文已保存。
        if (backup === undefined || savedText.length === 0 ||
          !this.backupSnapshotStillCurrent(afterFinish, sessionId, epoch)) {
          return false
        }
        if (!await backup(savedText) || !this.backupSnapshotStillCurrent(afterFinish, sessionId, epoch)) {
          return false
        }
      }
      // 5. 关闭编辑会话。Issue #629 评论9 第2项：先 closeAsync。
      // Issue #629 评论11 第3项：close 必须 success===true && data===true 才算成功。
      const closeResult = await this.editorCoordinator.closeAsync()
      if (!closeResult.success || closeResult.data !== true) {
        this.recordSaveFailure('close_session', closeResult.errorCode ?? 'EDITOR_CLOSE_REJECTED')
        return false
      }
      return true
    } catch (err) {
      this.recordSaveFailure('close', 'SAVE_CLOSE_EXCEPTION')
      return false
    }
  }

  private backupSnapshotStillCurrent(snapshot: EditorSessionSnapshot, sessionId: number | null,
    epoch: number): boolean {
    const latest = this.editorCoordinator.getSnapshot()
    return sessionId !== null && this.editorCoordinator.getSessionId() === sessionId &&
      epoch === this.sessionEpoch && latest !== null && latest.revision === snapshot.revision &&
      latest.text === snapshot.text && (latest.composition === null || latest.composition === undefined)
  }

  private backupLeaveRouteKey(): string {
    const names = this.navPathStack.getAllPathName()
    if (names.length === 0 || names[names.length - 1] !== Routes.Writing) {
      return ''
    }
    const writings = this.navPathStack.getParamByName(Routes.Writing) as WritingRouteParams[]
    const target = writings.length > 0 ? writings[writings.length - 1] : undefined
    if (target === undefined || target.chapterId !== this.chapterId ||
      target.projectId !== this.projectId || target.volumeId !== this.volumeId) {
      return ''
    }
    return JSON.stringify([names.length, target.projectId, target.volumeId, target.chapterId])
  }

  // Issue #629 评论9 第3项 + 评论11 第3项：统一的离开请求入口。
  // 走 NavigationTransactionCoordinator.safePopWithStack（内部先 await leaveGuard=performGracefulClose），
  // 成功才 pop；失败留在本页并提示。
  requestLeave(animated: boolean = true, beforePop?: () => void,
    backup?: (text: string) => Promise<boolean>): Promise<boolean> {
    if (this.leaveTask !== null) {
      return this.leaveTask
    }

    const task: Promise<boolean> = (async () => {
      if (backup !== undefined) {
        // 备份授权只用于这次显式返回，不向其他导航的离开守卫泄漏。
        const route = this.backupLeaveRouteKey()
        if (route.length === 0 || !await this.performGracefulClose(backup) ||
          this.backupLeaveRouteKey() !== route) {
          return false
        }
      }
      const ok = await this.navigation.safePopWithStack(this.navPathStack, animated, beforePop)

      if (!ok) {
        hilog.error(0x0000, 'WritingWorkflowCoordinator', 'requestLeave: graceful close rejected')
        this.saveMessage = this.textProvider(WritingTextKey.LeaveRejected)
        this.emit(null, null)
      }
      return ok
    })()

    this.leaveTask = task
    task.finally(() => {
      if (this.leaveTask === task) {
        this.leaveTask = null
      }
    })
    return task
  }

  // Issue #629 评论14 第1项：宽屏左侧切章节。
  // 先完成当前 Writing 的 performGracefulClose()（safeReplacePathWithStack 内部 guard），
  // 成功后把当前 Writing route 替换成目标章节的 Writing route；失败保持原章节。
  // 返回 false 表示导航事务没有真正替换路由（删除活动章节后的回退依赖它）。
  async switchChapter(chapterId: string, chapterTitle: string, volumeId: string): Promise<boolean> {
    if (chapterId === this.chapterId) {
      return true // 已是当前章节
    }
    const targetKey = `writing:${this.projectId}:${volumeId}:${chapterId}`
    return this.navigation.safeReplacePathWithStack(this.navPathStack, targetKey, () => {
      const replaceParam: WritingRouteParams = {
        chapterId: chapterId,
        chapterTitle: chapterTitle,
        projectId: this.projectId,
        volumeId: volumeId
      }
      this.navPathStack.replacePath({
        name: Routes.Writing,
        param: replaceParam
      })
    })
  }

  // ── 删除活动章节 / 卷（Issue #1069 D）──

  // 删除章节。非活动章节直接走 Core 删除（严格校验 success && data === true）；
  // 被删目标就是当前活动章节时必须先结束输入 → 冻结并保存 → 关闭会话，再让 Core 删除。
  // 删除失败恢复当前会话，页面留在本页；成功清除旧版本与章节身份，由页面切章/离页。
  async deleteChapter(chapterId: string): Promise<WritingDeletionResult> {
    if (chapterId.length === 0) {
      return { deleted: false, activeChapterClosed: false }
    }
    if (chapterId !== this.chapterId) {
      const deleted: boolean = await this.deleteChapterInCore(chapterId)
      return { deleted: deleted, activeChapterClosed: false }
    }
    return this.deleteActiveChapter((): Promise<boolean> => this.deleteChapterInCore(chapterId))
  }

  // 删除卷。包含当前活动章节的卷走同一套保存/关闭流程；其他卷直接删。
  async deleteVolume(volumeId: string): Promise<WritingDeletionResult> {
    if (volumeId.length === 0 || this.projectId.length === 0) {
      return { deleted: false, activeChapterClosed: false }
    }
    if (volumeId !== this.volumeId) {
      const deleted: boolean = await this.deleteVolumeInCore(volumeId)
      return { deleted: deleted, activeChapterClosed: false }
    }
    return this.deleteActiveChapter((): Promise<boolean> => this.deleteVolumeInCore(volumeId))
  }

  private async deleteChapterInCore(chapterId: string): Promise<boolean> {
    try {
      const result = await this.bridge.deleteChapter(chapterId)
      return result.success && result.data === true
    } catch (err) {
      hilog.error(0x0000, 'WritingWorkflowCoordinator', `delete chapter failed: ${err}`)
      return false
    }
  }

  private async deleteVolumeInCore(volumeId: string): Promise<boolean> {
    try {
      const result = await this.bridge.deleteVolume(this.projectId, volumeId)
      return result.success && result.data === true
    } catch (err) {
      hilog.error(0x0000, 'WritingWorkflowCoordinator', `delete volume failed: ${err}`)
      return false
    }
  }

  // 活动章节/卷的删除事务：结束输入 → 冻结并保存 → 关闭会话 → Core 删除。
  // - 屏障/保存失败：会话与正文都还在，本次不删除（页面按既有失败状态提示）；
  // - 删除失败：恢复当前会话，页面继续留在本页；
  // - 删除成功：清除旧版本与章节身份（含该章未提交的证明事实），页面切章或离页。
  private async deleteActiveChapter(
    deleteInCore: () => Promise<boolean>): Promise<WritingDeletionResult> {
    const closed: boolean = await this.performGracefulClose()
    if (!closed) {
      return { deleted: false, activeChapterClosed: false }
    }
    const deleted: boolean = await deleteInCore()
    if (!deleted) {
      await this.restoreSessionAfterFailedDelete()
      return { deleted: false, activeChapterClosed: true }
    }
    this.resetAfterActiveChapterDeleted()
    return { deleted: true, activeChapterClosed: true }
  }

  // 删除失败：用已落盘正文恢复当前会话，页面留在本页可继续写（不能只刷新目录树）。
  private async restoreSessionAfterFailedDelete(): Promise<void> {
    // 新代次：关闭前在飞的旧保存请求回执不能再改写恢复后的基线。
    this.beginSessionBoundary()
    // closeTask 里缓存的是“已关闭”的成功结果，恢复会话后必须允许重新关闭。
    this.closeTask = null
    try {
      const reopened = await this.editorCoordinator.open(
        this.chapterSessionTargetId(), this.lastSavedContent)
      if (!reopened.success || reopened.data === undefined) {
        // 会话恢复失败：给出明确失败状态，页面不会把空会话当成可继续写。
        this.lastSaveFailed = true
        this.saveMessage = this.textProvider(WritingTextKey.SaveFailed)
        this.emit(null, null)
        return
      }
      this.proofBaselineSent = false
      this.hasUnsavedChanges = false
      const hook = this.sessionOpenedHook
      if (hook !== null) {
        await hook(reopened.data)
      }
      this.emit(reopened.data, null)
    } catch (err) {
      hilog.error(0x0000, 'WritingWorkflowCoordinator',
        `restore session after failed delete failed: ${err}`)
      this.emit(null, null)
    }
  }

  // 活动章节/卷已删除：清除旧版本、正文投影与章节身份；该章未提交的证明事实一并丢弃
  // （Core 不会再接受这个章节的正文，保留只会变成无法解析的保存请求）。
  private resetAfterActiveChapterDeleted(): void {
    const deletedChapterId: string = this.chapterId
    this.beginSessionBoundary()
    this.closeTask = null
    this.statsQueue.discardProofFacts(this.projectId, this.volumeId, deletedChapterId)
    this.content = ''
    this.wordCount = 0
    this.hasUnsavedChanges = false
    this.lastSavedContent = ''
    this.lastSavedContentHash = null
    this.lastSavedVersion = null
    this.lastSaveFailed = false
    this.saveMessage = ''
    this.proofBaselineSent = false
    this.chapterId = ''
    this.emit(null, null)
  }

  // ── 内部工具 ──

  // 提交当前活跃的 IME composition（如果有）。
  // composition 唯一真源是 Core snapshot：从 snapshot.composition 读 sessionId/generation。
  // 无 composition 时 no-op（返回 success）。
  private async finishActiveComposition(): Promise<ResultEnvelope<EditorEditResult>> {
    const snap = this.editorCoordinator.getSnapshot()
    if (!snap || snap.composition === null || snap.composition === undefined) {
      return { success: true }
    }
    const comp = snap.composition
    return this.editorCoordinator.finishComposition(comp.sessionId, comp.generation)
  }

  // 保存 / 清空成功提示 2s 后自动清除（与页面原行为一致）。
  private scheduleSaveMessageClear(): void {
    this.saveMessageTimer = setTimeout(() => {
      this.saveMessageTimer = -1
      this.saveMessage = ''
      this.emit(null, null)
    }, 2000)
  }
}
