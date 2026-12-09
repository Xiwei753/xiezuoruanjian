import { AbilityConstant, UIAbility, Want, Configuration, ConfigurationConstant } from '@kit.AbilityKit'
import hilog from '@ohos.hilog'
import window from '@ohos.window'
import { HarmonyLifecycle } from '../platform/lifecycle/HarmonyLifecycle'
import { getAppContext, getAppDataRoot } from '../app/AppContext'
import { getAdaptiveContext } from '../ui/adaptive/AdaptiveContext'
import { ContinuationEntrypoint } from '../platform/continuity/ContinuationEntrypoint'
import { NativeWriterCoreBridge } from '../corebridge/NativeWriterCoreBridge'
import { HarmonyDeviceIdentity } from '../platform/identity/HarmonyDeviceIdentity'
import { HanddrawnTheme } from '../platform/handdrawn/HanddrawnTheme'
import { HarmonyThemeAdapter } from '../ui/theme/HarmonyThemeAdapter'
import { HarmonyColorModeController } from '../ui/theme/HarmonyColorModeController'
import { HarmonyCrashEventWatcher } from '../platform/diagnostics/HarmonyCrashEventWatcher'
import { HarmonyDiagnosticsCheckpoint } from '../platform/diagnostics/HarmonyDiagnosticsCheckpoint'
import { HarmonyDiagnosticsArchiveWorkerClient } from '../platform/diagnostics/HarmonyDiagnosticsArchiveWorkerClient'
import { HarmonyDiagnosticEvents, DiagnosticField } from '../platform/diagnostics/HarmonyDiagnosticEvents'
import { HarmonyAutoSyncScheduler } from '../feature/settings/presentation/HarmonyAutoSyncScheduler'
import { TrustedDeviceService } from '../platform/device/TrustedDeviceService'
import { NearbyDeviceSyncCoordinator } from '../platform/peer/NearbyDeviceSyncCoordinator'
import { TabletWindowPolicy } from '../platform/window/TabletWindowPolicy'
import i18n from '@ohos.i18n'
import bundleManager from '@ohos.bundle.bundleManager'
import { BUILD_GIT_SHA } from '../generated/BuildRevision'

// Issue #670 评论 5652500781：构建身份（命名 interface，避免对象字面量类型）。
interface BuildIdentity {
  appVersion: string
  buildKey: string
  gitSha: string
}

export default class EntryAbility extends UIAbility {
  private lifecycle: HarmonyLifecycle = HarmonyLifecycle.getInstance()
  private continuationEntrypoint: ContinuationEntrypoint = ContinuationEntrypoint.getInstance()

  private writingPaceTimer: number = -1

  private startWritingPaceCheckpoint(): void {
    if (this.writingPaceTimer !== -1) { return }
    this.writingPaceTimer = setInterval(() => {
      void NativeWriterCoreBridge.getInstance().getWritingSessionPace()
    }, 60000)
  }

  private stopWritingPaceCheckpoint(): void {
    if (this.writingPaceTimer === -1) { return }
    clearInterval(this.writingPaceTimer)
    this.writingPaceTimer = -1
    void NativeWriterCoreBridge.getInstance().getWritingSessionPace()
  }

  onCreate(want: Want, launchParam: AbilityConstant.LaunchParam): void {
    hilog.info(0x0000, 'EntryAbility', 'onCreate')
    getAppContext().setAbilityContext(this.context)

    // Issue #906 评论：共享 Rust diagnostics 必须在记录 ability.created 之前初始化。
    // writer_diagnostics::enqueue 在 initialized=false 时直接丢弃事件，先 init 再记，
    // 这条启动事件才会真正进入 JSONL；否则 NAPI/Rust 层返回 0 也落不了盘。
    // hilog 作为系统实时输出可以在前面；Harmony 起 ArkTS → NAPI → C ABI → Rust。
    this.initDiagnostics()
    HarmonyDiagnosticEvents.record('Info', 'App', 'ability.created', 'EntryAbility', [])

    // Issue #767 评论 5831321551：把 UIAbilityContext 注入 HarmonyColorModeController，
    // 使其能在页面 loadContent 后调用 setColorMode 下发用户选择的深浅色模式。
    HarmonyColorModeController.getInstance().bindContext(this.context)

    // Issue #767：首次启动注入当前系统 colorMode，避免一直靠默认值 0 先按亮色启动。
    this.initSystemColorMode()
    // Device art needs neither a workspace nor a loaded editor session.
    void HanddrawnTheme.instance().initialize(this.context)

    // Issue #773 评论 5844589231：订阅系统 HiAppEvent 崩溃事件，
    // 在下一次启动时把上一轮 crash fault log 补进 diagnostics/crashes/。
    HarmonyCrashEventWatcher.getInstance().init(this.context)

    // Issue #1017：启动只落运行态快照，不再强制生成整包 latest.zip。归档由用户
    // 显式导出、真实故障收尾和后台收尾触发；冷启动回放的 APP_KILLED 等事件由
    // HarmonyCrashEventWatcher 按 eventKey 去重后各自生成 fault 包。
    const checkpoint = HarmonyDiagnosticsCheckpoint.getInstance()
    checkpoint.init(this.context)
    checkpoint.persistRuntimeSnapshot()

    this.lifecycle.notifyCreate()

    // Issue #925：Ability 级装配唯一自动同步调度器——只注册生命周期与网络恢复监听，
    // 不在 onCreate 抢读尚未初始化的 Core（loadSyncConfig 会失败且被误记为"未开启自动同步"）。
    // 真实配置的首次读取与到期判断由 HarmonyAutoSyncScheduler.onCoreReady() 在
    // NativeWriterCoreBridge.initialize() 成功后触发（Issue #925 复核）。
    HarmonyAutoSyncScheduler.getInstance().attach(this.lifecycle)

    // 附近设备同步接收端：即使设置页未打开，也要在系统协作回调后接住首条 hello。
    NearbyDeviceSyncCoordinator.getInstance().attach()

    // 接续恢复：检查 launchReason === CONTINUATION，从 want.parameters 读取 payload。
    if (launchParam.launchReason === AbilityConstant.LaunchReason.CONTINUATION) {
      this.continuationEntrypoint.restoreFromWant(want)
    }
  }

  // Issue #767：读取当前系统 colorMode 并注入 HarmonyThemeAdapter。
  // 使用 this.context.config.colorMode 获取系统当前的深浅色模式。
  private initSystemColorMode(): void {
    try {
      const config = this.context.config
      if (config && config.colorMode !== undefined) {
        HarmonyThemeAdapter.getInstance().initSystemColorMode(config.colorMode)
        hilog.info(0x0000, 'EntryAbility', 'initSystemColorMode: colorMode=%{public}d', config.colorMode)
      }
    } catch (e) {
      hilog.error(0x0000, 'EntryAbility', 'initSystemColorMode exception: %{public}s', String(e))
    }
  }

  // 初始化 Rust 诊断后端 — Issue #670 评论 5652119660 修复 2e。
  // 在 EntryAbility.onCreate() 中调用，把目录/设备/版本/locale/timezone 传进 Rust。
  // 失败只记 hilog，不阻塞应用启动。
  // Issue #773 评论 5844589231：logDir 从 cacheDir/log 改为 filesDir/diagnostics/live/log。
  // cacheDir 属于应用私有缓存，文件管理器看不到且系统可清理；filesDir 是持久化目录，进程崩溃后文件仍然存在。
  // HarmonyOS 随进程启动标准级日志，不读取旧开关。仍按 ABI 传 appDataRoot，
  // 调用顺序保持先 initDiagnostics 再 ability.created。
  private initDiagnostics(): void {
    try {
      const filesDir = this.context.filesDir
      const logDir = `${filesDir}/diagnostics/live/log`
      const appDataRoot = getAppDataRoot()
      const deviceId = HarmonyDeviceIdentity.getOrCreateDeviceId(this.context)
      const identity = this.getBuildIdentity()
      const appVersion = identity.appVersion
      const buildKey = identity.buildKey
      // Issue #670 评论 5652500781：i18n.getSystemTimezone() 不存在，
      // 官方时区接口是 i18n.getTimeZone()，默认返回当前系统时区，用 getID() 取 IANA 时区 ID。
      // locale 用新文档推荐的 i18n.System.getSystemLanguage()。
      const locale = i18n.System.getSystemLanguage()
      const timezone = i18n.getTimeZone().getID()
      const result = NativeWriterCoreBridge.getInstance().initDiagnostics(
        logDir, appDataRoot, deviceId, appVersion, buildKey, locale, timezone
      )
      if (result !== 0) {
        hilog.error(0x0000, 'EntryAbility', 'initDiagnostics failed with code %{public}d', result)
        // Issue #906：init 失败时日志后端未就绪，这条事件大概率落不了盘（enqueue 在未初始化时丢弃），
        // 仅作 best-effort 记录，不视为已持久化。
        const resultField: DiagnosticField = { key: 'result', value: String(result) }
        HarmonyDiagnosticEvents.record('Error', 'App', 'ability.diagnostics_init_failed', 'EntryAbility', [resultField])
      }
    } catch (e) {
      hilog.error(0x0000, 'EntryAbility', 'initDiagnostics exception: %{public}s', String(e))
    }
  }

  // 获取构建身份 — Issue #670 评论 5652500781：一次读取完整 bundle info，
  // 同时给出 appVersion（versionName）、buildKey（harmony-v{versionCode}-{versionName}-{gitSha}）和 gitSha。
  // buildKey 用于 writer_diagnostics 日志文件名 sujian-current-{build_key}.log 和导出 manifest 的 build_identity，
  // 不能留空，否则不同版本的日志无法按构建身份区分。失败返回 'unknown' / 'harmony-unknown'。
  // git SHA 由 entry/hvigorfile.ts 在 CompileArkTS 前生成，避免源码已修、设备上仍是旧 .so 却无法凭 buildKey 区分。
  private getBuildIdentity(): BuildIdentity {
    try {
      const info = bundleManager.getBundleInfoForSelfSync(
        bundleManager.BundleFlag.GET_BUNDLE_INFO_DEFAULT
      )
      const identity: BuildIdentity = {
        appVersion: info.versionName,
        buildKey: `harmony-v${info.versionCode}-${info.versionName}-${BUILD_GIT_SHA}`,
        gitSha: BUILD_GIT_SHA
      }
      return identity
    } catch (_) {
      const fallback: BuildIdentity = {
        appVersion: 'unknown',
        buildKey: `harmony-unknown-${BUILD_GIT_SHA}`,
        gitSha: BUILD_GIT_SHA
      }
      return fallback
    }
  }

  // Issue #773 评论 5845398115：Ability 销毁时解绑诊断 checkpoint 和 crash watcher，
  // 避免同一进程里 UIAbility 重建后重复订阅 observer / 重复开 timer / 重复注册 HiAppEvent watcher。
  onDestroy() {
    hilog.info(0x0000, 'EntryAbility', 'onDestroy')
    HarmonyDiagnosticEvents.record('Info', 'App', 'ability.destroyed', 'EntryAbility', [])
    HarmonyDiagnosticsCheckpoint.getInstance().destroy()
    HarmonyCrashEventWatcher.getInstance().destroy()
    // Issue #1017：checkpoint/crash watcher 都解绑后终止诊断归档 Worker，避免
    // Ability 重建后遗留线程与未完成请求。
    HarmonyDiagnosticsArchiveWorkerClient.getInstance().terminate()
    // Issue #925：Ability 级解绑自动同步调度器（移除生命周期与网络恢复监听）。
    HarmonyAutoSyncScheduler.getInstance().detach(this.lifecycle)
    this.stopWritingPaceCheckpoint()
    this.lifecycle.notifyDestroy()
  }

  onWindowStageCreate(windowStage: window.WindowStage) {
    hilog.info(0x0000, 'EntryAbility', 'onWindowStageCreate')
    // Issue #906：窗口舞台创建事件，放在异步 loadContent 之前，保证首帧前就有记录。
    HarmonyDiagnosticEvents.record('Info', 'App', 'ability.window_stage_created', 'EntryAbility', [])

    // Issue #880：在 loadContent 之前应用平板专用横屏窗口政策。
    // applyTabletWindowPolicy 是异步的，必须 await 完成后再 loadContent，
    // 否则方向和系统栏的设置可能晚于页面加载，导致首帧方向错误。
    this.initWindowPolicy(windowStage).then(() => {
      // Issue #752：先 loadContent 成功再 initialize AdaptiveContext。
      // 实机冷启动 loadContent 完成前 windowRect 可能是 0x0，提前 initialize 会把 0x0 写入布局状态导致白屏。
      windowStage.loadContent('pages/Index', async (err, data) => {
        if (err.code) {
          hilog.error(0x0000, 'EntryAbility', 'Failed to load the content. Cause: %{public}s', JSON.stringify(err))
          return
        }
        hilog.info(0x0000, 'EntryAbility', 'Succeeded in loading the content. Data: %{public}s', JSON.stringify(data))
        // Issue #752：loadContent 成功后才初始化 AdaptiveContext，此时窗口尺寸已就绪。
        hilog.info(0x0000, 'EntryAbility', 'Initializing AdaptiveContext after loadContent succeeded')
        getAdaptiveContext().initialize(windowStage)
        // Issue #767 评论 5831321551：页面 loadContent 成功后标记 pageLoaded，
        // 此时 HarmonyColorModeController 把之前缓存的 desiredMode 真正下发给 UIAbility。
        HarmonyColorModeController.getInstance().markPageLoaded()
      })
    })

    HarmonyDiagnosticsCheckpoint.getInstance().onForeground()
    this.lifecycle.notifyForeground()
    this.startWritingPaceCheckpoint()
  }

  // 接续恢复阶段的目标设备窗口初始化：与 onWindowStageCreate 等价的根页面装载。
  // SUPPORT_CONTINUE_PAGE_STACK_KEY=false 禁用了自动页面栈迁移，这里只装载根页 pages/Index，
  // AppNavigation 在 aboutToAppear 注册恢复回调，由 NavigationTransactionCoordinator 转交
  // AppNavigation.applyContinuation 手动重建 NavPathStack；回调或 homeStack 未就绪时先暂存，
  // 待 PrimaryTabShell 注册 homeStack 后由 tryConsumePendingRestore() 消费。
  onWindowStageRestore(windowStage: window.WindowStage) {
    hilog.info(0x0000, 'EntryAbility', 'onWindowStageRestore')

    // Issue #880：与 onWindowStageCreate 等价，在 loadContent 之前应用平板专用横屏窗口政策。
    this.initWindowPolicy(windowStage).then(() => {
      // Issue #752：与 onWindowStageCreate 等价，先 loadContent 成功再 initialize AdaptiveContext。
      windowStage.loadContent('pages/Index', async (err, data) => {
        if (err.code) {
          hilog.error(0x0000, 'EntryAbility', 'Failed to load the content on restore. Cause: %{public}s', JSON.stringify(err))
          return
        }
        hilog.info(0x0000, 'EntryAbility', 'Succeeded in loading the content on restore. Data: %{public}s', JSON.stringify(data))
        // Issue #752：loadContent 成功后才初始化 AdaptiveContext，此时窗口尺寸已就绪。
        hilog.info(0x0000, 'EntryAbility', 'Initializing AdaptiveContext after loadContent succeeded on restore')
        getAdaptiveContext().initialize(windowStage)
        // Issue #767 评论 5831321551：页面 loadContent 成功后标记 pageLoaded，
        // 此时 HarmonyColorModeController 把之前缓存的 desiredMode 真正下发给 UIAbility。
        HarmonyColorModeController.getInstance().markPageLoaded()
      })
    })

    HarmonyDiagnosticsCheckpoint.getInstance().onForeground()
    this.lifecycle.notifyForeground()
    this.startWritingPaceCheckpoint()
  }

  onWindowStageDestroy() {
    hilog.info(0x0000, 'EntryAbility', 'onWindowStageDestroy')
    // Issue #968：窗口舞台销毁时解除 AdaptiveContext 在旧 Window / display 上的监听，
    // 恢复或重建拿到新 WindowStage 时 initialize() 才会重新绑定。
    getAdaptiveContext().dispose()
    // Issue #927：与 onBackground 可能连续触发，这里仍只派发一次全局事件；
    // 后台保存事务的重复由 AutoSaveLifecycleObserver 的 in-flight 标志在 observer 层去重，
    // 不删除任何生命周期事件。保存由平台短时任务托管，这里不 await 保存 Promise。
    HarmonyDiagnosticsCheckpoint.getInstance().onBackground()
    this.lifecycle.notifyBackground()
    this.stopWritingPaceCheckpoint()
  }

  onForeground() {
    hilog.info(0x0000, 'EntryAbility', 'onForeground')
    HarmonyDiagnosticEvents.record('Info', 'App', 'ability.foreground', 'EntryAbility', [])
    HarmonyDiagnosticsCheckpoint.getInstance().onForeground()
    this.lifecycle.notifyForeground()
    this.startWritingPaceCheckpoint()
  }

  onBackground() {
    hilog.info(0x0000, 'EntryAbility', 'onBackground')
    HarmonyDiagnosticEvents.record('Info', 'App', 'ability.background', 'EntryAbility', [])
    HarmonyDiagnosticsCheckpoint.getInstance().onBackground()
    // Issue #927：保存和诊断收尾由 Lifecycle 的同一个短时任务托管；这里只派发一次
    // 全局事件，不在 UIAbility 回调中直接等待后台事务。
    this.lifecycle.notifyBackground()
    this.stopWritingPaceCheckpoint()
  }

  // Issue #767 评论 5831067980：系统配置变更回调（深色模式切换等）。
  // 读取 newConfig.colorMode 并转给 HarmonyThemeAdapter，
  // 只在 appearanceMode = system 时跟随系统切换（该逻辑在 HarmonyThemeAdapter.onConfigurationUpdate 中处理）。
  // colorMode 是可选字段，必须先判 undefined，不能直接当 number 传。
  onConfigurationUpdate(newConfig: Configuration): void {
    if (newConfig.colorMode === undefined) {
      hilog.info(0x0000, 'EntryAbility', 'onConfigurationUpdate: colorMode is undefined, skip')
      return
    }
    hilog.info(0x0000, 'EntryAbility', 'onConfigurationUpdate: colorMode=%{public}d', newConfig.colorMode)
    try {
      HarmonyThemeAdapter.getInstance().onConfigurationUpdate(newConfig.colorMode)
    } catch (e) {
      hilog.error(0x0000, 'EntryAbility', 'onConfigurationUpdate exception: %{public}s', String(e))
    }
  }

  // 应用接续：源设备触发接续时调用。委托给 ContinuationEntrypoint，
  // EntryAbility 仅保留 Ability 生命周期调用。
  onContinue(wantParam: Record<string, Object>): AbilityConstant.OnContinueResult {
    return this.continuationEntrypoint.onContinue(wantParam)
  }

  // Issue #988：接收附近可信设备的跨设备协作连接。系统只在
  // FLAG_ABILITY_ON_COLLABORATE 的 want 中回调；这里只委托稳定平台服务，
  // 不把华为账号登录态当同账号证明，也不要求调用方有 GitHub 仓库。
  onCollaborate(wantParam: Record<string, Object>): AbilityConstant.CollaborateResult {
    const accepted: boolean =
      TrustedDeviceService.getInstance().acceptCollaboration(wantParam, this.context)
    return accepted ? AbilityConstant.CollaborateResult.ACCEPT : AbilityConstant.CollaborateResult.REJECT
  }

  // 新 want 到达（接续恢复在目标设备的二次入口）。
  onNewWant(want: Want, launchParam: AbilityConstant.LaunchParam): void {
    hilog.info(0x0000, 'EntryAbility', 'onNewWant')
    if (launchParam.launchReason === AbilityConstant.LaunchReason.CONTINUATION) {
      this.continuationEntrypoint.restoreFromWant(want)
    }
  }

  // —— private ——

  // Issue #880：在 loadContent 之前应用平板专用横屏窗口政策。
  // 冷启动（onWindowStageCreate）和接续恢复（onWindowStageRestore）共用同一初始化路径，
  // 避免两者表现不同。applyTabletWindowPolicy 是异步的，必须 await 完成后再 loadContent，
  // 否则方向和系统栏的设置可能晚于页面加载，导致首帧方向错误。
  private async initWindowPolicy(windowStage: window.WindowStage): Promise<void> {
    try {
      const mainWindow: window.Window = windowStage.getMainWindowSync()
      await TabletWindowPolicy.applyTabletWindowPolicy(mainWindow)
    } catch (e) {
      hilog.error(0x0000, 'EntryAbility', 'initWindowPolicy exception: %{public}s', String(e))
    }
  }
}
