# HarmonyOS 平台能力矩阵

表中的最低 API 指所调用的接口或重载，产品启用条件另列。工程模板为 API 12 起、目标 26.0.0。核对来源为 [HarmonyOS API 参考](https://developer.huawei.com/consumer/cn/doc/harmonyos-references/development-intro-api/)、工具链 26.0.0.821 的 `default/openharmony/ets/{api,component}`、`default/hms/ets/api` 和 Native SDK 头文件。权限以 [entry 清单](../../module.json5) 与 [ACL 清单](../../../../../privacy_acl/src/main/module.json5) 为准，版本分层见[客户端规则](../../../../../AGENTS.md)。

## 能力总览

| 能力 | Kit | 最低 API | SystemCapability | 权限 | ACL | 实现文件 |
|------|-----|---------|------------------|------|-----|---------|
| 握姿感知 | @kit.MultimodalAwarenessKit (motion) | 20 | SystemCapability.MultimodalAwareness.Motion | ohos.permission.DETECT_GESTURE | 否 | awareness/impl/api20/GripPostureApi20.ets |
| 防窥屏 | @kit.DeviceSecurityKit (dlpAntiPeep) | 20（基础）/ 23（requestAntiPeepOptions） | SystemCapability.Security.DlpAntiPeep | ohos.permission.DLP_GET_HIDE_STATUS | 是（仅 ACL product 装配 privacy_acl HSP） | privacy_acl/src/main/ets/impl/api20/DlpAntiPeepApi20.ets, privacy_acl/src/main/ets/impl/api23/DlpAntiPeepApi23.ets |
| 窗口隐私 | @kit.ArkUI (window) | 9 | SystemCapability.WindowManager.WindowManager.Core | ohos.permission.PRIVACY_WINDOW | 否 | privacy/WindowPrivacyService.ets |
| 应用接续 | @kit.AbilityKit (`UIAbility.onContinue`、`onNewWant`、WindowStage 恢复) | 9（onContinue） | SystemCapability.Ability.AbilityRuntime.AbilityCore | 无；清单 `continuable: true` | 否 | entryability/EntryAbility.ets、continuity/ContinuationEntrypoint.ets |
| 可信设备发现 | @kit.DistributedServiceKit (distributedDeviceManager) | 10（createDeviceManager；本端与协作一起从 18 启用） | SystemCapability.DistributedHardware.DeviceManager | ohos.permission.DISTRIBUTED_DATASYNC | 否 | device/impl/api18/TrustedDeviceApi18.ets, device/TrustedDeviceService.ets |
| 附近设备连接 | @kit.DistributedServiceKit (abilityConnectionManager) | 18 | SystemCapability.DistributedSched.AppCollaboration | ohos.permission.INTERNET、ohos.permission.GET_NETWORK_INFO、ohos.permission.SET_NETWORK_INFO、ohos.permission.DISTRIBUTED_DATASYNC（发现可信设备） | 否 | device/impl/api18/TrustedDeviceApi18.ets, device/TrustedDeviceService.ets, peer/PeerSyncTransport.ets, peer/PeerSyncSession.ets, peer/PeerObjectStore.ets |
| 跨设备文件互传 | @kit.CoreFileKit (fileIo.connectDfs/disconnectDfs、context.distributedFilesDir) | 12 | SystemCapability.FileManagement.File.FileIO | ohos.permission.DISTRIBUTED_DATASYNC | 否 | peer/PeerDfsFileChannel.ets、peer/PeerSyncTransport.ets；对象和清单正文走分布式文件系统，文本消息只做控制与 ACK |
| 普通系统分享 | @kit.ShareKit (systemShare) | 11 | SystemCapability.Collaboration.SystemShare | 无 | 否 | share/impl/api11/SystemShareApi11.ets, share/SystemShareService.ets |
| 碰一碰分享 | @kit.ShareKit (harmonyShare knockShare) | 12 | SystemCapability.Collaboration.HarmonyShare | 无 | 否 | share/impl/api12/KnockShareApi12.ets, share/TapShareService.ets |
| 隔空传送 | @kit.ShareKit (harmonyShare gesturesShare) | 20 | SystemCapability.Collaboration.HarmonyShare | 无 | 否 | share/impl/api20/GesturesShareApi20.ets, share/AirTransferService.ets |
| 手写笔 | ArkUI `TouchEvent.sourceTool`、`SourceTool.Pen` | 9 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | input/StylusInputService.ets；由实际笔事件确认能力 |
| Native HiLog | Native HiLog (`hilog/log.h`) | 11（OH_LOG_SetCallback） | SystemCapability.HiviewDFX.HiLog | 无 | 否 | diagnostics/HarmonyDiagnosticsExporter.ets（ArkTS 侧调用 getHilogSnapshot），cpp/corebridge/napi/napi_lifecycle.cpp（C++ 侧 OH_LOG_SetCallback） |
| ArkTS 诊断 ZIP 归档 | @kit.BasicServicesKit (`@ohos.zlib`) | 9（应用最低系统版本为 12） | SystemCapability.BundleManager.Zlib | 无 | 否 | diagnostics/HarmonyDiagnosticsArchive.ets, diagnostics/HarmonyDiagnosticsExporter.ets, diagnostics/HarmonyCrashEventWatcher.ets |
| 生成分享 URI | @kit.CoreFileKit (`fileUri.getUriFromPath`) | 9 | SystemCapability.FileManagement.AppFileService | 无 | 否 | diagnostics/HarmonyDiagnosticsExporter.ets |
| 校对资源文件选择与导入 | @kit.CoreFileKit (picker.DocumentViewPicker, fileIo) | 12 | SystemCapability.FileManagement.UserFileService; SystemCapability.FileManagement.File.FileIO | 无（系统 Picker 授权用户所选 URI） | 否 | feature/editor/correction/CorrectionResourceImporter.ets（保留实现，普通设置无手动导入入口） |
| 正文 TTF 文件选择与注册 | @kit.CoreFileKit (DocumentViewPicker, fileIo) / @kit.ArkGraphics2D (FontCollection.loadFontWithCheck) | 12 / 23（检查式注册） | SystemCapability.FileManagement.UserFileService; SystemCapability.FileManagement.File.FileIO; SystemCapability.Graphics.Drawing | 无（系统 Picker 授权用户所选 URI） | 否 | font/EditorFontFile.ets、font/impl/api23/CheckedFontRegistration.ets；能力缺失则使用系统字体 |
| 手绘主题资源导入与绘制 | @kit.CoreFileKit (DocumentViewPicker、fileIo) / ArkUI Canvas | 12（应用基线） | SystemCapability.FileManagement.UserFileService; SystemCapability.FileManagement.File.FileIO; SystemCapability.ArkUI.ArkUI.Full | 无（只读用户选择的 URI） | 否 | handdrawn/HanddrawnTheme.ets、handdrawn/HanddrawnCanvas.ets；缺失语义资源时保留原生图标 |
| 正文 TTF 排版与键入样式 | ArkUI `TextStyle.fontFamily`、`RichEditorBaseController.setTypingStyle`、`AppStorage` | 12（StyledString 编辑器） | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | feature/editor/ui/SujianEditor.ets、feature/editor/ui/WritingScreen.ets |
| 内置校对模型（native rawfile 流式复制） | 无 ArkTS Kit（`resourceManager.ResourceManager` 仅作 NAPI 参数；读取走 native `rawfile/raw_file*.h` C 接口） | 8 | SystemCapability.Global.ResourceManager | 无 | 否 | cpp/corebridge/napi/napi_correction.cpp, cpp/CMakeLists.txt, feature/editor/correction/CorrectionResourceImporter.ets, feature/editor/correction/NativeCorrectionBridge.ets, feature/editor/correction/CorrectionCoordinator.ets, feature/editor/ui/WritingScreen.ets |
| 内置校对模型（SHA-256 完整性校验） | CryptoArchitectureKit NDK（`OH_CryptoDigest_*`，`libohcrypto.so`） | 12 | SystemCapability.Security.CryptoFramework | 无 | 否 | cpp/corebridge/napi/napi_correction.cpp, cpp/CMakeLists.txt；校验失败不启用内置模型，沿用词典和规则 |
| 系统剪贴板 | @ohos.pasteboard | 9（createData 的 MIME + 值重载、setData） | SystemCapability.MiscServices.Pasteboard | 无 | 否 | feature/settings/presentation/SettingsViewModel.ets |
| Application 颜色模式 | @kit.AbilityKit (ApplicationContext) | 11 | SystemCapability.Ability.AbilityRuntime.Core | 无 | 否 | ui/theme/HarmonyColorModeController.ets |
| HDS Tabs（悬浮页签） | @kit.UIDesignKit (HdsTabs) | 20（组件定义），本端 HDS 分支从 23 启用 | SystemCapability.UIDesign.HDSComponent.Core | 无 | 否 | app/navigation/impl/api23/HdsPrimaryTabsApi23.ets, app/navigation/PrimaryTabShell.ets |
| 富文本排版查询 | ArkUI `RichEditorStyledStringController.getLayoutManager`、`LayoutManager.getLineCount/getGlyphPositionAtCoordinate/getLineMetrics` | 12 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | feature/editor/ui/SujianEditor.ets、feature/editor/input/NativeRichEditorBridge.ets |
| 动态手写字形裁切 | ArkUI `getRectsForRange`、`getGlyphRangeForCharacterRange(range, encoding)`、`PathShape` / `clipShape` | 14 / 26 / 12（重置 18）；仅 API 26+ 启用 | SystemCapability.ArkUI.ArkUI.Full; SystemCapability.Graphics.Drawing | 无 | 否 | font/impl/api26/NativeGlyphRange.ets、feature/editor/render/HandwritingReveal.ets；无法隔离字形时保留静态字形 |
| 原生变更与段落首行缩进 | ArkUI `RichEditorStyledStringController.onContentChanged/setStyledString`、`ParagraphStyle.textIndent` | 12 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | feature/editor/input/NativeRichEditorBridge.ets、feature/editor/input/StyledParagraphIndent.ets、feature/editor/ui/SujianEditor.ets |
| RichEditor 中文标点排版 | @kit.ArkUI (RichEditorAttribute.compressLeadingPunctuation / punctuationOverflow) | 23（compressLeadingPunctuation）/ 26（punctuationOverflow） | SystemCapability.ArkUI.ArkUI.Full | 无 | 否（AttributeModifier 内按 PlatformApiResolver.isApiAtLeast 分版本启用；低版本不调用） | feature/editor/ui/SujianEditor.ets |
| RichEditor 光标几何 | @kit.ArkUI (RichEditorStyledStringController.getCaretRect) | 18 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否（PlatformApiResolver.isApiAtLeast(18) 判断；低版本不启用自绘光标，保持原生 caretColor） | feature/editor/ui/SujianEditor.ets |
| 帧回调 | @kit.ArkUI (UIContext.postFrameCallback / FrameCallback.onIdle) | 12 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | feature/editor/ui/SujianEditor.ets |
| StyledString / MutableStyledString | @kit.ArkUI (StyledString / MutableStyledString) | 12 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | feature/editor/ui/SujianEditor.ets、feature/editor/input/StyledParagraphIndent.ets |
| 沉浸光感材质运行态 | @kit.ArkUI (uiMaterial) | 26 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | material/impl/api26/HarmonyMaterialRuntimeApi26.ets |
| 应用共享目录 / 捐献沙箱目录 | 无独立 Kit（module.json5 shareFiles profile） | 23（共享目录 scopes）/ 26.0.0（捐献目录 sharingOS*） | 无独立 SystemCapability（模块级配置） | 无 | 否 | entry/src/main/resources/base/profile/share_files.json（工程资源，不在 platform/ 下） |
| 菜单 / 气泡菜单 | @kit.ArkUI (bindMenu / bindContextMenu) | 7（bindMenu 基础）/ 8（bindContextMenu）/ 11（bindMenu(isShow, ...)） | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | feature/starmap/ui/StarMapScene.ets, feature/starmap/ui/StarMapListScreen.ets, feature/project/ui/HomeScreen.ets |
| 触摸事件拦截 | @kit.ArkUI (onTouchIntercept) | 12 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | feature/starmap/ui/StarMapScene.ets |
| 自定义触摸热区 | @kit.ArkUI (responseRegion) | 8 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | feature/starmap/ui/StarMapScene.ets |
| 自定义对话框 | @kit.ArkUI (ComponentContent / PromptAction.openCustomDialog) | 12 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | feature/starmap/ui/CreateTitleDialog.ets, feature/starmap/ui/StarMapScene.ets |
| 系统日期选择 | @kit.ArkUI (UIContext.showDatePickerDialog) | 10 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | feature/stats/ui/StatsScreen.ets |
| display.isFoldable | @kit.ArkUI (display) | 10 | SystemCapability.Window.SessionManager | 无 | 否 | window/TabletWindowPolicy.ets |
| setPreferredOrientation | @kit.ArkUI (window) | 9 | SystemCapability.WindowManager.WindowManager.Core | 无 | 否 | window/TabletWindowPolicy.ets |
| setWindowSystemBarEnable | @kit.ArkUI (window) | 9（当前使用 Promise 重载） | SystemCapability.WindowManager.WindowManager.Core | 无 | 否 | window/TabletWindowPolicy.ets |
| getWindowStatus / windowStatusChange | @kit.ArkUI (window) | 12（getWindowStatus）/ 11（windowStatusChange） | SystemCapability.Window.SessionManager | 无 | 否 | window/TabletWindowPolicy.ets, ui/adaptive/AdaptiveContext.ets |
| 网络状态 | @kit.NetworkKit (`createNetConnection`、`hasDefaultNet`、`isDefaultNetMetered`) | 8（连接及默认网络）/ 9（计费状态） | SystemCapability.Communication.NetManager.Core | ohos.permission.GET_NETWORK_INFO | 否 | network/NetworkStatusService.ets 查询并监听；NativeWriterCoreBridge.updateNetworkState 向 Core 提交三态 |
| 短时任务（退后台保存与保存后同步） | @kit.BackgroundTasksKit (backgroundTaskManager) | 9 | SystemCapability.ResourceSchedule.BackgroundTaskManager.TransientTask | 无 | 否 | lifecycle/HarmonyBackgroundSaveTask.ets |
| 输入设备上线/下线 | @kit.InputKit (`getDeviceList/getDeviceInfo/on('change')`) | 9 | SystemCapability.MultimodalInput.Input.InputDevice | 无 | 否 | input/InputDeviceService.ets；查询失败时忽略该设备，结束监听时清理缓存 |
| 故障事件 | HiAppEvent (`addWatcher`、`APP_CRASH/APP_FREEZE/APP_KILLED`) | 9（watcher）/ 11（crash、freeze）/ 20（killed） | SystemCapability.HiviewDFX.HiAppEvent | 无 | 否 | diagnostics/HarmonyCrashEventWatcher.ets；API 20 以下只订阅前两类 |
| 诊断归档线程 | @kit.ArkTS (`worker.ThreadWorker`) | 9 | SystemCapability.Utils.Lang | 无 | 否 | diagnostics/HarmonyDiagnosticsArchiveWorkerClient.ets、DiagnosticsArchiveWorker.ets；终止时释放 worker 并结束未完成请求 |
| 附近设备对象扫描任务 | @kit.ArkTS (`taskpool`) | 9 | SystemCapability.Utils.Lang | 无 | 否 | peer/PeerLocalObjectTaskClient.ets、PeerLocalObjectTasks.ets、PeerLocalObjectProtocol.ets、PeerLocalObjectScanner.ets；清单枚举与全量哈希在 TaskPool 执行，单对象读取在主线程完成，避免阻塞 ArkUI 线程并避免高频 TaskPool 任务触发 EAWorkers 上限 |
| 星图节点摆动 | @kit.ArkUI (`UIContext.createAnimator(AnimatorOptions)`) | 10 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | feature/starmap/ui/StarMapScreen.ets；仅在页面存续期间维护 AnimatorResult |

`entry` 还声明 `ohos.permission.INTERNET`，供 Core 的网络传输使用。系统 Picker 只授予用户选定的 URI。校对资源状态是应用自身的异步 NAPI 接口，线程与资源生命周期见桥接实现 `entry/src/main/ets/corebridge`。使用具体 API 时按 SDK 声明区分普通应用与原子化服务的 `@since`，以及 Promise 和 callback 重载。

## 防窥屏

DLP 防窥只随 `privacy_acl` 分发，设备 API 版本与签名 ACL 互不替代。API20 提供基础查询和事件，API21 增加 `setAntiPeepMaskLayer`，API23 增加 `requestAntiPeepOptions`；普通包、低版本或不支持的设备不启用。不往普通包的 entry 声明受限权限。

## 导航与沉浸材质

- HDS 导航和悬浮页签在本项目从 API23 启用；更早版本使用普通导航与页签。HDS 的 `stackBuilder` 必须调用 `@Builder`，且不会为系统返回按钮自动预留空间。
- API26 的 `uiMaterial.ImmersiveMaterial` 要求设备支持，适用于合规的导航标题栏和底部页签；真机在普通页面内容区会报告 `Material inactive: out of scope`。标题栏自绘区域需要通过通用 `systemMaterial` 挂载，且背景、描边、阴影不应覆盖材质层。
- 内容区域的 `PrimaryFab` 按[华为《沉浸阅读》浮层实践](https://developer.huawei.com/consumer/cn/doc/best-practices/bpta-immersive-reading/)使用 `ToggleType.Button` 承载 API26+ 沉浸材质，位置和创建动作不变：内部普通 Button 是唯一业务按钮，低版本或设备不支持时继续使用普通毛玻璃与按压效果。Pocket 2 窄屏测试中，按压左右两侧分别点亮对应一侧；工作区新建卷、主页新建作品及星图列表新建操作正常。[Issue #937](https://github.com/Xiwei753/xiezuoruanjian/issues/937) 记录了当时目标 SDK 上 `hdsEffect.pointLight` 的可用性与实机取证；这里不依赖它。

## 诊断目录

API23+ 的 `shareFiles` scope 使用系统逻辑沙箱路径；API26+ 的捐献路径须与 scope 匹配，且只捐献只读的 `/diagnostics` 子目录，避免暴露整个应用文件目录。低版本仍走系统分享。实际配置以 `share_files.json` 为准。

## 退后台保存

短时任务给保存与保存后的同步争取系统时间，不能代替保存结果。能力不可用时仍走既有后台保存流程，失败保留待保存或待同步状态；完成或失败后由生命周期协调器统一释放短时任务。
