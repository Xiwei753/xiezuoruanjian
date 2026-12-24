// ProjectWorkspaceViewModel — 作品工作区 ViewModel。
// Issue #760 评论 5821290182 问题5+7：
// - ViewModel 改为 @ObservedV2，所有页面观察的状态字段加 @Trace
// - 加载 ScreenPolicy，暴露排序后的 Context actions 供 UI 渲染菜单
// - Rename 接 bridge.renameVolume/renameChapter，Delete 按 requiresConfirmation 决定是否弹确认框
// - 页面不再维护 @State 副本，直接观察 ViewModel 的 @Trace 字段

import hilog from '@ohos.hilog'
import { IWriterCoreBridge } from '../../../corebridge/IWriterCoreBridge'
import { Project, Volume, VolumeTree, ChapterMeta } from '../../../corebridge/dto/ProjectDtos'
import { ScreenPolicy, ScreenRole, ActionSlot, ActionTarget, ActionRegion, resolveScreenPolicy } from '../../../app/navigation/ScreenSemantics'
import { getBridge } from '../../../app/AppContext'
import { ChapterSavedEvent } from '../../../app/ChapterSavedEvent'

const TAG = 'ProjectWorkspaceViewModel'
const DOMAIN = 0x0000

// ─── 页面状态对象（V2 状态管理） ───
// Core DTO 不绑定 ArkUI 装饰器；这些页面状态对象是 UI 专用视图模型，
// 由 ViewModel 从 Core DTO 转换而来。

/** 章节行状态 — 对应窄屏卷卡展开后的每个章节行 */
@ObservedV2
export class ChapterRowState {
  @Trace chapterId: string = ''
  @Trace chapterTitle: string = ''
  @Trace wordCount: number = 0
  @Trace lastEditedTime: string = ''
  @Trace volumeId: string = ''
}

/** 卷卡状态 — 对应窄屏每个可展开卷卡 */
@ObservedV2
export class VolumeCardState {
  @Trace volumeId: string = ''
  @Trace volumeTitle: string = ''
  @Trace chapterCount: number = 0
  @Trace totalWordCount: number = 0
  @Trace chapters: ChapterRowState[] = []
}

/** 重命名目标类型 */
export type RenameTargetType = 'volume' | 'chapter'

/** 重命名目标 — 包含类型、ID 和当前名称 */
@ObservedV2
export class RenameTarget {
  @Trace type: RenameTargetType = 'volume'
  @Trace id: string = ''
  @Trace currentName: string = ''
}

/** 删除目标 — 包含类型、ID、名称和是否需要确认 */
@ObservedV2
export class DeleteTarget {
  @Trace type: RenameTargetType = 'volume'
  @Trace id: string = ''
  @Trace name: string = ''
  @Trace requiresConfirmation: boolean = true
}

// ─── ViewModel（@ObservedV2，页面直接观察 @Trace 字段） ───

/**
 * ProjectWorkspaceViewModel — 作品工作区状态与业务逻辑管理器。
 *
 * 职责：
 * - 加载项目树（getProjectTree）和页面策略（resolveScreenPolicy）
 * - 创建/删除/重命名卷和章节
 * - 管理 expandedVolumes 展开状态
 * - 将 Core DTO（VolumeTree / ChapterMeta）转换为页面状态对象（VolumeCardState / ChapterRowState）
 * - 管理 loading / error / rename / delete 状态
 * - 暴露排序后的 Context actions 供 UI 按 action slot 渲染菜单
 *
 * 不负责：
 * - UI 渲染、导航、AlertDialog、Menu 组件
 * - 资源字符串本地化（由 UI 层处理）
 */
@ObservedV2
export class ProjectWorkspaceViewModel {
  private bridge: IWriterCoreBridge = getBridge()

  // ─── 页面观察的状态字段（@Trace） ───
  @Trace project: Project | null = null
  @Trace volumeTrees: VolumeTree[] = []
  @Trace volumeCardStates: VolumeCardState[] = []
  @Trace isLoadingState: boolean = true
  @Trace errorMessageState: string = ''
  @Trace expandedVolumes: Set<string> = new Set()
  @Trace screenPolicy: ScreenPolicy | null = null
  @Trace primaryActions: ActionSlot[] = []
  @Trace renameTarget: RenameTarget | null = null
  @Trace renameInput: string = ''
  @Trace deleteTarget: DeleteTarget | null = null
  @Trace projectId: string = ''
  @Trace projectName: string = ''
  // 当前更多菜单上下文 — 用于 @Builder 无参数方法访问正确的 volumeId/chapterId
  @Trace currentMenuVolumeId: string = ''
  @Trace currentMenuChapterId: string = ''

  // Issue #774 评论5847908386：区分"首次加载"和"普通刷新"，
  // 不再用 expandedVolumes.size === 0 冒充首次加载判断
  private loadedProjectId: string = ''

// ─── 数据加载 ───

  async loadData(projectId: string): Promise<void> {
    // 同一作品已加载完成后的刷新（如同步广播）不切回全屏加载态，避免列表闪烁；
    // 首次进入或切换作品仍保持原加载态。
    const refreshingLoadedProject: boolean =
      this.loadedProjectId.length > 0 && this.loadedProjectId === projectId && this.projectId === projectId
    this.projectId = projectId
    if (!refreshingLoadedProject) {
      this.isLoadingState = true
    }
    this.errorMessageState = ''

    try {
      const result = await this.bridge.getProjectTree(this.projectId)
      if (result.success && result.data) {
        // Issue #774 评论5847908386：按项目身份区分首次加载和普通刷新
        const isFirstLoadForProject: boolean = this.loadedProjectId !== this.projectId

        this.project = result.data.project
        this.volumeTrees = result.data.volumes
        this.volumeCardStates = this.convertToCardStates(this.volumeTrees)

        // 收集当前有效的 volumeId 集合（用于清理已删除卷的残留展开 ID）
        const validVolumeIds = new Set<string>()
        for (const card of this.volumeCardStates) {
          validVolumeIds.add(card.volumeId)
        }

        if (isFirstLoadForProject) {
          // 首次打开一个作品：默认展开第一卷
          const newSet = new Set<string>()
          if (this.volumeCardStates.length > 0) {
            newSet.add(this.volumeCardStates[0].volumeId)
          }
          this.expandedVolumes = newSet
          this.loadedProjectId = this.projectId
        } else {
          // 普通刷新：保持用户当前展开状态，清理已删除卷的残留 ID
          const nextExpanded = new Set<string>()
          for (const volumeId of this.expandedVolumes) {
            if (validVolumeIds.has(volumeId)) {
              nextExpanded.add(volumeId)
            }
          }
          this.expandedVolumes = nextExpanded
        }
      } else {
        // Issue #1073：读取失败要带 Core 真实原因（rawError > messageKey > errorCode）。
        // success + 空 volumes 是「空项目」，不经过这里，也不会被当成错误。
        hilog.warn(DOMAIN, TAG,
          'loadData: getProjectTree failed: projectId=%{public}s success=%{public}s errorCode=%{public}s ' +
          'messageKey=%{public}s rawError=%{public}s',
          this.projectId, String(result.success), result.errorCode ?? 'UNKNOWN',
          result.messageKey ?? '', result.rawError ?? '')
        // envelope 成功却没有 data 属于契约缺失（SCHEMA_MISMATCH），不是「空项目」。
        const reason: string = result.success
          ? 'SCHEMA_MISMATCH: data is null or undefined'
          : this.describeEnvelopeFailure(result.errorCode, result.messageKey, result.rawError)
        this.errorMessageState = `加载项目失败：${reason}`
      }

      // 加载页面动作表（平台 UI 语义，不再经过 Core）
      const policy: ScreenPolicy = resolveScreenPolicy(ScreenRole.ProjectWorkspace)
      this.screenPolicy = policy
      this.primaryActions = policy.actionSlots
        .filter((slot: ActionSlot) => slot.region === ActionRegion.PrimaryAction)
        .sort((a: ActionSlot, b: ActionSlot) => a.order - b.order)
    } catch (err) {
      // 保留异常文本与日志，便于定位；空项目（success + 空卷列表）不会走这里。
      hilog.error(DOMAIN, TAG, `loadData: getProjectTree exception: ${err}`)
      this.errorMessageState = `加载项目时发生错误：${err}`
    } finally {
      this.isLoadingState = false
    }
  }

  /**
   * 把 Core 失败 envelope 的真实原因压成一行可展示文本（Issue #1073）。
   * 优先级：rawError → messageKey → errorCode；三者都没有时明确标 UNKNOWN_ERROR。
   */
  private describeEnvelopeFailure(errorCode: string | undefined, messageKey: string | undefined,
    rawError: string | undefined): string {
    if (rawError !== undefined && rawError.length > 0) {
      return rawError
    }
    if (messageKey !== undefined && messageKey.length > 0) {
      return messageKey
    }
    if (errorCode !== undefined && errorCode.length > 0) {
      return errorCode
    }
    return 'UNKNOWN_ERROR'
  }

  async retry(): Promise<void> {
    await this.loadData(this.projectId)
  }

  // ─── ScreenPolicy / Context Actions ───

  /** 获取指定目标的排序后 Context actions（供 UI 按 action slot 渲染菜单） */
  getContextActions(target: ActionTarget): ActionSlot[] {
    if (!this.screenPolicy) {
      return []
    }
    const actions: ActionSlot[] = []
    for (const slot of this.screenPolicy.actionSlots) {
      if (slot.region === ActionRegion.Context && slot.target === target) {
        actions.push(slot)
      }
    }
    actions.sort((a: ActionSlot, b: ActionSlot) => a.order - b.order)
    return actions
  }

  /** 查找指定目标和角色的 ActionSlot（用于获取 requiresConfirmation 等属性） */
  findContextAction(target: ActionTarget, role: string): ActionSlot | null {
    const actions = this.getContextActions(target)
    for (const slot of actions) {
      if (slot.role === role) {
        return slot
      }
    }
    return null
  }

  // ─── 展开状态管理 ───

  isVolumeExpanded(volumeId: string): boolean {
    return this.expandedVolumes.has(volumeId)
  }

  toggleVolume(volumeId: string): void {
    const newSet = new Set<string>(this.expandedVolumes)
    if (newSet.has(volumeId)) {
      newSet.delete(volumeId)
    } else {
      newSet.add(volumeId)
    }
    this.expandedVolumes = newSet
  }

  /** 搜索定位卷：只展开，不切换成收起（与用户点击 toggle 区分）。 */
  expandVolume(volumeId: string): void {
    if (this.expandedVolumes.has(volumeId)) {
      return
    }
    const newSet = new Set<string>(this.expandedVolumes)
    newSet.add(volumeId)
    this.expandedVolumes = newSet
  }

  // ─── 卷/章节共享业务入口 ───
  // Issue #920 A：作品工作区页与写作页（宽屏章节树）复用同一套卷/章节创建/删除规则，
  // 写作页不再各自维护第二套创建/删除逻辑。这里只做 Core 调用与错误处理，不碰页面状态。

  /** 在指定作品下新建卷。成功返回新建的卷，失败返回 null。 */
  async createVolumeIn(projectId: string, name: string): Promise<Volume | null> {
    try {
      const result = await this.bridge.createVolume(projectId, name)
      if (result.success && result.data) {
        return result.data
      }
    } catch (_err) {
      console.error('Failed to create volume:', _err)
    }
    return null
  }

  /** 在指定卷下新建章节。成功返回新建的章节，失败返回 null。 */
  async createChapterIn(volumeId: string, name: string): Promise<ChapterMeta | null> {
    try {
      const result = await this.bridge.createChapter(volumeId, name)
      if (result.success && result.data) {
        return result.data
      }
    } catch (_err) {
      console.error('Failed to create chapter:', _err)
    }
    return null
  }

  /** 删除指定作品下的卷。 */
  async deleteVolumeIn(projectId: string, volumeId: string): Promise<boolean> {
    try {
      const result = await this.bridge.deleteVolume(projectId, volumeId)
      if (result.success) {
        return true
      }
    } catch (_err) {
      console.error('Failed to delete volume:', _err)
    }
    return false
  }

  /** 删除指定章节。 */
  async deleteChapterIn(chapterId: string): Promise<boolean> {
    try {
      const result = await this.bridge.deleteChapter(chapterId)
      if (result.success) {
        return true
      }
    } catch (_err) {
      console.error('Failed to delete chapter:', _err)
    }
    return false
  }

  // ─── CRUD 操作（工作区页面入口，复用上面的共享业务入口 + 刷新工作区状态） ───

  async createVolume(): Promise<boolean> {
    const created: Volume | null = await this.createVolumeIn(this.projectId, '新卷')
    if (created === null) {
      return false
    }
    await this.loadData(this.projectId)
    return true
  }

  async createChapter(volumeId: string): Promise<boolean> {
    const newChapterMeta: ChapterMeta | null = await this.createChapterIn(volumeId, '新章节')
    if (newChapterMeta === null) {
      return false
    }
    // 1. 在 volumeTrees 中找到目标卷，追加新 ChapterMeta
    // Issue #774 评论5847638284 第4项：顶层重新赋值 volumeTrees，不原地改嵌套 chapters，
    // 确保 V2 状态管理正确触发更新（VolumeTree 是普通 interface，不是 @ObservedV2）。
    const nextTrees: VolumeTree[] = []
    for (const vt of this.volumeTrees) {
      if (vt.volume.id === volumeId) {
        const nextTree: VolumeTree = {
          volume: vt.volume,
          chapters: vt.chapters.concat([newChapterMeta])
        }
        nextTrees.push(nextTree)
      } else {
        nextTrees.push(vt)
      }
    }
    this.volumeTrees = nextTrees

    // 2. 在 volumeCardStates 中找到对应 VolumeCardState，追加新 ChapterRowState
    for (const card of this.volumeCardStates) {
      if (card.volumeId === volumeId) {
        const chState: ChapterRowState = new ChapterRowState()
        chState.chapterId = newChapterMeta.id
        chState.chapterTitle = newChapterMeta.title
        chState.wordCount = newChapterMeta.wordCount
        chState.lastEditedTime = newChapterMeta.updatedAt
        chState.volumeId = volumeId
        card.chapters.push(chState)
        card.chapterCount = card.chapters.length
        break
      }
    }

    // 3. 保证目标卷在 expandedVolumes 中（新增章节后应展开该卷）
    if (!this.expandedVolumes.has(volumeId)) {
      const newSet = new Set<string>(this.expandedVolumes)
      newSet.add(volumeId)
      this.expandedVolumes = newSet
    }

    return true
  }

  async deleteVolume(volumeId: string): Promise<boolean> {
    const ok: boolean = await this.deleteVolumeIn(this.projectId, volumeId)
    if (ok) {
      await this.loadData(this.projectId)
      return true
    }
    return false
  }

  async deleteChapter(chapterId: string): Promise<boolean> {
    const ok: boolean = await this.deleteChapterIn(chapterId)
    if (ok) {
      await this.loadData(this.projectId)
      return true
    }
    return false
  }

  async renameVolume(volumeId: string, newName: string): Promise<boolean> {
    try {
      const result = await this.bridge.renameVolume(this.projectId, volumeId, newName)
      if (result.success && result.data === true) {
        await this.loadData(this.projectId)
        return true
      }
    } catch (_err) {
      console.error('Failed to rename volume:', _err)
    }
    return false
  }

  async renameChapter(chapterId: string, newName: string): Promise<boolean> {
    try {
      const result = await this.bridge.renameChapter(chapterId, newName)
      if (result.success && result.data === true) {
        await this.loadData(this.projectId)
        return true
      }
    } catch (_err) {
      console.error('Failed to rename chapter:', _err)
    }
    return false
  }

  // ─── 卷/章节排序（MoveEarlier / MoveLater） ───

  /** 将指定卷上移一位（与前一个卷交换顺序） */
  async moveVolumeEarlier(volumeId: string): Promise<boolean> {
    const ids: string[] = []
    for (const card of this.volumeCardStates) {
      ids.push(card.volumeId)
    }
    const index = ids.indexOf(volumeId)
    if (index <= 0) {
      return false
    }
    // 交换 index 和 index-1
    const tmp = ids[index]
    ids[index] = ids[index - 1]
    ids[index - 1] = tmp
    try {
      const result = await this.bridge.reorderVolumes(this.projectId, ids)
      if (result.success) {
        await this.loadData(this.projectId)
        return true
      }
    } catch (_err) {
      console.error('Failed to move volume earlier:', _err)
    }
    return false
  }

  /** 将指定卷下移一位（与后一个卷交换顺序） */
  async moveVolumeLater(volumeId: string): Promise<boolean> {
    const ids: string[] = []
    for (const card of this.volumeCardStates) {
      ids.push(card.volumeId)
    }
    const index = ids.indexOf(volumeId)
    if (index < 0 || index >= ids.length - 1) {
      return false
    }
    // 交换 index 和 index+1
    const tmp = ids[index]
    ids[index] = ids[index + 1]
    ids[index + 1] = tmp
    try {
      const result = await this.bridge.reorderVolumes(this.projectId, ids)
      if (result.success) {
        await this.loadData(this.projectId)
        return true
      }
    } catch (_err) {
      console.error('Failed to move volume later:', _err)
    }
    return false
  }

  /** 将指定章节上移一位（在同一卷内与前一个章节交换顺序） */
  async moveChapterEarlier(chapterId: string): Promise<boolean> {
    // 找到 chapterId 所在的 volume 及其在 chapters 中的位置
    let volumeId: string = ''
    let chapterIds: string[] = []
    let chapterIndex: number = -1
    for (const card of this.volumeCardStates) {
      const idx = card.chapters.findIndex((ch: ChapterRowState) => ch.chapterId === chapterId)
      if (idx >= 0) {
        volumeId = card.volumeId
        chapterIds = card.chapters.map((ch: ChapterRowState) => ch.chapterId)
        chapterIndex = idx
        break
      }
    }
    if (chapterIndex <= 0) {
      return false
    }
    // 交换 chapterIndex 和 chapterIndex-1
    const tmp = chapterIds[chapterIndex]
    chapterIds[chapterIndex] = chapterIds[chapterIndex - 1]
    chapterIds[chapterIndex - 1] = tmp
    try {
      const result = await this.bridge.reorderChapters(volumeId, chapterIds)
      if (result.success) {
        await this.loadData(this.projectId)
        return true
      }
    } catch (_err) {
      console.error('Failed to move chapter earlier:', _err)
    }
    return false
  }

  /** 将指定章节下移一位（在同一卷内与后一个章节交换顺序） */
  async moveChapterLater(chapterId: string): Promise<boolean> {
    // 找到 chapterId 所在的 volume 及其在 chapters 中的位置
    let volumeId: string = ''
    let chapterIds: string[] = []
    let chapterIndex: number = -1
    for (const card of this.volumeCardStates) {
      const idx = card.chapters.findIndex((ch: ChapterRowState) => ch.chapterId === chapterId)
      if (idx >= 0) {
        volumeId = card.volumeId
        chapterIds = card.chapters.map((ch: ChapterRowState) => ch.chapterId)
        chapterIndex = idx
        break
      }
    }
    if (chapterIndex < 0 || chapterIndex >= chapterIds.length - 1) {
      return false
    }
    // 交换 chapterIndex 和 chapterIndex+1
    const tmp = chapterIds[chapterIndex]
    chapterIds[chapterIndex] = chapterIds[chapterIndex + 1]
    chapterIds[chapterIndex + 1] = tmp
    try {
      const result = await this.bridge.reorderChapters(volumeId, chapterIds)
      if (result.success) {
        await this.loadData(this.projectId)
        return true
      }
    } catch (_err) {
      console.error('Failed to move chapter later:', _err)
    }
    return false
  }

  // ─── 重命名对话框状态管理 ───

  /** 开始重命名卷 — 设置 renameTarget 和 renameInput */
  startRenameVolume(volumeId: string): void {
    let currentName = ''
    for (const card of this.volumeCardStates) {
      if (card.volumeId === volumeId) {
        currentName = card.volumeTitle
        break
      }
    }
    const target = new RenameTarget()
    target.type = 'volume'
    target.id = volumeId
    target.currentName = currentName
    this.renameTarget = target
    this.renameInput = currentName
  }

  /** 开始重命名章节 — 设置 renameTarget 和 renameInput */
  startRenameChapter(chapterId: string): void {
    let currentName = ''
    for (const card of this.volumeCardStates) {
      for (const ch of card.chapters) {
        if (ch.chapterId === chapterId) {
          currentName = ch.chapterTitle
          break
        }
      }
    }
    const target = new RenameTarget()
    target.type = 'chapter'
    target.id = chapterId
    target.currentName = currentName
    this.renameTarget = target
    this.renameInput = currentName
  }

  /** 确认重命名：返回保存结果；未提交或名称未改时返回 null。 */
  async confirmRename(): Promise<boolean | null> {
    const target = this.renameTarget
    const name = this.renameInput.trim()
    this.cancelRename()
    if (target === null || name.length === 0 || name === target.currentName) {
      return null
    }
    return target.type === 'volume' ? this.renameVolume(target.id, name) : this.renameChapter(target.id, name)
  }

  /** 取消重命名 — 清除对话框状态 */
  cancelRename(): void {
    this.renameTarget = null
    this.renameInput = ''
  }

  // ─── 删除确认状态管理 ───

  /** 开始删除卷 — 根据 requiresConfirmation 决定是否弹确认框 */
  startDeleteVolume(volumeId: string, requiresConfirmation: boolean): void {
    if (!requiresConfirmation) {
      // 不需要确认，直接删除
      this.deleteVolume(volumeId)
      return
    }
    // 需要确认，设置 deleteTarget 触发确认对话框
    let name = ''
    for (const card of this.volumeCardStates) {
      if (card.volumeId === volumeId) {
        name = card.volumeTitle
        break
      }
    }
    const target = new DeleteTarget()
    target.type = 'volume'
    target.id = volumeId
    target.name = name
    target.requiresConfirmation = true
    this.deleteTarget = target
  }

  /** 开始删除章节 — 根据 requiresConfirmation 决定是否弹确认框 */
  startDeleteChapter(chapterId: string, requiresConfirmation: boolean): void {
    if (!requiresConfirmation) {
      // 不需要确认，直接删除
      this.deleteChapter(chapterId)
      return
    }
    // 需要确认，设置 deleteTarget 触发确认对话框
    let name = ''
    for (const card of this.volumeCardStates) {
      for (const ch of card.chapters) {
        if (ch.chapterId === chapterId) {
          name = ch.chapterTitle
          break
        }
      }
    }
    const target = new DeleteTarget()
    target.type = 'chapter'
    target.id = chapterId
    target.name = name
    target.requiresConfirmation = true
    this.deleteTarget = target
  }

  /** 确认删除 — 调用 bridge 方法并清除对话框状态 */
  async confirmDelete(): Promise<void> {
    if (this.deleteTarget) {
      if (this.deleteTarget.type === 'volume') {
        await this.deleteVolume(this.deleteTarget.id)
      } else {
        await this.deleteChapter(this.deleteTarget.id)
      }
    }
    this.deleteTarget = null
  }

  applyChapterSave(saved: ChapterSavedEvent): void {
    if (saved.projectId !== this.projectId) {
      return
    }
    const tree = this.volumeTrees.find((volume: VolumeTree): boolean => volume.volume.id === saved.volumeId)
    const meta = tree?.chapters.find((chapter: ChapterMeta): boolean => chapter.id === saved.chapterId)
    if (meta !== undefined) {
      meta.wordCount = saved.wordCount
      meta.updatedAt = saved.updatedAt
    }
    const card = this.volumeCardStates.find((volume: VolumeCardState): boolean => volume.volumeId === saved.volumeId)
    if (card === undefined) {
      return
    }
    const row = card.chapters.find((chapter: ChapterRowState): boolean => chapter.chapterId === saved.chapterId)
    if (row !== undefined) {
      card.totalWordCount += saved.wordCount - row.wordCount
      row.wordCount = saved.wordCount
      row.lastEditedTime = saved.updatedAt
    }
  }

  /** 取消删除 — 清除对话框状态 */
  cancelDelete(): void {
    this.deleteTarget = null
  }

  // ─── Core DTO → 页面状态对象转换 ───

  private convertToCardStates(volumeTrees: VolumeTree[]): VolumeCardState[] {
    const states: VolumeCardState[] = []
    for (const vt of volumeTrees) {
      const cardState: VolumeCardState = new VolumeCardState()
      cardState.volumeId = vt.volume.id
      cardState.volumeTitle = vt.volume.title
      cardState.chapterCount = vt.chapters.length

      let totalWords: number = 0
      const chapterStates: ChapterRowState[] = []
      for (const ch of vt.chapters) {
        const chState: ChapterRowState = new ChapterRowState()
        chState.chapterId = ch.id
        chState.chapterTitle = ch.title
        chState.wordCount = ch.wordCount
        chState.lastEditedTime = ch.updatedAt
        chState.volumeId = vt.volume.id
        totalWords += ch.wordCount
        chapterStates.push(chState)
      }
      cardState.totalWordCount = totalWords
      cardState.chapters = chapterStates
      states.push(cardState)
    }
    return states
  }
}
