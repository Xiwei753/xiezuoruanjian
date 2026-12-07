// SyncConflictViewModel — 设置页同步冲突面板的状态与数据入口（Issue #926）。
//
// 唯一数据来源是 Core 的全局冲突列表（NativeSyncBridge.listAllSyncConflicts）：
// UI 不维护第二份"假冲突列表"，每次解决后都重新从 Core 拉取剩余冲突。
// 预览只在用户展开某项时按需加载；操作失败时保留 Core 返回的结构化 errorCode，
// 不伪造成功。
//
// 活跃章节协调不在这里做：面板里的"重新同步"走 SyncOperationController.performSync()，
// 由 #923 的 ActiveWritingSessionRegistry.withSyncBarrier 统一保存活跃正文并按落盘身份回填，
// 本文件不复制第二套编辑器会话逻辑。

import hilog from '@ohos.hilog'
import { getBridge } from '../../../app/AppContext'
import { ResultEnvelope } from '../../../corebridge/dto/ResultEnvelope'
import { ChapterMeta, ProjectTree, VolumeTree } from '../../../corebridge/dto/ProjectDtos'
import { StarMapMeta } from '../../../corebridge/dto/StarMapDtos'
import { AllSyncConflictEntry, SyncConflictPreview } from '../../../corebridge/dto/SyncDtos'
import { NativeSyncBridge } from '../../../corebridge/native/NativeSyncBridge'
import { NativeCoreModule } from '../../../corebridge/native/NativeCoreModule'
import { ActiveWritingSessionRegistry, SyncBarrierScope, SyncPreflightError, SYNC_PREFLIGHT_SAVE_FAILED } from '../../editor/session/ActiveWritingSessionRegistry'
import { StarMapSyncBarrier } from '../../starmap/platform/StarMapSyncBarrier'
import { PeerObjectCommitResult } from '../../../platform/peer/PeerObjectStore'

interface PeerConflictResolution {
  resolved: ResultEnvelope<boolean> | null
}

const TAG = 'SyncConflictViewModel'
const DOMAIN = 0x0000

/** 冲突解决动作线格式，与 Core FFI 的 decision 参数一致。 */
export type SyncConflictDecision = 'keep_local' | 'take_remote'

/** 兼容 `string` / `string | null` 两种 DTO 字段类型：只做展示，不改写数据。 */
function safeDisplayText(value: string | null): string {
  return value === null ? '' : value
}

/** 冲突对象路径，用于将新冲突与该路径上仍在编辑的旧稿关联。 */
function conflictPathKey(entry: AllSyncConflictEntry): string {
  return `${entry.targetKind}|${safeDisplayText(entry.projectId)}|${entry.path}`
}

/**
 * 从章节冲突路径解析 chapterId。
 *
 * 章节正文落盘路径固定为 `volumes/<volumeId>/chapters/<chapterId>/chapter.md`
 * （相对项目根，见 Core chapter/mod.rs）。只有这种路径才支持在面板内做真实合并：
 * 合并结果必须先写回该章节，再清除冲突标记。
 */
export function resolveChapterIdFromConflictPath(path: string): string | null {
  const parts: string[] = path.split('/')
  if (parts.length !== 5) {
    return null
  }
  if (parts[0] !== 'volumes' || parts[2] !== 'chapters' || parts[4] !== 'chapter.md') {
    return null
  }
  const chapterId: string = parts[3]
  return chapterId.length > 0 ? chapterId : null
}

/**
 * 单个冲突条目的 UI 状态。
 *
 * @ObservedV2 + @Trace：逐项展开、预览加载进度与解决进度都能被面板直接观察，
 * 不需要在 UI 层复制一份状态。
 */
@ObservedV2
export class SyncConflictItemState {
  // 条目身份字段来自 Core，创建后不再变化，不需要 @Trace。
  targetKind: string
  projectId: string
  projectTitle: string
  path: string
  kind: string
  createdAt: number
  conflictRevision: string

  @Trace displayName: string = ''
  @Trace expanded: boolean = false
  @Trace previewLoading: boolean = false
  @Trace previewLoaded: boolean = false
  @Trace preview: SyncConflictPreview | null = null
  @Trace previewErrorCode: string = ''
  @Trace resolving: boolean = false
  @Trace actionErrorCode: string = ''
  /** 面板内合并编辑：正在编辑合并结果 / 合并内容 / 正在保存合并结果。 */
  @Trace mergeEditing: boolean = false
  @Trace mergeDraft: string = ''
  @Trace mergeSaving: boolean = false
  @Trace mergeStale: boolean = false

  constructor(entry: AllSyncConflictEntry) {
    this.targetKind = entry.targetKind
    // App target 在 Core 里 project_id 为空字符串，这里统一压成空串（不参与解决调用）。
    this.projectId = safeDisplayText(entry.projectId)
    this.projectTitle = safeDisplayText(entry.projectTitle)
    this.path = entry.path
    this.kind = entry.kind
    this.createdAt = entry.createdAt
    this.conflictRevision = entry.conflictRevision
  }

  pathKey(): string {
    return `${this.targetKind}|${this.projectId}|${this.path}`
  }

  /** 同一路径上的新冲突不复用旧的预览组件。 */
  key(): string {
    return `${this.pathKey()}|${this.conflictRevision}`
  }

  /** 解决/预览接口的 projectId 参数：app target 传 null。 */
  resolveProjectId(): string | null {
    return this.targetKind === 'project' || this.targetKind === 'peer_project' ? this.projectId : null
  }

  /** 需要展开加载预览的条目。 */
  needsPreviewLoad(): boolean {
    return !this.previewLoaded && !this.previewLoading
  }

  /** 该冲突的章节正文身份（仅章节正文冲突可解析）。 */
  resolveChapterId(): string | null {
    return resolveChapterIdFromConflictPath(this.path)
  }

  /**
   * Core 仅为可合并的正文预览签发凭据，旧稿只能复制。
   */
  canMergeInPanel(): boolean {
    const current: SyncConflictPreview | null = this.preview
    return current !== null && current.mergeToken !== null && !this.mergeStale
  }
}

@ObservedV2
export class SyncConflictViewModel {
  private bridge: NativeSyncBridge = new NativeSyncBridge(new NativeCoreModule())
  private showDisplayNames: boolean

  constructor(showDisplayNames: boolean = false) {
    this.showDisplayNames = showDisplayNames
  }

  /** Core 全局冲突列表的 UI 状态；每次操作后整体从 Core 重新构建。 */
  @Trace items: SyncConflictItemState[] = []
  @Trace remainingCount: number = 0
  @Trace isLoading: boolean = false
  @Trace isResolving: boolean = false
  @Trace listErrorCode: string = ''
  /**
   * 解决操作成功但活跃写作会话未能按新落盘内容回填时的结构化错误码。
   * 此时条目可能已从剩余冲突列表消失，必须留在面板级提示，不能静默。
   */
  @Trace resolveNoticeCode: string = ''

  /** 是否有任何列表加载/解决操作在进行（面板据此统一禁用操作）。 */
  isBusy(): boolean {
    return this.isLoading || this.isResolving
  }

  /**
   * 从 Core 重新拉取全局冲突列表。
   * 仍存在的冲突复用原条目对象，保留展开/预览状态；已解决的条目自然消失。
   */
  async loadConflicts(): Promise<void> {
    if (this.isLoading) {
      return
    }
    this.isLoading = true
    this.listErrorCode = ''
    try {
      const result: ResultEnvelope<AllSyncConflictEntry[]> = await this.bridge.listAllSyncConflicts()
      if (!result.success || result.data === undefined) {
        // 拉取失败保留 Core 的结构化错误码，不清空上一次列表、不伪造"无冲突"。
        this.listErrorCode = result.errorCode ?? 'UNKNOWN_ERROR'
        hilog.error(DOMAIN, TAG, 'loadConflicts failed: errorCode=%{public}s', this.listErrorCode)
        return
      }

      const previous: Map<string, SyncConflictItemState> = new Map()
      for (const item of this.items) {
        previous.set(item.pathKey(), item)
      }
      const next: SyncConflictItemState[] = []
      for (const entry of result.data) {
        const key: string = conflictPathKey(entry)
        const old: SyncConflictItemState | undefined = previous.get(key)
        previous.delete(key)
        if (old !== undefined && (old.conflictRevision === entry.conflictRevision || old.mergeEditing)) {
          if (old.conflictRevision !== entry.conflictRevision) {
            old.mergeStale = true
          }
          next.push(old)
        } else {
          next.push(new SyncConflictItemState(entry))
        }
      }
      // 被别处解决的条目只保留正在编辑的旧草稿，方便复制；不计入剩余冲突。
      for (const old of previous.values()) {
        if (old.mergeEditing) {
          old.mergeStale = true
          next.push(old)
        }
      }
      this.remainingCount = result.data.length
      this.items = next
      if (this.showDisplayNames) {
        await this.loadDisplayNames(next)
      }
    } catch (e) {
      // 只记异常类型，不记 String(e)。
      hilog.error(DOMAIN, TAG, 'loadConflicts exception: %{public}s',
        e instanceof Error ? e.name : 'Unknown')
      this.listErrorCode = 'NATIVE_ERROR'
    } finally {
      this.isLoading = false
    }
  }

  /** 同一作品只取一次卷章树。设置页的计数查询不加载卷章树。 */
  private async loadDisplayNames(items: SyncConflictItemState[]): Promise<void> {
    const trees: Map<string, ProjectTree | null> = new Map()
    const starMapTitles: Map<string, string> = new Map()
    const bridge = getBridge()
    for (const item of items) {
      const parts: string[] = item.path.split('/')
      if ((item.targetKind === 'app' || item.targetKind === 'peer_app') &&
        parts[0] === 'starmaps' && parts.length >= 3 && parts[1] !== 'library') {
        const mapId: string = parts[1]
        if (!starMapTitles.has(mapId)) {
          const result: ResultEnvelope<StarMapMeta> = await bridge.getStarMap(mapId)
          starMapTitles.set(mapId, result.success ? (result.data?.title ?? '') : '')
        }
        item.displayName = starMapTitles.get(mapId) ?? ''
        continue
      }
      if ((item.targetKind !== 'project' && item.targetKind !== 'peer_project') || item.projectId.length === 0) {
        continue
      }
      const volumeId: string = parts[0] === 'volumes' && parts.length >= 3 ? parts[1] : ''
      if (volumeId.length === 0) {
        continue
      }
      if (!trees.has(item.projectId)) {
        const result: ResultEnvelope<ProjectTree> = await bridge.getProjectTree(item.projectId)
        trees.set(item.projectId, result.success ? (result.data ?? null) : null)
      }
      const tree: ProjectTree | null | undefined = trees.get(item.projectId)
      const volume: VolumeTree | undefined = tree?.volumes.find((entry: VolumeTree) => entry.volume.id === volumeId)
      if (volume === undefined) {
        continue
      }
      if (parts[2] === 'chapters' && parts.length === 5) {
        const chapter: ChapterMeta | undefined = volume.chapters.find((entry: ChapterMeta) => entry.id === parts[3])
        if (chapter !== undefined && chapter.title.trim().length > 0) {
          item.displayName = volume.volume.title.trim().length > 0 ?
            `${volume.volume.title} / ${chapter.title}` : chapter.title
        }
      } else if (parts.length === 3 && parts[2] === 'volume.json') {
        item.displayName = volume.volume.title
      }
    }
  }

  /** 展开/收起单条冲突；首次展开时按需加载预览。 */
  toggleExpand(item: SyncConflictItemState): void {
    item.expanded = !item.expanded
    if (item.expanded && item.needsPreviewLoad()) {
      void this.loadPreview(item)
    }
  }

  /** 加载单条冲突的本地/远端内容预览。 */
  async loadPreview(item: SyncConflictItemState): Promise<void> {
    if (item.previewLoading) {
      return
    }
    item.previewLoading = true
    item.previewErrorCode = ''
    try {
      const result: ResultEnvelope<SyncConflictPreview> = await this.bridge.loadSyncConflictPreview(
        item.targetKind, item.resolveProjectId(), item.path)
      if (result.success && result.data !== undefined) {
        if (result.data.conflictRevision !== item.conflictRevision) {
          item.previewErrorCode = 'SYNC_CONFLICT'
          if (!this.isResolving) {
            await this.loadConflicts()
          }
          return
        }
        item.preview = result.data
        item.previewLoaded = true
      } else {
        item.previewErrorCode = result.errorCode ?? 'UNKNOWN_ERROR'
        hilog.error(DOMAIN, TAG, 'loadPreview failed: errorCode=%{public}s', item.previewErrorCode)
      }
    } catch (e) {
      hilog.error(DOMAIN, TAG, 'loadPreview exception: %{public}s',
        e instanceof Error ? e.name : 'Unknown')
      item.previewErrorCode = 'NATIVE_ERROR'
    } finally {
      item.previewLoading = false
    }
  }

  /**
   * 提交决议后从 Core 重读权威冲突列表，即使请求返回错误。
   * 只有 Core 接受决议且该条已从列表消失，才报告本次操作已解决。
   */
  async resolve(item: SyncConflictItemState, decision: SyncConflictDecision): Promise<boolean> {
    if (this.isBusy() || item.resolving) {
      return false
    }

    this.isResolving = true
    item.resolving = true
    item.actionErrorCode = ''
    this.resolveNoticeCode = ''
    let accepted: boolean = false
    try {
      const result: ResultEnvelope<boolean> = decision === 'take_remote'
        ? await this.resolveTakeRemoteWithBarriers(item)
        : await this.bridge.resolveSyncConflict(
          item.targetKind, item.resolveProjectId(), item.path, decision)
      accepted = result.success
      if (!accepted) {
        item.actionErrorCode = result.errorCode ?? 'UNKNOWN_ERROR'
        hilog.error(DOMAIN, TAG, 'resolve failed: decision=%{public}s errorCode=%{public}s',
          decision, item.actionErrorCode)
      } else {
        // 旧记录缺少快照时，Core 只登记下一次同步采用远端，不把它算成已解决。
        if (decision === 'take_remote' && result.data === false) {
          this.resolveNoticeCode = 'SYNC_REMOTE_QUEUED'
        }
        hilog.info(DOMAIN, TAG, 'resolve ok: decision=%{public}s appliedLive=%{public}s',
          decision, (result.data === true).toString())
      }
    } catch (e) {
      if (e instanceof SyncPreflightError) {
        item.actionErrorCode = e.errorCode.length > 0 ? e.errorCode : SYNC_PREFLIGHT_SAVE_FAILED
        hilog.error(DOMAIN, TAG, 'resolve preflight save failed: decision=%{public}s errorCode=%{public}s',
          decision, item.actionErrorCode)
        return false
      }
      hilog.error(DOMAIN, TAG, 'resolve exception: %{public}s',
        e instanceof Error ? e.name : 'Unknown')
      item.actionErrorCode = 'NATIVE_ERROR'
      return false
    } finally {
      await this.loadConflicts()
      item.resolving = false
      this.isResolving = false
    }
    const stillListed: boolean = this.items.some(
      (current: SyncConflictItemState): boolean => current.pathKey() === item.pathKey())
    if (this.listErrorCode.length > 0 || stillListed) {
      return false
    }
    if (!accepted) {
      this.resolveNoticeCode = 'SYNC_CONFLICT_NO_LONGER_LISTED'
    }
    return accepted
  }

  /**
   * 进入合并编辑：保留本地正文，包括用户已清空的正文。
   * 只编辑内存草稿，不改写任何文件；真正写盘在 saveMerged()。
   */
  beginMerge(item: SyncConflictItemState): void {
    if (item.mergeEditing || this.isResolving || item.resolving || this.isLoading) {
      return
    }
    const current: SyncConflictPreview | null = item.preview
    if (current === null || !item.canMergeInPanel()) {
      return
    }
    item.mergeDraft = current.localContent
    item.actionErrorCode = ''
    item.mergeEditing = true
  }

  /** 放弃合并编辑，不改动任何文件与冲突状态。 */
  cancelMerge(item: SyncConflictItemState): void {
    if (item.mergeSaving) {
      return
    }
    const stale: boolean = item.mergeStale
    item.mergeEditing = false
    item.mergeDraft = ''
    item.actionErrorCode = ''
    if (stale) {
      item.mergeStale = false
      item.expanded = false
      item.preview = null
      item.previewLoaded = false
      void this.loadConflicts()
    }
  }

  /**
   * 保存合并结果（真实合并流程，Issue #926 复核）：
   * Core 在同一次操作中校验预览、写回章节并解决冲突，之后再回填已打开的章节。
   * 任一步失败都保留结构化 errorCode，不伪造成功、不静默清冲突。
   */
  async saveMerged(item: SyncConflictItemState): Promise<boolean> {
    if (this.isBusy() || item.resolving || item.mergeSaving) {
      return false
    }
    if (!item.mergeEditing || item.mergeStale) {
      return false
    }
    const mergeToken: string | null = item.preview?.mergeToken ?? null
    if (mergeToken === null) {
      item.actionErrorCode = 'INVALID_ARGUMENT'
      return false
    }
    const draft: string = item.mergeDraft

    this.isResolving = true
    item.resolving = true
    item.mergeSaving = true
    item.actionErrorCode = ''
    this.resolveNoticeCode = ''
    let merged: boolean = false
    try {
      merged = await ActiveWritingSessionRegistry.getInstance().withSyncBarrier<boolean>(
        async (scope: SyncBarrierScope): Promise<boolean> => {
          const saveResult: ResultEnvelope<boolean> = await this.bridge.mergeChapterConflict(
            item.projectId, item.path, mergeToken, draft)
          if (!saveResult.success) {
            item.actionErrorCode = saveResult.errorCode ?? 'UNKNOWN_ERROR'
            if (item.actionErrorCode === 'SYNC_CONFLICT' || item.actionErrorCode === 'CHAPTER_VERSION_CONFLICT') {
              item.mergeStale = true
            }
            hilog.error(DOMAIN, TAG, 'saveMerged failed: errorCode=%{public}s',
              item.actionErrorCode)
            return false
          }
          item.mergeEditing = false
          // 打开的章节可能正持有旧正文：按落盘身份回填（与 take_remote 同一套会话事务）。
          const aligned: boolean = await scope.reconcileAfterSync()
          if (!aligned) {
            this.resolveNoticeCode = 'SYNC_SESSION_UNALIGNED'
            hilog.error(DOMAIN, TAG,
              'saveMerged applied but active session has unsubmitted content; reload required')
          }
          return true
        })
    } catch (e) {
      if (e instanceof SyncPreflightError) {
        item.actionErrorCode = e.errorCode.length > 0 ? e.errorCode : SYNC_PREFLIGHT_SAVE_FAILED
        hilog.error(DOMAIN, TAG, 'saveMerged preflight save failed: errorCode=%{public}s',
          item.actionErrorCode)
        return false
      }
      hilog.error(DOMAIN, TAG, 'saveMerged exception: %{public}s',
        e instanceof Error ? e.name : 'Unknown')
      item.actionErrorCode = 'NATIVE_ERROR'
      return false
    } finally {
      await this.loadConflicts()
      item.mergeSaving = false
      item.resolving = false
      this.isResolving = false
    }
    return merged && this.listErrorCode.length === 0 && !this.items.some(
      (current: SyncConflictItemState): boolean => current.pathKey() === item.pathKey())
  }

  /**
   * "采用远端"会替换活跃章节的 live 正文，必须走 #923 的唯一写作会话事务：
   * 先保存活跃正文并建立屏障 → Core 替换文件 → 按落盘内容回填打开中的编辑器。
   * 未提交本地内容导致回填失败时记录明确冲突，不能静默让旧内存正文在下次保存覆盖已解决版本。
   */
  private async resolveTakeRemoteWithinActiveSession(item: SyncConflictItemState): Promise<ResultEnvelope<boolean>> {
    return await ActiveWritingSessionRegistry.getInstance().withSyncBarrier<ResultEnvelope<boolean>>(
      async (scope: SyncBarrierScope): Promise<ResultEnvelope<boolean>> => {
        const result: ResultEnvelope<boolean> =
          await this.bridge.resolveSyncConflict(item.targetKind, item.resolveProjectId(), item.path, 'take_remote')
        if (result.success && result.data === true) {
          const aligned: boolean = await scope.reconcileAfterSync()
          if (!aligned) {
            this.resolveNoticeCode = 'SYNC_SESSION_UNALIGNED'
            hilog.error(DOMAIN, TAG,
              'take_remote applied but active session has unsubmitted content; reload required')
          }
        }
        return result
      })
  }

  /** Peer 星图决议与附近设备提交共用同一星图闸门。 */
  private async resolveTakeRemoteWithBarriers(item: SyncConflictItemState): Promise<ResultEnvelope<boolean>> {
    if (item.targetKind !== 'peer_app' || !item.path.startsWith('starmaps/')) {
      return this.resolveTakeRemoteWithinActiveSession(item)
    }
    const resolution: PeerConflictResolution = { resolved: null }
    const fullPath: string = `app/${item.path}`
    const barrier: PeerObjectCommitResult = await StarMapSyncBarrier.getInstance().withSyncBarrier(
      [fullPath], async (): Promise<PeerObjectCommitResult> => {
        const resolved = await this.resolveTakeRemoteWithinActiveSession(item)
        resolution.resolved = resolved
        return { success: resolved.success, applied: resolved.success && resolved.data === true ? 1 : 0,
          conflicts: 0, message: resolved.errorCode ?? '' }
      })
    const resolved = resolution.resolved
    if (!barrier.success && resolved !== null && resolved.success) {
      this.resolveNoticeCode = 'SYNC_STARMAP_UNALIGNED'
      return resolved
    }
    if (resolved !== null) {
      return resolved
    }
    return { success: false, errorCode: 'SYNC_CONFLICT', rawError: barrier.message }
  }
}
