# HarmonyOS 平台能力矩阵

记录当前接入的系统能力及其 API Level、SystemCapability、权限和 ACL。新增能力前核对官方文档和所用 SDK 的声明，版本分流按 [HarmonyOS 客户端规则](../../../../../AGENTS.md) 接入。最低安装版本和编译目标以工程的构建配置模板为准。表中路径以相应的平台、ArkTS、Native 或受限模块源码目录为起点。

## 能力总览

| 能力 | Kit | 最低 API | SystemCapability | 权限 | ACL | 实现文件 |
|------|-----|---------|------------------|------|-----|---------|
| 握姿感知 | @kit.MultimodalAwarenessKit (motion) | 20 | SystemCapability.MultimodalAwareness.Motion | ohos.permission.DETECT_GESTURE | 否 | awareness/impl/api20/GripPostureApi20.ets |
| 防窥屏 | @kit.DeviceSecurityKit (dlpAntiPeep) | 20（基础）/ 23（requestAntiPeepOptions） | SystemCapability.Security.DlpAntiPeep | ohos.permission.DLP_GET_HIDE_STATUS | 是（仅 ACL product 装配 privacy_acl HSP） | privacy_acl/src/main/ets/impl/api20/DlpAntiPeepApi20.ets, privacy_acl/src/main/ets/impl/api23/DlpAntiPeepApi23.ets |
| 窗口隐私 | @kit.ArkUI (window) | 9 | SystemCapability.WindowManager.WindowManager.Core | ohos.permission.PRIVACY_WINDOW | 否 | privacy/WindowPrivacyService.ets |
| 应用接续 | 无独立 Kit（Ability 生命周期 + module.json5 continuable 配置） | 未限定独立 API（Staged 模型 ability 级配置） | 无独立 SystemCapability（Ability 级配置） | 无 | 否 | continuity/ContinuationEntrypoint.ets, continuity/AppContinuationService.ets |
| 可信设备发现 | @kit.DistributedServiceKit (distributedDeviceManager) | 10 | SystemCapability.DistributedHardware.DeviceManager | ohos.permission.DISTRIBUTED_DATASYNC | 否 | device/impl/api18/TrustedDeviceApi18.ets, device/TrustedDeviceService.ets |
| 附近设备连接 | @kit.DistributedServiceKit (abilityConnectionManager) | 18 | SystemCapability.DistributedSched.AppCollaboration | ohos.permission.DISTRIBUTED_DATASYNC（发现可信设备） | 否 | device/impl/api18/TrustedDeviceApi18.ets, device/TrustedDeviceService.ets, peer/PeerSyncTransport.ets, peer/PeerSyncSession.ets, peer/PeerObjectStore.ets |
| 普通系统分享 | @kit.ShareKit (systemShare) | 11 | SystemCapability.Collaboration.SystemShare | 无 | 否 | share/impl/api11/SystemShareApi11.ets, share/SystemShareService.ets |
| 碰一碰分享 | @kit.ShareKit (harmonyShare knockShare) | 12 | SystemCapability.Collaboration.HarmonyShare | 无 | 否 | share/impl/api12/KnockShareApi12.ets, share/TapShareService.ets |
| 隔空传送 | @kit.ShareKit (harmonyShare gesturesShare) | 20 | SystemCapability.Collaboration.HarmonyShare | 无 | 否 | share/impl/api20/GesturesShareApi20.ets, share/AirTransferService.ets |
| 手写笔 | @kit.ArkUI (组件 TouchEvent) | 未限定独立 API（基础输入事件，随 ArkUI） | 无独立 SystemCapability（基础输入事件） | 无独立权限（基础输入事件） | 否 | input/StylusInputService.ets |
| Native HiLog | @kit.BasicServicesKit (hilog) — C 接口 | 12 | SystemCapability.HiviewDFX.HiLog | 无 | 否 | diagnostics/HarmonyDiagnosticsExporter.ets（ArkTS 侧调用 getHilogSnapshot），cpp/corebridge/napi/napi_lifecycle.cpp（C++ 侧 OH_LOG_SetCallback） |
| ArkTS 诊断 ZIP 归档 | @kit.BasicServicesKit (`@ohos.zlib`) | 9（应用最低系统版本为 12） | SystemCapability.BundleManager.Zlib | 无 | 否 | diagnostics/HarmonyDiagnosticsArchive.ets, diagnostics/HarmonyDiagnosticsExporter.ets, diagnostics/HarmonyCrashEventWatcher.ets |
| Core File Kit (fileUri) | @kit.CoreFileKit (fileUri) | 12 | SystemCapability.FileManagement.File.FileUri | 无 | 否 | diagnostics/HarmonyDiagnosticsExporter.ets |
| 校对资源文件选择与导入 | @kit.CoreFileKit (picker.DocumentViewPicker, fileIo) | 12 | SystemCapability.FileManagement.UserFileService; SystemCapability.FileManagement.File.FileIO | 无（系统 Picker 授权用户所选 URI） | 否 | feature/editor/correction/CorrectionResourceImporter.ets, feature/editor/ui/WritingScreen.ets, feature/editor/correction/CorrectionSuggestionsPanel.ets |
| 校对资源状态查询 | WriterCore `get_correction_resource_status` | 1 | NAPI async worker | 无 | 否 | feature/editor/correction/CorrectionDtos.ets, feature/editor/correction/NativeCorrectionBridge.ets, corebridge/napi/napi_correction.cpp |
| 内置校对模型（native rawfile 流式复制） | 无 ArkTS Kit（`resourceManager.ResourceManager` 仅作 NAPI 参数；读取走 native `rawfile/raw_file*.h` C 接口） | 8 | SystemCapability.Global.ResourceManager | 无 | 否 | cpp/corebridge/napi/napi_correction.cpp, cpp/CMakeLists.txt, feature/editor/correction/CorrectionResourceImporter.ets, feature/editor/correction/NativeCorrectionBridge.ets, feature/editor/correction/CorrectionCoordinator.ets, feature/editor/ui/WritingScreen.ets |
| 内置校对模型（SHA-256 完整性校验） | CryptoArchitectureKit NDK（`OH_CryptoDigest_*`，`libohcrypto.so`） | 12 | SystemCapability.Security.CryptoFramework | 无 | 否 | cpp/corebridge/napi/napi_correction.cpp, cpp/CMakeLists.txt；校验失败不启用内置模型，沿用词典和规则 |
| 系统剪贴板 | @ohos.pasteboard | 12 | SystemCapability.MiscServices.Pasteboard | 无 | 否 | feature/settings/presentation/SettingsViewModel.ets |
| Application 颜色模式 | @kit.AbilityKit (ApplicationContext) | 11 | 无独立 SystemCapability（随 @kit.AbilityKit Application 生命周期） | 无 | 否 | ui/theme/HarmonyColorModeController.ets |
| 打开标准 URL | @kit.AbilityKit (UIAbilityContext.openLink) | 12 | SystemCapability.Ability.AbilityRuntime.Core | 无 | 否 | feature/editor/ui/WritingScreen.ets |
| HDS Tabs（悬浮页签） | @kit.UIDesignKit (HdsTabs) | 23 | SystemCapability.UIDesign.HDSComponent.Core | 无 | 否 | app/navigation/impl/api23/HdsPrimaryTabsApi23.ets, app/navigation/PrimaryTabShell.ets |
| TextController + LayoutManager | @kit.ArkUI (RichEditorController / LayoutManager) | 12（getLayoutManager/getLineCount/getGlyphPositionAtCoordinate/getLineMetrics） | 无独立 SystemCapability（随 @kit.ArkUI 整体可用） | 无 | 否 | feature/editor/ui/SujianEditor.ets, feature/editor/input/NativeRichEditorBridge.ets |
| RichEditor 段落样式 / 文本样式 | @kit.ArkUI (RichEditorController: setTypingParagraphStyle / updateParagraphStyle / updateSpanStyle / getParagraphs) | 11（updateParagraphStyle/updateSpanStyle/getParagraphs）/ 12（RichEditorParagraphStyle.wordBreak、lineBreakStrategy）/ 20（setTypingParagraphStyle） | SystemCapability.ArkUI.ArkUI.Full | 无 | 否（API 20 以下只走 updateParagraphStyle，setTypingParagraphStyle 在 try/catch 内按 PlatformApiResolver 版本判断） | feature/editor/ui/SujianEditor.ets |
| RichEditor 中文标点排版 | @kit.ArkUI (RichEditorAttribute.compressLeadingPunctuation / punctuationOverflow) | 23（compressLeadingPunctuation）/ 26（punctuationOverflow） | SystemCapability.ArkUI.ArkUI.Full | 无 | 否（AttributeModifier 内按 PlatformApiResolver.isApiAtLeast 分版本启用；低版本不调用） | feature/editor/ui/SujianEditor.ets |
| RichEditor 光标几何 | @kit.ArkUI (RichEditorStyledStringController.getCaretRect) | 18 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否（PlatformApiResolver.isApiAtLeast(18) 判断；低版本不启用自绘光标，保持原生 caretColor） | feature/editor/ui/SujianEditor.ets |
| 帧回调 | @kit.ArkUI (UIContext.postFrameCallback / FrameCallback.onIdle) | 12 | 无独立 SystemCapability（随 @kit.ArkUI 整体可用） | 无 | 否 | feature/editor/ui/SujianEditor.ets |
| StyledString / MutableStyledString | @kit.ArkUI (StyledString / MutableStyledString) | 12 | 无独立 SystemCapability（随 @kit.ArkUI 整体可用） | 无 | 否 | feature/editor/render/EditorTextStyleProjector.ets |
| ComponentObserver (inspector) | @kit.ArkUI (inspector) | 12（on('layout') 回调） | 无独立 SystemCapability（随 @kit.ArkUI 整体可用） | 无 | 否 | feature/editor/ui/SujianEditor.ets |
| 沉浸光感材质运行态 | @kit.ArkUI (uiMaterial) | 26 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | material/impl/api26/HarmonyMaterialRuntimeApi26.ets |
| 应用共享目录 / 捐献沙箱目录 | 无独立 Kit（module.json5 shareFiles profile） | 23（共享目录 scopes）/ 26.0.0（捐献目录 sharingOS*） | 无独立 SystemCapability（模块级配置） | 无 | 否 | entry/src/main/resources/base/profile/share_files.json（工程资源，不在 platform/ 下） |
| 菜单 / 气泡菜单 | @kit.ArkUI (bindMenu / bindContextMenu) | 12（声明式）/ 11（程序化 bindMenu(isShow, ...)） | 无独立 SystemCapability（随 @kit.ArkUI 整体可用） | 无 | 否 | feature/starmap/ui/StarMapScene.ets, feature/starmap/ui/StarMapListScreen.ets, feature/project/ui/HomeScreen.ets |
| 触摸事件拦截 | @kit.ArkUI (onTouchIntercept) | 12 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | feature/starmap/ui/StarMapScene.ets |
| 自定义触摸热区 | @kit.ArkUI (responseRegion) | 8 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | feature/starmap/ui/StarMapScene.ets |
| 自定义对话框 | @kit.ArkUI (ComponentContent / PromptAction.openCustomDialog) | 12 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | feature/starmap/ui/CreateTitleDialog.ets, feature/starmap/ui/StarMapScene.ets |
| 系统日期选择 | @kit.ArkUI (UIContext.showDatePickerDialog) | 10 | SystemCapability.ArkUI.ArkUI.Full | 无 | 否 | feature/stats/ui/StatsScreen.ets |
| display.isFoldable | @kit.ArkUI (display) | 10 | SystemCapability.Window.SessionManager | 无 | 否 | window/TabletWindowPolicy.ets |
| setPreferredOrientation | @kit.ArkUI (window) | 9 | 无独立 SystemCapability | 无 | 否 | window/TabletWindowPolicy.ets |
| setWindowSystemBarEnable | @kit.ArkUI (window) | 12 | 无独立 SystemCapability | 无 | 否 | window/TabletWindowPolicy.ets |
| getWindowStatus / windowStatusChange | @kit.ArkUI (window) | 12（getWindowStatus）/ 11（windowStatusChange） | SystemCapability.Window.SessionManager | 无 | 否 | window/TabletWindowPolicy.ets, ui/adaptive/AdaptiveContext.ets |
| 网络状态（hasDefaultNet / isDefaultNetMetered） | @kit.NetworkKit (connection) | 12 | SystemCapability.Communication.NetManager.Core | ohos.permission.GET_NETWORK_INFO | 否 | corebridge/NativeWriterCoreBridge.ets |
| 短时任务（退后台保存与保存后同步） | @kit.BackgroundTasksKit (backgroundTaskManager) | 9 | SystemCapability.ResourceSchedule.BackgroundTaskManager.TransientTask | 无 | 否 | lifecycle/HarmonyBackgroundSaveTask.ets |

> 说明：标"未限定独立 API/SystemCapability"的项，是该能力随所属 Kit/ArkUI 整体可用、官方未为它单独声明起始 API Level 或 SystemCapability。已查 HarmonyOS 官方文档与本机 SDK d.ts 确认无独立声明，不是未核实留空。

## 防窥屏

DLP 防窥只随 `privacy_acl` 分发，设备 API 版本与签名 ACL 互不替代。API20 提供基础查询和事件，API21 增加 `setAntiPeepMaskLayer`，API23 增加 `requestAntiPeepOptions`；普通包、低版本或不支持的设备不启用。不往普通包的 entry 声明受限权限。

## 导航与沉浸材质

- HDS 导航和悬浮页签在本项目从 API23 启用；更早版本使用普通导航与页签。HDS 的 `stackBuilder` 必须调用 `@Builder`，且不会为系统返回按钮自动预留空间。
- API26 的 `uiMaterial.ImmersiveMaterial` 要求设备支持，适用于合规的导航标题栏和底部页签；真机在普通页面内容区会报告 `Material inactive: out of scope`。标题栏自绘区域需要通过通用 `systemMaterial` 挂载，且背景、描边、阴影不应覆盖材质层。
- 内容区域的 `PrimaryFab` 使用普通玻璃视觉与系统按压效果，不宣称具备原生实时追光。[Issue #937](https://github.com/Xiwei753/xiezuoruanjian/issues/937) 记录了 `hdsEffect.pointLight` 的 SDK 与实机取证；它不属于公开 API，使用 `pressShadow` 等公开能力。

## 诊断目录

API23+ 的 `shareFiles` scope 使用系统逻辑沙箱路径；API26+ 的捐献路径须与 scope 匹配，且只捐献只读的 `/diagnostics` 子目录，避免暴露整个应用文件目录。低版本仍走系统分享。实际配置以 `share_files.json` 为准。

## 退后台保存

短时任务给保存与保存后的同步争取系统时间，不能代替保存结果。能力不可用时仍走既有后台保存流程，失败保留待保存或待同步状态；完成或失败后由生命周期协调器统一释放短时任务。
