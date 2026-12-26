// =============================================================================
// main.qml — 应用入口窗口
// =============================================================================
//
// 层级：Linux_qt UI 层（QML 页面）
// 职责：应用主窗口、全局路由管理、初始化 AppBackend、全局错误处理
// 约束：
//   - 不包含任何业务逻辑，所有操作委托给 AppBackend (Rust QObject)
//   - 页面切换通过 appController.route 状态驱动
//   - 不直接操作文件系统或 Core 层
//
// 调用链：main.qml → AppBackend (Rust QObject) → WriterCore (Core 层)
// =============================================================================

import QtQuick
import QtQml
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Window
import org.kde.kirigami as Kirigami
import Sujian 1.0

// Issue #900: 应用壳层迁移到 KDE Kirigami。QQC2 控件风格使用 KDE 桌面样式
// org.kde.desktop（Issue #933：Linux KDE/Plasma 下由已安装的 Breeze + Plasma
// Integration 自动选择，不再由 src/main.rs 强制指定）；此处用 Kirigami.ApplicationWindow
// 提供 pageStack/全局工具栏/主题桥。当前内容仍由既有 Loader 路由承载作品库/
// 写作/星图页面，避免用 Kirigami 页面切换动效驱动正文与光标。
Kirigami.ApplicationWindow {
    id: window
    visible: true
    // Issue #692 评论 5692612221: 默认逻辑尺寸 1100×768，窗口真正关联到屏幕后
    // 用当前窗口所属屏幕的 QScreen::availableGeometry()（已扣 KDE 面板/任务栏等
    // 窗口管理器保留区域）做一次性初始尺寸收口。QML 的 window.screen
    // （QQuickScreenInfo）只暴露 width/height（完整几何）和
    // desktopAvailableWidth/Height（虚拟桌面可用），都不合适：前者含任务栏，
    // 后者是所有屏幕合起来的可用尺寸，双屏混合 DPI 时限制等于没限制。
    // 因此通过 appBackend.available_screen_geometry_json() 桥接 Qt C++
    // QWindow::screen()->availableGeometry()，拿到当前屏幕扣保留区域后的可用
    // 尺寸做上限收口。窗口跨屏后的 DPR / fractional scaling 完全交给 Qt，
    // 不手工重算。
    width: 1100
    height: 768
    title: qsTr("素笺写作")
    // Issue #900：窗口底色跟随 KDE Breeze/系统主题（Kirigami.Theme），
    // 不再由 DesignTokens 决定通用界面外观；DesignTokens 只保留编辑器正文/
    // 星图等专用色彩的桥接职责。
    color: Kirigami.Theme.backgroundColor

    // 设置范围只从 Core 读取；各页不再维护自己的字号/行距/动画上下限。
    readonly property var settingsRanges: settingsBackend
        ? JSON.parse(settingsBackend.settings_ranges_json() || "{}") : ({})

    // Issue #1014：整窗唯一的页面骨架尺寸 / 折叠状态，注入所有主页面与顶栏。
    DesktopLayoutState {
        id: desktopLayout
        settingsBackendRef: settingsBackend
    }

    MotionTokens { id: motion }

    // Issue #912：深浅色以「实际显示的 KDE/Breeze 调色板」为准，而不是
    // Qt.styleHints.colorScheme。壳层底色来自 Kirigami.Theme，因此用它的
    // backgroundColor 与 textColor 亮度对比得到真实深浅；Kirigami.Theme 的
    // colorsChanged 会让这个绑定重新求值，从而驱动纸张与 system_is_dark 收口。
    //
    // 注意：显式深色/浅色由 themeController 通过 KDE ColorScheme 入口切换应用
    // 配色方案（见 sync_kde_color_scheme）。那时 Kirigami.Theme 反映的是应用
    // 选择而非桌面系统，因此只在「跟随系统」时才把它回写为 system_is_dark，
    // 避免从手动深色切回跟随系统时拿到错误的“系统深浅”。
    readonly property bool kdePaletteIsDark: colorLuminance(Kirigami.Theme.backgroundColor) < colorLuminance(Kirigami.Theme.textColor)

    // ── 初始窗口尺寸：记住上次尺寸，首次按屏幕可用区的 70% ──
    // 旧实现把 1100×768 当上限（min(1100, 屏幕宽)），2K/4K 屏上也只开这么大。
    // 现在：DesktopSettings 里存有上次窗口宽高（0 = 尚未记录），有就恢复，
    // 没有就取当前屏幕 availableGeometry 的 70%。两者都夹到当前屏幕可用区内，
    // 避免换到更小的屏幕后窗口超出可见区域。
    // initialWindowSizeApplied 之后不再跟随多屏切换强制改窗口大小；窗口跨屏后的
    // DPR / fractional scaling 完全交给 Qt。
    property bool initialWindowSizeApplied: false

    // 窗口尺寸稳定 500ms 后写回，合并拖动过程中的连续变化。
    Timer {
        id: windowSizeSaveTimer
        interval: 500
        repeat: false
        onTriggered: {
            if (settingsBackend)
                settingsBackend.set_desktop_window_size(window.width, window.height)
        }
    }

    onWidthChanged: if (initialWindowSizeApplied) windowSizeSaveTimer.restart()
    onHeightChanged: if (initialWindowSizeApplied) windowSizeSaveTimer.restart()

    function applyInitialWindowSize() {
        if (initialWindowSizeApplied)
            return
        if (appBackend === null)
            return

        var geomJson = appBackend.available_screen_geometry_json()
        var geom = null
        try {
            geom = JSON.parse(geomJson)
        } catch (e) {
            geom = null
        }
        if (!geom || !geom.valid)
            return

        var aw = geom.width
        var ah = geom.height
        if (aw <= 0 || ah <= 0)
            return

        var saved = null
        if (settingsBackend) {
            try {
                saved = JSON.parse(settingsBackend.desktop_layout_json())
            } catch (e) {
                saved = null
            }
        }
        // 0 表示还没记录过（首次启动）→ 屏幕可用区的 70%。
        var savedW = (saved && saved.windowWidth > 0) ? saved.windowWidth : Math.round(aw * 0.7)
        var savedH = (saved && saved.windowHeight > 0) ? saved.windowHeight : Math.round(ah * 0.7)
        window.width = Math.min(aw, Math.max(320, savedW))
        window.height = Math.min(ah, Math.max(240, savedH))
        initialWindowSizeApplied = true
    }

    onVisibleChanged: {
        if (visible && !initialWindowSizeApplied)
            Qt.callLater(applyInitialWindowSize)
    }

    onScreenChanged: {
        if (!initialWindowSizeApplied)
            Qt.callLater(applyInitialWindowSize)
    }

    // Issue #900: 移除 Material 全局覆写与手工 palette 注入，改用 KDE 桌面样式
    // （org.kde.desktop）的系统调色板。深浅色由 KDE 样式与系统 colorScheme 决定；
    // 应用自有主题 / 编辑区专用色仍由 designTokens 提供给编辑器与星图。
    // pageStack 仅作为 Kirigami 壳层存在；真实页面由下方 Loader 切换。
    // 空 PageRow 不参与侧滑，避免抢走星图画布的触屏缩放。
    pageStack.interactive: false
    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.None

    function reportNullBackend(name) {
        var message = "Required QML context property is null: " + name;
        console.error(message);
        if (appBackend !== null && appBackend.debug_qml_enabled) {
            appBackend.log_qml("error", "app", "null_context_property", message);
        }
    }

    function verifyBackendRuntime() {
        if (appBackend === null) reportNullBackend("appBackend");
        if (workspaceBackend === null) reportNullBackend("workspaceBackend");
        if (projectBackend === null) reportNullBackend("projectBackend");
        if (editorBackend === null) reportNullBackend("editorBackend");
        if (settingsBackend === null) reportNullBackend("settingsBackend");
        if (syncBackend === null) reportNullBackend("syncBackend");
        if (starmapBackend === null) reportNullBackend("starmapBackend");
    }

    function debugLog(module, event, message) {
        if (appBackend !== null && appBackend.debug_qml_enabled) {
            appBackend.log_qml("info", module, event, message);
        }
    }

    function debugWarn(module, event, message) {
        if (appBackend !== null && appBackend.debug_qml_enabled) {
            appBackend.log_qml("warn", module, event, message);
        }
    }

    function debugError(module, event, message) {
        if (appBackend !== null && appBackend.debug_qml_enabled) {
            appBackend.log_qml("error", module, event, message);
        }
    }

    // 同步 / 前台计时 / 关窗前保存屏障的 QML 协调层；见 SyncUiController.qml。
    SyncUiController {
        id: syncUi
        windowRef: window
        appControllerRef: appController
        syncBackendRef: syncBackend
        editorBackendRef: editorBackend
        settingsBackendRef: settingsBackend
        appBackendRef: appBackend
        rootHasWorkspaceValue: rootHasWorkspace
        workspaceLoader: writingWorkspaceLoader
    }

    // 兼容窗口根对象上既有的同步入口（SyncPage 与 main.qml 内部调用）。
    readonly property int manualSyncRequestSerial: syncUi.manualSyncRequestSerial
    readonly property string manualSyncOperationId: syncUi.manualSyncOperationId
    readonly property string manualSyncDisplayOperationId: syncUi.manualSyncDisplayOperationId
    readonly property string manualSyncFeedbackText: syncUi.manualSyncFeedbackText
    readonly property bool manualSyncFeedbackVisible: syncUi.manualSyncFeedbackVisible
    readonly property bool manualSyncFeedbackIsError: syncUi.manualSyncFeedbackIsError
    readonly property bool manualSyncPreparing: syncUi.manualSyncPreparing
    readonly property string manualSyncBarrierFailureReason: syncUi.manualSyncBarrierFailureReason
    readonly property bool writingSessionForeground: syncUi.writingSessionForeground

    function syncWritingSessionLifecycle() { syncUi.syncWritingSessionLifecycle() }
    function preSyncBarrier(onDone) { return syncUi.preSyncBarrier(onDone) }
    function maybeStartAutoSync(trigger) { return syncUi.maybeStartAutoSync(trigger) }
    function logAutoSyncEvent(level, event, message) { syncUi.logAutoSyncEvent(level, event, message) }
    function refreshManualSyncFeedback() { syncUi.refreshManualSyncFeedback() }
    function requestManualSync(source) { return syncUi.requestManualSync(source) }
    function runningFullSyncState() { return syncUi.runningFullSyncState() }

    function openSettingsDialog(section, settingKey) {
        if (!settingsDialogLoader.active) {
            settingsDialogLoader.active = true;
        }
        if (settingsDialogLoader.item) {
            settingsDialogLoader.item.open();
            if (section || settingKey) {
                Qt.callLater(function() {
                    var dialog = settingsDialogLoader.item
                    if (dialog && dialog.revealSection) {
                        dialog.revealSection(String(section || ""), String(settingKey || ""))
                    }
                })
            }
        }
    }

    // Issue #762 评论 5826175490 第 4 点：从 SyncPage 全局冲突入口跳到具体作品。
    // 搜索/批注/冲突导航的事务控制器；见 SearchNavigationController.qml。
    SearchNavigationController {
        id: searchNav
        windowRef: window
        appControllerRef: appController
        starmapBackendRef: starmapBackend
        writingWorkspaceLoaderRef: writingWorkspaceLoader
        starmapWorkspaceLoaderRef: starmapWorkspaceLoader
        globalSearchOverlayRef: globalSearchOverlay
        settingsDialogLoaderRef: settingsDialogLoader
        errorDialogRef: errorDialog
        annotationEntryDetailsDialogRef: annotationEntryDetailsDialog
        annotationBackendRef: annotationBackend
        workspaceBackendRef: workspaceBackend
    }

    // 兼容窗口根对象上既有的搜索/批注/冲突入口（页面与 SyncPage 调用）。
    readonly property string pendingConflictProjectId: searchNav.pendingConflictProjectId
    readonly property string pendingConflictPath: searchNav.pendingConflictPath
    readonly property string pendingConflictTargetKind: searchNav.pendingConflictTargetKind
    readonly property bool globalSearchVisible: searchNav.globalSearchVisible
    readonly property var globalSearchContext: searchNav.globalSearchContext
    readonly property var pendingSearchReveal: searchNav.pendingSearchReveal
    readonly property var pendingStarmapSearchTarget: searchNav.pendingStarmapSearchTarget
    readonly property var pendingAnnotationMapTarget: searchNav.pendingAnnotationMapTarget
    readonly property var pendingAnnotationChapter: searchNav.pendingAnnotationChapter
    readonly property int searchNavigationSerial: searchNav.searchNavigationSerial

    function projectTitleById(projectId) { return searchNav.projectTitleById(projectId) }
    function syncConflictLabel(projectId, path, index) { return searchNav.syncConflictLabel(projectId, path, index) }
    function applyPendingConflictPath() { return searchNav.applyPendingConflictPath() }
    function openGlobalSearch(context) { return searchNav.openGlobalSearch(context) }
    function searchTargetExists(result) { return searchNav.searchTargetExists(result) }
    function searchPathTail(path) { return searchNav.searchPathTail(path) }
    function currentWorkspaceGeneration() { return searchNav.currentWorkspaceGeneration() }
    function invalidateSearchNavigation() { return searchNav.invalidateSearchNavigation() }
    function cancelPendingSearchNavigation(message) { return searchNav.cancelPendingSearchNavigation(message) }
    function schedulePendingSearchReveal(pId, vId, cId, startByte, endByte, selectText) { return searchNav.schedulePendingSearchReveal(pId, vId, cId, startByte, endByte, selectText) }
    function applyPendingSearchReveal() { return searchNav.applyPendingSearchReveal() }
    function handleWritingWorkspaceReady() { return searchNav.handleWritingWorkspaceReady() }
    function handleSearchChapterLoaded(pId, vId, cId) { return searchNav.handleSearchChapterLoaded(pId, vId, cId) }
    function handleSearchChapterLoadFailed(pId, vId, cId, reason) { return searchNav.handleSearchChapterLoadFailed(pId, vId, cId, reason) }
    function schedulePendingStarmapSearchTarget(target) { return searchNav.schedulePendingStarmapSearchTarget(target) }
    function applyPendingStarmapSearchTarget() { return searchNav.applyPendingStarmapSearchTarget() }
    function openRootStarmapTarget(id, title) { return searchNav.openRootStarmapTarget(id, title) }
    function exitWritingToStarmapPage(starmapId, title) { return searchNav.exitWritingToStarmapPage(starmapId, title) }
    function revealAnnotationMapObject(owner, target) { return searchNav.revealAnnotationMapObject(owner, target) }
    function navigateAnnotationTarget(target) { return searchNav.navigateAnnotationTarget(target) }
    function findAnnotationStarmapOwner(projectId, kind, objectId) { return searchNav.findAnnotationStarmapOwner(projectId, kind, objectId) }
    function findAnnotationNodeAssetInstance(nodes, objectId) { return searchNav.findAnnotationNodeAssetInstance(nodes, objectId) }
    function applyPendingAnnotationMapTarget() { return searchNav.applyPendingAnnotationMapTarget() }
    function applyPendingAnnotationChapter() { return searchNav.applyPendingAnnotationChapter() }
    function handleStarmapSceneReady(starmapId, routeKey) { return searchNav.handleStarmapSceneReady(starmapId, routeKey) }
    function flushStarmapBeforeRouteChange() { return searchNav.flushStarmapBeforeRouteChange() }
    function navigateToSearchResult(result) { return searchNav.navigateToSearchResult(result) }
    function performSearchNavigation(result, target) { return searchNav.performSearchNavigation(result, target) }
    function openConflictInProject(targetKind, projectId, path) { return searchNav.openConflictInProject(targetKind, projectId, path) }
    function openSyncDialog() { return searchNav.openSyncDialog() }

    property alias appState: appController.appState
    readonly property bool rootHasWorkspace: workspaceBackend !== null && workspaceBackend.has_workspace === true
    readonly property string desktopTopBarMode: appController.inWriting
        ? "writing"
        : (appController.inStarmap ? "starmap" : "hub")
    // Issue #1014：页面 key 由当前页面 / Hub tab 决定；顶栏和页面共用同一 key。
    readonly property string desktopPageKey: desktopTopBarMode === "writing"
        ? "writing"
        : (desktopTopBarMode === "starmap"
           ? "starmap.workspace"
           : desktopLayout.hubPageKey(appController.hubTab))
    readonly property bool topBarCollapsed: desktopLayout.isCollapsed("writing", "topBar")
    // 顶栏显隐走高度/透明度过渡，不再瞬间切换 visible 让下方页面跳一下。
    readonly property bool desktopTopBarShown: rootHasWorkspace
        && !(window.desktopTopBarMode === "writing" && window.topBarCollapsed)
    property real desktopTopBarReveal: window.desktopTopBarShown ? 1 : 0
    Behavior on desktopTopBarReveal {
        NumberAnimation {
            duration: motion.paneMs
            easing.type: Easing.OutCubic
        }
    }

    property string previousEditorText: ""

    SystemPalette {
        id: systemPalette
        colorGroup: SystemPalette.Active
    }

    function colorLuminance(colorValue) {
        return 0.2126 * colorValue.r + 0.7152 * colorValue.g + 0.0722 * colorValue.b;
    }

    function systemPaletteIsDark() {
        return colorLuminance(systemPalette.window) < colorLuminance(systemPalette.windowText);
    }

    function systemThemeIsDark() {
        // Issue #912：以实际显示的 KDE/Breeze 调色板为准。Qt.styleHints.colorScheme
        // 在部分 KDE 环境拿不到或与 Breeze 实际渲染不一致，会让「跟随系统」与
        // 壳层/纸张显示脱节。这里直接用 Kirigami.Theme 底色与文字色亮度对比。
        return kdePaletteIsDark;
    }

    function syncVisibleSystemTheme() {
        // Issue #912：仅在「跟随系统」时把实际显示的 KDE/Breeze 调色板深浅回写为
        // system_is_dark。显式深色/浅色经 KDE ColorScheme 入口切换的是应用配色，
        // Kirigami.Theme 反映的是应用选择而非桌面系统，回写会污染真实系统深浅。
        if (themeController && themeController.appearance_mode === "system") {
            themeController.set_system_is_dark(window.kdePaletteIsDark);
        }
    }

    function logThemeDiagnostics(event, snapshot) {
        // Issue #709 评论 issue-body-709: 主题诊断只读 ThemeController runtime state
        // 和 designTokens，不再读旧 appState.settings.themeMode、Qt.styleHints.colorScheme、
        // systemPaletteIsDark()。这些不再是主题诊断的权威来源。同一条诊断写出
        // appearance_mode/is_dark/color_source/选中 theme id/最终
        // primary/surface/on_surface/on_surface_variant/editorText。
        // Issue #736 评论 5778543593 修改2: 当传入 snapshot 时（onThemeApplied 调用），
        // 直接用 snapshot 的字段记录诊断，不经过第二轮 QML binding（Qt 不保证 binding
        // 求值顺序，诊断可能读到上一份值）。未传入 snapshot 时（其他调用点如
        // "system_color_scheme_changed"/"startup"），继续用 designTokens 派生 property。
        if (appBackend === null || !appBackend.log_qml) return;
        var tc = themeController;
        var primaryVal, surfaceVal, onSurfaceVal, onSurfaceVariantVal, editorTextVal;
        if (snapshot) {
            primaryVal = snapshot.primary;
            surfaceVal = snapshot.surface;
            onSurfaceVal = snapshot.on_surface;
            onSurfaceVariantVal = snapshot.on_surface_variant;
            editorTextVal = snapshot.editor_text;
        } else {
            primaryVal = designTokens.primary;
            surfaceVal = designTokens.surface;
            onSurfaceVal = designTokens.onSurface;
            onSurfaceVariantVal = designTokens.onSurfaceVariant;
            editorTextVal = designTokens.editorText;
        }
        appBackend.log_qml("info", "theme", event,
                        "appearance_mode=" + (tc ? tc.appearance_mode : "<null>")
                        + " is_dark=" + (tc ? tc.is_dark : "<null>")
                        + " color_source=" + (tc ? tc.color_source : "<null>")
                        + " builtin_theme_id=" + (tc ? tc.selected_builtin_theme_id : "<null>")
                        // Issue #912：把实际显示来源也写进同一条诊断——snapshot 的
                        // is_dark/editor_background（theme_applied 时）与当前 Breeze
                        // 壳层底色，便于核对壳层与纸张是否闭合。仍是每次主题变化一行。
                        + " snapshot_is_dark=" + (snapshot ? snapshot.is_dark : "<none>")
                        + " snapshot_editor_background=" + (snapshot ? snapshot.editor_background : "<none>")
                        + " kde_background=" + Kirigami.Theme.backgroundColor
                        + " primary=" + primaryVal
                        + " surface=" + surfaceVal
                        + " on_surface=" + onSurfaceVal
                        + " on_surface_variant=" + onSurfaceVariantVal
                        + " editorText=" + editorTextVal);
    }

    // Design tokens
    DesignTokens {
        id: designTokens
        // Issue #721: 颜色直接读 themeControllerRef.*_hex，不再从 themeStateJson 解析。
        // Issue #721 评论 5747140241: 属性名用 themeControllerRef，右侧 themeController 是
        // QQmlContext 注入对象。若属性名也叫 themeController，QML 绑定作用域（接收对象自身）
        // 会让右侧裸 themeController 遮蔽 QQmlContext 注入对象，自绑定保持 null，颜色链全走
        // fallback。属性名与注入名不同名后右侧明确拿外部注入对象。
        // themeStateJson 保留做 DesignTokens 输入，诊断改监听 themeApplied 信号，不参与颜色计算。
        themeControllerRef: themeController
        // Issue #702: 根 DesignTokens 只绑定 themeStateJson 这一份完整主题状态。
        // themeController 把 is_dark 和最终 ThemeColorScheme 打包成
        // {"is_dark": bool, "scheme": <object>} 一次性发布，QML 侧从同一份
        // JSON 解析 isDark 和 scheme，彻底消除 isDark 已是 true 但 scheme
        // 还是上一套浅色值的中间状态。不再分开绑定 is_dark 和
        // resolved_scheme_json 两个可能不同步的属性。
        themeStateJson: themeController !== null ? themeController.theme_state_json : ""
    }

    // 全局选中文字样式跟随根 DesignTokens 的主色，编辑器与 QML 文本控件共用。
    Binding {
        target: SelectionStyle
        property: "tint"
        value: designTokens.primary
    }

    Connections {
        target: designTokens
        function onIsDarkChanged() {
            // Issue #668 评论 5646458592 问题 2: 删除 effective isDark 反写
            // themeController.set_system_is_dark 的逻辑。isDark 现在直接读
            // themeController.is_dark，反写会形成循环依赖。system_is_dark
            // 只由真实系统 colorScheme 变化（onColorSchemeChanged）和启动时
            // （Component.onCompleted）写入。
            if (appBackend) {
                appBackend.apply_window_dark_mode(designTokens.isDark);
            }
        }
        // Issue #736 评论 5777408243 问题2 / 5778543593 修改2: 主题诊断改为监听
        // DesignTokens 的 themeApplied 信号。themeApplied 在 applyThemeState() 完成
        // resolvedTheme 整体替换后发出，携带这份已发布的最终 token snapshot。
        // Issue #736 评论 5778543593 修改2: onThemeApplied(snapshot) 直接用 snapshot
        // 记录诊断，不经过第二轮 QML binding（Qt 不保证 binding 求值顺序，诊断可能
        // 读到上一份值）。
        function onThemeApplied(snapshot) {
            window.logThemeDiagnostics("theme_applied", snapshot);
        }
    }

    Connections {
        target: syncBackend
        function onSync_action_completed() {
            window.refreshManualSyncFeedback()
            if (settingsBackend) settingsBackend.refresh_theme_data()
            // Issue #724 评论 5750911834 问题 3: 改用 reload_from_backend_if_changed()
            // 避免重复 resolve。同步完成后主题输入可能未变，跳过 resolve。
            if (themeController) themeController.reload_from_backend_if_changed()
            // Issue #1058 复审：同步运行期间收到的 startup/handoff 请求不直接丢弃。
            // 旧任务结束后在这里重新走 QML 保存屏障（maybeStartAutoSync → preSyncBarrier）
            // 再发起——不在 Rust 完成回调里直接启动而跳过保存屏障。
            if (syncBackend && syncBackend.take_pending_handoff()) {
                window.logAutoSyncEvent("info", "auto_sync_handoff_followup",
                                        "reason=after_running_sync")
                Qt.callLater(function() {
                    window.maybeStartAutoSync("handoff")
                })
            }
        }
        // Issue #754 评论 5814866116 改动1: 同步真正修改/重新加载了当前工作区内容时，
        // 由 SyncBackend::sync_content_applied 触发正文/树刷新。
        // onSync_action_completed 只处理同步状态/主题相关刷新，不无条件重载正文。
        // Issue #754 评论 5815901258: 用 refreshStateImmediate 立即拿到最新 appState，
        // 再用 reconcileActiveChapter 以权威 appState.selected 收口编辑器——同步删除当前
        // 章节/分卷/作品时编辑器退回"请选择或新建章节"，不再残留已删除正文。
        function onSync_content_applied() {
            appController.refreshStateImmediate(qsTr("刷新工作区内容失败"));

            if (appController.inWriting && writingWorkspaceLoader.item) {
                var rawChanges = ""
                try { rawChanges = syncBackend.sync_chapter_changes_json || "" } catch (e) { rawChanges = "" }
                var chapterChanges = []
                try { chapterChanges = rawChanges ? JSON.parse(rawChanges) : [] } catch (e) { chapterChanges = [] }
                writingWorkspaceLoader.item.reconcileActiveChapter(
                    appController.appState && appController.appState.selected
                        ? appController.appState.selected
                        : null,
                    chapterChanges
                );
            }
        }
        function onSync_status_changed() {
            window.refreshManualSyncFeedback()
        }
        // Issue #983：保存配置/重新加载配置后立即重新检查一次到期条件。
        // 用 callLater 等本轮配置通知结束再启动，避免与设置页保存流程重入。
        // Issue #1058：配置变化不是启动/交接，仍按 timer 语义只检查间隔。
        function onSync_config_changed() {
            Qt.callLater(function() {
                window.maybeStartAutoSync("config_changed")
            })
        }
    }

    // Issue #912：只有当实际显示的 KDE/Breeze 调色板深浅变化时才写入
    // system_is_dark，取代原来监听 Qt.styleHints.colorSchemeChanged 的做法
    // （该系统信号在本环境可能与 Breeze 实际渲染不一致，导致跟随系统模式
    // 与壳层/纸张显示脱节）。这是 system_is_dark 的两个写入点之一
    // （另一个是 Component.onCompleted 启动时）。
    //
    // 仅「跟随系统」时回写：显式深色/浅色会通过 KDE ColorScheme 入口切换应用
    // 配色方案，此时 Kirigami.Theme 反映的是应用选择而非桌面系统，回写会污染
    // 真实的系统深浅（例如手动深色后切回跟随系统时得到错误的深色）。
    //
    // 延迟到本轮属性通知结束后执行：set_appearance_mode() 里的 sync_kde_color_scheme()
    // 会先 activateScheme 再发 scheme_changed，色板可能在 QML 还持有旧的
    // appearance_mode 绑定值时先变化。立即回写会把刚切换的应用色板误记成系统色板。
    // Qt.callLater 在 QML 引擎返回事件循环后调用，多次排队自动合并。
    onKdePaletteIsDarkChanged: {
        Qt.callLater(window.syncVisibleSystemTheme)
        window.logThemeDiagnostics("kde_palette_changed");
    }

    AppController {
        id: appController
        backend: workspaceBackend
        appBackendRef: appBackend
        onErrorRaised: function(message) {
            errorDialog.message = message;
            errorDialog.open();
        }
    }

    ProjectController {
        id: projectController
        projectBackendRef: projectBackend
        appController: appController
    }

    StarMapController {
        id: globalStarMapController
        readWorkspaceGeneration: window.currentWorkspaceGeneration
        starmapBackendRef: starmapBackend
        appController: appController
    }

    Component.onCompleted: {
        // 启动守卫：确保 DesignTokens 已初始化
        if (!designTokens) {
            console.error("[STARTUP GUARD] designTokens is null!")
        }
        // 窗口尺寸要从本地 DesktopSettings 恢复；工作区打开前的这次加载只读
        // 平台本地设置（XDG 配置文件），不依赖工作区数据根，因此可以在
        // applyInitialWindowSize() 之前执行，避免首帧先按 70% 显示再跳尺寸。
        if (settingsBackend)
            settingsBackend.load_local_settings()
        window.verifyBackendRuntime();
        window.debugLog("app", "qml_completed", "QML components fully loaded");
        // Issue #668 评论 5646458592 问题 2: 启动时把真实系统 colorScheme
        // 写给 ThemeController，作为 system_is_dark 的唯一写入点之一。
        // themeController 内部根据 appearance_mode（dark/light/system）决定
        // 是否使用 system_is_dark，QML 不再自算 isDark。
        if (themeController) {
            themeController.set_system_is_dark(window.systemThemeIsDark());
        }
        window.logThemeDiagnostics("startup");
        if (appBackend) {
            appBackend.apply_window_dark_mode(designTokens.isDark);
        }
        // Issue #1047 复审：写作 → Hub / 作品 → 星图 / 关闭工作区都经由
        // AppController 的路由函数；在 Loader 卸载前由仍存活的 EditorViewport
        // 即时抓取视口快照，不依赖 700ms 节流缓存。
        appController.beforeLeaveWriting = function() {
            var workspace = writingWorkspaceLoader.item;
            if (workspace) {
                workspace.saveActiveViewState();
                // Issue #1062 1.3：卸载前用仍存活的编辑器把最新正文 force
                // 写进可恢复草稿；路由切换不等 durable 保存。
                if (workspace.flushActiveChapterDraft)
                    workspace.flushActiveChapterDraft();
            }
        };
        appController.restoreWorkspace();
        // 启动时同步一次真实前台状态，避免窗口已经 active 却不触发 onActiveChanged。
        window.syncWritingSessionLifecycle();
        // Issue #696 评论 5696993601: 无工作区时 load_app_theme_mode() 已在
        // try_restore_last_workspace 内部执行完毕，这里发布一次
        // themeController.reload() 作为无工作区 fallback 路径的主题收口点。
        // 有工作区时由 onWorkspace_opened 收口，此处不重复触发。
        Qt.callLater(function() {
            if (!window.rootHasWorkspace && themeController) {
                themeController.reload();
            }
        });
    }

    WindowCloseController {
        id: windowClose
        windowRef: window
        appControllerRef: appController
        starmapBackendRef: starmapBackend
        writingWorkspaceLoaderRef: writingWorkspaceLoader
        editorBackendRef: editorBackend
        settingsBackendRef: settingsBackend
        syncUiRef: syncUi
    }
    onClosing: function(close) {
        windowClose.handleClosing(close)
    }

    // ── Debounced settings save Timer ──
    // settingsBackend.save_requested 信号触发后，延迟 300ms 执行实际保存
    Timer {
        id: settingsDebounceSaveTimer
        interval: 300
        repeat: false
        onTriggered: {
            if (settingsBackend) {
                settingsBackend.do_save_local_settings();
            }
        }
    }

    Connections {
        target: settingsBackend
        function onSave_requested() {
            settingsDebounceSaveTimer.restart();
        }
    }

    Connections {
        target: projectBackend
        function onProjects_reloaded() {
            appController.refreshState(qsTr("刷新作品列表失败"));
        }
        function onSelected_item_changed() {
            appController.refreshSelectionState(qsTr("刷新当前选择失败"))
            if (appController.inWriting)
                appController.saveNavigationState()
        }
    }

    Connections {
        target: workspaceBackend
        function onWorkspace_state_changed() {
            appController.refreshState(qsTr("刷新工作区状态失败"));
        }
        function onWorkspace_opened() {
            // Issue #696 评论 5696993601: 工作区恢复完成、
            // AppBackend::load_local_settings() 已执行后，立即调用一次
            // themeController.reload() 发布首次有效 scheme。不再等设置页
            // onOpened 重新 load_local_settings 触发 settings_changed 才切换。
            if (themeController) {
                themeController.reload();
            }
            // Issue #983：工作区已成功打开且同步配置已加载，立即检查一次是否到期。
            // Issue #1058：首次打开用 startup 触发，只绕过间隔条件主动拉一次远端，
            // 避免切设备后继续显示旧内容；配置/工作区/single-flight 判断不变。
            Qt.callLater(function() {
                window.maybeStartAutoSync("startup")
            })
        }
        function onWorkspace_content_changed() {
            appController.refreshState(qsTr("刷新工作区内容失败"));
        }
    }

    Connections {
        target: editorBackend
        function onClear_editor() {
            if (writingWorkspaceLoader.item) {
                writingWorkspaceLoader.item.previousEditorText = "";
            }
        }
    }

    Connections {
        target: settingsBackend
        function onSettings_changed() {
            appController.refreshState(qsTr("刷新设置失败"));
            // Issue #668 评论 5646458592 问题 2: 设置变更（如切换主题/配色/
            // appearance_mode）后调用 themeController.reload()，让
            // themeController 重新解析主题并发出 scheme_changed，使
            // DesignTokens.isDark / resolvedSchemeJson 等跟随更新。
            // 不再只 refreshState 而漏掉主题重载，导致 light/dark、isDark、
            // editorText 不同步。
            // Issue #724 评论 5750911834 问题 3: 改用 reload_from_backend_if_changed()
            // 避免重复 resolve。设置变更可能不涉及主题输入（如字体大小），
            // 此时跳过 resolve，避免 574 次 theme.resolve 和 light/dark 混合状态。
            if (themeController) {
                themeController.reload_from_backend_if_changed();
            }
        }
    }

    // === Main Content ===
    // Issue #977：全窗口只剩这一条 DesktopTopBar。三个工作区 Loader 都放在
    // workspaceBody 里，只负责顶栏底线以下的内容和交互，不再各自画顶栏。
    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        DesktopTopBar {
            Layout.fillWidth: true
            // 高度/透明度由 desktopTopBarReveal 驱动，展开/收起时下方页面顺势移动；
            // 完全收起后再移出布局，避免隐藏项仍占 0 以外的高度。
            Layout.preferredHeight: window.desktopTopBarReveal * implicitHeight
            visible: window.desktopTopBarShown || window.desktopTopBarReveal > 0.001
            opacity: window.desktopTopBarReveal
            clip: true
            mode: window.desktopTopBarMode
            pageKey: window.desktopPageKey
            layoutState: desktopLayout
            settingsRanges: window.settingsRanges
            dt: designTokens
            appState: window.appState
            handdrawnBackend: settingsBackend
            starmapTitle: appController.starmapTitle
            starmapFocusIsRoot: starmapWorkspaceLoader.item
                && starmapWorkspaceLoader.item.focusIsRoot !== undefined
                ? starmapWorkspaceLoader.item.focusIsRoot : true
            currentFontSize: settingsBackend ? settingsBackend.setting_font_size : 16
            currentLineSpacing: settingsBackend ? settingsBackend.setting_line_spacing : 1.5
            firstLineIndent: settingsBackend ? settingsBackend.setting_auto_indent_enabled : false
            saveStatus: writingWorkspaceLoader.item
                ? writingWorkspaceLoader.item.saveStatus : ""

            onBackRequested: {
                if (window.desktopTopBarMode === "writing") {
                    // 离开写作区前的视口保存由 AppController.openHub → beforeLeaveWriting 完成。
                    appController.openHub(0);
                    window.debugLog("workspace", "exit_writing_mode", "");
                } else if (window.desktopTopBarMode === "starmap"
                           && starmapWorkspaceLoader.item) {
                    starmapWorkspaceLoader.item.navigateBack();
                }
            }
            onUndoRequested: {
                var ws = writingWorkspaceLoader.item;
                if (ws) ws.undoActiveEditor();
            }
            onRedoRequested: {
                var ws = writingWorkspaceLoader.item;
                if (ws) ws.redoActiveEditor();
            }
            onFontSizeChanged: function(size) {
                var ws = writingWorkspaceLoader.item;
                if (ws) ws.setWritingFontSize(size);
            }
            onLineSpacingChanged: function(spacing) {
                var ws = writingWorkspaceLoader.item;
                if (ws) ws.setWritingLineSpacing(spacing);
            }
            onFirstLineIndentToggled: {
                var ws = writingWorkspaceLoader.item;
                if (ws) ws.toggleWritingFirstLineIndent();
            }
            onFormatOneClick: {
                var ws = writingWorkspaceLoader.item;
                if (ws) ws.formatActiveEditor();
            }
            onRequestSync: window.requestManualSync(window.desktopTopBarMode)
            onRequestSearch: window.openGlobalSearch({})
            onOpenSettings: window.openSettingsDialog()
        }

        Item {
            id: workspaceBody
            Layout.fillWidth: true
            Layout.fillHeight: true

            // Issue #1014：顶栏折叠箭头属于应用壳层，浮在写作区顶部，不占布局高度。
            // 顶栏收起后同一位置成为贴边恢复入口；返回作品列表仍由顶栏 go-previous 负责。
            PaneFoldButton {
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.top: parent.top
                anchors.topMargin: Kirigami.Units.smallSpacing
                z: 100
                visible: rootHasWorkspace && window.desktopTopBarMode === "writing"
                dt: designTokens
                glyph: window.topBarCollapsed ? "\u2303" : "\u2304"
                onTriggered: desktopLayout.toggleCollapsed("writing", "topBar")
            }

        // StarMapWorkspace: shown when in starmap editor mode
        Loader {
            id: starmapWorkspaceLoader
            anchors.fill: parent
            active: rootHasWorkspace && appController.inStarmap
            // 页面进入时淡入并轻微上移，避免路由切换生硬跳变。
            property real entryReveal: 0
            opacity: entryReveal
            transform: Translate { y: (1 - starmapWorkspaceLoader.entryReveal) * 12 }
            Behavior on entryReveal {
                NumberAnimation { duration: motion.dialogMs; easing.type: Easing.OutCubic }
            }
            onLoaded: entryReveal = 1
            onActiveChanged: {
                if (!active)
                    entryReveal = 0
            }
            sourceComponent: StarMapWorkspace {
                dt: designTokens
                workspaceGeneration: window.currentWorkspaceGeneration()
                layoutState: desktopLayout
                pageKey: "starmap.workspace"
                starmapBackendRef: starmapBackend
                globalLibraryModelRef: starmapGlobalLibraryModel
                projectLibraryModelRef: starmapProjectLibraryModel
                treeBackendRef: starmapTreeBackend
                annotationBackendRef: annotationBackend
                searchBackendRef: searchBackend
                aiAvailable: settingsBackend.ai_available
                aiEnabled: settingsBackend.ai_enabled
                // Issue #1016：星图与写作共用同一 AI 会话；未绑定作品的根星图
                // 用星图身份作为会话上下文 key。
                agentCliBackendRef: agentCliBackend
                agentRuntimeBackendRef: agentRuntimeBackend
                workspaceProjectId: appController.writingProjectId !== ""
                    ? appController.writingProjectId
                    : (appController.starmapId !== "" ? "starmap:" + appController.starmapId : "")
                workspaceProjectTitle: appController.writingProjectTitle !== ""
                    ? appController.writingProjectTitle : appController.starmapTitle
                starmapId: appController.starmapId
                starmapTitle: appController.starmapTitle
                appState: window.appState
                onBackClicked: {
                    // Issue #801: Workspace 自己已处理层级返回，只有根星图时才退到 Hub
                    appController.openHub(1);
                }
                onRootStarmapNavigated: function(starmapId) {
                    // 素材定位已切换根画布；壳层跟进以保存真实的重启位置。
                    var envelope = appController.parseJson(starmapBackend.get_starmap_json(starmapId),
                                                           qsTr("无法读取星图目标"))
                    var meta = envelope && envelope.success === true ? envelope.data : null
                    appController.openRootStarmap(starmapId, meta ? meta.title : qsTr("星图"))
                }
                onRootStarmapTitleUpdated: function(starmapId, title) {
                    if (appController.starmapId === starmapId)
                        appController.updateStarmapTitle(title)
                }
                // Issue #790 评论 5875963057: 顶栏收口后的同步/搜索/设置入口
                onRequestSync: {
                    window.requestManualSync("starmap")
                }
                onRequestSearch: {
                    window.openGlobalSearch({});
                }
                onOpenSettings: {
                    window.openSettingsDialog();
                }
                onSceneGeometryReady: function(starmapId, routeKey) {
                    window.handleStarmapSceneReady(starmapId, routeKey)
                }
                onAnnotationTargetRequested: function(target) {
                    window.navigateAnnotationTarget(target)
                }
            }
        }

        // CreativeHub: shown when workspace open and not in writing mode
        Loader {
            id: creativeHubLoader
            anchors.fill: parent
            active: rootHasWorkspace && appController.route === "hub"
            property real entryReveal: 0
            opacity: entryReveal
            transform: Translate { y: (1 - creativeHubLoader.entryReveal) * 12 }
            Behavior on entryReveal {
                NumberAnimation { duration: motion.dialogMs; easing.type: Easing.OutCubic }
            }
            onLoaded: entryReveal = 1
            onActiveChanged: {
                if (!active)
                    entryReveal = 0
            }
            sourceComponent: CreativeHub {
                handdrawnBackend: settingsBackend
                dt: designTokens
                layoutState: desktopLayout
                projectBackendRef: projectBackend
            editorBackendRef: editorBackend
                starmapBackendRef: starmapBackend
                annotationBackendRef: annotationBackend
                starMapController: globalStarMapController
                // Issue #796 评论 5886483653: 传 appControllerRef，Hub tab 由 hubTab 驱动。
                appControllerRef: appController
                appState: window.appState
                tree: window.appState.tree || []
                deletingProjects: confirmDialog.deletingProjects
                aiCapable: settingsBackend.ai_available
                aiEnabled: settingsBackend.ai_enabled

                onOpenStarmapWorkspace: function(smId, smTitle) {
                    // Issue #796 评论 5887280405: 从 Hub 星图列表点卡片进入根星图，清空栈。
                    appController.openRootStarmap(smId, smTitle);
                }

                onOpenProject: function(projectId, projectTitle) {
                    appController.openWriting(projectId, projectTitle);
                    window.debugLog("workspace", "enter_writing_mode", "projectId=" + projectId);
                }

                onCreateProject: {
                    window.debugLog("project", "create_project_dialog_open", "");
                    createProjectDialog.open();
                }

                onRenameProjectRequested: function(projectId, title) {
                    projectController.renameProject(projectId, title);
                }

                onDeleteProjectsRequested: function(projects) {
                    confirmDialog.actionType = "delete_project_selection";
                    confirmDialog.contextData = { projects: projects, workspaceGeneration: window.currentWorkspaceGeneration() };
                    confirmDialog.open();
                }

                onOpenSettings: {
                    window.debugLog("settings", "settings_dialog_open", "");
                    window.openSettingsDialog();
                }

                onRequestSync: {
                    window.requestManualSync("hub")
                }

                onRequestSearch: {
                    window.openGlobalSearch({});
                }

                onReferenceTargetRequested: function(target) {
                    window.navigateAnnotationTarget(target)
                }
            }
        }

        // WritingWorkspace: shown when in writing mode
        Loader {
            id: writingWorkspaceLoader
            anchors.fill: parent
            active: rootHasWorkspace && appController.inWriting
            property real entryReveal: 0
            opacity: entryReveal
            transform: Translate { y: (1 - writingWorkspaceLoader.entryReveal) * 12 }
            Behavior on entryReveal {
                NumberAnimation { duration: motion.dialogMs; easing.type: Easing.OutCubic }
            }
            onActiveChanged: {
                if (!active)
                    entryReveal = 0
            }
            // Issue #762 评论 5826175490 第 4 点：作品从全局冲突入口打开时，
            // Loader 到这里才有 item，补交待选中的冲突路径。
            onLoaded: {
                window.applyPendingConflictPath()
                entryReveal = 1
            }
            sourceComponent: WritingWorkspace {
                dt: designTokens
                layoutState: desktopLayout
                pageKey: "writing"
                projectBackendRef: projectBackend
                editorBackendRef: editorBackend
                // Issue #933：设置/导航后端显式交给写作区，不再由子页面读全局 context property。
                settingsBackendRef: settingsBackend
                workspaceBackendRef: workspaceBackend
                // Issue #835：透传星图后端给 WritingWorkspace，再由它透传给 RightDrawer。
                starmapBackendRef: starmapBackend
                // Issue #1074：写作区右栏内嵌 StarMapWorkspace 的三个 required 依赖，
                // 沿用独立星图入口已有的全局库 / 作品库模型与导航树后端，不再实例化第二份。
                globalLibraryModelRef: starmapGlobalLibraryModel
                projectLibraryModelRef: starmapProjectLibraryModel
                treeBackendRef: starmapTreeBackend
                // Issue #835 评论 6019713847: 透传真实 StarMapController，RightDrawer 里
                // StarMapPage 据此调 listStarmaps() 读真实根星图，不用写死卡片占位。
                starMapControllerRef: globalStarMapController
                // Issue #709 评论 issue-body-709: 传入 themeController 使
                // EditorController.logRenderColorProbe 能读取 runtime state。
                themeController: themeController
                appState: window.appState
                annotationBackendRef: annotationBackend
                // Issue #1064：纠错 60s 周期只在前台活动章节计时；退后台/最小化停止。
                applicationForeground: window.writingSessionForeground
                searchBackendRef: searchBackend
                aiAvailable: settingsBackend.ai_available
                aiEnabled: settingsBackend.ai_enabled
                // Issue #1014：写作栏 AI 面板与设置页共享 Agent CLI 清单/选择。
                agentCliBackendRef: agentCliBackend
                // Issue #1016：撰写页与星图共用同一个 Agent 会话运行时。
                agentRuntimeBackendRef: agentRuntimeBackend
                tree: window.appState.tree || []
                workspaceProjectId: appController.writingProjectId
                // Issue #757 评论 5818193510 第 5 点：传入 syncBackend 给 WritingWorkspace，
                // 用于监听同步完成信号并在冲突产生时打开临时冲突侧栏。
                syncBackendRef: syncBackend
                // Issue #770 评论 5842877986: 作品切到位后发 projectReady，
                // main.qml 据此消费 pendingConflictPath（项目 id 匹配才消费）。
                onProjectReady: {
                    window.applyPendingConflictPath()
                    window.handleWritingWorkspaceReady()
                    window.applyPendingAnnotationChapter()
                }
                onChapterLoaded: function(projectId, volumeId, chapterId) {
                    window.handleSearchChapterLoaded(projectId, volumeId, chapterId)
                    var pendingAnnotation = window.pendingAnnotationChapter
                    if (pendingAnnotation
                            && pendingAnnotation.projectId === projectId
                            && pendingAnnotation.chapterId === chapterId) {
                        if (pendingAnnotation.startByte !== undefined
                                && pendingAnnotation.endByte !== undefined
                                && !writingWorkspaceLoader.item.requestSearchReveal(
                                    pendingAnnotation.projectId, pendingAnnotation.volumeId,
                                    pendingAnnotation.chapterId, pendingAnnotation.startByte,
                                    pendingAnnotation.endByte)) {
                            errorDialog.message = qsTr("无法定位正文锚点范围")
                            errorDialog.open()
                        }
                        searchNav.pendingAnnotationChapter = null
                    }
                }
                onChapterLoadFailed: function(projectId, volumeId, chapterId, reason) {
                    window.handleSearchChapterLoadFailed(projectId, volumeId, chapterId, reason)
                    if (window.pendingAnnotationChapter
                            && window.pendingAnnotationChapter.projectId === projectId
                            && window.pendingAnnotationChapter.chapterId === chapterId) {
                        searchNav.pendingAnnotationChapter = null
                        errorDialog.message = qsTr("无法打开链接目标章节：%1").arg(String(reason || ""))
                        errorDialog.open()
                    }
                }
                onChapterNavigationReorderFailed: function(messageKey) {
                    appController.emitError(qsTr("调整目录顺序失败：%1")
                                            .arg(appController.resolveMessageKey(messageKey)))
                }
                onAnnotationTargetRequested: function(target) {
                    window.navigateAnnotationTarget(target)
                }
                onExitToStarmapPageRequested: function(starmapId, title) {
                    window.exitWritingToStarmapPage(starmapId, title)
                }

                onBackToProjects: {
                    // Issue #796 评论 5886483653: 从写作区返回仍回 openHub(0)（作品页）。
                    // 视口保存由 openHub → beforeLeaveWriting 完成。
                    appController.openHub(0);
                    window.debugLog("workspace", "exit_writing_mode", "");
                }

                onOpenSettings: {
                    window.openSettingsDialog();
                }

                // Issue #790 评论 5875963057: 顶栏收口后的同步/搜索入口
                onRequestSync: {
                    window.requestManualSync("writing")
                }
                onRequestSearch: {
                    window.openGlobalSearch({});
                }


                onCreateVolumeRequested: function(projectId) {
                    inputDialog.actionType = "volume";
                    inputDialog.projectId = projectId;
                    inputDialog.volumeId = "";
                    inputDialog.dialogTitle = qsTr("新建卷");
                    inputDialog.defaultText = "";
                    inputDialog.open();
                }

                onCreateChapterRequested: function(projectId, volumeId) {
                    inputDialog.actionType = "chapter";
                    inputDialog.projectId = projectId;
                    inputDialog.volumeId = volumeId;
                    inputDialog.dialogTitle = qsTr("新建章节");
                    // 从树数据中统计当前卷的章节数量，生成默认标题
                    var chapterCount = 0;
                    var treeData = window.appState ? (window.appState.tree || []) : [];
                    for (var i = 0; i < treeData.length; i++) {
                        if (treeData[i].type === "chapter" && treeData[i].volumeId === volumeId) {
                            chapterCount++;
                        }
                    }
                    inputDialog.defaultText = qsTr("第%1章").arg(chapterCount + 1);
                    inputDialog.open();
                }

                onRenameItemRequested: function(itemData) {
                    inputDialog.actionType = "rename_" + itemData.type;
                    inputDialog.projectId = itemData.projectId || "";
                    inputDialog.volumeId = itemData.volumeId || "";
                    inputDialog.chapterId = itemData.id || "";
                    inputDialog.dialogTitle = qsTr("重命名");
                    inputDialog.defaultText = itemData.title || "";
                    inputDialog.open();
                }

                onDeleteItemRequested: function(itemData) {
                    confirmDialog.actionType = "delete_" + itemData.type;
                    confirmDialog.contextData = {
                        projectId: itemData.projectId || "",
                        volumeId: itemData.volumeId || "",
                        chapterId: itemData.id || "",
                        title: itemData.title || ""
                    };
                    confirmDialog.open();
                }
            }
        }

        // EmptyWorkspace: loaded only when no workspace (Loader destroys on deactivate)
        Loader {
            id: emptyWorkspaceLoader
            anchors.fill: parent
            active: !rootHasWorkspace
            property real entryReveal: 0
            opacity: entryReveal
            transform: Translate { y: (1 - emptyWorkspaceLoader.entryReveal) * 12 }
            Behavior on entryReveal {
                NumberAnimation { duration: motion.dialogMs; easing.type: Easing.OutCubic }
            }
            onLoaded: entryReveal = 1
            onActiveChanged: {
                if (!active) entryReveal = 0
                window.debugLog("app", "empty_workspace_loader_active_changed", "active=" + active);
            }
            sourceComponent: EmptyWorkspace {
                workspaceBackendRef: workspaceBackend
                dt: designTokens
                onCreateWorkspaceWithPath: (path) => {
                    appController.createWorkspaceWithPath(path, false);
                }
                onOpenWorkspaceWithPath: (path) => {
                    appController.createWorkspaceWithPath(path, true);
                }
                onInitFromGithub: {
                    window.openSyncDialog()
                }

            }
        }
        }
    }

    // 非模态状态条：持续显示本轮同步的排队、运行或终态信息，不阻挡编辑区操作。
    SyncFeedbackBanner {
        id: manualSyncFeedbackBanner
        designTokensRef: designTokens
        motionRef: motion
        feedbackText: window.manualSyncFeedbackText
        feedbackVisible: window.manualSyncFeedbackVisible
        feedbackIsError: window.manualSyncFeedbackIsError
        operationId: window.manualSyncOperationId
        availableHeight: window.height
        onDismissRequested: syncUi.manualSyncFeedbackVisible = false
    }

    // === Dialogs ===
    CreateProjectDialog {
        id: createProjectDialog
        theme: designTokens
        onSubmitProject: function(title) {
            var trimmedTitle = title ? title.trim() : "";
            var isEmpty = (trimmedTitle === "");
            window.debugLog("project", "create_project_submit", "titleLength=" + (title ? title.length : 0) + ", isEmpty=" + isEmpty);
            if (projectController.createProject(title)) {
                createProjectDialog.close();
            }
        }
    }

    // Issue #900: 用 KDE Controls 标准 Dialog 替换手绘背景与按钮，交由 Breeze 样式渲染。
    MotionDialog {
        id: confirmDialog
        property string actionType: ""
        property var contextData: ({})
        property bool deletingProjects: false
        property bool projectDeletionStopped: false

        closePolicy: deletingProjects ? Popup.NoAutoClose : Popup.CloseOnEscape
        onClosed: {
            deleteProjectStep.stop()
            deletingProjects = false
            projectDeletionStopped = false
        }

        Timer {
            id: deleteProjectStep
            interval: 16
            property var pendingIds: []
            property int next: 0
            property int completed: 0
            onTriggered: {
                const projectId = pendingIds[next++];
                if (!creativeHubLoader.active || window.currentWorkspaceGeneration() !== confirmDialog.contextData.workspaceGeneration) {
                    confirmDialog.close();
                    return;
                }
                const current = (window.appState.tree || []).some(item => item.type === "project" && item.id === projectId);
                if (current) {
                    if (!projectController.deleteItem("delete_project", { projectId: projectId })) {
                        confirmDialog.deletingProjects = false;
                        confirmDialog.projectDeletionStopped = true;
                        return;
                    }
                    completed++;
                }
                if (next < pendingIds.length)
                    restart();
                else
                    confirmDialog.close();
            }
        }

        title: qsTr("确认删除")
        modal: true
        anchors.centerIn: Overlay.overlay
        width: 420

        Label {
            width: parent.width
            wrapMode: Text.Wrap
            text: {
                if (confirmDialog.deletingProjects)
                    return qsTr("正在删除（%1/%2）…").arg(deleteProjectStep.completed).arg(deleteProjectStep.pendingIds.length);
                if (confirmDialog.projectDeletionStopped)
                    return qsTr("批量删除已停止。已删除 %1 部作品，其余 %2 部未删除。")
                        .arg(deleteProjectStep.completed).arg(deleteProjectStep.pendingIds.length - deleteProjectStep.completed);
                if (confirmDialog.actionType === "delete_project_selection") {
                    const projects = confirmDialog.contextData.projects;
                    return projects.length === 1
                        ? qsTr("您确定要删除作品「%1」及其所有分卷、章节吗？").arg(projects[0].title || qsTr("未命名作品"))
                        : qsTr("您确定要删除所选的 %1 部作品及其所有分卷、章节吗？").arg(projects.length);
                }
                if (confirmDialog.actionType === "delete_project") return qsTr("您确定要删除作品「%1」及其所有分卷、章节吗？").arg(confirmDialog.contextData.title);
                if (confirmDialog.actionType === "delete_volume") return qsTr("您确定要删除分卷「%1」及包含的所有章节吗？").arg(confirmDialog.contextData.title);
                if (confirmDialog.actionType === "delete_chapter") return qsTr("您确定要删除章节「%1」吗？").arg(confirmDialog.contextData.title);
                return qsTr("确定要删除吗？");
            }
        }

        footer: DialogButtonBox {
            Button {
                text: confirmDialog.projectDeletionStopped ? qsTr("关闭") : qsTr("取消")
                enabled: !confirmDialog.deletingProjects
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
            Button {
                text: qsTr("删除")
                enabled: !confirmDialog.deletingProjects
                visible: !confirmDialog.projectDeletionStopped
                DialogButtonBox.buttonRole: DialogButtonBox.DestructiveRole
                palette.buttonText: Kirigami.Theme.negativeTextColor
                onClicked: {
                    if (confirmDialog.actionType === "delete_project_selection") {
                        deleteProjectStep.pendingIds = confirmDialog.contextData.projects.map(project => project.id);
                        deleteProjectStep.next = 0;
                        deleteProjectStep.completed = 0;
                        confirmDialog.deletingProjects = true;
                        deleteProjectStep.start();
                        return;
                    }
                    if (projectController.deleteItem(confirmDialog.actionType, confirmDialog.contextData)) {
                        confirmDialog.close();
                    }
                }
            }
        }
    }

    MotionDialog {
        id: errorDialog
        property string message: ""
        title: qsTr("提示")
        modal: true
        anchors.centerIn: Overlay.overlay
        width: 360
        standardButtons: Dialog.Ok

        Label {
            width: parent.width
            wrapMode: Text.Wrap
            text: errorDialog.message
        }
    }

    MotionDialog {
        id: annotationEntryDetailsDialog
        property var entry: null
        title: entry ? String(entry.canonicalName || qsTr("登记名称")) : qsTr("登记名称")
        modal: true
        anchors.centerIn: Overlay.overlay
        width: Math.min(460, window.width - 40)
        standardButtons: Dialog.Ok
        contentItem: ColumnLayout {
            spacing: Kirigami.Units.smallSpacing
            Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: qsTr("别名：%1").arg((annotationEntryDetailsDialog.entry
                    && annotationEntryDetailsDialog.entry.aliases
                    ? annotationEntryDetailsDialog.entry.aliases : []).join("、") || qsTr("无"))
            }
            Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: qsTr("已确认误写：%1").arg((annotationEntryDetailsDialog.entry
                    && annotationEntryDetailsDialog.entry.confirmedMisspellings
                    ? annotationEntryDetailsDialog.entry.confirmedMisspellings : []).join("、") || qsTr("无"))
            }
            Label {
                Layout.fillWidth: true
                text: annotationEntryDetailsDialog.entry
                    && annotationEntryDetailsDialog.entry.autoLinkEnabled
                    ? qsTr("正文中自动链接已开启") : qsTr("正文中自动链接已关闭")
            }
        }
    }

    Loader {
        id: settingsDialogLoader
        // Issue #912：Loader 只是 Dialog 的惰性实例化宿主，本身不渲染。填满父级
        // 是为了不让它保持零尺寸——Dialog 的位置改由 Overlay.overlay 决定后，
        // 零尺寸宿主只是历史遗留，这里显式收口避免歧义。
        anchors.fill: parent
        active: false
        sourceComponent: SettingsDialog {
            theme: designTokens
            // Issue #920：设置面板是否为宽屏两列由面板自身按宽度断点决定，
            // 不再从 Core 布局契约注入 layoutPlan。
            settingsBackendRef: settingsBackend
            workspaceBackendRef: workspaceBackend
            syncBackendRef: syncBackend
            editorBackendRef: editorBackend
            themeControllerRef: themeController
            // Issue #1062 1.3：保存屏障异步化，调用方传 onDone(ok) 取结果。
            beforeSyncHook: function(onDone) { return window.preSyncBarrier(onDone) }
            onSettingsChanged: {
                appController.refreshState(qsTr("刷新设置失败"));
                // Issue #724 评论 5750911834 问题 3: 改用 reload_from_backend_if_changed()
                // 避免与 settingsBackend.onSettings_changed 重复 resolve。
                if (themeController) themeController.reload_from_backend_if_changed();
            }
            // Issue #762 评论 5826175490 第 4 点：处理 SyncPage 的 openConflict 信号。
            // 打开对应作品并把目标冲突路径交给 WritingWorkspace/SyncConflictPanel 选中，
            // 不要求这一轮同步先结束。
            onSettingsSaveFailed: globalSearchOverlay.showMessage(qsTr("设置未保存。请重新打开设置并重试。"))
            onOpenConflict: function(targetKind, projectId, path) {
                window.openConflictInProject(targetKind, projectId, path)
            }
            // Issue #790 评论 5875963057: 切换工作区入口收口到设置页
            onSwitchWorkspaceRequested: {
                // Issue #984：切换工作区会让星图 Loader 失活，先统一提交节点编辑。
                var dialog = settingsDialogLoader.item
                if (!window.flushStarmapBeforeRouteChange()) {
                    if (dialog) dialog.workspaceSwitchError = qsTr("星图节点尚未保存。请关闭设置并保存草稿，再切换工作区。")
                    return
                }
                if (dialog)
                    dialog.close()
                appController.switchWorkspace();
            }
        }
    }


    ProjectInputDialog {
        id: inputDialog
        projectControllerRef: projectController
    }

    // Issue #982：全局搜索浮层放在最上层；只有点击结果才触发导航。
    GlobalSearchOverlay {
        id: globalSearchOverlay
        dt: designTokens
        searchBackendRef: searchBackend
        onResultActivated: function(result) {
            window.navigateToSearchResult(result)
        }
        onClosed: {
            searchNav.globalSearchVisible = false
            window.invalidateSearchNavigation()
        }
    }
}
