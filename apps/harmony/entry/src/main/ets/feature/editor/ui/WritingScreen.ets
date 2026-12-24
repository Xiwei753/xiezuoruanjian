import { openChapterLinksDialog } from '../annotation/ChapterLinksDialog'
import { Routes, StarMapRouteParams, WorkspaceRouteParams, WritingRouteParams } from '../../../app/navigation/Routes'
import { WideLayoutMode, WIDE_LEFT_PANE_WIDTH_VP, WIDE_RIGHT_CONTENT_WIDTH_VP, WIDE_TOOL_RAIL_WIDTH_VP } from '../../../app/navigation/wide/WideLayoutMode'
import hilog from '@ohos.hilog'
import { emitter } from '@kit.BasicServicesKit'
import { NavigationTransactionCoordinator } from '../../../app/navigation/NavigationTransactionCoordinator'
import { IWriterCoreBridge } from '../../../corebridge/IWriterCoreBridge'
import { LocalSettings, ThemeMode } from '../../../corebridge/dto/SettingsDtos'
import { HarmonyThemeAdapter, ThemeConfig, ThemeObserver, ThemeUpdateParams, ThemeObserverImpl } from '../../../ui/theme/HarmonyThemeAdapter'
import { HarmonyLifecycle, AutoSaveLifecycleObserver, ShareLifecycleObserver } from '../../../platform/lifecycle/HarmonyLifecycle'
import { getAppContext, getAppDataRoot, getBridge } from '../../../app/AppContext'
import { AdaptiveContext, AdaptiveState, AdaptiveObserver, SimpleAdaptiveObserver, getAdaptiveState } from '../../../ui/adaptive/AdaptiveContext'
import { EditorSessionCoordinator } from '../session/EditorSessionCoordinator'
import {
  WritingWorkflowCoordinator,
  WritingWorkflowConfig,
  WritingWorkflowUpdate,
  WritingTextKey,
  WritingTextProvider,
  WritingDeletionResult
} from '../session/WritingWorkflowCoordinator'
import { NativeEditorSessionBridge } from '../interop/NativeEditorSessionBridge'
import { EditorStatsQueue } from '../stats/EditorStatsQueue'
import { WritingSessionTracker } from '../stats/WritingSessionTracker'
import { EditorEditResult, EditorSessionSnapshot, EditorEditOutcome } from '../../../corebridge/dto/EditorDtos'
import { EditorTransactionCause, EditorOperationKind } from '../../../corebridge/dto/EditorDtos'
import { NativeRichEditorBridge, EditorConflictPayload } from '../input/NativeRichEditorBridge'
import { ConflictRecoveryResult } from '../session/editor_reconcile_logic'
import { SujianEditor } from './SujianEditor'
import { EditorFontFile } from '../../../platform/font/EditorFontFile'
import { ProofReplayPanel } from './ProofReplayPanel'
import { PANE_HANDLE_WIDTH_VP } from './wide/WidePaneDivider'
import { WritingOperationsButton } from './WritingOperationsButton'
import { WideWritingWorkbench } from './wide/WideWritingWorkbench'
// Issue #825 复核8第 3 点：订阅"刚落盘的 LocalSettings"广播，
// 让宽屏设置浮层的改动实时回流到本页（对齐 Linux 的 settingsBackend.onSettings_changed）。
import { LocalSettingsStore } from '../../../feature/settings/presentation/LocalSettingsStore'
import { SYNC_DURABLE_COMMIT_EVENT_ID } from '../../../feature/settings/presentation/SyncRunTypes'
import {
  SyncRunListener,
  SyncRunPresentationState,
  SyncRunSnapshot
} from '../../../feature/settings/presentation/SyncRunPresentationState'
import { ActiveWritingSessionRegistry } from '../session/ActiveWritingSessionRegistry'
import { TextOffsetMapper } from '../input/TextOffsetMapper'
import { EditorViewportState } from '../render/EditorViewportState'
import { AppContinuationService } from '../../../platform/continuity/AppContinuationService'
import { ContinuationPayload } from '../../../platform/continuity/ContinuationPayload'
import { ContinuationSnapshotStore } from '../../../platform/continuity/ContinuationSnapshotStore'
import { NearbyDeviceSyncCoordinator } from '../../../platform/peer/NearbyDeviceSyncCoordinator'
import { HarmonyShareService } from '../../../platform/share/HarmonyShareService'
import { SharePayload } from '../../../platform/share/SharePayload'
import { LifecycleObserver } from '../../../platform/lifecycle/HarmonyLifecycle'
import { ChapterMeta, ProjectTree, VolumeTree } from '../../../corebridge/dto/ProjectDtos'
import { NavigationChromeStore } from '../../../app/navigation/NavigationChromeStore'
import {
  ScreenRole,
  ActionSlot,
  ActionRole,
  resolveScreenPolicy
} from '../../../app/navigation/ScreenSemantics'
import { PlatformApiResolver } from '../../../platform/version/PlatformApiResolver'
import { HarmonyDeviceIdentity } from '../../../platform/identity/HarmonyDeviceIdentity'
import { TrustedDeviceService } from '../../../platform/device/TrustedDeviceService'
import { HdsWritingDestinationApi23 } from '../../../app/navigation/impl/api23/HdsWritingDestinationApi23'
import { sortedHeaderTrailingActions } from '../../../app/navigation/NavigationHeaderActionModel'
import { NavigationHeaderActionDispatcher } from '../../../app/navigation/NavigationHeaderActionDispatcher'
import { ProjectWorkspaceViewModel } from '../../project/presentation/ProjectWorkspaceViewModel'
import { CorrectionCoordinator, CorrectionPresentationState } from '../correction/CorrectionCoordinator'
import { correctionFailureMessage } from '../correction/CorrectionUiMessages'
import {
  CorrectionExactIgnoreDto,
  CorrectionExactIgnoresDto,
  CorrectionExactIgnoreScope,
  MappedCorrectionSuggestion
} from '../correction/CorrectionDtos'
import { CorrectionIgnoreScope } from '../correction/ICorrectionBridge'
import { ResultEnvelope } from '../../../corebridge/dto/ResultEnvelope'
import { NativeCorrectionBridge } from '../correction/NativeCorrectionBridge'
import { CorrectionSuggestionsPanel } from '../correction/CorrectionSuggestionsPanel'
import { CorrectionResourceImporter } from '../correction/CorrectionResourceImporter'
import { NativeAnnotationBridge } from '../../../corebridge/native/NativeAnnotationBridge'
import {
  AnnotationEditDto, AnnotationObjectRefDto, AnnotationTargetDto, AnnotationTextAnchorDto,
  ChapterAnnotationsDto
} from '../../../corebridge/dto/AnnotationDtos'
import { AnnotationPanel } from '../annotation/AnnotationPanel'

// Issue #920 A：写作页不再向 Core 要七角色 bounds，布局由 ArkUI 自适应自行决定。
// Issue #932 / #972 复核：宽窄形态统一由 PrimaryTabShell 传入的 WideLayoutMode 判定，
// 不再维护写作页私有的宽屏断点（原 WORKBENCH_MIN_WIDTH_VP = 696 已删除）。
// 下面是平台自己的面板尺寸与正文最小宽度（vp），不再从 Core 的 WorkbenchLayoutPlan 取。
// 宽屏外壳与各页面共用默认栏宽；显式拖动才修改写作页的期望宽度。
const EDITOR_MIN_WIDTH_VP: number = 240

// 时钟刷新间隔（ms）。秒级跳动对手稿里的 HH:mm 没有意义，30s 对齐即可。
const STATUS_CLOCK_INTERVAL_MS: number = 30000
// 接续状态 trailing 防抖：连续输入/选区/视口变化只在停顿后发布一次；离页/后台保存前 flush。
const CONTINUATION_STATE_DEBOUNCE_MS: number = 500
// 有标注章节：applyAnnotationEdits 后合并整章 getChapterAnnotations，避免每键整章重拉。
const ANNOTATION_REFRESH_DEBOUNCE_MS: number = 250

interface HyperlinkChoice {
  target: AnnotationTargetDto
  label: string
}

interface HyperlinkChoiceButton {
  value: string
  action: () => void
}

// Issue #750 评论 5805761237：移除 EditableTitleBarV2 相关 import。
// 返回入口和标题改由 NavDestination 原生标题栏承载。

// Issue #981：写作计时生命周期观察者。ArkTS 不允许把接口实现写成无类型对象字面量，
// 这里用显式类承载同一组前后台/焦点回调。
class WritingSessionLifecycleObserver implements LifecycleObserver {
  private tracker: WritingSessionTracker

  constructor(tracker: WritingSessionTracker) {
    this.tracker = tracker
  }

  onForeground(): void {
    this.tracker.resume()
  }

  onBackground(): void {
    this.tracker.pause('background')
  }

  onFocus(): void {
    this.tracker.resume()
  }

  onBlur(): void {
    this.tracker.pause('windowInactive')
  }

  onDestroy(): void {
    this.tracker.close('close')
  }
}

// Issue #1064：纠错周期只在前台活动章节运行；退后台/失焦停止本章 timer，
// 回到前台只恢复缓存并重新启动 60s 周期，不立即扫描。
class CorrectionScheduleLifecycleObserver implements LifecycleObserver {
  private coordinator: CorrectionCoordinator

  constructor(coordinator: CorrectionCoordinator) {
    this.coordinator = coordinator
  }

  onForeground(): void {
    this.coordinator.onPageForeground()
  }

  onBackground(): void {
    this.coordinator.onPageBackground()
  }

  onFocus(): void {
    this.coordinator.onPageForeground()
  }

  onBlur(): void {
    this.coordinator.onPageBackground()
  }

  onDestroy(): void {
    this.coordinator.onPageBackground()
  }
}

@Component
export struct WritingScreen {
  @StorageProp('bodyEditorFontFamily') private editorFontFamily: string = ''
  navPathStack: NavPathStack = new NavPathStack()
  // Issue #972 复核：宽窄形态由 PrimaryTabShell 唯一判定后传入，页面不再自行推断。
  @Prop layoutMode: WideLayoutMode = WideLayoutMode.Compact
  @State chapterId: string = ''
  @State chapterTitle: string = ''
  @State projectId: string = ''
  @State volumeId: string = ''
  // 正文与磁盘基线只用于分享载荷兜底/内部状态，不在 build()/子组件中展示，避免每键驱动渲染。
  private content: string = ''
  @State correctionSuggestions: MappedCorrectionSuggestion[] = []
  @State correctionIsChecking: boolean = false
  @State correctionErrorMessage: string = ''
  // Issue #1054：校对资源/模型状态与最近一次检查结果必须真实显示，不能只写日志。
  @State correctionResourceState: string = 'uninitialized'
  @State correctionResourceMessage: string = '校对资源尚未初始化'
  @State correctionCheckMessage: string = ''
  // Issue #1064：面板的已校对/待校对进度与周期检查状态。
  @State correctionCheckedBytes: number = 0
  @State correctionTotalBytes: number = 0
  @State correctionPendingBytes: number = 0
  @State correctionHasUncheckedSegments: boolean = false
  @State correctionProgressKnown: boolean = false
  @State correctionSheetOpen: boolean = false
  @State annotationPanelOpen: boolean = false
  @State proofReplayOpen: boolean = false
  @State annotationTarget: AnnotationObjectRefDto | null = null
  @State annotationErrorMessage: string = ''
  @State chapterAnnotations: ChapterAnnotationsDto | null = null
  @State annotationBaselineId: string = ''
  private annotationBaselineRevision: number = -1
  private annotationBaselineRefresh: Promise<void> = Promise.resolve()
  private pendingAnnotationEdits: number = 0
  private nextAnnotationEditBaseRevision: number = -1
  // 当前章节标注存在性：成功加载一次整章标注后才知道；未知时保持保守（按有标注路径处理）。
  private annotationPresenceKnown: boolean = false
  private annotationChapterHasContent: boolean = false
  // 有标注章节的整章标注刷新 trailing 定时器；逐键仍同步 applyAnnotationEdits 以保持重映射。
  private annotationRefreshTimer: number = -1
  @State wordCount: number = 0
  @State isLoading: boolean = true
  @State isSaving: boolean = false
  @State errorMessage: string = ''
  @State saveMessage: string = ''
  @State settings: LocalSettings = {
    editorFontSize: 16,
    editorLineSpacingMultiplier: 1.8,
    themeMode: 'system',
    appearanceMode: 'system',
    colorSource: 'built_in',
    dynamicColorEnabled: false,
    selectedBuiltinThemeId: '',
    selectedPaletteId: '',
    locale: null,
    autoSaveEnabled: true,
    autoSaveDelayMs: 30000,
    autoIndentEnabled: true,
    autoIndentWidth: 2,
    editorTypingAnimationEnabled: false,
    editorSmoothCursorEnabled: false,
    editorTypingAnimationDurationMs: 100,
    editorSmoothCursorDurationMs: 80,
    aiEnabled: false,
    statsDeviceId: null,
    editorCoordinatedTextCursorAnimationEnabled: false,
    diagnosticsEnabled: false,
    diagnosticsVerbose: false
  }
  // 跨设备稳定内容身份（Issue #629 评论 5 第 8 节），来自协调器回流。
  @State lastSavedContentHash: string | null = null
  @State hasUnsavedChanges: boolean = false
  @State isAutoSaving: boolean = false
  @State lastSaveFailed: boolean = false
  // Issue #1063 复审评论第 4 条：最近一次 Core 成功回执的冲突材料目录（无材料时为空串）。
  @State conflictMaterialDir: string = ''
  @State themeConfig: ThemeConfig = HarmonyThemeAdapter.getInstance().getCurrentTheme()
  @State adaptiveState: AdaptiveState = getAdaptiveState()
  // 编辑会话协调器（唯一编辑命令入口），由协调器持有并驱动。
  private editorCoordinator: EditorSessionCoordinator = new EditorSessionCoordinator(new NativeEditorSessionBridge())
  // Issue #1034：RichEditor 桥接，替代旧的 presentationUpdate/motionPolicy。
  // RichEditor 自行处理滚动、选区、IME；输入通过 NativeRichEditorBridge 转发给 coordinator。
  private richEditorBridge: NativeRichEditorBridge = new NativeRichEditorBridge(this.editorCoordinator)
  // Issue #629 评论14 第1项：宽屏双栏模式下的目录数据。
  @State volumeTrees: VolumeTree[] = []
  // Issue #829 手稿：章节树的作品名分组头。
  @State projectTitle: string = ''
  // Issue #829：底部状态栏的时钟（HH:mm），只做展示，不参与任何业务判定。
  @State clockText: string = ''
  // Issue #829 评论3第2项：状态栏两段进度数据都来自 Core，端侧不自己算。
  @State sessionCharsPerHour: number | null = null
  @State todayTypedChars: number = 0
  @State dailyWritingGoal: number = 0
  @State expandedVolumes: Set<string> = new Set()
  @State isTreeLoading: boolean = false
  // Issue #880 修复2：目录树加载失败标志，WideChapterTree 据此显示错误提示和重试按钮。
  @State projectTreeError: boolean = false
  // Issue #920 A：左右 pane 的展开状态只属于 ArkUI，纯平台 UI 状态，不进 Core。
  @State wideTopBarCollapsed: boolean = false
  @State leftPaneCollapsed: boolean = false
  @State rightPaneCollapsed: boolean = true
  @State toolRailHidden: boolean = false
  @State toolPaneWidthVp: number = WIDE_RIGHT_CONTENT_WIDTH_VP
  @State workbenchRowWidthVp: number = 0
  // Issue #829：手稿把最右 ToolRail 固定成“星图 / AI”。
  @State selectedToolKey: string = 'starmap'
  // 当前 UI 滚动位置（viewport），接续恢复时只设 UI，不写 Core。
  // Issue #1063 评论第 6 条：由 SujianEditor 的真实视口回调持续更新。
  @State currentViewport: EditorViewportState | null = null
  // 接续状态 trailing 防抖句柄（输入/选区/视口共用，避免每次变化都整章算 hash 并保存快照）。
  private continuationStateTimer: number = -1
  // Issue #768 评论5835171266 第3项：API23+ 时用 HdsNavDestination 替代 NavDestination。
  @State useHdsNav: boolean = false
  // Issue #784 评论5857397503 第4点 / Issue #825 复核第2项：headerActions 由 WritingScreen
  // 唯一持有（窄屏页头胶囊与宽屏顶部工具条右侧动作读同一份数组）。
  @State headerActions: ActionSlot[] = []
  // Issue #825 复核第1项：窗口由窄变宽时，adaptive observer 第一次进入 Workbench
  // 也要触发一次目录树加载，不能只在 aboutToAppear 加载。
  private wideWorkbenchTreeLoaded: boolean = false
  // Issue #880 修复2：复用进行中的加载任务，避免并发请求覆盖目录状态。
  private projectTreeLoadTask: Promise<boolean> | null = null

  // Issue #825 复核8第 3 点：顶栏字号 / 行距的"编辑中草稿值"（响应式 @State）。
  @State editorFormatDraftLineSpacing: number = 0

  // Issue #825 复核8第 3 点：订阅"刚落盘的 LocalSettings"广播。
  private unsubscribeLocalSettings: (() => void) | null = null

  private bridge: IWriterCoreBridge = getBridge()
  private themeAdapter: HarmonyThemeAdapter = HarmonyThemeAdapter.getInstance()
  private lifecycle: HarmonyLifecycle = HarmonyLifecycle.getInstance()
  private autoSaveObserver: AutoSaveLifecycleObserver | null = null
  private themeObserver: ThemeObserver | null = null
  private adaptiveObserver: AdaptiveObserver | null = null
  private correctionCoordinator: CorrectionCoordinator = new CorrectionCoordinator(
    new NativeCorrectionBridge(), this.editorCoordinator)
  private annotationBridge: NativeAnnotationBridge = new NativeAnnotationBridge()
  private annotationEditQueue: Promise<void> = Promise.resolve()
  private correctionModelCleanupQueue: Promise<void> = Promise.resolve()
  // Issue #1034：旧的自研编辑器组件（inputAdapter/selectionController/harmonyImeConnection/dispatcher）
  // 已移除，RichEditor 自行处理 IME/选区/输入。
  // Share 生命周期服务（Issue #629 评论 5 第 7 节）：碰一碰/隔空传送由页面拥有生命周期。
  private shareService: HarmonyShareService = HarmonyShareService.getInstance()
  // Issue #829 评论 #5995146525：本页编辑会话的统计入口。正文证明事实按会话持有；
  // 实际统计写入由 EditorStatsQueue 内的进程级 actor 串行执行，不随页面销毁
  // （Issue #1069 复审 #7250901967）。
  private editorStatsQueue: EditorStatsQueue = new EditorStatsQueue(this.bridge, 'harmony')
  // Issue #981：真实前台写作计时；与编辑字数事件共用同一条进程级串行统计队列。
  private writingSessionTracker: WritingSessionTracker = new WritingSessionTracker(this.editorStatsQueue, 'harmony')
  private writingSessionLifecycleObserver: LifecycleObserver | null = null
  // Issue #1064：纠错调度生命周期与同步回流（只恢复缓存）。
  private correctionScheduleObserver: LifecycleObserver | null = null
  private syncRunUnsubscribe: (() => void) | null = null
  private lastSyncPhase: string = 'idle'
  // Issue #920 A：写作流程协调器。页面只把事件交给它，并映射它产出的显示状态。
  private writingTextProvider: WritingTextProvider = (key: WritingTextKey): string => this.resolveWritingText(key)
  private writingWorkflow: WritingWorkflowCoordinator = new WritingWorkflowCoordinator(
    this.bridge,
    this.editorCoordinator,
    this.editorStatsQueue,
    this.writingSessionTracker,
    NavigationTransactionCoordinator.getInstance(),
    this.writingTextProvider
  )
  // Issue #920 A：卷/章节创建/删除复用工作区 ViewModel 的共享业务入口，写作页不再维护第二套规则。
  private workspaceViewModel: ProjectWorkspaceViewModel = new ProjectWorkspaceViewModel()
  // Share 生命周期观察者：onForeground 重新注册，onBackground stop（成对）。
  private shareLifecycleObserver: LifecycleObserver | null = null
  // 接续进入时携带的编辑器状态（selection/cursor/viewport/contentHash），loadChapter 恢复时消费。
  private continuationParams: WritingRouteParams | null = null
  // Issue #988：未保存正文快照按 1.5s 合并发送，避免每次按键都切分文本消息。
  private continuationPublishTimer: number = -1
  private lastContinuationPublishAt: number = 0
  private pendingContinuationSnapshotId: string = ''
  // 上次哈希对应的正文引用与结果：同一 snap.text 引用不重复整章 FNV。
  private lastContinuationHashText: string | null = null
  private lastContinuationHash: string = ''
  // Issue #1034：viewportController 和 editorScroller 已移除，RichEditor 自行处理滚动。
  // Issue #629 评论14 第2项：离开守卫唯一 token。
  private leaveGuardToken: number = -1
  // Issue #923：活跃写作会话注册 token（aboutToDisappear 精确注销自身）。
  private activeSessionToken: (() => void) | null = null
  // Issue #829：状态栏时钟 interval 句柄，-1 表示未启动。
  private clockTimer: number = -1

  async aboutToAppear() {
    hilog.info(0x0000, 'WritingScreen', 'route name=Writing')
    const fontContext = getAppContext().getAbilityContext()
    if (fontContext !== null) {
      void EditorFontFile.initialize(fontContext)
    }
    // Issue #829：底部状态栏时钟。30s 对齐一次，aboutToDisappear 里成对 clearInterval。
    this.refreshClockText()
    this.clockTimer = setInterval(() => {
      this.refreshClockText()
      // Issue #829 评论2第2项：「字/时」展示的是分钟级速度折算，必须跟着时间走。
      this.refreshWritingStatusData().catch(() => {})
      // Issue #981：写作中每约 30 秒落一段已测时间，异常退出最多丢一个片段。
      this.writingSessionTracker.heartbeat()
    }, STATUS_CLOCK_INTERVAL_MS)
    // Issue #768 评论5835171266 第3项：检测 API Level，决定是否使用 HdsNavDestination。
    this.useHdsNav = PlatformApiResolver.getInstance().isApiAtLeast(23)
    // Issue #784 评论5857397503 第4点 + Issue #825 复核第2点：HeaderTrailing 动作统一解析一次。
    this.resolveHeaderActions()
    const paramsArr = this.navPathStack.getParamByName(Routes.Writing) as WritingRouteParams[]
    const params = paramsArr && paramsArr.length > 0 ? paramsArr[paramsArr.length - 1] : null
    if (params) {
      this.projectId = params.projectId || ''
      this.volumeId = params.volumeId || ''
      this.chapterId = params.chapterId || ''
      this.chapterTitle = params.chapterTitle || ''
      const initialTree = params.initialProjectTree
      params.initialProjectTree = undefined
      if (initialTree !== undefined && initialTree.project.id === this.projectId &&
        this.layoutMode === WideLayoutMode.Wide) {
        this.applyProjectTree(initialTree)
      }
      this.continuationParams = params
    }

    this.correctionCoordinator.setStateListener((state: CorrectionPresentationState): void => {
      // 只在展示值真正变化时写入 @State，避免等价状态反复触发页面重绘。
      if (this.correctionSuggestions !== state.suggestions) {
        this.correctionSuggestions = state.suggestions
      }
      if (this.correctionIsChecking !== state.isChecking) {
        this.correctionIsChecking = state.isChecking
      }
      if (this.correctionErrorMessage !== state.errorMessage) {
        this.correctionErrorMessage = state.errorMessage
      }
      if (this.correctionResourceState !== state.resourceState) {
        this.correctionResourceState = state.resourceState
      }
      if (this.correctionResourceMessage !== state.resourceMessage) {
        this.correctionResourceMessage = state.resourceMessage
      }
      if (this.correctionCheckMessage !== state.checkMessage) {
        this.correctionCheckMessage = state.checkMessage
      }
      if (this.correctionCheckedBytes !== state.checkedBytes) {
        this.correctionCheckedBytes = state.checkedBytes
      }
      if (this.correctionTotalBytes !== state.totalBytes) {
        this.correctionTotalBytes = state.totalBytes
      }
      if (this.correctionPendingBytes !== state.pendingBytes) {
        this.correctionPendingBytes = state.pendingBytes
      }
      if (this.correctionHasUncheckedSegments !== state.hasUncheckedSegments) {
        this.correctionHasUncheckedSegments = state.hasUncheckedSegments
      }
      if (this.correctionProgressKnown !== state.progressKnown) {
        this.correctionProgressKnown = state.progressKnown
      }
    })
    this.correctionCoordinator.setScanCompletionListener((): void => {
      void this.cleanupInactiveCorrectionModels().catch(() => {})
      // Issue #1064 复审 #7196305554：校对结果已由 Core 持久事务 + mutation
      // 账本落盘；批次完成后唤醒既有 durable 上传调度，由调度器按版本比对
      // 合并上传，不在这里另起同步循环。
      emitter.emit({ eventId: SYNC_DURABLE_COMMIT_EVENT_ID })
    })
    // Issue #1064：模型只在真正需要扫描时准备；冷启动缓存全部有效就不加载 ONNX。
    this.correctionCoordinator.setModelPreparationHandler(
      (): Promise<void> => this.ensureBundledCorrectionModel())
    // Issue #920 A：把路由上下文交给协调器，并注册显示状态回流 + 会话打开后的平台侧恢复。
    const workflowConfig: WritingWorkflowConfig = {
      chapterId: this.chapterId,
      projectId: this.projectId,
      volumeId: this.volumeId,
      navPathStack: this.navPathStack
    }
    this.writingWorkflow.configure(workflowConfig)
    this.writingWorkflow.setSessionOpenedHook((snap: EditorSessionSnapshot): Promise<void> => {
      // Issue #1064：开章/冷启动只恢复缓存，不在这里初始化模型；真正需要
      // 扫描时由 CorrectionCoordinator 的 modelPreparationHandler 延迟准备。
      return this.restoreContinuationEditorState(snap)
    })
    this.writingWorkflow.setListener((update: WritingWorkflowUpdate): void => {
      this.applyWorkflowUpdate(update)
    })
    this.writingWorkflow.setBridgeWhenIdle((): Promise<void> => this.richEditorBridge.whenIdle())
    this.writingWorkflow.setBridgeFinishEditingAndWhenIdle((): Promise<void> => this.richEditorBridge.finishEditingAndWhenIdle())
    // Issue #1063 复审评论第 2 条：保存/同步/关闭前先尝试会话内冲突恢复（可验证 rebase）。
    // 不可合并的冲突仍保留在 bridge 原生正文 + pendingEdits，走既有保存失败提示。
    this.writingWorkflow.setBridgeRetryReconcile(
      (): Promise<ConflictRecoveryResult> => this.richEditorBridge.retryReconcile())
    // Issue #1063 复审评论第 4 条：冲突材料只走协调器 persistEditorConflict。
    // 协调器直接调用 Core 专用材料入口（只写材料、不发布正文），成功回执才记为已持久化；
    // 实际材料目录随既有保存失败状态回流，页面不另造第二套保存/材料流程。
    this.richEditorBridge.setConflictPersistenceHandler(
      (payload: EditorConflictPayload) => this.writingWorkflow.persistEditorConflict(payload))
    // Issue #1054：保存路径只接受“用户删除事务把当前非空会话删空”的精确 session/revision 意图，
    // 程序性初始空视图或未加载章节不会产生该意图。
    this.writingWorkflow.setEmptyDocumentIntentCheck(
      (sessionId: number, revision: number): boolean =>
        this.richEditorBridge.isLegitimateEmptyDocument(sessionId, revision))

    // Issue #923：把本页工作流登记为活跃写作会话（宽窄屏共用同一实例，
    // 不按布局创建第二份同步会话）；同步事务从这里取得保存屏障与同步后的会话回填入口。
    this.activeSessionToken = ActiveWritingSessionRegistry.getInstance().register(this.writingWorkflow)


    if (params) {
      // 只要有 projectId 就加载目录树；有有效 chapterId 才加载正文和打开编辑会话。
      this.ensureWorkbenchProjectTree()
      this.refreshWritingStatusData()
      void this.loadDailyWritingGoal()
      if (this.chapterId.length > 0) {
        this.loadWritingContent()
      } else {
        this.isLoading = false
      }
    }

    const self = this
    this.themeObserver = new ThemeObserverImpl((theme: ThemeConfig) => {
      self.themeConfig = theme
    })
    this.themeAdapter.addObserver(this.themeObserver!)

    this.adaptiveObserver = new SimpleAdaptiveObserver((state: AdaptiveState) => {
      self.adaptiveState = state
      // Issue #825 复核第1项：窗口从窄变宽时第一次进入 Workbench 也要补一次目录树。
      self.ensureWorkbenchProjectTree()
    })
    AdaptiveContext.getInstance().addObserver(this.adaptiveObserver!)

    // Issue #629 评论6 Part G：退后台用 performBackgroundSave（flush+idle+save）。
    // Issue #927：回调改为返回真实成功/失败；Lifecycle 把全部后台保存和诊断归档
    // 包在同一个 HarmonyBackgroundSaveTask 短时任务中，页面只接收保存结果。
    this.autoSaveObserver = new AutoSaveLifecycleObserver(
      (): Promise<boolean> => {
        // 退后台保存前先把防抖中的接续状态发布为最终态。
        this.flushContinuationState()
        return this.writingWorkflow.performBackgroundSave()
      },
      this.settings.autoSaveDelayMs,
      this.settings.autoSaveEnabled,
      (success: boolean): void => { this.onBackgroundSaveResult(success) }
    )
    this.lifecycle.addObserver(this.autoSaveObserver)
    // 页面出现时通常已经在前台，addObserver 不会补发 onForeground，显式起一次。
    this.autoSaveObserver.reconfigure(
      this.settings.autoSaveEnabled,
      this.settings.autoSaveDelayMs,
      this.lifecycle.isForeground()
    )

    // Issue #981：窗口前后台/焦点变化立即结算计时片段；回到前台只解灰，不补算离开期间。
    const sessionObserver: LifecycleObserver = new WritingSessionLifecycleObserver(this.writingSessionTracker)
    this.writingSessionLifecycleObserver = sessionObserver
    this.lifecycle.addObserver(sessionObserver)
    // 注册观察者不会重放“当前已在前台”，页面打开时主动同步一次，避免首笔输入被丢。
    if (this.lifecycle.isForeground() && this.lifecycle.isFocused()) {
      this.writingSessionTracker.resume()
    }

    // Issue #1064：纠错周期跟随页面前后台；页面打开时观察者不会补发 onForeground，
    // 显式起一次（只恢复缓存，60s 后才首轮扫描）。
    const correctionObserver: LifecycleObserver =
      new CorrectionScheduleLifecycleObserver(this.correctionCoordinator)
    this.correctionScheduleObserver = correctionObserver
    this.lifecycle.addObserver(correctionObserver)
    if (this.lifecycle.isForeground()) {
      this.correctionCoordinator.onPageForeground()
    }
    // 同步回流只读 Core 缓存刷新结果，不在同步完成回调里启动模型扫描。
    const syncState: SyncRunPresentationState = SyncRunPresentationState.getInstance()
    this.lastSyncPhase = syncState.snapshot().phase
    const syncListener: SyncRunListener = (snapshot: SyncRunSnapshot): void => {
      const finished: boolean = snapshot.phase === 'success' || snapshot.phase === 'failed'
      if (finished && this.lastSyncPhase === 'in_progress') {
        this.correctionCoordinator.restoreCachedResults()
      }
      this.lastSyncPhase = snapshot.phase
    }
    this.syncRunUnsubscribe = syncState.subscribe(syncListener)

    // Issue #825 复核8第 3 点：订阅 LocalSettings 落盘广播，让宽屏设置浮层的改动实时回流到本页。
    this.unsubscribeLocalSettings = LocalSettingsStore.getInstance().subscribe(
      (latest: LocalSettings): void => { this.applyPublishedSettings(latest) }
    )

    // Issue #629 评论 5 第 7 节：碰一碰/隔空传送由页面拥有生命周期。
    this.startShareLifecycle()
    const shareObserver: ShareLifecycleObserver = new ShareLifecycleObserver(
      (): void => { this.startShareLifecycle() },
      (): void => { this.stopShareLifecycle() }
    )
    this.shareLifecycleObserver = shareObserver
    this.lifecycle.addObserver(this.shareLifecycleObserver!)

    // Issue #629 评论14 第2项：注册当前 WritingScreen 的离开守卫（协调器的 performGracefulClose）。
    // Issue #1054：守卫绑定本页真实的 NavPathStack 与 Writing 路由，只有本次导航确实移除
    // Writing 时才执行保存/关闭；设置页、搜索页等子页面 pop 不再误触发写作会话关闭。
    this.leaveGuardToken = NavigationTransactionCoordinator.getInstance().registerLeaveGuard(
      this.navPathStack,
      Routes.Writing,
      (): Promise<boolean> => {
        // 离页保存屏障前确保最后一次接续状态已发布。
        this.flushContinuationState()
        return this.writingWorkflow.performGracefulClose()
      }
    )
  }

  // Issue #920 A：协调器产出的显示状态映射到页面 @State；编辑会话驱动的更新顺带重建排版快照、
  // 接续 / 分享 payload（平台侧呈现）。
  private applyWorkflowUpdate(update: WritingWorkflowUpdate): void {
    const state = update.state
    if (state.chapterId !== this.chapterId) {
      this.chapterId = state.chapterId
      this.cancelAnnotationRefreshTimer()
      this.annotationBaselineId = ''
      this.annotationBaselineRevision = -1
      this.annotationBaselineRefresh = Promise.resolve()
      this.pendingAnnotationEdits = 0
      this.nextAnnotationEditBaseRevision = -1
      this.annotationPresenceKnown = false
      this.annotationChapterHasContent = false
      this.chapterAnnotations = null
      this.annotationTarget = null
      this.annotationPanelOpen = false
    }
    const hashChanged: boolean = state.lastSavedContentHash !== this.lastSavedContentHash
    if (hashChanged) {
      // Issue #1054：记录最近一次成功保存的磁盘基线 hash（仅诊断，不参与保存判定）。
      this.richEditorBridge.setSaveBaselineHash(state.lastSavedContentHash)
      this.lastSavedContentHash = state.lastSavedContentHash
    }
    // content 不是响应式字段，直接赋值即可；其余 @State 只在值变化时写入。
    this.content = state.content
    if (this.wordCount !== state.wordCount) {
      this.wordCount = state.wordCount
    }
    if (this.hasUnsavedChanges !== state.hasUnsavedChanges) {
      this.hasUnsavedChanges = state.hasUnsavedChanges
    }
    if (this.isLoading !== state.isLoading) {
      this.isLoading = state.isLoading
    }
    if (this.errorMessage !== state.errorMessage) {
      this.errorMessage = state.errorMessage
    }
    if (this.isSaving !== state.isSaving) {
      this.isSaving = state.isSaving
    }
    if (this.isAutoSaving !== state.isAutoSaving) {
      this.isAutoSaving = state.isAutoSaving
    }
    if (this.lastSaveFailed !== state.lastSaveFailed) {
      this.lastSaveFailed = state.lastSaveFailed
    }
    if (this.saveMessage !== state.saveMessage) {
      this.saveMessage = state.saveMessage
    }
    if (this.conflictMaterialDir !== state.conflictMaterialDir) {
      this.conflictMaterialDir = state.conflictMaterialDir
    }

    const snap = update.snapshot
    if (snap !== null) {
      // Issue #1034 评论 #18：CursorOnly 仅更新依赖选区的接续状态，
      // 跳过纠错扫描、标注刷新、分享 payload 等正文未变化时的工作。
      const isCursorOnly = update.editResult !== null &&
        update.editResult.operationKind === EditorOperationKind.CursorOnly

      if (!isCursorOnly) {
        this.correctionCoordinator.acceptSnapshot(this.projectId, this.chapterId, snap, update.editResult)
      }

      // Issue #1034 评论 #6：只在非用户输入时才通过 syncFromCore 同步 RichEditor。
      // 用户输入的选区回显在 NativeRichEditorBridge.onDidChange 中处理。
      // Issue #1034 评论 #16：CursorOnly（选区上报）不触发 syncFromCore，
      // 避免系统选区经 Core 异步回写形成闭环，干扰原生手柄拖选。
      const isUserInput = update.editResult !== null &&
        (update.editResult.cause === EditorTransactionCause.Typing ||
         update.editResult.cause === EditorTransactionCause.Delete ||
         update.editResult.cause === EditorTransactionCause.ImeComposition ||
         update.editResult.cause === EditorTransactionCause.TypingCommit)
      if (!isUserInput && !isCursorOnly) {
        void this.richEditorBridge.syncFromCore()
      }

      if (!isCursorOnly) {
        if (update.editResult !== null && update.editResult.cause !== EditorTransactionCause.Load &&
            update.editResult.displayPatches.length > 0) {
          if (this.annotationPresenceKnown && !this.annotationChapterHasContent) {
            // 无标注章节：跳过每键 applyAnnotationEdits + 整章 getChapterAnnotations。
            // 旧会话基线已落后于正文 revision，丢弃它，下次显式加载（标注面板/切章/刷新）
            // 会用空 baseline 按当前正文重新建立基线。
            if (this.annotationBaselineId.length > 0 && this.annotationBaselineRevision !== snap.revision) {
              this.annotationBaselineId = ''
              this.annotationBaselineRevision = -1
              this.nextAnnotationEditBaseRevision = -1
            }
          } else {
            void this.persistAnnotationEditAndRefresh(snap, update.editResult)
          }
        } else if (update.editResult === null || update.editResult.cause === EditorTransactionCause.Load) {
          void this.refreshChapterAnnotations(snap)
        }
      }

      this.updateContinuationState()

      if (!isCursorOnly) {
        this.updateSharePayload()
      }
    } else {
      if (state.isLoading || state.errorMessage.length > 0) {
        this.correctionCoordinator.clear()
      }
      if (hashChanged) {
        // 保存成功后 contentHash 前进：更新接续状态（此时 hasUnsavedChanges=false 带完整 selection/cursor）。
        this.updateContinuationState()
        // Issue #988：已连接的附近设备独立于 GitHub 自动同步；正文落盘后主动走一次
        // Core 对象事务，让没有云端仓库的对端也能继续写作。
        NearbyDeviceSyncCoordinator.getInstance().requestAllSessionsSync()
      }
    }
  }

  // Issue #927：退后台保存结果回调。保存失败/平台不支持时，dirty 与 lastSaveFailed 由
  // WritingWorkflowCoordinator 内部状态保证（此处不清除、不另造第二套状态），页面只补日志。
  private onBackgroundSaveResult(success: boolean): void {
    if (!success) {
      hilog.warn(0x0000, 'WritingScreen', 'background save did not complete; unsaved content stays dirty')
    }
  }

  // Issue #1063 复审评论第 2 条：保存失败后点状态文字重试。
  // 只调协调器既有的 performBackgroundSave（内部先重试会话内冲突恢复，再走原屏障/保存），
  // 结果交给既有 listener 与 saveMessage，不在这里写第二套保存或状态。
  private async retrySaveAfterConflict(): Promise<void> {
    const saved: boolean = await this.writingWorkflow.performBackgroundSave()
    this.onBackgroundSaveResult(saved)
  }

  // Issue #629 评论9 第3项：aboutToDisappear 只做页面已确定离开后的清理。
  async aboutToDisappear() {
    // 页面离开前把防抖中的接续状态发布为最终态，避免最后一次选区/正文/视口丢失。
    this.flushContinuationState()
    this.cancelAnnotationRefreshTimer()
    if (this.continuationPublishTimer >= 0) {
      clearTimeout(this.continuationPublishTimer)
      this.continuationPublishTimer = -1
    }
    // flush 可能刚好排了下一次附近设备发布；离页清定时器前先直接完成最后一份快照广播。
    this.publishPendingContinuationSnapshot()
    // Issue #629 评论14 第2项：用唯一 token 注销自己的离开守卫，不影响其他 WritingScreen 实例。
    if (this.leaveGuardToken >= 0) {
      NavigationTransactionCoordinator.getInstance().unregisterLeaveGuard(this.leaveGuardToken)
      this.leaveGuardToken = -1
    }
    // Issue #981：离开正文页先结算最后一段前台计时，再清理生命周期观察者。
    this.writingSessionTracker.close('leftEditor')
    if (this.writingSessionLifecycleObserver) {
      this.lifecycle.removeObserver(this.writingSessionLifecycleObserver)
      this.writingSessionLifecycleObserver = null
    }
    // Issue #1064：页面销毁停止纠错周期表；脏区保留在 Core，重开时再恢复缓存。
    this.correctionCoordinator.onPageBackground()
    if (this.correctionScheduleObserver) {
      this.lifecycle.removeObserver(this.correctionScheduleObserver)
      this.correctionScheduleObserver = null
    }
    if (this.syncRunUnsubscribe) {
      this.syncRunUnsubscribe()
      this.syncRunUnsubscribe = null
    }
    // Issue #981 复核：片段已进入进程级统计 actor。关闭时刷到当前序号只是一次立即
    // 重试；未写成功的事件和稳定 eventId 留在共享 actor，下一次页面进入、统计页查询
    // 或关闭刷新会继续重试（Issue #1069 复审 #7250901967），页面销毁不解除统计屏障。
    const statsBarrier: number = this.editorStatsQueue.currentSeq()
    void this.editorStatsQueue.flushThrough(statsBarrier).then((clean: boolean): void => {
      if (!clean) {
        console.warn('[WritingScreen] 关闭正文时仍有写作统计数据未写成功，已保留在共享统计队列等待重试')
      }
    }).catch((): void => {
      console.warn('[WritingScreen] 关闭正文时统计队列刷新失败，事件已保留在共享统计队列')
    })
    // Issue #923：精确注销自身的活跃会话 token（不影响切章时新页面已完成的注册）。
    if (this.activeSessionToken !== null) {
      this.activeSessionToken()
      this.activeSessionToken = null
    }
    // 清除协调器监听器（避免 close 后回调）。
    this.writingWorkflow.dispose()
    this.correctionCoordinator.dispose()
    // Issue #1063 复审评论：页面销毁时解除冲突持久化回调，避免旧页面触碰已结束的写作流程。
    this.richEditorBridge.setConflictPersistenceHandler(null)
    // Issue #1063：页面退出时给所有 idle waiter 确定结果（不悬挂保存/退出屏障）。
    this.richEditorBridge.cancelIdleWaiters('writing screen disposed')
    if (this.continuationStateTimer !== -1) {
      clearTimeout(this.continuationStateTimer)
      this.continuationStateTimer = -1
    }

    // Issue #629 评论 5 第 7 节：页面离开时 stop 碰一碰/隔空传送（成对，不留监听）。
    this.stopShareLifecycle()

    if (this.autoSaveObserver) {
      // Issue #825 复核10：removeObserver 只从 Set 里删引用，不会停定时器，先显式 stopAutoSave()。
      this.autoSaveObserver.stopAutoSave()
      this.lifecycle.removeObserver(this.autoSaveObserver)
      this.autoSaveObserver = null
    }
    if (this.shareLifecycleObserver) {
      this.lifecycle.removeObserver(this.shareLifecycleObserver)
      this.shareLifecycleObserver = null
    }
    if (this.themeObserver) {
      this.themeAdapter.removeObserver(this.themeObserver)
    }
    // Issue #825 复核8第 3 点：退订 LocalSettings 广播（成对，不留悬挂回调）。
    if (this.unsubscribeLocalSettings) {
      this.unsubscribeLocalSettings()
      this.unsubscribeLocalSettings = null
    }
    if (this.adaptiveObserver) {
      AdaptiveContext.getInstance().removeObserver(this.adaptiveObserver)
    }
    // Issue #829：状态栏时钟定时器成对清理，页面离开后不留 interval。
    if (this.clockTimer >= 0) {
      clearInterval(this.clockTimer)
      this.clockTimer = -1
    }
  }

  // Issue #783 评论5855754605：把"标题栏返回"和"系统返回手势"分成两个意图。
  // 标题栏返回按钮始终走 requestLeave（退出页面）。
  // 系统返回手势在 IME 打开时先收键盘（dismissForBack），再次手势才退出页面。
  private handleTitleBack(): void {
    void this.leaveWriting()
  }

  private handleSystemBack(): void {
    void this.leaveWriting()
  }

  private leaveWriting(): Promise<boolean> {
    this.flushContinuationState()
    if (this.layoutMode !== WideLayoutMode.Wide) {
      return this.writingWorkflow.requestLeave()
    }
    return this.writingWorkflow.requestLeave(false, (): void => {
      // 退栈前同步外壳；保存被拒绝时不会执行。
      const names: string[] = this.navPathStack.getAllPathName()
      const parent: string | undefined = names[names.length - 2]
      let role: ScreenRole = ScreenRole.ProjectList
      if (parent === Routes.Workspace) {
        role = ScreenRole.ProjectWorkspace
      } else if (parent === Routes.Writing) {
        role = ScreenRole.Writing
      } else if (parent !== undefined && parent !== Routes.Home) {
        // 其他路由由目标页面自己的 onShown 发布。
        return
      }
      NavigationChromeStore.getInstance().prepareScreenRole(role, 0)
    })
  }

  // 宽屏工具面板里的星图条目复用现有星图详情路由和 Core 数据，不另造详情页。
  private openStarMapFromWorkbench(starmapId: string, starmapTitle: string): void {
    const param: StarMapRouteParams = { starmapId, starmapTitle }
    this.navPathStack.pushPath({ name: Routes.StarMap, param })
  }

  // Issue #829：HH:mm。两位补零，手稿里就是「14:26」这种宽度。只做展示。
  private refreshClockText(): void {
    const now = new Date()
    const hour = String(now.getHours()).padStart(2, '0')
    const minute = String(now.getMinutes()).padStart(2, '0')
    this.clockText = `${hour}:${minute}`
  }

  // 两段状态都失败时保持旧值：状态栏是只读展示，查询失败不该把已有数字清零。
  private async refreshWritingStatusData(): Promise<void> {
    const speed = await this.bridge.getWritingSessionPace()
    if (speed.success && speed.data) {
      this.sessionCharsPerHour = speed.data.charsPerHour
    }

    // 中段：今日纯输入字数。日历日语义只留在 Core 一处，端侧不自己拼日期。
    const projectId = this.projectId
    if (projectId.length === 0) {
      return
    }
    const summary = await this.bridge.getTodayProjectWritingStatsSummary(projectId)
    if (this.projectId === projectId && summary.success && summary.data) {
      this.todayTypedChars = summary.data.totalHumanTypedChars
    }
  }

  // Issue #768 评论5838296806：先加载排版设置，再打开章节会话（避免并发时用默认设置生成 presentationUpdate）。
  private async loadWritingContent(): Promise<void> {
    await this.loadSettings()
    await this.writingWorkflow.loadChapter()
  }

  private async loadDailyWritingGoal(): Promise<void> {
    const projectId = this.projectId
    if (projectId.length === 0) return
    const result = await this.bridge.getProjectDailyWritingGoal(projectId)
    if (this.projectId === projectId && result.success && result.data !== undefined) {
      this.dailyWritingGoal = result.data
    }
  }

  // 恢复接续编辑器状态。在 coordinator.open 成功后由协调器回调进入。
  // offset 转换方向：payload(UTF-16) → Core(UTF-8)，用 TextOffsetMapper.utf16ToUtf8。
  private async restoreContinuationEditorState(snap: EditorSessionSnapshot): Promise<void> {
    const params = this.continuationParams
    if (params === null) {
      // 非接续进入；写入当前状态供后续 onContinue 读取。
      this.updateContinuationState()
      return
    }

    // contentHash 校验：优先 Core 落盘身份；源设备有未保存修改时，用源设备冻结的
    // snapshotHash 对真实编辑器文本再校验一次，不能仅凭旧 contentHash 把旧选区套到新正文。
    const snapshotHashMatches: boolean =
      params.snapshotHash !== undefined && params.snapshotHash === this.computeSnapshotHash(snap.text)
    const hasFrozenRevision: boolean =
      params.contentHash !== undefined || params.snapshotHash !== undefined
    const contentHashMatches: boolean =
      params.contentHash !== undefined && params.contentHash === this.lastSavedContentHash
    // snapshotId 表示源设备有未保存正文：即使基线 contentHash 相同，也不能把源选区
    // 直接套到目标旧正文；必须先拿到并校验 snapshotHash 对应的快照。
    const hasUnsavedSnapshot: boolean =
      params.snapshotId !== undefined || (params.snapshotHash !== undefined && params.contentHash === undefined)
    let canRestoreEditorState: boolean =
      !hasFrozenRevision || snapshotHashMatches || (!hasUnsavedSnapshot && contentHashMatches)
    let restoreText: string = snap.text

    if (!canRestoreEditorState && params.snapshotId !== undefined &&
      params.snapshotHash !== undefined &&
      (params.contentHash === undefined || params.contentHash === this.lastSavedContentHash) &&
      !this.hasUnsavedChanges) {
      // Issue #1034 评论 #27：await 前捕获不可变基线，防止 await 期间本地编辑导致旧快照覆盖新输入
      const baselineSessionId: number | null = this.editorCoordinator.getSessionId()
      const baselineRevision: number | null = this.editorCoordinator.getRevision()
      const baselineText: string = snap.text
      if (params.sourceNetworkId !== undefined && params.sourceNetworkId.length > 0) {
        await NearbyDeviceSyncCoordinator.getInstance().requestContinuationFromDevice(
          params.sourceNetworkId, params.snapshotId, params.snapshotHash)
      }
      const snapshotText: string | null =
        await this.waitForContinuationSnapshot(params.snapshotId, params.snapshotHash)
      if (snapshotText !== null && baselineSessionId !== null && baselineRevision !== null) {
        const textByteLength: number = TextOffsetMapper.utf16ToUtf8(baselineText, baselineText.length)
        const applied = await this.editorCoordinator.replaceIfUnchanged(
          baselineSessionId, baselineRevision, baselineText,
          0, textByteLength, snapshotText, EditorTransactionCause.Programmatic)
        if (applied.success && applied.data !== undefined &&
            (applied.data.outcome === EditorEditOutcome.Applied ||
             applied.data.outcome === EditorEditOutcome.AppliedWithAdjustedSelection ||
             applied.data.outcome === EditorEditOutcome.NoChange)) {
          const actual = this.editorCoordinator.getSnapshot()
          if (actual !== null && actual.text === snapshotText &&
              (params.snapshotHash === undefined ||
               this.computeSnapshotHash(actual.text) === params.snapshotHash)) {
            restoreText = actual.text
            canRestoreEditorState = true
          }
        }
      }
    }

    if (!canRestoreEditorState) {
      // 源设备冻结的正文版本还没有到达本机：保留接续意图，但不把旧正文的
      // 选区/视口套到当前内容上，也不冒充“已恢复最新内容”。
      this.showContinuationUnavailableNotice()
    }

    if (canRestoreEditorState) {
      const latestSnap = this.editorCoordinator.getSnapshot()
      if (latestSnap === null) {
        this.updateContinuationState()
        return
      }
      const coreText = latestSnap.text
      if (params.selection !== undefined && params.selection.length >= 2) {
        const anchorByte: number | null = TextOffsetMapper.utf16ToUtf8Checked(coreText, params.selection[0])
        const headByte: number | null = TextOffsetMapper.utf16ToUtf8Checked(coreText, params.selection[1])
        if (anchorByte !== null && headByte !== null) {
          const selResult = await this.editorCoordinator.setSelection(anchorByte, headByte)
          if (selResult.success && selResult.data !== undefined &&
              (selResult.data.outcome === EditorEditOutcome.Applied ||
               selResult.data.outcome === EditorEditOutcome.AppliedWithAdjustedSelection ||
               selResult.data.outcome === EditorEditOutcome.NoChange)) {
            await this.richEditorBridge.syncSelectionFromCore()
          }
        }
      } else if (params.cursor !== undefined) {
        const cursorByte: number | null = TextOffsetMapper.utf16ToUtf8Checked(coreText, params.cursor)
        if (cursorByte !== null) {
          const selResult = await this.editorCoordinator.setSelection(cursorByte, cursorByte)
          if (selResult.success && selResult.data !== undefined &&
              (selResult.data.outcome === EditorEditOutcome.Applied ||
               selResult.data.outcome === EditorEditOutcome.AppliedWithAdjustedSelection ||
               selResult.data.outcome === EditorEditOutcome.NoChange)) {
            await this.richEditorBridge.syncSelectionFromCore()
          }
        }
      }
      // Issue #1063 评论第 6 条：按源设备真实视口（Core UTF-8 byte 锚点）恢复滚动。
      // 章节布局完成（lineCount>0）后由 bridge 重试滚动；有正文搜索命中时以搜索定位优先。
      if (params.viewport !== undefined && params.viewport.topVisibleByteOffset >= 0 &&
          !(params.searchField === 'body' && params.searchByteStart !== undefined)) {
        this.richEditorBridge.restoreViewport(params.viewport)
      }
    }

    // Issue #982：全局搜索正文命中直接使用 Core 的原文 UTF-8 byte 范围。
    // 先按当前真实正文 clamp，再交给 Core 设置选区；滚动定位用同一段文字转 UTF-16。
    if (params.searchField === 'body'
      && params.searchByteStart !== undefined
      && params.searchByteEnd !== undefined) {
      const searchSnap = this.editorCoordinator.getSnapshot()
      if (searchSnap !== null) {
        const textByteLength: number = TextOffsetMapper.utf16ToUtf8(searchSnap.text, searchSnap.text.length)
        const startByte: number = Math.max(0, Math.min(params.searchByteStart, textByteLength))
        const endByte: number = Math.max(startByte, Math.min(params.searchByteEnd, textByteLength))
        const searchResult = await this.editorCoordinator.setSelection(startByte, endByte)
        if (searchResult.success && searchResult.data !== undefined &&
            (searchResult.data.outcome === EditorEditOutcome.Applied ||
             searchResult.data.outcome === EditorEditOutcome.AppliedWithAdjustedSelection ||
             searchResult.data.outcome === EditorEditOutcome.NoChange)) {
          await this.richEditorBridge.syncSelectionFromCore()
          params.searchByteStart = undefined
          params.searchByteEnd = undefined
          params.searchField = undefined
        }
      }
    }

    // 匹配的接续只恢复一次；尚未收到源正文或正文定位仍未完成时保留待处理状态。
    if (canRestoreEditorState && this.continuationParams === params &&
      !(params.searchField === 'body' && params.searchByteStart !== undefined && params.searchByteEnd !== undefined)) {
      this.continuationParams = null
    }
    this.updateContinuationState()
  }

  // Issue #1063 评论第 6 条：编辑器上报的真实视口 → 更新接续状态。
  // 视口在滚动停稳后上报；与输入/选区共用同一个 trailing 防抖，不单独起第二套定时器。
  private handleEditorViewportChanged(viewport: EditorViewportState): void {
    const previous = this.currentViewport
    if (previous !== null && previous.equals(viewport)) {
      return
    }
    this.currentViewport = viewport
    this.updateContinuationState()
  }

  // 调度接续状态发布：输入/选区/正文/viewport 频繁变化时只在停顿 500ms 后发布一次。
  // 退出页面、离页保存屏障、后台保存前调用 flushContinuationState() 发布最终态。
  private updateContinuationState(): void {
    if (!this.projectId || !this.chapterId) {
      return
    }
    if (this.continuationStateTimer !== -1) {
      clearTimeout(this.continuationStateTimer)
    }
    this.continuationStateTimer = setTimeout((): void => {
      this.continuationStateTimer = -1
      this.publishContinuationState()
    }, CONTINUATION_STATE_DEBOUNCE_MS)
  }

  private flushContinuationState(): void {
    if (this.continuationStateTimer !== -1) {
      clearTimeout(this.continuationStateTimer)
      this.continuationStateTimer = -1
    }
    this.publishContinuationState()
  }

  // UI 内部快照校验用；正文的跨设备稳定身份仍是 Core 的 contentHash。
  // 同一 snap.text 引用复用上次 FNV 结果，避免每秒整章重算。
  private continuationSnapshotHash(text: string): string {
    if (this.lastContinuationHashText !== null &&
      this.lastContinuationHashText.length === text.length &&
      this.lastContinuationHashText === text) {
      return this.lastContinuationHash
    }
    const hash: string = this.computeSnapshotHash(text)
    this.lastContinuationHashText = text
    this.lastContinuationHash = hash
    return hash
  }

  // 实际发布当前接续状态。每次章节打开、选区变化、正文编辑、viewport 变化经防抖进入。
  // Issue #988：在用户点击接续前就冻结同一 revision 的 contentHash/选区/视口；
  // 有未保存正文时用 snapshotId + snapshotHash 标识，不能因为 dirty 就把选区/视口丢掉。
  private publishContinuationState(): void {
    if (!this.projectId || !this.chapterId) {
      return
    }
    const snap = this.editorCoordinator.getSnapshot()
    if (!snap) {
      return
    }
    const payload: ContinuationPayload = {
      screen: 'writing',
      tabIndex: 0,
      projectId: this.projectId,
      volumeId: this.volumeId,
      chapterId: this.chapterId
    }
    if (this.lastSavedContentHash !== null) {
      // 有未保存内容时，contentHash 仍是源设备这份未保存正文的落盘基线；
      // 目标设备先校验基线相同，再校验 snapshotHash，避免覆盖目标的新修改。
      payload.contentHash = this.lastSavedContentHash
    }
    if (this.hasUnsavedChanges) {
      // 未保存内容不进 Core 的 contentHash；快照身份在接续/附近设备通道中校验。
      // 只有真正有未保存正文时才整章算 hash 并保存快照，已落盘状态不重复计算。
      const snapshotHash: string = this.continuationSnapshotHash(snap.text)
      payload.snapshotHash = snapshotHash
      payload.snapshotId = `${this.chapterId}:${snapshotHash}`
    }
    const abilityContext = getAppContext().getAbilityContext()
    if (abilityContext !== null) {
      payload.sourceDeviceId = HarmonyDeviceIdentity.getOrCreateDeviceId(abilityContext)
      const sourceNetworkId: string = TrustedDeviceService.getInstance().getLocalNetworkId()
      if (sourceNetworkId.length > 0) {
        payload.sourceNetworkId = sourceNetworkId
      }
    }
    const cursorUtf16: number = TextOffsetMapper.utf8ToUtf16(snap.text, snap.cursor)
    const anchorUtf16: number = TextOffsetMapper.utf8ToUtf16(snap.text, snap.selectionAnchor)
    payload.selection = [anchorUtf16, cursorUtf16]
    payload.cursor = cursorUtf16
    if (this.currentViewport !== null) {
      payload.viewport = this.currentViewport
    }
    AppContinuationService.getInstance().updateCurrentScreen(payload)
    if (payload.snapshotId !== undefined) {
      // Issue #988：源设备先固定这一版未保存正文；附近设备已连接时再按 snapshotId
      // 异步交付。正文快照不写入 Core 数据根，只有目标校验 snapshotHash 后才应用。
      ContinuationSnapshotStore.getInstance().save(payload.snapshotId, snap.text)
      this.scheduleContinuationSnapshotPublish(payload.snapshotId)
    }
  }

  private scheduleContinuationSnapshotPublish(snapshotId: string): void {
    this.pendingContinuationSnapshotId = snapshotId
    const now: number = Date.now()
    if (now - this.lastContinuationPublishAt >= 1500) {
      this.publishPendingContinuationSnapshot()
      return
    }
    if (this.continuationPublishTimer >= 0) {
      return
    }
    const delay: number = Math.max(0, 1500 - (now - this.lastContinuationPublishAt))
    this.continuationPublishTimer = setTimeout((): void => {
      this.continuationPublishTimer = -1
      this.publishPendingContinuationSnapshot()
    }, delay)
  }

  private publishPendingContinuationSnapshot(): void {
    const snapshotId: string = this.pendingContinuationSnapshotId
    this.pendingContinuationSnapshotId = ''
    if (snapshotId.length === 0) {
      return
    }
    const content: string | null = ContinuationSnapshotStore.getInstance().get(snapshotId)
    if (content === null) {
      return
    }
    this.lastContinuationPublishAt = Date.now()
    NearbyDeviceSyncCoordinator.getInstance().publishContinuationSnapshot(snapshotId, content)
  }

  // UI 内部快照校验用；正文的跨设备稳定身份仍是 Core 的 contentHash。
  // FNV-1a 只用于判断源设备冻结的文本与目标当前文本是否一致，不写数据格式。
  private computeSnapshotHash(text: string): string {
    let hash: number = 0x811c9dc5
    for (let i = 0; i < text.length; i++) {
      hash ^= text.charCodeAt(i)
      hash = Math.imul(hash, 0x01000193) >>> 0
    }
    return hash.toString(16).padStart(8, '0')
  }

  // 附近设备快照是异步对象消息；接续打开后订阅同一 snapshotId，哈希匹配才恢复。
  // 绝不把等待放在 onContinue 的同步返回路径里，也不依赖固定轮询。
  private async waitForContinuationSnapshot(snapshotId: string, snapshotHash: string): Promise<string | null> {
    return ContinuationSnapshotStore.getInstance().waitFor(snapshotId,
      (content: string): boolean => this.computeSnapshotHash(content) === snapshotHash, 5000)
  }

  private showContinuationUnavailableNotice(): void {
    try {
      this.getUIContext().getPromptAction().showToast({
        message: '接续正文版本尚未同步到本机，已保留目标章节；未套用源设备的选区与视口'
      })
    } catch (_e) {
      // 提示失败不影响已打开的目标页面。
    }
  }

  private showWritingToast(message: string): void {
    try {
      this.getUIContext().getPromptAction().showToast({ message: message })
    } catch (_e) {
      // 提示失败不影响编辑。
    }
  }

  // ── Issue #629 评论 5 第 7 节：碰一碰/隔空传送 Share 生命周期 ──

  // 构造当前章节的 SharePayload。内容来自 coordinator snapshot（不另算一份）。
  private buildSharePayload(): SharePayload | null {
    if (!this.chapterId) {
      return null
    }
    const snap = this.editorCoordinator.getSnapshot()
    const text: string = snap ? snap.text : this.content
    const payload: SharePayload = {
      kind: 'text',
      title: this.chapterTitle,
      text: text
    }
    return payload
  }

  // 内容变化时更新碰一碰/隔空传送 payload。
  private updateSharePayload(): void {
    const payload = this.buildSharePayload()
    this.shareService.updateTapPayload(payload)
    this.shareService.updateAirTransferPayload(payload)
  }

  // 进入前台/页面显示时注册碰一碰/隔空传送监听。注册失败不抛错，下次 onForeground 重试。
  private startShareLifecycle(): void {
    const payload = this.buildSharePayload()
    if (payload === null) {
      return
    }
    this.shareService.startTapSharing(payload)
    this.shareService.startAirTransferSharing(payload).then(() => {})
  }

  // 页面离开/退后台时 stop 碰一碰/隔空传送监听（成对，不留监听）。
  private stopShareLifecycle(): void {
    this.shareService.stopTapSharing()
    this.shareService.stopAirTransferSharing().then(() => {})
  }


  // Issue #825 复核第2项 / #920 D：HeaderTrailing 动作只在这里解析一次（平台动作表）。
  private async resolveHeaderActions(): Promise<void> {
    this.headerActions = resolveScreenPolicy(ScreenRole.Writing).actionSlots
  }

  private getWorkbenchWidthVp(): number {
    return this.workbenchRowWidthVp > 0 ? this.workbenchRowWidthVp : this.adaptiveState.widthVp
  }

  // 宽屏正文由中央工作台列决定宽度，不再套 840vp 阅读栏；窄屏保持原阅读宽度。
  private editorMaxWidthVp(): number {
    return this.layoutMode === WideLayoutMode.Wide ? this.getWorkbenchWidthVp() : this.adaptiveState.contentMaxWidth
  }

  private toolRailWidthVp(): number {
    return this.toolRailHidden ? 0 : WIDE_TOOL_RAIL_WIDTH_VP
  }

  private minimumToolPaneWidthVp(): number {
    return 200
  }

  private paneBudgetVp(): number {
    return this.getWorkbenchWidthVp() - EDITOR_MIN_WIDTH_VP - this.toolRailWidthVp() - PANE_HANDLE_WIDTH_VP * 2
  }

  private chapterNavIsShown(): boolean {
    return !this.leftPaneCollapsed && this.paneBudgetVp() >= WIDE_LEFT_PANE_WIDTH_VP
  }

  private remainingToolPaneWidthVp(): number {
    return this.paneBudgetVp() - (this.chapterNavIsShown() ? WIDE_LEFT_PANE_WIDTH_VP : 0)
  }

  private maximumToolPaneWidthVp(): number {
    return Math.max(this.minimumToolPaneWidthVp(), Math.min(464, this.remainingToolPaneWidthVp()))
  }

  private renderedToolPaneWidthVp(): number {
    return Math.min(this.toolPaneWidthVp, this.maximumToolPaneWidthVp())
  }

  private toolPaneIsShown(): boolean {
    return !this.rightPaneCollapsed && this.remainingToolPaneWidthVp() >= this.minimumToolPaneWidthVp()
  }

  // 正文空间不足时仅临时让工具面板让位。开关另一侧或改变窗口大小不改目录宽度。
  private requestToolPaneOpen(toolKey: string): void {
    this.selectedToolKey = toolKey
    this.rightPaneCollapsed = false
  }

  private requestChapterNavigationOpen(): void {
    this.leftPaneCollapsed = false
  }

  // 收起方向永远放得下：只改状态。
  private closeToolPane(): void {
    this.rightPaneCollapsed = true
  }

  private closeChapterNavigation(): void {
    this.leftPaneCollapsed = true
  }

  // 拖动只修改右侧工具面板的期望宽度。
  private resizeToolPane(widthVp: number): void {
    const maximum: number = this.maximumToolPaneWidthVp()
    const minimum: number = this.minimumToolPaneWidthVp()
    this.toolPaneWidthVp = Math.max(minimum, Math.min(maximum, widthVp))
  }

  // 宽屏工作台内容行宽度变化：只更新平台侧布局状态，不改编辑会话。
  private handleWorkbenchRowWidth(widthVp: number): void {
    if (widthVp > 0 && Math.abs(this.workbenchRowWidthVp - widthVp) >= 0.5) {
      this.workbenchRowWidthVp = widthVp
    }
  }

  // Issue #880 复核第 2 项：宽屏工作台目录树只有这一个加载入口，在途请求复用同一个 Promise。
  private ensureWorkbenchProjectTree(): Promise<boolean> {
    if (!(this.layoutMode === WideLayoutMode.Wide) || this.wideWorkbenchTreeLoaded) {
      return Promise.resolve(this.wideWorkbenchTreeLoaded)
    }
    if (this.projectTreeLoadTask !== null) {
      return this.projectTreeLoadTask
    }
    const task: Promise<boolean> = this.loadProjectTree()
    this.projectTreeLoadTask = task
    task.finally((): void => {
      if (this.projectTreeLoadTask === task) {
        this.projectTreeLoadTask = null
      }
    })
    return task
  }

  // Issue #629 评论14 第1项：宽屏双栏模式加载项目树。
  // Issue #880 修复4b：返回 boolean，成功时才标记 wideWorkbenchTreeLoaded，失败时可重试。
  private async loadProjectTree(): Promise<boolean> {
    if (!this.projectId || !(this.layoutMode === WideLayoutMode.Wide)) {
      return false
    }
    this.isTreeLoading = true
    this.projectTreeError = false
    try {
      const result = await this.bridge.getProjectTree(this.projectId)
      if (result.success && result.data) {
        this.applyProjectTree(result.data)
        return true
      }
    } catch (err) {
      console.error('Failed to load project tree:', err)
    } finally {
      this.isTreeLoading = false
    }
    // 失败：保留明确错误状态，并撤销「已加载」标记（否则「重试」会被已加载判断挡掉）。
    this.projectTreeError = true
    this.wideWorkbenchTreeLoaded = false
    return false
  }

  private applyProjectTree(tree: ProjectTree): void {
    this.volumeTrees = tree.volumes
    this.projectTitle = tree.project.title
    const expanded: Set<string> = new Set<string>()
    this.expandedVolumes.forEach((id: string): void => {
      expanded.add(id)
    })
    for (const vt of this.volumeTrees) {
      if (vt.chapters.some((chapter: ChapterMeta): boolean => chapter.id === this.chapterId)) {
        expanded.add(vt.volume.id)
      }
    }
    this.expandedVolumes = expanded
    this.wideWorkbenchTreeLoaded = true
  }

  // Issue #629 评论14 第1项：宽屏左侧切章节，流程在协调器里（先关闭当前会话再安全 replace）。
  private switchChapter(chapterId: string, chapterTitle: string, volumeId: string): void {
    // Issue #1063：切章前给旧章节的 idle waiter 确定结果，不让保存屏障挂在已关闭的会话上。
    this.richEditorBridge.cancelIdleWaiters('chapter switch')
    this.cancelAnnotationRefreshTimer()
    this.annotationEditQueue.then(() => this.writingWorkflow.switchChapter(chapterId, chapterTitle, volumeId))
      .catch(() => {})
  }

  // Issue #629 评论14 第1项：展开/折叠卷。
  private toggleVolume(volumeId: string): void {
    const next: Set<string> = new Set<string>()
    this.expandedVolumes.forEach((id: string): void => {
      next.add(id)
    })
    if (next.has(volumeId)) {
      next.delete(volumeId)
    } else {
      next.add(volumeId)
    }
    // 整体赋值触发子组件 @Param 更新；Set 原地增删不保证宽屏树重绘。
    this.expandedVolumes = next
  }

  // Issue #920 A：创建/删除卷章复用 ProjectWorkspaceViewModel 的共享业务入口，
  // 写作页只负责本地文案与目录刷新，不再维护第二套创建/删除规则。
  private async createVolume(): Promise<void> {
    if (!this.projectId) {
      return
    }
    const defaultName = getContext(this).resourceManager.getStringSync($r('app.string.default_new_volume_title').id)
    const created = await this.workspaceViewModel.createVolumeIn(this.projectId, defaultName)
    if (created === null) {
      return
    }
    this.loadProjectTree()
  }

  // 创建成功后直接 switchChapter 打开新章节，不再只刷新目录树。
  private async createChapter(volumeId: string): Promise<void> {
    const defaultName = getContext(this).resourceManager.getStringSync($r('app.string.default_new_chapter_title').id)
    const created = await this.workspaceViewModel.createChapterIn(volumeId, defaultName)
    this.loadProjectTree()
    if (created === null) {
      return
    }
    this.switchChapter(created.id, created.title, volumeId)
  }

  // Issue #629 评论14 第1项：删除卷（宽屏左侧目录面板回调）— 确认后删除。
  private deleteVolume(volumeId: string): void {
    AlertDialog.show({
      title: $r('app.string.confirm_delete'),
      message: $r('app.string.confirm_delete_volume'),
      primaryButton: { value: $r('app.string.cancel'), action: () => {} },
      secondaryButton: { value: $r('app.string.delete'), action: () => this.doDeleteVolume(volumeId) }
    })
  }

  private async doDeleteVolume(volumeId: string): Promise<void> {
    if (!this.projectId) {
      return
    }
    // Issue #1069：包含当前活动章节的卷不能直接删。协调器统一做「结束输入 →
    // 冻结并保存 → 关闭会话 → Core 删除」，失败会恢复当前会话，页面留在本页。
    const result: WritingDeletionResult = await this.writingWorkflow.deleteVolume(volumeId)
    await this.applyDirectoryDeletionResult(result)
  }

  // Issue #629 评论14 第1项：删除章节（宽屏左侧目录面板回调）— 确认后删除。
  private deleteChapter(chapterId: string): void {
    AlertDialog.show({
      title: $r('app.string.confirm_delete'),
      message: $r('app.string.confirm_delete_chapter'),
      primaryButton: { value: $r('app.string.cancel'), action: () => {} },
      secondaryButton: { value: $r('app.string.delete'), action: () => this.doDeleteChapter(chapterId) }
    })
  }

  private async doDeleteChapter(chapterId: string): Promise<void> {
    // Issue #1069：当前活动章节的删除必须先完成保存并关闭会话，不能直接调
    // workspaceViewModel.deleteChapterIn；非活动章节由协调器严格校验回执后直接删。
    const result: WritingDeletionResult = await this.writingWorkflow.deleteChapter(chapterId)
    await this.applyDirectoryDeletionResult(result)
  }

  // “会话已关闭”不等于“已恢复”。失败只报告操作结果，不切章，也不刷新目录。
  private async applyDirectoryDeletionResult(result: WritingDeletionResult): Promise<void> {
    if (!result.deleted) {
      const message = getContext(this).resourceManager.getStringSync($r('app.string.error_other').id)
      this.showWritingToast(message)
      return
    }
    if (result.activeChapterClosed) {
      await this.continueAfterDeletedActiveChapter()
      return
    }
    await this.loadProjectTree()
  }

  // Issue #1069：活动章节删除成功后会话已关闭、章节身份已清除。
  // 从刷新后的目录树取一个有效章节切过去；切章事务被拒绝或没有可用章节时离页，
  // 绝不留在已删除章节的空编辑态。
  private async continueAfterDeletedActiveChapter(): Promise<void> {
    const treeLoaded: boolean = await this.loadProjectTree()
    const next: ChapterMeta | null = treeLoaded ? this.firstChapterInTree() : null
    if (next !== null) {
      this.richEditorBridge.cancelIdleWaiters('chapter switch')
      this.cancelAnnotationRefreshTimer()
      const switched: boolean = await this.annotationEditQueue
        .then((): Promise<boolean> => this.writingWorkflow.switchChapter(
          next.id, next.title, this.volumeIdOfChapter(next.id)))
        .catch((): boolean => false)
      if (switched) {
        return
      }
    }
    await this.leaveWriting()
  }

  private firstChapterInTree(): ChapterMeta | null {
    for (const vt of this.volumeTrees) {
      if (vt.chapters.length > 0) {
        return vt.chapters[0]
      }
    }
    return null
  }

  // 目录树里章节所属的卷；找不到时返回空串（路由只用它参与 targetKey 身份）。
  private volumeIdOfChapter(chapterId: string): string {
    for (const vt of this.volumeTrees) {
      for (const ch of vt.chapters) {
        if (ch.id === chapterId) {
          return vt.volume.id
        }
      }
    }
    return ''
  }

  async loadSettings() {
    // A newer persisted settings publication can arrive while opening the chapter.
    const settingsBeforeLoad = this.settings
    try {
      const result = await this.bridge.getLocalSettings()
      if (result.success && result.data && this.settings === settingsBeforeLoad) {
        this.applyPublishedSettings(result.data)
      }
    } catch (err) {
      // Ignore settings load error
    }
  }

  // 把一份"已经是真相"的 LocalSettings 应用到本页：重建正文排版、同步主题、
  // 按新的自动保存间隔重配 observer，并让顶栏草稿对齐。
  private applyPublishedSettings(settings: LocalSettings): void {
    this.settings = settings
    // Issue #1034：motionPolicy 已移除，RichEditor 自行处理动画。
    // 队列里还有用户点出来的目标时不把草稿拽回旧值（pending 目标由 applyEditorFormat 队列自己收尾）。
    if (!this.hasPendingEditorFormat) {
      this.editorFormatDraftLineSpacing = settings.editorLineSpacingMultiplier
    }
    // Issue #1034：不再重建 presentationUpdate，改为通过 richEditorBridge.syncFromCore() 同步。
    void this.richEditorBridge.syncFromCore()
    // Issue #705：主题真相是 appearanceMode（与 SettingsScreen 同一读法）。
    const appearanceMode = this.settings.appearanceMode || this.settings.themeMode || 'system'
    this.themeAdapter.updateFromSettings({
      theme: appearanceMode as ThemeMode,
      fontSize: this.settings.editorFontSize,
      fontFamily: 'HarmonyOS Sans',
      lineHeight: this.settings.editorLineSpacingMultiplier
    } as ThemeUpdateParams)

    // Issue #825 复核10：设置真相变了就地重配同一个 observer，不再 remove + new。
    this.autoSaveObserver?.reconfigure(
      this.settings.autoSaveEnabled,
      this.settings.autoSaveDelayMs,
      this.lifecycle.isForeground()
    )
  }

  private getSaveStatusColor(): ResourceColor {
    if (this.lastSaveFailed) return "#E84026"
    if (this.isSaving) return "#99000000"
    if (this.hasUnsavedChanges) return "#007DFF"
    return "#0A59F7"
  }

  private getSaveStatusText(): string {
    if (this.lastSaveFailed) return getContext(this).resourceManager.getStringSync($r('app.string.save_failed').id)
    if (this.isSaving) return getContext(this).resourceManager.getStringSync($r('app.string.saving').id)
    if (this.hasUnsavedChanges) return getContext(this).resourceManager.getStringSync($r('app.string.unsaved').id)
    return getContext(this).resourceManager.getStringSync($r('app.string.saved').id)
  }

  // 协调器文案键 → 资源字符串（资源本地化留在 UI 层）。
  private resolveWritingText(key: WritingTextKey): string {
    const rm = getContext(this).resourceManager
    if (key === WritingTextKey.AutoSaved) return rm.getStringSync($r('app.string.auto_saved').id)
    if (key === WritingTextKey.Saved) return rm.getStringSync($r('app.string.saved').id)
    if (key === WritingTextKey.SaveFailed) return rm.getStringSync($r('app.string.save_failed').id)
    if (key === WritingTextKey.SaveError) return rm.getStringSync($r('app.string.error_save').id)
    if (key === WritingTextKey.LoadChapterFailed) return rm.getStringSync($r('app.string.error_load_chapter').id)
    if (key === WritingTextKey.LoadChapterDetailFailed) return rm.getStringSync($r('app.string.error_load_chapter_detail').id)
    if (key === WritingTextKey.ClearFailed) return rm.getStringSync($r('app.string.clear_failed').id)
    if (key === WritingTextKey.Cleared) return rm.getStringSync($r('app.string.cleared').id)
    return '保存或关闭失败，未退出'
  }

  // Issue #784 评论5857856673 问题2：API<23 自定义标题 Row 右侧动作按钮的图标映射。
  private getHeaderActionIcon(role: ActionRole): Resource {
    if (role === ActionRole.Sync) {
      return $r('app.media.ic_refresh')
    }
    if (role === ActionRole.Search) {
      return $r('app.media.ic_search')
    }
    if (role === ActionRole.Settings) {
      return $r('app.media.ic_settings')
    }
    // 非预期 role 不应出现，给一个 fallback 图标避免编译报错。
    return $r('app.media.ic_settings')
  }

  async clearContent() {
    AlertDialog.show({
      title: $r('app.string.confirm_clear'),
      message: $r('app.string.confirm_clear_message'),
      primaryButton: { value: $r('app.string.cancel'), action: () => {} },
      secondaryButton: { value: $r('app.string.confirm_clear_action'), action: () => { this.doClearContent() } }
    })
  }

  // Issue #629 评论 5 第 4 节 + 评论9 第4项 + 评论11 第1项：清空正文的编排在协调器里。
  private async doClearContent(): Promise<void> {
    await this.writingWorkflow.clearDocument()
  }

  // Issue #768 评论5835171266 第3项：NavDestination 内容部分抽取为 @Builder，供两个分支共用。
  @Builder
  NavContent() {
    if (this.layoutMode === WideLayoutMode.Wide) {
      // Issue #972：宽屏只挂一个整页工作台。上下左右都是同一个布局流，
      // 折叠/拖动只改变列宽；编辑会话仍是本页唯一的 coordinator/dispatcher/IME。
      WideWritingWorkbench({
        safeTopVp: this.adaptiveState.safeTopVp,
        topBarCollapsed: this.wideTopBarCollapsed,
        onToggleTopBar: (): void => { this.wideTopBarCollapsed = !this.wideTopBarCollapsed },
        headerActions: this.headerActions,
        // Issue #825 复核8第 3 点：步进器显示并基于"编辑中草稿"，不是最后一次已落盘值。
        lineSpacing: this.editorFormatDraftLineSpacing,
        onBack: (): void => { this.handleTitleBack() },
        onUndo: (): void => { this.applyUndo() },
        onRedo: (): void => { this.applyRedo() },
        onLineSpacingChange: (value: number): void => { this.changeEditorLineSpacing(value) },
        onHeaderAction: (role: ActionRole): void => {
          NavigationHeaderActionDispatcher.getInstance().dispatchAction(role)
        },
        proofingSuggestionCount: this.correctionSuggestions.length,
        isProofing: this.correctionIsChecking,
        onOpenProofing: (): void => { this.openProofingSheet() },
        onOpenAnnotation: (): void => {
          void this.openAnnotationPanel()
        },
        onOpenProofReplay: (): void => {
          this.proofReplayOpen = true
        },

        projectTitle: this.projectTitle,
        volumeTrees: this.volumeTrees,
        expandedVolumes: this.expandedVolumes,
        selectedChapterId: this.chapterId,
        isTreeLoading: this.isTreeLoading,
        projectTreeError: this.projectTreeError,
        onToggleVolume: (volumeId: string): void => { this.toggleVolume(volumeId) },
        onSelectChapter: (chapterId: string, chapterTitle: string, volumeId: string): void => {
          this.switchChapter(chapterId, chapterTitle, volumeId)
        },
        onCreateVolume: (): void => { this.createVolume() },
        onCreateChapter: (volumeId: string): void => { this.createChapter(volumeId) },
        onDeleteVolume: (volumeId: string): void => { this.deleteVolume(volumeId) },
        onChapterLinks: (chapterId: string, title: string): void => {
          openChapterLinksDialog(this.getUIContext(), this.projectId, chapterId, title, this.navPathStack)
        },
        onDeleteChapter: (chapterId: string): void => { this.deleteChapter(chapterId) },
        onRetryTree: (): void => {
          void this.ensureWorkbenchProjectTree()
        },

        hasChapter: this.chapterId.length > 0,
        leftPaneCollapsed: !this.chapterNavIsShown(),
        rightPaneCollapsed: !this.toolPaneIsShown(),
        toolRailHidden: this.toolRailHidden,
        toolPaneWidthVp: this.renderedToolPaneWidthVp(),
        toolPaneMinWidthVp: this.minimumToolPaneWidthVp(),
        toolPaneMaxWidthVp: this.maximumToolPaneWidthVp(),
        selectedToolKey: this.selectedToolKey,
        projectId: this.projectId,
        annotationTarget: this.annotationTarget,
        onAnnotationChanged: (): void => {
          const snapshot = this.editorCoordinator.getSnapshot()
          if (snapshot !== null) void this.refreshAnnotationsAfterPendingEdits(snapshot)
        },
        onOpenStarMap: (starmapId: string, starmapTitle: string): void => {
          this.openStarMapFromWorkbench(starmapId, starmapTitle)
        },
        onToolPaneResize: (widthVp: number): void => { this.resizeToolPane(widthVp) },
        onCollapseChapterTree: (): void => { this.closeChapterNavigation() },
        onExpandChapterTree: (): void => { this.requestChapterNavigationOpen() },
        onCollapseToolPane: (): void => { this.closeToolPane() },
        onExpandToolPane: (): void => { this.requestToolPaneOpen(this.selectedToolKey || 'starmap') },
        onSelectTool: (key: string): void => { this.onSelectTool(key) },
        onToolRailHiddenChange: (hidden: boolean): void => { this.toolRailHidden = hidden },
        onRowWidthChange: (widthVp: number): void => { this.handleWorkbenchRowWidth(widthVp) },

        // 硬约束 6：正文列底部只放状态信息，不承担页面导航。
        sessionCharsPerHour: this.sessionCharsPerHour,
        progressCurrent: this.todayTypedChars,
        progressTarget: this.dailyWritingGoal,
        onSaveDailyGoal: async (goal: number): Promise<boolean> => {
          const projectId = this.projectId
          const result = await this.bridge.saveProjectDailyWritingGoal(projectId, goal)
          if (this.projectId !== projectId || !result.success) return false
          this.dailyWritingGoal = goal
          return true
        },
        clockText: this.clockText,
        saveStatus: this.getSaveStatusText(),
        saveStatusColor: this.getSaveStatusColor()
      }) {
        this.EditorBody()
      }
    } else {
      // Issue #629 评论9 第3项：窄屏单栏布局（或窄窗口）。
      this.EditorPane()
    }
  }

  // Issue #825 复核第 3 项：撤销/重做走唯一的 EditorSemanticDispatcher 串行队列（与输入同一条顺序边界）。
  private applyUndo(): void {
    void this.editorCoordinator.undo()
  }

  private applyRedo(): void {
    void this.editorCoordinator.redo()
  }

  // 宽屏顶栏只改行距；正文字号由编辑器设置保存。
  private editorFormatSaveRunning: boolean = false
  private pendingEditorLineSpacing: number = 0
  private hasPendingEditorFormat: boolean = false

  private async applyEditorFormat(lineSpacingMultiplier: number): Promise<void> {
    // 只登记目标；真正落盘由下面的串行队列执行。
    this.pendingEditorLineSpacing = lineSpacingMultiplier
    this.hasPendingEditorFormat = true
    if (this.editorFormatSaveRunning) {
      return
    }
    this.editorFormatSaveRunning = true
    try {
      while (this.hasPendingEditorFormat) {
        const targetLineSpacing = this.pendingEditorLineSpacing
        this.hasPendingEditorFormat = false
        await this.saveEditorFormatOnce(targetLineSpacing)
      }
    } finally {
      this.editorFormatSaveRunning = false
    }
  }

  // 单次落盘：在全局 LocalSettings 写入序列内读取最新设置，只覆盖行距。
  // 读取与保存不能被设置浮层的写入隔开，否则会把对方刚写入的其它字段覆盖回旧值。
  private async saveEditorFormatOnce(lineSpacingMultiplier: number): Promise<void> {
    try {
      const saved = await this.bridge.updateLocalSettings((latest: LocalSettings): LocalSettings => {
        latest.editorLineSpacingMultiplier = lineSpacingMultiplier
        return latest
      })
      if (!saved.success || !saved.data) {
        this.realignDraftToPersisted()
        return
      }
      // 广播的就是本次落盘后重新读回的同一份 DTO，不再另读一次可能已被后续写入改变的状态。
      LocalSettingsStore.getInstance().publish(saved.data)
    } catch (err) {
      this.realignDraftToPersisted()
    }
  }

  // 保存失败时把顶栏草稿按最新已知磁盘真相回正；但有 pending 目标时保持那个目标。
  private realignDraftToPersisted(): void {
    if (this.hasPendingEditorFormat) {
      return
    }
    this.editorFormatDraftLineSpacing = this.settings.editorLineSpacingMultiplier
  }

  private changeEditorLineSpacing(lineSpacingMultiplier: number): void {
    this.editorFormatDraftLineSpacing = lineSpacingMultiplier
    this.applyEditorFormat(this.editorFormatDraftLineSpacing)
  }

  // Issue #825 复核第 2 项：选中工具时同时请求展开 ToolPane。
  private async onSelectTool(key: string): Promise<void> {
    if (key === 'tags') {
      await this.openAnnotationPanel()
    }
    this.requestToolPaneOpen(key)
  }

  // Issue #972：旧宽屏分隔条 / 收起把手 / 右侧工具面板已迁到
  // ui/wide/WidePaneDivider 与 ui/wide/WideToolPanel；本页只保留布局状态和业务回调。

  build() {
    // Issue #768 评论5835171266 第3项：API23+ 用 HdsNavDestination，API < 23 保持普通 NavDestination。
    if (this.useHdsNav) {
      HdsWritingDestinationApi23({
        onTitleBack: () => { this.handleTitleBack() },
        onSystemBack: () => { this.handleSystemBack() },
        onShown: () => {
          NavigationChromeStore.getInstance().reportScreenRole(ScreenRole.Writing, 0)
        },
        headerActions: this.headerActions,
        contentBuilder: (): void => { this.NavContent() },
        writingActionBuilder: (): void => { this.CompactOperationsButton() },
        // Issue #920 A / #972：宽屏由 WideWritingWorkbench 整页排版，HDS 标题栏必须让位。
        showTitleBar: !(this.layoutMode === WideLayoutMode.Wide),
      })
    } else {
      NavDestination() {
        Column() {
          // 宽屏这条自绘标题行让位给 WideWritingWorkbench 的顶部工具条。
          if (!(this.layoutMode === WideLayoutMode.Wide)) {
            // Issue #783 评论5856245403：自定义标题行 — 圆形返回按钮 + 标题。
            Row() {
              Button({ type: ButtonType.Circle, stateEffect: true }) {
                SymbolGlyph($r('sys.symbol.chevron_left'))
                  .fontSize(24)
              }
              .width(40)
              .height(40)
              .onClick(() => this.handleTitleBack())

              Blank().layoutWeight(1)

              Row() {
                this.CompactOperationsButton()
                ForEach(sortedHeaderTrailingActions(this.headerActions), (slot: ActionSlot) => {
                  Button({ type: ButtonType.Circle, stateEffect: true }) {
                    Image(this.getHeaderActionIcon(slot.role))
                      .width(24)
                      .height(24)
                      .fillColor($r('sys.color.icon_primary'))
                  }
                  .width(40)
                  .height(40)
                  .backgroundColor(Color.Transparent)
                  .onClick(() => {
                    NavigationHeaderActionDispatcher.getInstance().dispatchAction(slot.role)
                  })
                }, (slot: ActionSlot) => slot.role)
              }
              .height(44)
              .padding({ left: 4, right: 4 })
              .borderRadius(22)
              .backgroundColor($r('sys.color.comp_background_gray'))
            }
            .width('100%')
            .padding({ left: 12, right: 12, top: 8, bottom: 8 })
          }

          Stack() {
            this.NavContent()
          }
          .layoutWeight(1)
        }
      }
      // Issue #783 评论5856245403：隐藏内置标题栏，用自定义标题 Row 替代。
      .hideTitleBar(true)
      .onBackPressed(() => {
        // 系统返回手势（包括全面屏侧滑返回）：IME 打开时先收键盘，否则退出页面。
        this.handleSystemBack()
        return true
      })
      .onShown(() => {
        NavigationChromeStore.getInstance().reportScreenRole(ScreenRole.Writing, 0)
      })
    }
  }

  // Issue #629 评论14 第1项：编辑区域 Builder（窄屏和宽屏复用同一套编辑会话）。
  // Issue #829 评论2第1项：正文主体抽成不含任何状态栏的 EditorBody()。
  @Builder
  ProofReplaySheet() {
    ProofReplayPanel({
      chapterId: this.chapterId,
      coordinator: this.writingWorkflow
    })
  }

  private openProofingSheet(): void {
    // Issue #1054：显示面板时刷新校对资源状态。
    void this.correctionCoordinator.refreshResourceState()
    this.correctionSheetOpen = true
  }

  @Builder
  CompactOperationsButton() {
    WritingOperationsButton({
      hasChapter: this.chapterId.length > 0,
      suggestionCount: this.correctionSuggestions.length,
      isChecking: this.correctionIsChecking,
      onProofing: (): void => { this.openProofingSheet() },
      onAnnotation: (): void => { void this.openAnnotationPanel() },
      onReplay: (): void => { this.proofReplayOpen = true }
    })
  }

  // Issue #1017：校对面板只在用户点击“校对”后以 sheet 出现，正文不再被常驻面板挤占。
  @Builder
  CorrectionSheet() {
    Column() {
      Scroll() {
        CorrectionSuggestionsPanel({
          projectId: this.projectId,
          onListExactIgnores: (): Promise<ResultEnvelope<CorrectionExactIgnoresDto>> => {
            return this.correctionCoordinator.listExactIgnores()
          },
          onRemoveExactIgnore: (scope: CorrectionExactIgnoreScope,
            entry: CorrectionExactIgnoreDto): Promise<ResultEnvelope<boolean>> => {
            return this.correctionCoordinator.removeExactIgnore(scope, entry)
          },
          suggestions: this.correctionSuggestions,
          isChecking: this.correctionIsChecking,
          errorMessage: this.correctionErrorMessage,
          resourceState: this.correctionResourceState,
          resourceMessage: this.correctionResourceMessage,
          checkMessage: this.correctionCheckMessage,
          checkedBytes: this.correctionCheckedBytes,
          totalBytes: this.correctionTotalBytes,
          pendingBytes: this.correctionPendingBytes,
          hasUncheckedSegments: this.correctionHasUncheckedSegments,
          progressKnown: this.correctionProgressKnown,
          onCheckChapter: (): void => { void this.checkCurrentChapter() },
          onApply: (suggestion: MappedCorrectionSuggestion): void => { void this.applyCorrection(suggestion) },
          onIgnore: (suggestion: MappedCorrectionSuggestion, scope: CorrectionIgnoreScope): void => {
            void this.ignoreCorrection(suggestion, scope)
          },
          onAddDictionary: (suggestion: MappedCorrectionSuggestion): void => {
            void this.addCorrectionDictionaryEntry(suggestion)
          },
          onJump: (suggestion: MappedCorrectionSuggestion): void => {
            void this.jumpToCorrectionSuggestion(suggestion)
          }
        })
          .width('100%')
      }
      .width('100%')
      .layoutWeight(1)
      .scrollBar(BarState.Auto)
      .align(Alignment.Top)
    }
    .width('100%')
    .height('100%')
    .padding({ left: 8, right: 8, bottom: 12 })
    .backgroundColor($r('sys.color.background_secondary'))
  }

  // 标注内容沿用现有 AnnotationPanel，只把入口从正文前的常驻按钮移进操作菜单。
  @Builder
  AnnotationSheet() {
    Column() {
      if (this.annotationTarget !== null) {
        AnnotationPanel({
          projectId: this.annotationTarget !== null ? this.annotationTarget.projectId : this.projectId,
          target: this.annotationTarget,
          onChanged: (): void => {
            const snapshot = this.editorCoordinator.getSnapshot()
            if (snapshot !== null) void this.refreshAnnotationsAfterPendingEdits(snapshot)
          }
        })
          .width('100%')
          .constraintSize({ maxWidth: this.editorMaxWidthVp() })
      }
    }
    .width('100%')
    .height('100%')
    .padding(12)
    .backgroundColor($r('sys.color.background_secondary'))
  }

  @Builder
  EditorBody() {
    Stack({ alignContent: Alignment.Top }) {
      Column() {
        if (this.isLoading) {
          Column() {
            LoadingProgress()
              .width(48)
              .height(48)
            Text($r('app.string.loading'))
              .fontSize(14)
              .margin({ top: 12 })
          }
          .width('100%')
          .layoutWeight(1)
          .justifyContent(FlexAlign.Center)
        } else if (this.errorMessage) {
          Column() {
            Text(this.errorMessage)
              .fontSize(16)
              .margin({ bottom: 16 })

            Button($r('app.string.retry'))
              .onClick(() => { this.writingWorkflow.loadChapter() })
          }
          .width('100%')
          .layoutWeight(1)
          .justifyContent(FlexAlign.Center)
        } else {
          SujianEditor({
            editorCoordinator: this.editorCoordinator,
            richEditorBridge: this.richEditorBridge,
            immersiveTopEdge: this.useHdsNav && this.layoutMode !== WideLayoutMode.Wide,
            // Issue #1063 评论第 6 条：真实视口回调（滚动停稳、布局/输入变化后上报）。
            onViewportChange: (viewport: EditorViewportState): void => {
              this.handleEditorViewportChanged(viewport)
            },
            hasHyperlinkAt: (utf16Offset: number, revision: number, text: string): boolean =>
              this.hasHyperlinkAt(utf16Offset, revision, text),
            onHyperlinkTap: (utf16Offset: number, revision: number, text: string): boolean => {
              if (!this.hasHyperlinkAt(utf16Offset, revision, text)) return false
              void this.activateHyperlinkAt(utf16Offset, revision, text)
              return true
            },
            fontSize: this.settings.editorFontSize,
            fontFamily: this.editorFontFamily,
            lineSpacingMultiplier: this.settings.editorLineSpacingMultiplier,
            // Issue #1056：光标动画设置接入编辑器展示层；文字动画开关不混作光标开关。
            smoothCursorEnabled: this.settings.editorSmoothCursorEnabled,
            smoothCursorDurationMs: this.settings.editorSmoothCursorDurationMs,
            // Issue #1054：首行缩进与 Qt 共用同一设置语义，只影响视觉排版。
            autoIndentEnabled: this.settings.autoIndentEnabled,
            autoIndentWidth: this.settings.autoIndentWidth
          })
            .width('100%')
            .layoutWeight(1)
        }
      }
      .width('100%')
      .height('100%')
      .constraintSize({ maxWidth: this.editorMaxWidthVp() })

      // 三个 sheet 各自挂在独立锚点上，避免同一节点重复 bindSheet 只保留最后一个。
      Row()
        .width(1)
        .height(1)
        .bindSheet($$this.correctionSheetOpen, this.CorrectionSheet(), { height: 560 })
      if (this.layoutMode !== WideLayoutMode.Wide) {
        // 宽屏的标注由右侧工具面板承载；若保留 sheet 绑定，点标签页会同时弹出底部
        // sheet 并和右侧面板显示两份相同内容。
        Row()
          .width(1)
          .height(1)
          .bindSheet($$this.annotationPanelOpen, this.AnnotationSheet(), { height: 560 })
      }
      Row()
        .width(1)
        .height(1)
        .bindSheet($$this.proofReplayOpen, this.ProofReplaySheet(), { height: 560 })
    }
    .width('100%')
    .height('100%')
  }

  private async openAnnotationPanel(): Promise<void> {
    await this.annotationEditQueue
    const snapshot = this.editorCoordinator.getSnapshot()
    if (snapshot === null || this.projectId.length === 0 || this.chapterId.length === 0) return
    // 打开标注面板即刷新当前章节标注存在性判断（无选区也刷新），避免跳过逐键同步后状态过期。
    let annotations = this.chapterAnnotations
    if (annotations === null || annotations.textRevision !== snapshot.revision) {
      await this.refreshAnnotationsAfterPendingEdits(snapshot)
      annotations = this.chapterAnnotations
    }
    let target: AnnotationObjectRefDto = {
      kind: 'chapter', projectId: this.projectId, objectId: this.chapterId
    }
    const startByte = Math.min(snapshot.selectionAnchor, snapshot.cursor)
    const endByte = Math.max(snapshot.selectionAnchor, snapshot.cursor)
    if (endByte > startByte) {
      let anchor: AnnotationTextAnchorDto | undefined = annotations?.anchors.find((item: AnnotationTextAnchorDto) =>
        item.deletedAtMs === null && item.startByte === startByte && item.endByte === endByte)
      if (anchor === undefined) {
        const created = await this.annotationBridge.createTextAnchor(
          this.projectId, this.chapterId, startByte, endByte, snapshot.revision, snapshot.text)
        if (!created.success || created.data === undefined) {
          const message = created.userMessage ?? '选区标注创建失败'
          this.annotationErrorMessage = message
          this.showWritingToast(message)
          return
        }
        anchor = created.data
        await this.refreshAnnotationsAfterPendingEdits(snapshot)
      }
      target = { kind: 'textAnchor', projectId: this.projectId, objectId: anchor.anchorId }
    }
    this.annotationErrorMessage = ''
    this.annotationTarget = target
    this.presentAnnotationPanel()
  }

  /** 标注面板按布局选唯一承载：宽屏用右侧工具面板，窄屏用底部 sheet，避免同时出现两份。 */
  private presentAnnotationPanel(): void {
    if (this.layoutMode === WideLayoutMode.Wide) {
      this.annotationPanelOpen = false
      this.requestToolPaneOpen('tags')
      return
    }
    this.annotationPanelOpen = true
  }

  private async refreshAnnotationsAfterPendingEdits(snapshot: EditorSessionSnapshot): Promise<void> {
    // 面板/显式刷新期间先回到保守路径：加载完成前若并发输入，不因旧的无标注结论跳过同步。
    this.annotationPresenceKnown = false
    await this.annotationEditQueue
    const current = this.editorCoordinator.getSnapshot()
    await this.refreshChapterAnnotations(
      current !== null && current.chapterId === snapshot.chapterId ? current : snapshot)
  }

  private hyperlinkOffsets(text: string, utf16Offset: number): number[] {
    const bounded: number = Math.max(0, Math.min(utf16Offset, text.length))
    const offsets: number[] = [TextOffsetMapper.utf16ToUtf8(text, bounded)]
    if (bounded > 0) {
      let previous: number = bounded - 1
      const lastCodeUnit: number = text.charCodeAt(previous)
      if (lastCodeUnit >= 0xDC00 && lastCodeUnit <= 0xDFFF && previous > 0) {
        const highCodeUnit: number = text.charCodeAt(previous - 1)
        if (highCodeUnit >= 0xD800 && highCodeUnit <= 0xDBFF) previous -= 1
      }
      offsets.push(TextOffsetMapper.utf16ToUtf8(text, previous))
    }
    return offsets
  }

  private hyperlinkTargetsAt(utf16Offset: number, revision: number, text: string): AnnotationTargetDto[] {
    const annotations = this.chapterAnnotations
    if (annotations === null || annotations.chapterId !== this.chapterId ||
      annotations.textRevision !== revision) return []
    const offsets: number[] = this.hyperlinkOffsets(text, utf16Offset)
    const covers = (startByte: number, endByte: number): boolean => {
      for (const offset of offsets) {
        if (offset >= startByte && offset < endByte) return true
      }
      return false
    }
    const sourceIds: string[] = []
    for (const anchor of annotations.anchors) {
      if (anchor.deletedAtMs === null && covers(anchor.startByte, anchor.endByte)) {
        sourceIds.push(anchor.anchorId)
      }
    }
    const manualTargets: AnnotationTargetDto[] = []
    for (const link of annotations.links) {
      if (link.deletedAtMs !== null || link.source.kind !== 'textAnchor' ||
        link.source.projectId !== this.projectId || !sourceIds.includes(link.source.objectId)) continue
      manualTargets.push(link.target)
    }
    if (manualTargets.length > 0) return this.uniqueHyperlinkTargets(manualTargets)

    const automaticTargets: AnnotationTargetDto[] = []
    for (const match of annotations.autoMatches) {
      if (!covers(match.startByte, match.endByte)) continue
      for (const candidate of match.candidates) {
        automaticTargets.push({ objectRef: candidate })
      }
      if (match.candidates.length === 0) {
        for (const entryId of match.entryIds) {
          automaticTargets.push({
            objectRef: { kind: 'namedEntry', projectId: this.projectId, objectId: entryId }
          })
        }
      }
    }
    return this.uniqueHyperlinkTargets(automaticTargets)
  }

  private uniqueHyperlinkTargets(targets: AnnotationTargetDto[]): AnnotationTargetDto[] {
    const output: AnnotationTargetDto[] = []
    const keys: Set<string> = new Set<string>()
    for (const target of targets) {
      // #1060：目标要么是对象引用，要么是画布导航路径，两种身份分开去重。
      const ref = target.objectRef
      const route = target.canvasRoute
      let key: string = 'unknown'
      if (ref !== undefined) {
        key = `${ref.kind}:${ref.projectId}:${ref.objectId}`
      } else if (route !== undefined) {
        key = `canvas:${route.starmapId}:${route.segments.length}:${route.target.nodeId ?? ''}:${route.target.anchorId ?? ''}`
      }
      if (keys.has(key)) continue
      keys.add(key)
      output.push(target)
    }
    return output
  }

  private hasHyperlinkAt(utf16Offset: number, revision: number, text: string): boolean {
    return this.hyperlinkTargetsAt(utf16Offset, revision, text).length > 0
  }

  private showHyperlinkToast(message: string): void {
    try {
      this.getUIContext().getPromptAction().showToast({ message: message })
    } catch (_error) {
      // A toast failure must not affect editor selection or routing.
    }
  }

  private async activateHyperlinkAt(utf16Offset: number, revision: number, text: string): Promise<void> {
    const targets = this.hyperlinkTargetsAt(utf16Offset, revision, text)
    if (targets.length === 0) return
    const choices: HyperlinkChoice[] = []
    let missingCount: number = 0
    let notDownloadedCount: number = 0
    let resolutionFailedCount: number = 0
    for (const target of targets) {
      const result = await this.annotationBridge.resolveLink(target)
      if (!result.success || result.data === undefined) {
        resolutionFailedCount += 1
        continue
      }
      if (result.data.state === 'missing') {
        missingCount += 1
        continue
      }
      if (result.data.state === 'projectNotDownloaded') {
        notDownloadedCount += 1
        continue
      }
      const resolved: AnnotationTargetDto = result.data.target
      choices.push({ target: resolved, label: await this.hyperlinkTargetLabel(resolved) })
    }
    if (choices.length === 0) {
      const unavailable: string[] = []
      if (missingCount > 0) unavailable.push(`${missingCount} 个目标已删除或不存在`)
      if (notDownloadedCount > 0) unavailable.push(`${notDownloadedCount} 个目标所属作品尚未下载`)
      if (resolutionFailedCount > 0) unavailable.push(`${resolutionFailedCount} 个目标解析失败`)
      this.showHyperlinkToast(unavailable.length > 0
        ? `链接目标不可用：${unavailable.join('；')}`
        : '链接目标不可用')
      return
    }
    if (choices.length === 1) {
      await this.openHyperlinkTarget(choices[0].target)
      return
    }

    const duplicateLabels = new Map<string, number>()
    for (const choice of choices) {
      duplicateLabels.set(choice.label, (duplicateLabels.get(choice.label) ?? 0) + 1)
    }
    const labelIndex = new Map<string, number>()
    const buttons: HyperlinkChoiceButton[] = choices.map((choice: HyperlinkChoice): HyperlinkChoiceButton => {
      const duplicateCount: number = duplicateLabels.get(choice.label) ?? 0
      let label: string = choice.label
      if (duplicateCount > 1) {
        const nextIndex: number = (labelIndex.get(choice.label) ?? 0) + 1
        labelIndex.set(choice.label, nextIndex)
        label = `${label}（候选 ${nextIndex}）`
      }
      const button: HyperlinkChoiceButton = {
        value: label,
        action: (): void => { void this.openHyperlinkTarget(choice.target) }
      }
      return button
    })
    if (targets.length > 1) {
      let message: string = '找到多个链接目标，请选择要打开的对象。'
      if (missingCount + notDownloadedCount > 0) {
        const skipped: string[] = []
        if (missingCount > 0) skipped.push(`${missingCount} 个已删除目标`)
        if (notDownloadedCount > 0) skipped.push(`${notDownloadedCount} 个未下载目标`)
        message += ` 已跳过${skipped.join('、')}。`
      }
      if (resolutionFailedCount > 0) {
        message += ` ${resolutionFailedCount} 个目标解析失败。`
      }
      AlertDialog.show({ title: '选择链接目标', message: message, buttons: buttons })
      return
    }
    await this.openHyperlinkTarget(choices[0].target)
  }

  /** 画布导航目标的标题：解析完整路径后，用终点节点标题作为链接文字。 */
  private async canvasRouteLabel(target: AnnotationTargetDto): Promise<string> {
    const route = target.canvasRoute
    if (route === undefined) return '链接目标'
    const nodeId: string | null = route.target.nodeId
    if (nodeId === null) return '星图内的跳转'
    const resolved = await this.bridge.resolveStarMapPath(route.starmapId, route.segments)
    if (resolved.success && resolved.data !== undefined) {
      const graph = await this.bridge.getStarMapGraph(resolved.data.finalStarmapId)
      if (graph.success && graph.data !== undefined) {
        const node = graph.data.nodes.find((item) => item.id === nodeId)
        if (node !== undefined) return node.title
      }
    }
    return '星图内的跳转'
  }

  private async hyperlinkTargetLabel(target: AnnotationTargetDto): Promise<string> {
    const ref = target.objectRef
    if (ref === undefined) return await this.canvasRouteLabel(target)
    if (ref.kind === 'namedEntry') {
      const result = await this.annotationBridge.listNamedEntries(ref.projectId)
      const entry = result.data?.find((item) => item.entryId === ref.objectId && item.deletedAtMs === null)
      if (entry !== undefined) {
        const aliases: string = entry.aliases.length > 0 ? `（${entry.aliases.join('、')}）` : ''
        return `专名：${entry.canonicalName}${aliases}`
      }
      return '专名条目'
    }
    if (ref.kind === 'project' || ref.kind === 'volume' || ref.kind === 'chapter') {
      const tree = await this.bridge.getProjectTree(ref.projectId)
      if (tree.success && tree.data !== undefined) {
        if (ref.kind === 'project') return tree.data.project.title
        for (const volume of tree.data.volumes) {
          if (ref.kind === 'volume' && volume.volume.id === ref.objectId) return volume.volume.title
          for (const chapter of volume.chapters) {
            if (ref.kind === 'chapter' && chapter.id === ref.objectId) return chapter.title
          }
        }
      }
    }
    if (ref.kind === 'starMap') {
      const maps = await this.bridge.listStarMapsForProject(ref.projectId)
      if (maps.success && maps.data !== undefined) {
        const map = maps.data.find((item) => item.starmapId === ref.objectId)
        if (map !== undefined) return map.title
      }
    }
    if (ref.kind === 'nodeInstance' || ref.kind === 'embedInstance') {
      const starmapId: string | undefined = ref.starmapId
      if (starmapId !== undefined) {
        const graph = await this.bridge.getStarMapGraph(starmapId)
        if (graph.success && graph.data !== undefined) {
          if (ref.kind === 'nodeInstance') {
            const node = graph.data.nodes.find((item) => item.id === ref.objectId)
            if (node !== undefined) return node.title
          } else {
            const embed = graph.data.embeds.find((item) => item.instanceId === ref.objectId)
            if (embed !== undefined) return embed.label ?? starmapId
          }
        }
      }
    }
    // #1060：nodeAsset 是共享素材，链接按 assetId 绑定；标题从任一投影实例读取。
    if (ref.kind === 'nodeAsset') {
      const targetJson: string = JSON.stringify({ kind: 'node', assetId: ref.objectId })
      const references = await this.bridge.listStarMapAssetReferences(targetJson)
      if (references.success && references.data !== undefined) {
        for (const reference of references.data) {
          const graph = await this.bridge.getStarMapGraph(reference.starmapId)
          if (!graph.success || graph.data === undefined) continue
          const node = graph.data.nodes.find((item) => item.id === reference.instanceId)
          if (node !== undefined) return node.title
        }
      }
      return '星图节点素材'
    }
    if (ref.kind === 'canvasAnchor') return '星图节点端口'
    if (ref.kind === 'textAnchor') return '正文选区'
    return `${ref.kind} · ${ref.objectId}`
  }

  /** 按画布实例打开星图：先确认实例还在，再带上焦点对象进星图页。 */
  private async openStarMapAtObject(starmapId: string, focusKind: 'node' | 'embed',
    focusId: string): Promise<void> {
    const graph = await this.bridge.getStarMapGraph(starmapId)
    if (!graph.success || graph.data === undefined) {
      this.showHyperlinkToast('星图目标无法打开')
      return
    }
    const found: boolean = focusKind === 'node'
      ? graph.data.nodes.some((item) => item.id === focusId)
      : graph.data.embeds.some((item) => item.instanceId === focusId)
    if (!found) {
      this.showHyperlinkToast('星图目标已删除或不存在')
      return
    }
    const meta = await this.bridge.getStarMap(starmapId)
    const starmapTitle: string = meta.success && meta.data !== undefined ? meta.data.title : ''
    const param: StarMapRouteParams = {
      starmapId: starmapId,
      starmapTitle: starmapTitle,
      focusKind: focusKind,
      focusId: focusId
    }
    this.navPathStack.pushPath({ name: Routes.StarMap, param: param })
  }

  /** 打开画布导航目标：Core 负责逐段穿越，最终落到哪张画布由 Core 决定。 */
  private async openCanvasRouteTarget(target: AnnotationTargetDto): Promise<void> {
    const route = target.canvasRoute
    if (route === undefined) {
      this.showHyperlinkToast('链接目标不可用')
      return
    }
    const resolved = await this.bridge.resolveStarMapPath(route.starmapId, route.segments)
    if (!resolved.success || resolved.data === undefined) {
      this.showHyperlinkToast(resolved.userMessage ?? '星图路径无法解析')
      return
    }
    const finalStarmapId: string = resolved.data.finalStarmapId
    const nodeId: string | null = route.target.nodeId
    if (nodeId !== null) {
      await this.openStarMapAtObject(finalStarmapId, 'node', nodeId)
      return
    }
    const meta = await this.bridge.getStarMap(finalStarmapId)
    if (!meta.success || meta.data === undefined) {
      this.showHyperlinkToast('星图目标无法打开')
      return
    }
    const param: StarMapRouteParams = { starmapId: finalStarmapId, starmapTitle: meta.data.title }
    this.navPathStack.pushPath({ name: Routes.StarMap, param: param })
  }

  private async openHyperlinkTarget(target: AnnotationTargetDto): Promise<void> {
    const ref = target.objectRef
    if (ref === undefined) {
      await this.openCanvasRouteTarget(target)
      return
    }
    if (ref.kind === 'namedEntry') {
      this.annotationTarget = ref
      this.presentAnnotationPanel()
      return
    }
    if (ref.kind === 'textAnchor') {
      const anchor = await this.annotationBridge.getTextAnchor(ref.projectId, ref.objectId)
      if (!anchor.success) {
        this.showHyperlinkToast(anchor.userMessage ?? '正文选区链接无法解析')
        return
      }
      if (anchor.data === undefined || anchor.data === null || anchor.data.deletedAtMs !== null) {
        this.showHyperlinkToast('正文选区已删除或不存在')
        return
      }
      if (anchor.data.chapterId === this.chapterId && anchor.data.projectId === this.projectId) {
        const selected = await this.editorCoordinator.setSelection(anchor.data.startByte, anchor.data.endByte)
        if (selected.success) {
          // Issue #1034：viewportController 已移除，RichEditor 自行滚动到选区位置。
        }
        return
      }
      const route: WritingRouteParams = {
        projectId: anchor.data.projectId,
        chapterId: anchor.data.chapterId,
        searchByteStart: anchor.data.startByte,
        searchByteEnd: anchor.data.endByte,
        searchField: 'body'
      }
      this.navPathStack.pushPath({ name: Routes.Writing, param: route })
      return
    }
    if (ref.kind === 'chapter') {
      let title: string = ref.objectId
      let volumeId: string = ''
      const tree = await this.bridge.getProjectTree(ref.projectId)
      if (tree.success && tree.data !== undefined) {
        for (const volume of tree.data.volumes) {
          for (const chapter of volume.chapters) {
            if (chapter.id === ref.objectId) {
              title = chapter.title
              volumeId = volume.volume.id
            }
          }
        }
      }
      const route: WritingRouteParams = {
        chapterId: ref.objectId, chapterTitle: title, projectId: ref.projectId, volumeId: volumeId
      }
      this.navPathStack.pushPath({ name: Routes.Writing, param: route })
      return
    }
    if (ref.kind === 'project' || ref.kind === 'volume') {
      const tree = await this.bridge.getProjectTree(ref.projectId)
      const projectName: string = tree.success && tree.data !== undefined
        ? tree.data.project.title
        : (ref.projectId === this.projectId ? this.projectTitle : ref.projectId)
      let param: WorkspaceRouteParams
      if (ref.kind === 'volume') {
        const volumeParam: WorkspaceRouteParams = {
          projectId: ref.projectId,
          projectName: projectName,
          focusVolumeId: ref.objectId
        }
        param = volumeParam
      } else {
        const projectParam: WorkspaceRouteParams = {
          projectId: ref.projectId,
          projectName: projectName
        }
        param = projectParam
      }
      this.navPathStack.pushPath({ name: Routes.Workspace, param: param })
      return
    }
    if (ref.kind === 'starMap') {
      const maps = await this.bridge.listStarMapsForProject(ref.projectId)
      if (!maps.success || maps.data === undefined) {
        this.showHyperlinkToast(maps.userMessage ?? '星图目标无法打开')
        return
      }
      for (const map of maps.data) {
        if (map.starmapId === ref.objectId) {
          this.navPathStack.pushPath({ name: Routes.StarMap, param: {
            starmapId: map.starmapId, starmapTitle: map.title
          } as StarMapRouteParams })
          return
        }
      }
      this.showHyperlinkToast('星图目标已删除或不存在')
      return
    }
    // #1060：画布实例自带 starmapId，直接按所在画布打开，不再遍历作品全部星图。
    if (ref.kind === 'nodeInstance' || ref.kind === 'embedInstance') {
      const starmapId: string | undefined = ref.starmapId
      if (starmapId === undefined) {
        this.showHyperlinkToast('星图目标缺少画布信息')
        return
      }
      const focusKind: 'node' | 'embed' = ref.kind === 'nodeInstance' ? 'node' : 'embed'
      await this.openStarMapAtObject(starmapId, focusKind, ref.objectId)
      return
    }
    // #1060：共享节点素材按 assetId 找引用实例，优先停在当前作品引用的画布。
    if (ref.kind === 'nodeAsset') {
      const targetJson: string = JSON.stringify({ kind: 'node', assetId: ref.objectId })
      const references = await this.bridge.listStarMapAssetReferences(targetJson)
      if (!references.success || references.data === undefined || references.data.length === 0) {
        this.showHyperlinkToast('星图节点素材已删除或不存在')
        return
      }
      const reference = references.data.find((item) => item.projectId === this.projectId)
        ?? references.data[0]
      await this.openStarMapAtObject(reference.starmapId, 'node', reference.instanceId)
      return
    }
    if (ref.kind === 'canvasAnchor') {
      this.showHyperlinkToast('星图节点端口暂不支持直接打开')
      return
    }
    this.showHyperlinkToast('暂不支持打开此链接目标')
  }

  private async persistAnnotationEditAndRefresh(
    snapshot: EditorSessionSnapshot,
    edit: EditorEditResult
  ): Promise<void> {
    const projectId: string = this.projectId
    const chapterId: string = this.chapterId
    if (this.pendingAnnotationEdits === 0) {
      this.nextAnnotationEditBaseRevision = edit.baseRevision
    }
    this.pendingAnnotationEdits += 1
    const task = this.annotationEditQueue.then(async (): Promise<void> => {
      if (projectId.length === 0 || chapterId.length === 0 ||
        snapshot.chapterId !== this.writingWorkflow.chapterSessionTargetId()) return
      if (this.annotationBaselineId.length === 0 || this.annotationBaselineRevision !== edit.baseRevision) {
        await this.annotationBaselineRefresh
      }
      if (this.annotationBaselineId.length === 0 || this.annotationBaselineRevision !== edit.baseRevision) {
        this.annotationErrorMessage = '标注基线与正文版本不一致，已保留正文编辑'
        return
      }
      const baselineId: string = this.annotationBaselineId
      const annotationEdits: AnnotationEditDto[] = edit.displayPatches.map((patch) => {
        const annotationEdit: AnnotationEditDto = {
          oldStartByte: patch.replaceByteStart,
          oldEndByte: patch.replaceByteEndExclusive,
          newStartByte: patch.insertedByteStart,
          newEndByte: patch.insertedByteEndExclusive
        }
        return annotationEdit
      })
      const result = await this.annotationBridge.applyAnnotationEdits(
        projectId, chapterId, baselineId, edit.baseRevision, edit.newRevision, edit.cause,
        annotationEdits
      )
      if (!result.success) {
        this.annotationErrorMessage = result.userMessage ?? '选区标注位置同步失败'
        this.annotationBaselineId = ''
        this.annotationBaselineRevision = -1
        return
      }
      this.annotationBaselineRevision = edit.newRevision
      this.nextAnnotationEditBaseRevision = edit.newRevision
      // 逐键 applyAnnotationEdits 仍按序执行以保持重映射正确；整章 getChapterAnnotations
      // 合并到 trailing 防抖，避免每个按键都同步拉回整章标注 JSON。
      this.scheduleAnnotationRefreshAfterEdit()
    })
    this.annotationEditQueue = task.catch((error: Object): void => {
      hilog.error(0x0000, 'WritingScreen', `annotation edit synchronization failed: ${String(error)}`)
      this.annotationErrorMessage = '选区标注位置同步失败'
    })
    try {
      await this.annotationEditQueue
    } finally {
      this.pendingAnnotationEdits = Math.max(0, this.pendingAnnotationEdits - 1)
      if (this.pendingAnnotationEdits === 0) {
        this.nextAnnotationEditBaseRevision = -1
        const current = this.editorCoordinator.getSnapshot()
        if (current !== null && current.chapterId === this.writingWorkflow.chapterSessionTargetId() &&
          current.revision !== this.annotationBaselineRevision) {
          await this.refreshChapterAnnotations(current)
        }
      }
    }
  }

  private cancelAnnotationRefreshTimer(): void {
    if (this.annotationRefreshTimer !== -1) {
      clearTimeout(this.annotationRefreshTimer)
      this.annotationRefreshTimer = -1
    }
  }

  private scheduleAnnotationRefreshAfterEdit(): void {
    if (this.annotationRefreshTimer !== -1) {
      clearTimeout(this.annotationRefreshTimer)
    }
    this.annotationRefreshTimer = setTimeout((): void => {
      this.annotationRefreshTimer = -1
      if (this.pendingAnnotationEdits > 0) {
        // 仍有标注重映射待完成，继续延后，等队列结算后再整章刷新。
        this.scheduleAnnotationRefreshAfterEdit()
        return
      }
      if (this.projectId.length === 0 || this.chapterId.length === 0) {
        return
      }
      const current = this.editorCoordinator.getSnapshot()
      if (current !== null && current.chapterId === this.writingWorkflow.chapterSessionTargetId()) {
        void this.refreshChapterAnnotations(current)
      }
    }, ANNOTATION_REFRESH_DEBOUNCE_MS)
  }

  private refreshChapterAnnotations(snapshot: EditorSessionSnapshot): Promise<void> {
    this.cancelAnnotationRefreshTimer()
    // 所有整章刷新入口先回到保守路径：加载成功前并发输入仍逐键同步标注，避免
    // Load/恢复刷新在途时沿用旧的无标注结论跳过重映射。
    this.annotationPresenceKnown = false
    const task = this.loadChapterAnnotations(snapshot, false)
    if (this.pendingAnnotationEdits === 0 ||
      (this.annotationBaselineId.length === 0 && snapshot.revision === this.nextAnnotationEditBaseRevision)) {
      this.annotationBaselineRefresh = task
    }
    return task
  }

  private async loadChapterAnnotations(snapshot: EditorSessionSnapshot, allowBaselineAdvanceWhileEditing: boolean): Promise<void> {
    if (this.projectId.length === 0 || this.chapterId.length === 0 ||
      snapshot.chapterId !== this.writingWorkflow.chapterSessionTargetId()) return
    const requestedBaselineId: string = this.annotationBaselineId
    const result = await this.annotationBridge.getChapterAnnotations(
      this.projectId, this.chapterId, snapshot.revision, snapshot.text, requestedBaselineId)
    if (!result.success || result.data === undefined) {
      const current = this.editorCoordinator.getSnapshot()
      if (requestedBaselineId.length > 0 && this.annotationBaselineId === requestedBaselineId &&
        current !== null && current.revision === snapshot.revision && current.chapterId === snapshot.chapterId) {
        this.annotationBaselineId = ''
        this.annotationBaselineRevision = -1
        await this.loadChapterAnnotations(snapshot, allowBaselineAdvanceWhileEditing)
        return
      }
      if (current !== null && (current.revision !== snapshot.revision || current.chapterId !== snapshot.chapterId)) return
      // 加载失败后存在性未知：保守回退到逐键标注链，等待下一次成功加载再决定跳过。
      this.annotationPresenceKnown = false
      this.annotationErrorMessage = result.userMessage ?? '标注加载失败'
      return
    }
    const annotations = result.data
    // snapshot.chapterId 是 Core 会话 target 身份（chapter-body:...），标注 DTO 仍是真实章节 UUID。
    if (snapshot.chapterId !== this.writingWorkflow.chapterSessionTargetId() ||
      annotations.projectId !== this.projectId ||
      annotations.chapterId !== this.chapterId ||
      annotations.textRevision !== snapshot.revision) return
    const mayAdvanceBaseline: boolean = allowBaselineAdvanceWhileEditing || this.pendingAnnotationEdits === 0 ||
      (this.annotationBaselineId.length === 0 && snapshot.revision === this.nextAnnotationEditBaseRevision)
    if (mayAdvanceBaseline && snapshot.revision >= this.annotationBaselineRevision) {
      this.annotationBaselineId = annotations.baselineId
      this.annotationBaselineRevision = snapshot.revision
    }
    const current = this.editorCoordinator.getSnapshot()
    if (current === null || current.revision !== snapshot.revision || current.chapterId !== snapshot.chapterId) return
    this.chapterAnnotations = annotations
    this.annotationChapterHasContent = this.chapterAnnotationsHaveContent(annotations)
    this.annotationPresenceKnown = true
    // 原生属性字符串没有局部装饰更新通道，标注高亮/链接下划线改由标注面板呈现；
    // 这里只保留章节标注数据本身，不构造正文装饰范围。
    this.annotationErrorMessage = ''
  }

  // 章节是否存在任何需要随正文重映射的标注/绑定/链接/自动匹配。
  private chapterAnnotationsHaveContent(annotations: ChapterAnnotationsDto): boolean {
    for (let i = 0; i < annotations.anchors.length; i++) {
      if (annotations.anchors[i].deletedAtMs === null) {
        return true
      }
    }
    for (let i = 0; i < annotations.bindings.length; i++) {
      if (annotations.bindings[i].deletedAtMs === null) {
        return true
      }
    }
    for (let i = 0; i < annotations.links.length; i++) {
      if (annotations.links[i].deletedAtMs === null) {
        return true
      }
    }
    return annotations.autoMatches.length > 0
  }

  /**
   * Issue #1054 复审：“校对本章”的唯一入口。
   * 先固定 chapter/session，再依次结束 IME 预编辑、排空原生输入队列并核对
   * native/mirror/Core，最后等 Core 命令队列空闲；全部完成后才冻结 revision 发起校对。
   * 任一步失败都通过 CorrectionCoordinator 的可见状态报错，不再静默校对旧正文。
   */
  private async checkCurrentChapter(): Promise<void> {
    const projectId = this.projectId
    const chapterId = this.chapterId
    const sessionId = this.editorCoordinator.getSessionId()
    if (projectId.length === 0 || chapterId.length === 0 || sessionId === null) {
      this.correctionCoordinator.reportCheckBarrierFailure('当前没有打开的章节会话，无法校对本章')
      return
    }
    if (!this.correctionCoordinator.beginCheckRequest()) {
      return
    }
    try {
      await this.richEditorBridge.finishEditingAndWhenIdle()
    } catch (e) {
      const detail = e instanceof Error ? e.message : String(e)
      hilog.warn(0x0000, 'WritingScreen', 'proofing input settlement failed: %{public}s', detail)
      this.correctionCoordinator.reportCheckBarrierFailure('输入还没处理完，请稍后重试')
      return
    }
    await this.editorCoordinator.whenIdle()
    if (this.projectId !== projectId || this.chapterId !== chapterId ||
        this.editorCoordinator.getSessionId() !== sessionId) {
      this.correctionCoordinator.reportCheckBarrierFailure('章节会话已切换，请重新打开校对面板后再试')
      return
    }
    await this.correctionCoordinator.checkChapterAfterInputBarrier(projectId, chapterId, sessionId)
  }

  private async applyCorrection(suggestion: MappedCorrectionSuggestion): Promise<void> {
    const result = await this.correctionCoordinator.apply(suggestion)
    if (!result.success) {
      this.correctionErrorMessage = correctionFailureMessage(result.errorCode, '未能采纳这条建议，请重试',
        result.userMessage)
    } else if (this.correctionSheetOpen) {
      await this.checkCurrentChapter()
    }
  }

  /**
   * Issue #985：内置 MacBERT4CSC ONNX 模型兜底。用户导入的模型始终优先；只有 Core 尚未
   * 配置模型时才把 HAP 内置模型流式复制到沙箱并交给 Core（协调器每会话只做一次）。
   * 资源管理器沿用现有 UIAbilityContext 获取方式；失败只记 warning，不阻断编辑。
   */
  private async ensureBundledCorrectionModel(): Promise<void> {
    const context = getAppContext().getAbilityContext()
    const appDataRoot = getAppDataRoot()
    if (context === null || appDataRoot.length === 0) {
      return
    }
    const result = await this.correctionCoordinator.ensureBundledModel(
      (): Promise<string> => CorrectionResourceImporter.ensureBundledModel(context.resourceManager, appDataRoot))
    if (!result.success) {
      // Issue #1054：失败状态已由协调器写入校对视图；这里保留可检索日志。
      hilog.warn(0x0000, 'WritingScreen', 'bundled correction model fallback failed: %{public}s',
        result.userMessage ?? result.errorCode ?? 'unknown')
    }
  }

  private cleanupInactiveCorrectionModels(): Promise<string> {
    let lifecycleMessage = ''
    const task = this.correctionModelCleanupQueue.then(async (): Promise<void> => {
      lifecycleMessage = await this.performInactiveCorrectionModelCleanup()
    })
    this.correctionModelCleanupQueue = task.then((): void => {}, (): void => {})
    return task.then((): string => lifecycleMessage,
      (): string => '；清理状态无法确认，旧模型均已保留')
  }

  private async performInactiveCorrectionModelCleanup(): Promise<string> {
    const appDataRoot = getAppDataRoot()
    if (appDataRoot.length === 0) {
      return '；无法获取应用数据目录，旧模型均已保留'
    }
    const currentStatus = await this.correctionCoordinator.getResourceStatus()
    if (!currentStatus.success || currentStatus.data === undefined) {
      return '；无法读取 Core 活动模型路径，旧模型均已保留'
    }
    const currentModelPath = currentStatus.data.modelPath
    const currentModelName = currentModelPath === null
      ? ''
      : currentModelPath.substring(currentModelPath.lastIndexOf('/') + 1)
    const snapshot = CorrectionResourceImporter.inspect(appDataRoot)
    let managedModelCount = 0
    let removedModels = 0
    let retainedModels = 0
    for (let i = 0; i < snapshot.modelFiles.length; i++) {
      const name = snapshot.modelFiles[i]
      if (!CorrectionResourceImporter.isManagedModelFile(name)) {
        continue
      }
      const path = `${snapshot.directory}/${name}`
      if (currentModelPath !== null && (path === currentModelPath || name === currentModelName)) {
        continue
      }
      managedModelCount++
      const pathStatus = await this.correctionCoordinator.getModelPathStatus(path)
      if (pathStatus.success && pathStatus.data !== undefined &&
          CorrectionResourceImporter.removeModelIfEligible(appDataRoot, path, pathStatus.data)) {
        removedModels++
      } else {
        retainedModels++
      }
    }
    if (managedModelCount === 0) {
      return ''
    }
    let message = removedModels > 0
      ? `；Core 确认并清理了 ${removedModels} 个无活动引用的旧模型`
      : ''
    if (retainedModels > 0) {
      message += `；${retainedModels} 个旧模型仍由 Core 保留`
    }
    return message
  }

  // Issue #1017：把建议范围交给现有 Core 选区命令，再用现有 viewport reveal 滚到可见行。
  private async jumpToCorrectionSuggestion(suggestion: MappedCorrectionSuggestion): Promise<void> {
    const snapshot = this.editorCoordinator.getSnapshot()
    if (snapshot === null) {
      return
    }
    const textByteLength: number = TextOffsetMapper.utf16ToUtf8(snapshot.text, snapshot.text.length)
    const startByte: number = Math.max(0, Math.min(suggestion.startByte, textByteLength))
    const endByte: number = Math.max(startByte, Math.min(suggestion.endByte, textByteLength))
    const result = await this.editorCoordinator.setSelection(startByte, endByte)
    if (!result.success) {
      this.correctionErrorMessage = correctionFailureMessage(result.errorCode, '无法定位到建议位置',
        result.userMessage)
      return
    }
    this.correctionSheetOpen = false
    await this.richEditorBridge.syncSelectionFromCore()
    const restored = this.editorCoordinator.getSnapshot()
    const revealUtf16: number = restored !== null
      ? TextOffsetMapper.utf8ToUtf16(restored.text, startByte)
      : suggestion.startUtf16
    // Issue #1034：viewportController 已移除，RichEditor 自行滚动到选区位置。
  }

  private async ignoreCorrection(suggestion: MappedCorrectionSuggestion, scope: CorrectionIgnoreScope): Promise<void> {
    const result = await this.correctionCoordinator.ignore(suggestion, scope)
    if (!result.success) {
      this.correctionErrorMessage = correctionFailureMessage(result.errorCode, '未能忽略这条建议，请重试',
        result.userMessage)
    }
  }

  private async addCorrectionDictionaryEntry(suggestion: MappedCorrectionSuggestion): Promise<void> {
    const result = await this.correctionCoordinator.addToDictionary(suggestion)
    if (!result.success) {
      this.correctionErrorMessage = correctionFailureMessage(result.errorCode, '未能加入词典，请重试',
        result.userMessage)
    }
  }

  // 窄屏专用底栏（Issue #767 评论 5828146609 第 2 节：字数显示合并到底部保存状态栏）。
  @Builder
  NarrowStatusBar() {
    Row() {
        Text(getContext(this).resourceManager
          .getStringSync($r('app.string.word_count_format').id)
          .replace('%s', String(this.wordCount)))
          .fontSize(12)
        if (this.settings.autoSaveEnabled) {
          Text($r('app.string.auto_save'))
            .fontSize(12)
            .margin({ left: 8 })
        }

        Blank()

        Text(this.getSaveStatusText())
          .fontSize(12)
          .fontColor(this.getSaveStatusColor())
          // Issue #1063 复审评论第 2 条：保存失败时点状态文字重试一次保存。
          // 内部仍走协调器既有的 performBackgroundSave / 保存失败状态，不另写保存流程。
          .onClick(() => {
            if (this.lastSaveFailed && !this.isSaving) {
              // Issue #1063 复审评论第 4 条：有实际冲突材料时先告诉用户材料位置，再走既有重试。
              if (this.conflictMaterialDir.length > 0) {
                this.showWritingToast(`冲突材料已保留：${this.conflictMaterialDir}`)
              }
              void this.retrySaveAfterConflict()
            }
          })
      }
      .width('100%')
      .constraintSize({ maxWidth: this.adaptiveState.contentMaxWidth })
      .padding({ left: this.adaptiveState.pagePadding, right: this.adaptiveState.pagePadding, top: 10, bottom: 10 })
  }

  // 窄屏编辑区 = 正文主体 + 窄屏旧底栏。
  @Builder
  EditorPane() {
    Column() {
      if (this.chapterId.length === 0) {
        Column() {
          Text('请先选择或创建章节')
            .fontSize(16)
            .fontColor($r('sys.color.font_secondary'))
        }
        .width('100%')
        .layoutWeight(1)
        .justifyContent(FlexAlign.Center)
      } else {
        this.EditorBody()
      }
      this.NarrowStatusBar()
    }
    .width('100%')
    .height('100%')
    // HDS 将标题栏设为组件安全区：正文起始位置避让顶栏，滚动时下方内容可以进入模糊区。
    .clip(false)
    // 页面底色放在正文侧，标题栏本身不再铺一条不透明色。
    .backgroundColor($r('sys.color.background_secondary'))
  }
}
