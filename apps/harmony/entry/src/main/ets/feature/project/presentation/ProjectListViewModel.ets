// ProjectListViewModel — 作品列表页 ViewModel。
// 从 HomeScreen.ets 移出的所有 Core/NAPI 调用、async 加载、CRUD 操作。
// 页面只调 ViewModel 暴露的接口，不直接接触 bridge/native。
// Issue #760 评论 5821290182 问题7：改为 @ObservedV2 + @Trace，页面直接观察状态。
// Issue #760 评论 5821290182 问题5：加载 ScreenPolicy，暴露排序后的 Context actions。

import hilog from '@ohos.hilog'
import { IWriterCoreBridge } from '../../../corebridge/IWriterCoreBridge'
import { ProjectSummary, WritingStats } from '../../../corebridge/dto/ProjectDtos'
import { RecentEdit } from '../../../corebridge/dto/ResultEnvelope'
import { getBridge, getAppDataRoot, getAppContext } from '../../../app/AppContext'
import { NativeWriterCoreBridge } from '../../../corebridge/NativeWriterCoreBridge'
import { HarmonyAutoSyncScheduler } from '../../settings/presentation/HarmonyAutoSyncScheduler'
import { HarmonyThemeAdapter } from '../../../ui/theme/HarmonyThemeAdapter'
import { ScreenPolicy, ScreenRole, ActionSlot, ActionRegion, ActionTarget, resolveScreenPolicy } from '../../../app/navigation/ScreenSemantics'

const TAG = 'ProjectListViewModel'
const DOMAIN = 0x0000

// Issue #880 复核第 1 项：宽屏点作品直进写作工作台时，目录读取成功后的打开目标。
// chapterId 为空字符串表示「目录读取成功但作品还没有章节」，
// 与「读取失败」是两种状态，不能混用（失败留在作品页重试）。
export interface ProjectOpenTarget {
  projectId: string
  chapterId: string
  chapterTitle: string
  volumeId: string
}

@ObservedV2
export class ProjectListViewModel {
  // ── 可观察状态字段（@Trace，UI 直接观察） ──
  @Trace projects: ProjectSummary[] = []
  @Trace isLoading: boolean = true
  @Trace errorMessage: string = ''
  @Trace showCreateDialog: boolean = false
  @Trace newProjectName: string = ''
  @Trace renameTarget: ProjectSummary | null = null
  @Trace renameInput: string = ''
  @Trace deleteTarget: ProjectSummary | null = null
  @Trace contextActions: ActionSlot[] = []
  @Trace primaryActions: ActionSlot[] = []
  @Trace selectedProjectId: string = ''
  // 宽屏布局所需字段（Issue #760 评论 5822350374 问题3）
  @Trace writingStats: WritingStats | null = null
  @Trace recentEdit: RecentEdit | null = null
  @Trace nativeStatus: string = ''
  @Trace appDataRoot: string = ''
  @Trace currentMenuProjectId: string = ''
  // Issue #880 复核第 1 项：宽屏点作品直进写作工作台的目录读取状态。
  // openProjectError 非空时页面留在作品首页显示「加载目录失败 + 重试」，
  // 不跳 Workspace，也不把读取失败伪装成空作品。
  @Trace openProjectId: string = ''
  @Trace openProjectName: string = ''
  @Trace openProjectError: string = ''

  // ── 非观察私有字段 ──
  private bridge: IWriterCoreBridge = getBridge()
  private themeAdapter: HarmonyThemeAdapter = HarmonyThemeAdapter.getInstance()
  private screenPolicy: ScreenPolicy | null = null
  // 目录读取成功后的打开目标；null 表示还没有成功读取过
  private openProjectTarget: ProjectOpenTarget | null = null
  // 并发安全：每次选作品/取消/重试时递增，过期请求的返回值被丢弃
  private openGeneration: number = 0
  // 进行中的目录读取任务；同作品重复点击时复用，不同作品时废弃旧任务
  private openProjectTask: Promise<ProjectOpenTarget | null> | null = null

  // ── 初始化+加载 ──

  async loadData(): Promise<void> {
    this.isLoading = true
    this.errorMessage = ''

    try {
      const ctx = getAppContext()
      if (ctx.isNativeEnvironment()) {
        const nativeBridge = NativeWriterCoreBridge.getInstance()
        const appDataRoot = getAppDataRoot()
        const initParams = await ctx.buildNativeInitParams()
        if (initParams === null) {
          ctx.markNativeInitFailed()
          this.errorMessage = `Native core init failed: UIAbilityContext unavailable\nPath: ${appDataRoot}`
          this.isLoading = false
          return
        }
        const initOk = await nativeBridge.initialize(initParams)
        if (!initOk) {
          ctx.markNativeInitFailed()
          const errCode = nativeBridge.getLastInitErrorCode()
          const firstFailureDetail = nativeBridge.getFirstInitFailureDetail()
          let errDesc = `Unknown error(${errCode})`
          if (errCode === -1) { errDesc = 'Path is empty' }
          else if (errCode === -2) { errDesc = 'Invalid path encoding' }
          else if (errCode === -3) { errDesc = 'Internal state error' }
          else if (errCode === -4) { errDesc = 'Workspace dir creation failed' }
          else if (errCode === -5) { errDesc = 'App data root path is empty' }
          else if (errCode === -999) {
            errDesc = firstFailureDetail.length > 0
              ? `NAPI exception (${firstFailureDetail})`
              : 'NAPI exception (unknown cause)'
          }
          const rustError = errCode === -999
            ? firstFailureDetail
            : await nativeBridge.getLastError()
          this.errorMessage = `Native core init failed: ${errDesc}\nPath: ${appDataRoot}\nDetail: ${rustError}`
          this.isLoading = false
          return
        }
        const statusResult = await nativeBridge.getNativeLoadStatus()
        this.nativeStatus = statusResult.success ? (statusResult.data || 'unknown') : 'error'
        // Issue #925 复核：这里是 Core 唯一初始化路径（NativeWriterCoreBridge.initialize）
        // 成功之后的位置——通知自动同步调度器读取真实配置并按需启动前台自动同步。
        // 读取失败不记为"自动同步关闭"，由调度器在后续前台/网络恢复时重试。
        HarmonyAutoSyncScheduler.getInstance().onCoreReady().catch((e: Object): void => {
          hilog.warn(DOMAIN, TAG, 'onCoreReady failed: %{public}s', String(e))
        })
      }

      await this.loadWorkspace()
      this.loadScreenPolicy()
      this.initializeTheme()
    } catch (err) {
      this.errorMessage = `Init error: ${err}`
    } finally {
      this.isLoading = false
    }
  }

  // ── 加载 workspace 数据 ──

  private async loadWorkspace(): Promise<void> {
    this.errorMessage = ''

    try {
      const appDataRoot = getAppDataRoot()
      this.appDataRoot = appDataRoot
      const appStateResult = await this.bridge.getAppState()
      const statsResult = await this.bridge.getWritingStats()

      if (appStateResult.success && appStateResult.data) {
        this.projects = appStateResult.data.projects
        this.recentEdit = appStateResult.data.recentEdit
      } else {
        // Issue #1073：失败必须带 Core 的真实原因，不能只写一句固定文案。
        hilog.warn(DOMAIN, TAG,
          'loadWorkspace: getAppState failed: success=%{public}s errorCode=%{public}s messageKey=%{public}s ' +
          'rawError=%{public}s',
          String(appStateResult.success),
          appStateResult.errorCode ?? 'UNKNOWN',
          appStateResult.messageKey ?? '',
          appStateResult.rawError ?? '')
        // envelope 成功却没有 data 属于契约缺失（SCHEMA_MISMATCH），不是空作品列表。
        const reason: string = appStateResult.success
          ? 'SCHEMA_MISMATCH: data is null or undefined'
          : this.describeEnvelopeFailure(appStateResult.errorCode,
            appStateResult.messageKey, appStateResult.rawError)
        this.errorMessage = `Failed to load workspace data: ${reason}`
      }

      if (statsResult.success && statsResult.data) {
        this.writingStats = statsResult.data
      } else {
        // 统计不是作品列表的必要数据：读取失败只记日志，不清空已加载的作品列表。
        hilog.warn(DOMAIN, TAG,
          'loadWorkspace: getWritingStats failed: errorCode=%{public}s messageKey=%{public}s rawError=%{public}s',
          statsResult.errorCode ?? 'UNKNOWN',
          statsResult.messageKey ?? '',
          statsResult.rawError ?? '')
      }
    } catch (err) {
      this.errorMessage = `Failed to load workspace: ${err}`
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

  // ── 加载页面动作表（平台 UI 语义，不再经过 Core） ──

  private loadScreenPolicy(): void {
    const policy: ScreenPolicy = resolveScreenPolicy(ScreenRole.ProjectList)
    this.screenPolicy = policy
    this.contextActions = policy.actionSlots
      .filter((slot: ActionSlot) => slot.region === ActionRegion.Context)
      .sort((a: ActionSlot, b: ActionSlot) => a.order - b.order)
    this.primaryActions = policy.actionSlots
      .filter((slot: ActionSlot) => slot.region === ActionRegion.PrimaryAction)
      .sort((a: ActionSlot, b: ActionSlot) => a.order - b.order)
  }

  // ── 初始化主题 ──

  private initializeTheme(): void {
    this.loadBuiltinThemes()
    this.loadLocalSettings()
  }

  private async loadBuiltinThemes(): Promise<void> {
    try {
      const builtinResult = await this.bridge.listBuiltinThemes()
      if (builtinResult.success && builtinResult.data) {
        this.themeAdapter.setBuiltinThemes(builtinResult.data)
      }
    } catch (_e) {
      hilog.warn(DOMAIN, TAG, 'loadBuiltinThemes failed')
    }
  }

  private async loadLocalSettings(): Promise<void> {
    try {
      const settingsResult = await this.bridge.getLocalSettings()
      if (settingsResult.success && settingsResult.data) {
        const appearanceMode = settingsResult.data.appearanceMode || settingsResult.data.themeMode || 'system'
        this.themeAdapter.updateFromLocalSettings(
          appearanceMode,
          settingsResult.data.selectedBuiltinThemeId || ''
        )
      }
    } catch (_e) {
      hilog.warn(DOMAIN, TAG, 'loadLocalSettings failed')
    }
  }

  // ── CRUD 操作 ──

  async createProject(name: string): Promise<boolean> {
    try {
      const result = await this.bridge.createProject(name)
      if (result.success) {
        await this.loadWorkspace()
        return true
      }
      return false
    } catch (err) {
      hilog.error(DOMAIN, TAG, `createProject failed: ${err}`)
      return false
    }
  }

  async deleteProject(projectId: string): Promise<boolean> {
    try {
      const result = await this.bridge.deleteProject(projectId)
      if (result.success) {
        await this.loadWorkspace()
        return true
      }
      return false
    } catch (err) {
      hilog.error(DOMAIN, TAG, `deleteProject failed: ${err}`)
      return false
    }
  }

  async renameProject(projectId: string, newName: string): Promise<boolean> {
    try {
      const result = await this.bridge.renameProject(projectId, newName)
      if (result.success) {
        await this.loadWorkspace()
        return true
      }
      return false
    } catch (err) {
      hilog.error(DOMAIN, TAG, `renameProject failed: ${err}`)
      return false
    }
  }

  // ── 事件方法（页面派发意图，ViewModel 内部管理 async 和状态） ──

  onCreateProject(): void {
    if (this.newProjectName.trim().length === 0) {
      return
    }
    this.createProject(this.newProjectName.trim())
    this.showCreateDialog = false
    this.newProjectName = ''
  }

  onDeleteProject(): void {
    if (this.deleteTarget) {
      this.deleteProject(this.deleteTarget.id)
    }
    this.deleteTarget = null
  }

  onRenameProject(): void {
    if (this.renameTarget && this.renameInput.trim().length > 0) {
      this.renameProject(this.renameTarget.id, this.renameInput.trim())
    }
    this.renameTarget = null
    this.renameInput = ''
  }

  // ── 重新加载 ──

  async retry(): Promise<void> {
    await this.loadData()
  }

  // ─── 宽屏点作品直进写作工作台（Issue #880 复核第 1 项） ───

  /**
   * 读取作品目录，决定要打开的章节。
   *
   * 并发安全：每次调用递增 openGeneration，只有最新 generation 的返回值才能更新状态。
   * 同作品重复点击时复用进行中的任务，不重复发请求。
   * 不同作品快速切换时，旧任务的返回值因 generation 不匹配而被丢弃。
   *
   * 成功（含目录为空）返回 ProjectOpenTarget（chapterId 为空表示「还没有章节」）。
   * 失败返回 null 并置 openProjectError，页面留在作品首页显示错误与重试，
   * 不跳 Workspace，也不把读取失败伪装成空作品。
   */
  async prepareOpenProject(projectId: string, projectName: string): Promise<ProjectOpenTarget | null> {
    // 复用进行中的同作品请求，不重复发请求
    if (this.openProjectTask !== null && this.openProjectId === projectId) {
      return this.openProjectTask
    }

    this.openGeneration++
    const myGeneration = this.openGeneration
    this.openProjectId = projectId
    this.openProjectName = projectName
    this.openProjectError = ''
    this.openProjectTarget = null

    const task = this.doPrepareOpenProject(projectId, projectName, myGeneration)
    this.openProjectTask = task
    task.finally(() => {
      if (this.openProjectTask === task) {
        this.openProjectTask = null
      }
    })
    return task
  }

  private async doPrepareOpenProject(
    projectId: string,
    projectName: string,
    generation: number
  ): Promise<ProjectOpenTarget | null> {
    try {
      const result = await this.bridge.getProjectTree(projectId)
      // 过期请求：generation 不匹配说明已有更新的请求取代了本次，丢弃结果
      if (generation !== this.openGeneration) {
        return null
      }
      if (!result.success) {
        // Issue #1073：目录读取失败要带 Core 的真实原因（rawError > messageKey > errorCode）。
        hilog.warn(DOMAIN, TAG,
          'prepareOpenProject: getProjectTree failed: projectId=%{public}s errorCode=%{public}s ' +
          'messageKey=%{public}s rawError=%{public}s',
          projectId, result.errorCode ?? 'UNKNOWN', result.messageKey ?? '', result.rawError ?? '')
        this.openProjectError =
          `加载作品目录失败：${this.describeEnvelopeFailure(result.errorCode, result.messageKey, result.rawError)}`
        return null
      }
      if (!result.data) {
        // envelope 成功却没有 data：属于读取失败（契约缺失），不是「作品没有卷/章」。
        hilog.warn(DOMAIN, TAG,
          'prepareOpenProject: getProjectTree success without data: projectId=%{public}s errorCode=SCHEMA_MISMATCH',
          projectId)
        this.openProjectError = '加载作品目录失败：返回数据缺失（SCHEMA_MISMATCH）'
        return null
      }
      const volumes = result.data.volumes
      // 优先上次编辑的章节（有现成记录且仍存在才用），否则第一个有效章节。
      let target: ProjectOpenTarget | null = null
      if (this.recentEdit !== null && this.recentEdit.projectId === projectId) {
        const recentId: string = this.recentEdit.chapterId
        for (const volumeTree of volumes) {
          for (const chapter of volumeTree.chapters) {
            if (chapter.id === recentId) {
              target = {
                projectId: projectId,
                chapterId: chapter.id,
                chapterTitle: chapter.title,
                volumeId: volumeTree.volume.id
              }
              break
            }
          }
          if (target !== null) {
            break
          }
        }
      }
      if (target === null) {
        for (const volumeTree of volumes) {
          if (volumeTree.chapters.length > 0) {
            target = {
              projectId: projectId,
              chapterId: volumeTree.chapters[0].id,
              chapterTitle: volumeTree.chapters[0].title,
              volumeId: volumeTree.volume.id
            }
            break
          }
        }
      }
      // 成功但没有任何章节：仍然算成功，给一个 chapterId 为空的打开目标
      this.openProjectTarget = target ?? {
        projectId: projectId,
        chapterId: '',
        chapterTitle: '',
        volumeId: ''
      }
      return this.openProjectTarget
    } catch (err) {
      hilog.error(DOMAIN, TAG, `prepareOpenProject failed: ${err}`)
      if (generation !== this.openGeneration) {
        return null
      }
      // 异常文本保留到文案里，不把它伪装成「作品没有章节」。
      this.openProjectError = `加载作品目录失败：${err}`
      return null
    }
  }

  /** 上次 prepareOpenProject 成功的打开目标；null 表示尚未成功读取过 */
  getOpenProjectTarget(): ProjectOpenTarget | null {
    return this.openProjectTarget
  }

  /** 重试：只重跑 getProjectTree(projectId)，成功后由页面按原逻辑进 Writing */
  async retryOpenProject(): Promise<ProjectOpenTarget | null> {
    if (this.openProjectId.length === 0) {
      return null
    }
    return this.prepareOpenProject(this.openProjectId, this.openProjectName)
  }

  /** 放弃进入写作工作台，留在作品页 */
  dismissOpenProjectError(): void {
    this.openGeneration++
    this.openProjectError = ''
    this.openProjectTarget = null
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

  // ─── 项目 Context Action 处理 ───

  /** 开始重命名项目 */
  startRenameProject(projectId: string): void {
    const project = this.projects.find((p: ProjectSummary) => p.id === projectId)
    if (project) {
      this.renameTarget = project
      this.renameInput = project.title
    }
  }

  /** 开始删除项目（按 requiresConfirmation 决定是否需要确认对话框） */
  startDeleteProject(projectId: string, requiresConfirmation: boolean): void {
    const project = this.projects.find((p: ProjectSummary) => p.id === projectId)
    if (project) {
      if (requiresConfirmation) {
        this.deleteTarget = project
      } else {
        // 不需要确认，直接删除
        this.deleteProject(projectId)
      }
    }
  }

  /** 取消重命名 */
  cancelRename(): void {
    this.renameTarget = null
    this.renameInput = ''
  }

  /** 确认重命名 */
  confirmRename(): void {
    this.onRenameProject()
  }

  /** 取消删除 */
  cancelDelete(): void {
    this.deleteTarget = null
  }

  /** 确认删除 */
  confirmDelete(): void {
    this.onDeleteProject()
  }
}
