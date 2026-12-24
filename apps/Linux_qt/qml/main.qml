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

    // Issue #981：正文页 + 应用/窗口前台才允许累计写作计时。离开正文、切应用、
    // 锁屏、最小化或隐藏窗口立即结束当前切片；回到前台只解除暂停，不补算离开时间。
    readonly property bool writingSessionApplicationActive: Qt.application.state === Qt.ApplicationActive
    readonly property bool writingSessionForeground: rootHasWorkspace
        && (appController.inWriting || appController.inStarmap)
        && window.writingSessionApplicationActive
        && window.active
        && window.visibility !== Window.Minimized
        && window.visibility !== Window.Hidden

    function syncWritingSessionLifecycle() {
        if (!editorBackend) return
        if (!appController.inWriting && !appController.inStarmap) {
            editorBackend.close_writing_session("leftEditor")
            return
        }
        if (!window.writingSessionApplicationActive) {
            editorBackend.pause_writing_session("background")
        } else if (!window.active || window.visibility === Window.Minimized
                || window.visibility === Window.Hidden) {
            editorBackend.pause_writing_session("windowInactive")
        } else {
            editorBackend.resume_writing_session()
        }
    }

    onActiveChanged: syncWritingSessionLifecycle()
    onVisibilityChanged: {
        syncWritingSessionLifecycle()
        window.noteWindowForegroundState()
    }
    onWritingSessionForegroundChanged: syncWritingSessionLifecycle()

    Connections {
        target: appController
        function onInWritingChanged() {
            // 视口快照已由 AppController.beforeLeaveWriting 在路由改变前保存。
            window.syncWritingSessionLifecycle()
        }
    }

    // Issue #981：写作中每 30 秒把已经测量的前台切片交给 Core；没有输入也继续
    // 计时（思考时间不能因为“最近没按键”被扣掉）。
    Timer {
        id: writingSessionHeartbeatTimer
        interval: 30000
        repeat: true
        running: window.writingSessionForeground
        onTriggered: {
            if (editorBackend) editorBackend.writing_session_heartbeat()
        }
    }

    // Issue #1062 1.3：同步前保存屏障改为异步续接。先等正文 durable 回执
    // （flushActiveEditorBeforeSync），再 flush 编辑事实与应用设置，最后
    // onDone(ok, reason) 通知调用方；不再在 GUI 线程同步等待保存。
    function preSyncBarrier(onDone) {
        manualSyncBarrierFailureReason = ""
        var finished = typeof onDone === "function" ? onDone : null
        var completed = false
        var finish = function(ok, reason) {
            // 异步 flush 与同步异常路径都收口到这里，保证只通知一次。
            if (completed) return
            completed = true
            if (!ok && reason) manualSyncBarrierFailureReason = reason
            if (finished) finished(ok, manualSyncBarrierFailureReason)
        }
        var flushFactsAndSettings = function() {
            if (editorBackend) {
                editorBackend.flush_recent_edits()
            }
            if (settingsBackend) {
                if (!settingsBackend.flush_pending_settings_save()) {
                    finish(false, qsTr("保存应用设置失败"))
                    return
                }
            }
            finish(true, "")
        }
        if (appController.inWriting && writingWorkspaceLoader.item) {
            var workspace = writingWorkspaceLoader.item
            var onFlushed = function(ok) {
                if (!ok) {
                    finish(false, workspace.preSyncFlushFailureReason || "")
                    return
                }
                flushFactsAndSettings()
            }
            try {
                workspace.flushActiveEditorBeforeSync(onFlushed)
            } catch (e) {
                finish(false, e && e.toString ? e.toString() : qsTr("保存当前章节失败"))
            }
            return
        }
        flushFactsAndSettings()
    }

    // Issue #983：自动同步的唯一 QML 定时入口。QML 只负责每 30 秒唤醒一次；
    // 是否到期、工作区身份和单任务互斥全部由 SyncBackend/AppBackend 判断。
    // 真正启动沿用已有 perform_sync_internal("auto", ...)，不复用手动请求链路。
    property bool autoSyncShutdown: false
    property string autoSyncLastPreflightFailureReason: ""

    function logAutoSyncEvent(level, event, message) {
        if (!appBackend || typeof appBackend.log_qml !== "function") return
        try {
            appBackend.log_qml(level, "sync", event, message)
        } catch (e) {
            console.warn("Unable to log auto sync event", event, e)
        }
    }

    // Issue #1058：自动同步的触发原因统一从这里传进后端：timer 只检查间隔；
    // startup（工作区首次打开）与 handoff（窗口从后台恢复）只绕过间隔条件，
    // 配置、工作区、single-flight 判断仍由 SyncBackend/AppBackend 完成。
    // 同步启动后的新变更进入下一轮同步，不把本轮开始时的快照当成最新。
    // Issue #1065：到期后真正发起自动同步（保存屏障与轻量探测共用的唯一入口）。
    function dispatchAutoSync(trigger) {
        var operationId = ""
        try {
            operationId = String(syncBackend.start_auto_sync(trigger) || "").trim()
        } catch (e) {
            window.logAutoSyncEvent("warn", "auto_sync_dispatch_failed",
                                    "trigger=" + trigger + ", error=" + e)
            return
        }
        if (operationId.length > 0) {
            window.logAutoSyncEvent("info", "auto_sync_started",
                                    "trigger=" + trigger + ", operation_id=" + operationId)
            return
        }
        window.logAutoSyncEvent("info", "auto_sync_not_started",
                                "trigger=" + trigger + ", reason=backend_recheck")
    }

    function maybeStartAutoSync(trigger) {
        if (autoSyncShutdown || !syncBackend || typeof syncBackend.auto_sync_due !== "function")
            return false
        var due = false
        try {
            due = syncBackend.auto_sync_due(trigger) === true
        } catch (e) {
            window.logAutoSyncEvent("warn", "auto_sync_due_failed",
                                    "trigger=" + trigger + ", error=" + e)
            return false
        }
        if (!due) return false

        // Issue #1065：Core 账本里没有待上传的已落盘变更、且当前不在写作会话中时，
        // 本轮只做轻量探测（Core 只读 HEAD/版本 checkpoint），不进入写作区保存
        // 屏障；写作会话期间仍先保存再发布，避免下载覆盖正在编辑的正文。
        var hasPending = true
        try {
            if (typeof syncBackend.has_pending_sync_mutations === "function") {
                hasPending = syncBackend.has_pending_sync_mutations() === true
            }
        } catch (e) {
            hasPending = true
        }
        if (!hasPending && !appController.inWriting) {
            autoSyncLastPreflightFailureReason = ""
            window.dispatchAutoSync(trigger)
            return true
        }

        // Issue #1062 1.3：屏障异步完成后才发起同步；等待期间若窗口已进入
        // 退出流程则放弃本次自动同步。
        window.preSyncBarrier(function(barrierPassed) {
            if (window.autoSyncShutdown) return
            if (!barrierPassed) {
                var reason = window.manualSyncBarrierFailureReason || qsTr("保存失败")
                // 同一失败原因不每 30 秒重复刷日志；原因变化时再记一次。
                if (reason !== autoSyncLastPreflightFailureReason) {
                    autoSyncLastPreflightFailureReason = reason
                    window.logAutoSyncEvent("warn", "auto_sync_preflight_failed",
                                            "trigger=" + trigger + ", reason=" + reason)
                }
                return
            }
            autoSyncLastPreflightFailureReason = ""
            window.dispatchAutoSync(trigger)
        })
        // “已发起到期检查”，真正是否启动由屏障回调决定。
        return true
    }

    // Issue #1058：窗口真正从后台恢复时的交接检查（handoff）。
    // 只有「最小化 / 隐藏」之后重新可见才算一次恢复：普通焦点切换（点到别的窗口再点回来）
    // 不是设备切换，交回给 30 秒 timer 按间隔判断，不在这里强行绕过间隔。
    // 启动后的第一次可见同样不是交接（首次远端检查由 workspace_opened 的
    // startup 触发负责）；同一次恢复里的多个可见信号由这里的边沿判断去重。
    property bool windowInBackground: false

    function noteWindowForegroundState() {
        if (window.visibility === Window.Minimized || window.visibility === Window.Hidden) {
            window.windowInBackground = true
            return
        }
        if (!window.windowInBackground) return
        window.windowInBackground = false
        if (!rootHasWorkspace) return
        Qt.callLater(function() {
            window.maybeStartAutoSync("handoff")
        })
    }

    // Issue #963：三个工作区顶栏共用这一条手动同步入口。先留下一条正常级别
    // 的操作日志（即使 QML debug 日志关闭也会进入诊断日志），再执行编辑保存屏障，
    // 最后按后端返回的操作 ID 跟踪同一条 sync_operation_state。
    property bool manualSyncPreparing: false
    property string manualSyncOperationId: ""
    // 最近一次手动同步对应的状态 ID（包含后端前置检查失败的请求）。
    // 只有 manualSyncOperationId 才表示已接受执行，用于顶栏反馈和终态追踪。
    property string manualSyncDisplayOperationId: ""
    property string manualSyncRequestId: ""
    property string manualSyncSource: ""
    property string manualSyncFeedbackText: ""
    property bool manualSyncFeedbackVisible: false
    property bool manualSyncFeedbackIsError: false
    property string manualSyncLastLoggedTerminalStatus: ""
    property int manualSyncRequestSerial: 0
    property string manualSyncBarrierFailureReason: ""

    function logManualSyncEvent(event, message) {
        if (!appBackend || typeof appBackend.log_qml !== "function") return
        try {
            appBackend.log_qml("info", "sync", event, message)
        } catch (e) {
            console.warn("Unable to log manual sync event", event, e)
        }
    }

    function isManualSyncOperationId(value) {
        return /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i.test(value || "")
    }

    function manualSyncMessageForKey(key) {
        switch (key || "") {
        case "sync.block.no_workspace": return qsTr("未打开工作区")
        case "sync.block.no_workspace_layout": return qsTr("工作区同步布局尚未就绪")
        case "sync.block.disabled": return qsTr("同步已禁用")
        case "sync.block.remote_url_missing": return qsTr("未设置远程仓库地址")
        case "sync.block.token_missing": return qsTr("未设置访问 Token")
        case "sync.block.invalid_directory": return qsTr("工作区目录无效")
        case "sync.result.token_missing": return qsTr("未设置访问 Token")
        case "sync.result.token_invalid": return qsTr("GitHub Token 无效或已过期，请检查 Token 是否正确")
        case "sync.result.token_permission_denied": return qsTr("GitHub Token 权限不足，请为目标仓库授予 Contents 读写权限")
        case "sync.result.repo_not_found_or_no_permission": return qsTr("仓库不存在或无访问权限")
        case "sync.result.branch_missing": return qsTr("远程分支不存在")
        case "sync.result.network_failed": return qsTr("网络连接失败")
        case "sync.result.retry_backoff": return qsTr("上次同步未完成，等待自动重试；也可手动同步")
        case "sync.result.auth_failed": return qsTr("身份验证失败")
        case "sync.result.non_fast_forward": return qsTr("推送被拒绝：远端包含本地尚未同步的提交")
        case "sync.result.unrelated_histories": return qsTr("本地与远端仓库历史不相关，无法自动同步")
        case "sync.status.already_running": return qsTr("当前同步正在运行，本次请求已排队")
        case "sync.phase.syncing": return qsTr("正在同步")
        case "sync.phase.background_syncing": return qsTr("正在同步")
        case "sync.phase.github_init": return qsTr("正在初始化同步连接")
        case "sync.result.success_summary": return qsTr("同步完成")
        case "sync.result.latest_wins_summary": return qsTr("已按较新版本合并")
        case "sync.result.no_changes_summary": return qsTr("无需同步，本地与远端一致")
        case "sync.result.conflict_summary": return qsTr("同步完成，存在冲突文件")
        case "sync.result.partial_conflict_summary": return qsTr("部分同步，仍有冲突待处理")
        case "sync.result.dirty_repo_blocked": return qsTr("同步被阻止：本地有未提交的更改")
        case "sync.result.branch_recovered_summary": return qsTr("分支已恢复并同步完成")
        case "sync.result.local_missing_without_tombstone": return qsTr("本地文件缺失，请检查工作区后重试。")
        case "sync.result.configured_not_tested": return qsTr("已配置，尚未测试")
        case "sync.result.generic_error": return qsTr("同步出错")
        case "error.sync_panic": return qsTr("同步过程异常终止")
        case "error.other": return qsTr("操作失败")
        default: return ""
        }
    }

    // Core SyncOperationStateDto is serialized as camelCase, apart from the
    // Qt-only core_attempt_started flag appended by SyncBackend.
    function parseManualSyncOperationState() {
        if (!syncBackend) return null
        var raw = syncBackend.sync_operation_state || ""
        if (raw === "") return null
        try { return JSON.parse(raw) } catch (e) { return null }
    }

    function manualSyncStateFeedback(state) {
        var status = state.statusCode || ""
        var pending = syncBackend && syncBackend.manual_sync_pending
        var isRunning = status === "syncing"
        var knownSuccess = status === "success" || status === "no_changes"
            || status === "latest_wins_applied" || status === "branch_missing_recovered"
        var isError = !isRunning && !knownSuccess
        var lines = []

        if (isRunning) {
            lines.push(pending ? qsTr("已排队：当前同步结束后开始") : qsTr("正在同步"))
            if (!pending && state.phaseKey) {
                var phase = manualSyncMessageForKey(state.phaseKey)
                if (phase && phase !== lines[0]) lines.push(phase)
            }
        } else {
            var summary = manualSyncMessageForKey(state.summaryKey)
            if (!summary) summary = knownSuccess ? qsTr("同步完成") : qsTr("同步失败")
            lines.push(summary)
        }

        var conflicts = state.counts ? state.counts.conflicts : 0
        if (conflicts > 0)
            lines.push(qsTr("还有 %1 处冲突待处理。请在同步设置中查看。").arg(conflicts))
        var failedGroups = Number(state.summaryArgs ? state.summaryArgs.failed_target_count : 0)
        if (failedGroups > 0 && !(conflicts > 0))
            lines.push(qsTr("有 %1 个数据组未同步。请在同步设置中查看。").arg(failedGroups))

        return { text: lines.join("\n"), isError: isError }
    }

    function refreshManualSyncFeedback() {
        if (!manualSyncOperationId) return
        var state = parseManualSyncOperationState()
        if (!state || state.operationKind !== "sync"
                || state.operationId !== manualSyncOperationId) return

        var feedback = manualSyncStateFeedback(state)
        manualSyncFeedbackText = feedback.text
        manualSyncFeedbackIsError = feedback.isError
        manualSyncFeedbackVisible = true

        var status = state.statusCode || "unknown"
        if (status !== "syncing" && status !== manualSyncLastLoggedTerminalStatus) {
            manualSyncLastLoggedTerminalStatus = status
            logManualSyncEvent("manual_sync_result",
                "source=" + manualSyncSource
                    + " operation_id=" + manualSyncOperationId
                    + " status=" + status
                    + " phase=" + (state.phaseKey || state.summaryKey || ""))
        }
    }

    function showManualSyncNotStarted(message, event, operationId) {
        manualSyncOperationId = ""
        manualSyncDisplayOperationId = isManualSyncOperationId(operationId) ? operationId : ""
        manualSyncFeedbackText = qsTr("同步未开始：%1").arg(message)
        manualSyncFeedbackIsError = true
        manualSyncFeedbackVisible = true
        var trackedOperationId = isManualSyncOperationId(operationId) ? operationId : ""
        logManualSyncEvent(event,
            "source=" + manualSyncSource
                + " request_id=" + manualSyncRequestId
                + " operation_id=" + trackedOperationId)
        return manualSyncDisplayOperationId
    }

    function runningFullSyncState() {
        if (!syncBackend || !syncBackend.sync_in_progress) return null
        var state = parseManualSyncOperationState()
        return state && state.operationKind === "sync" && state.statusCode === "syncing"
            ? state : null
    }

    function requestManualSync(source) {
        var validSources = ["starmap", "hub", "writing", "settings"]
        var requestSource = validSources.indexOf(source) >= 0 ? source : "unknown"
        // 重复点击只回显现有状态。不要重跑保存屏障、覆盖请求序号或排下一轮。
        var running = runningFullSyncState()
        if (manualSyncPreparing || running) {
            if (!manualSyncPreparing && isManualSyncOperationId(running.operationId)
                    && manualSyncOperationId !== running.operationId) {
                manualSyncSource = requestSource
                manualSyncOperationId = running.operationId
                manualSyncDisplayOperationId = running.operationId
                manualSyncLastLoggedTerminalStatus = ""
            }
            manualSyncFeedbackText = qsTr("正在同步")
            manualSyncFeedbackIsError = false
            manualSyncFeedbackVisible = true
            return manualSyncOperationId || manualSyncRequestId
        }
        manualSyncSource = requestSource
        manualSyncRequestSerial += 1
        manualSyncOperationId = ""
        manualSyncDisplayOperationId = ""
        manualSyncRequestId = ""
        manualSyncLastLoggedTerminalStatus = ""
        manualSyncFeedbackText = qsTr("正在准备同步…")
        manualSyncFeedbackIsError = false
        manualSyncFeedbackVisible = true

        if (!syncBackend)
            return showManualSyncNotStarted(qsTr("同步服务当前不可用"), "manual_sync_backend_unavailable")

        logManualSyncEvent("manual_sync_requested",
            "source=" + manualSyncSource + " phase=entry")

        try {
            manualSyncRequestId = String(syncBackend.record_manual_sync_request(manualSyncSource) || "").trim()
        } catch (e) {
            var recordReason = e && e.toString ? e.toString() : qsTr("无法记录同步请求")
            return showManualSyncNotStarted(recordReason, "manual_sync_request_record_failed")
        }
        if (!isManualSyncOperationId(manualSyncRequestId))
            return showManualSyncNotStarted(qsTr("未能取得有效的同步请求编号"), "manual_sync_request_record_failed")

        logManualSyncEvent("manual_sync_request_recorded",
            "source=" + manualSyncSource
                + " request_id=" + manualSyncRequestId
                + " phase=request_recorded")

        // Issue #1062 1.3：保存屏障改为异步续接；同步真正发起在屏障回调里
        // 完成。返回值是本轮同步请求编号（“已发起”语义），最终操作编号由
        // continueManualSyncAfterBarrier 记录到 manualSyncDisplayOperationId。
        var requestSerial = manualSyncRequestSerial
        manualSyncPreparing = true
        try {
            window.preSyncBarrier(function(barrierPassed) {
                if (requestSerial !== window.manualSyncRequestSerial) return
                try {
                    window.continueManualSyncAfterBarrier(barrierPassed)
                } finally {
                    window.manualSyncPreparing = false
                }
            })
        } catch (e) {
            manualSyncPreparing = false
            logManualSyncEvent("manual_sync_save_exception", e && e.name ? String(e.name) : "unknown")
            return showManualSyncNotStarted(
                qsTr("当前编辑内容尚未保存，请先保存再同步。"),
                "manual_sync_precondition_failed")
        }
        return manualSyncRequestId
    }

    // Issue #1062 1.3：保存屏障完成后的手动同步收口。
    function continueManualSyncAfterBarrier(barrierPassed) {
        if (!barrierPassed) {
            return showManualSyncNotStarted(
                qsTr("当前编辑内容尚未保存，请先保存再同步。"),
                "manual_sync_precondition_failed")
        }
        var returnedOperationId = ""
        try {
            returnedOperationId = String(syncBackend.perform_sync(manualSyncSource, manualSyncRequestId) || "").trim()
        } catch (e) {
            logManualSyncEvent("manual_sync_backend_exception", e && e.name ? String(e.name) : "unknown")
            return showManualSyncNotStarted(qsTr("无法启动同步，请稍后重试。"), "manual_sync_backend_call_failed")
        }

        var state = parseManualSyncOperationState()
        var stateOperationId = state && state.operationKind === "sync"
            && isManualSyncOperationId(state.operationId) ? state.operationId : ""
        if (isManualSyncOperationId(returnedOperationId))
            manualSyncOperationId = returnedOperationId
        else if (returnedOperationId === "" && stateOperationId
                && state.statusCode === "syncing")
            manualSyncOperationId = stateOperationId

        if (!manualSyncOperationId) {
            var callError = null
            try { callError = JSON.parse(returnedOperationId) } catch (e) { callError = null }
            var errorKey = callError
                ? (callError.message_key || callError.messageKey || "") : ""
            var reason = manualSyncMessageForKey(errorKey) || qsTr("无法启动同步，请稍后重试。")
            return showManualSyncNotStarted(reason, "manual_sync_backend_call_failed")
        }

        manualSyncDisplayOperationId = manualSyncOperationId

        // perform_sync 会为前置校验失败也返回 operation_id。只有同一 ID 的
        // 状态确认为 Core 未启动、且当前没有排队/运行中的手动同步时，才将它
        // 反馈为“同步未开始”；不能把旧状态或其它操作的 busy 标记套到本次请求。
        var operationStateMatchesRequest = state && state.operationKind === "sync"
            && state.operationId === manualSyncOperationId
        var thisAttemptStarted = operationStateMatchesRequest
            && state.core_attempt_started === true
        var syncIsInProgress = Boolean(syncBackend.sync_in_progress)
        var manualSyncIsPending = Boolean(syncBackend.manual_sync_pending)
        var thisAttemptIsQueued = operationStateMatchesRequest
            && (state.statusCode === "syncing" || manualSyncIsPending)
        if (operationStateMatchesRequest && state.statusCode === "error"
                && state.core_attempt_started === false
                && !syncIsInProgress && !manualSyncIsPending) {
            var summary = manualSyncMessageForKey(state.summaryKey)
            var preflightReason = summary || qsTr("同步前置检查失败")
            manualSyncOperationId = ""
            return showManualSyncNotStarted(
                preflightReason, "manual_sync_preflight_failed", manualSyncDisplayOperationId)
        }
        if (!operationStateMatchesRequest
                || (!thisAttemptStarted && !thisAttemptIsQueued && !syncIsInProgress)) {
            var unconfirmedReason = operationStateMatchesRequest
                ? (manualSyncMessageForKey(state.summaryKey)
                    || qsTr("未能确认本次同步已启动或排队"))
                : qsTr("未能确认本次同步状态")
            return showManualSyncNotStarted(
                unconfirmedReason, "manual_sync_state_unconfirmed",
                operationStateMatchesRequest ? manualSyncDisplayOperationId : "")
        }

        logManualSyncEvent("manual_sync_accepted",
            "source=" + manualSyncSource
                + " request_id=" + manualSyncRequestId
                + " operation_id=" + manualSyncOperationId)
        manualSyncFeedbackText = qsTr("同步请求已接收，正在确认执行状态")
        manualSyncFeedbackVisible = true
        refreshManualSyncFeedback()
        return manualSyncOperationId
    }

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
    // 待选中的冲突路径先记在这里，等 WritingWorkspace 实例化后再交给它——
    // 用户可能在 hub/设置页触发，此时 writingWorkspaceLoader.item 还不存在。
    // Issue #770 评论 5842877986: 跨作品点冲突时不能只缓存 path，还要缓存 projectId，
    // 否则项目没切到位就消费 pending，会落到错误作品的冲突列表里。
    property string pendingConflictProjectId: ""
    property string pendingConflictPath: ""
    // Issue #902 第二十轮：pending 冲突的 target 类型，只处理 project target。
    property string pendingConflictTargetKind: ""

    function projectTitleById(projectId) {
        var treeData = appState ? (appState.tree || []) : []
        for (var i = 0; i < treeData.length; i++) {
            if (treeData[i].type === "project" && treeData[i].id === projectId) {
                return treeData[i].title || ""
            }
        }
        return ""
    }

    // 路径仅用于定位 Core 对象，不作为标题显示。
    function syncConflictLabel(projectId, path, index) {
        var parts = String(path || "").split("/")
        if (parts[0] === "starmaps")
            return qsTr("星图数据冲突 %1").arg(index)
        if (parts[0] === "project.json")
            return qsTr("作品信息冲突")
        if (parts[0] === "settings.sync.json")
            return qsTr("应用设置冲突")
        if (parts[0] === "volumes" && parts.length >= 3) {
            var tree = window.appState ? (window.appState.tree || []) : []
            var isChapter = parts[2] === "chapters" && parts.length >= 5
            for (var i = 0; i < tree.length; ++i) {
                var node = tree[i]
                if (!node || node.projectId !== projectId || !node.title)
                    continue
                if (isChapter && node.type === "chapter" && node.volumeId === parts[1] && node.id === parts[3])
                    return qsTr("章节「%1」").arg(node.title)
                if (!isChapter && node.type === "volume" && node.id === parts[1])
                    return qsTr("卷「%1」").arg(node.title)
            }
            return isChapter ? qsTr("章节冲突 %1").arg(index) : qsTr("卷冲突 %1").arg(index)
        }
        return qsTr("文件冲突 %1").arg(index)
    }

    function applyPendingConflictPath() {
        if (!pendingConflictPath) return
        var workspace = writingWorkspaceLoader.item
        if (!workspace) return
        // Issue #770 评论 5842877986: 只有项目真正切到位才消费 pending，
        // 否则保留等 projectReady 信号到来再消费。
        if (workspace.workspaceProjectId !== pendingConflictProjectId) return
        workspace.openConflictPath(pendingConflictPath)
        pendingConflictPath = ""
        pendingConflictProjectId = ""
    }

    // ── Issue #982：全局搜索入口与跨页面定位 ──────────────────────────────
    // 搜索本身由常驻 worker 上的 Core 索引完成；这里只负责收集当前页面上下文、
    // 应用保存屏障，以及把点击结果交给现有路由和编辑器定位。

    function openGlobalSearch(context) {
        window.invalidateSearchNavigation()

        // 打开搜索前先收口当前编辑内容，让 Core 索引包含刚落盘的正文；
        // 保存失败不阻断搜索，只保留后端给出的保存状态。
        // Issue #1062 1.3：保存屏障异步执行，搜索结果浮层不等待它。
        try {
            window.preSyncBarrier(function(ok) {
                if (!ok) {
                    window.debugLog("search", "pre_search_flush_failed",
                                    window.manualSyncBarrierFailureReason || "save_failed")
                }
            })
        } catch (e) {
            window.debugLog("search", "pre_search_flush_failed", String(e))
        }

        var selected = window.appState && window.appState.selected
            ? window.appState.selected : ({})
        var origin = "general"
        if (settingsDialogLoader.item && settingsDialogLoader.item.visible) {
            origin = "settings"
        } else if (appController.inWriting) {
            origin = "writing"
        } else if (appController.inStarmap) {
            origin = "starmap"
        } else if (window.rootHasWorkspace) {
            origin = "home"
        }

        var ctx = context || ({})
        if (!ctx.originScreen) ctx.originScreen = origin
        if (!ctx.currentProjectId) {
            ctx.currentProjectId = appController.writingProjectId
                || selected.projectId || ""
        }
        if (!ctx.currentVolumeId) ctx.currentVolumeId = selected.volumeId || ""
        if (!ctx.currentChapterId) ctx.currentChapterId = selected.chapterId || ""
        if (!ctx.currentStarmapId) ctx.currentStarmapId = appController.starmapId || ""

        window.globalSearchContext = ctx
        window.globalSearchVisible = true
        globalSearchOverlay.open(ctx)
        window.debugLog("search", "open", "origin=" + ctx.originScreen)
    }

    function searchTargetExists(result) {
        if (!result || !result.target) return false
        var target = result.target
        // 星图和设置是全局数据，不依赖当前打开的作品树；绑定星图带 projectId
        // 也不能因此被误判为「已删除」。
        if (target.starmapId || target.settingKey || target.settingSection) return true
        if (!target.projectId) return true

        var tree = window.appState && window.appState.tree
            ? window.appState.tree : []
        var projectFound = false
        var volumeFound = !target.volumeId
        var chapterFound = !target.chapterId
        for (var i = 0; i < tree.length; i += 1) {
            var node = tree[i]
            if (!node) continue
            if (node.type === "project" && node.id === target.projectId) {
                projectFound = true
            } else if (node.type === "volume"
                       && node.id === target.volumeId
                       && node.projectId === target.projectId) {
                volumeFound = true
            } else if (node.type === "chapter"
                       && node.id === target.chapterId
                       && node.volumeId === target.volumeId
                       && node.projectId === target.projectId) {
                chapterFound = true
            }
        }
        if (target.chapterId) return projectFound && volumeFound && chapterFound
        if (target.volumeId) return projectFound && volumeFound
        return projectFound
    }

    function searchPathTail(path) {
        var parts = String(path || "").split(" / ")
        return parts.length > 0 ? parts[parts.length - 1] : ""
    }

    function currentWorkspaceGeneration() {
        return workspaceBackend ? workspaceBackend.workspace_generation_value : 0
    }

    function invalidateSearchNavigation() {
        window.searchNavigationSerial += 1
        window.cancelPendingSearchNavigation("")
    }

    function cancelPendingSearchNavigation(message) {
        window.pendingSearchReveal = null
        window.pendingStarmapSearchTarget = null
        if (message && globalSearchOverlay.visible) {
            globalSearchOverlay.showMessage(message)
        }
    }

    function schedulePendingSearchReveal(pId, vId, cId, startByte, endByte, selectText) {
        window.pendingStarmapSearchTarget = null
        window.pendingSearchReveal = {
            projectId: pId,
            volumeId: vId,
            chapterId: cId,
            startByte: Number(startByte),
            endByte: Number(endByte),
            selectText: selectText,
            workspaceGeneration: window.currentWorkspaceGeneration(),
            serial: window.searchNavigationSerial
        }
        window.applyPendingSearchReveal()
    }

    function applyPendingSearchReveal() {
        var pending = window.pendingSearchReveal
        if (!pending) return false
        if (pending.serial !== window.searchNavigationSerial) {
            window.pendingSearchReveal = null
            return false
        }
        var workspace = writingWorkspaceLoader.item
        if (!workspace || !workspace.requestSearchReveal) return false
        var revealed = workspace.requestSearchReveal(
            pending.projectId,
            pending.volumeId,
            pending.chapterId,
            pending.startByte,
            pending.endByte,
            pending.selectText
        )
        if (revealed) {
            window.pendingSearchReveal = null
            // 标题/备注打开目标章节即完成；正文还需要真正选中并滚动。
            if (globalSearchOverlay.visible) globalSearchOverlay.close()
        }
        return revealed
    }

    function handleWritingWorkspaceReady() {
        var pending = window.pendingSearchReveal
        if (!pending || pending.serial !== window.searchNavigationSerial) return
        var workspace = writingWorkspaceLoader.item
        if (!workspace) return
        if (workspace.workspaceProjectId
                && pending.projectId
                && workspace.workspaceProjectId !== pending.projectId) {
            window.cancelPendingSearchNavigation(qsTr("无法打开目标作品，请重新搜索"))
            return
        }
        // 工作区已切到目标作品，记录新的 generation 后再尝试打开/定位章节。
        pending.workspaceGeneration = window.currentWorkspaceGeneration()
        window.applyPendingSearchReveal()
    }

    function handleSearchChapterLoaded(pId, vId, cId) {
        var pending = window.pendingSearchReveal
        if (!pending || pending.serial !== window.searchNavigationSerial) return
        if (pending.projectId !== pId
                || pending.volumeId !== vId
                || pending.chapterId !== cId) return
        pending.workspaceGeneration = window.currentWorkspaceGeneration()
        window.applyPendingSearchReveal()
    }

    function handleSearchChapterLoadFailed(pId, vId, cId, reason) {
        var pending = window.pendingSearchReveal
        if (!pending || pending.serial !== window.searchNavigationSerial) return
        if (pending.projectId !== pId
                || pending.volumeId !== vId
                || pending.chapterId !== cId) return
        window.cancelPendingSearchNavigation(
            qsTr("无法打开目标章节：%1").arg(String(reason || qsTr("未知错误")))
        )
        window.debugLog("search", "chapter_reveal_failed", String(reason || ""))
    }

    function schedulePendingStarmapSearchTarget(target) {
        window.pendingSearchReveal = null
        window.pendingStarmapSearchTarget = {
            target: target || null,
            starmapId: target && target.starmapId ? String(target.starmapId) : "",
            workspaceGeneration: window.currentWorkspaceGeneration(),
            serial: window.searchNavigationSerial
        }
        window.applyPendingStarmapSearchTarget()
    }

    function applyPendingStarmapSearchTarget() {
        var pending = window.pendingStarmapSearchTarget
        if (!pending || !pending.target) return false
        if (pending.serial !== window.searchNavigationSerial) {
            window.pendingStarmapSearchTarget = null
            return false
        }
        var workspace = starmapWorkspaceLoader.item
        if (!workspace || !workspace.revealSearchTarget) return false
        if (workspace.revealSearchTarget(pending.target)) {
            window.pendingStarmapSearchTarget = null
            // 星图目标真正选中并进入视野后才关闭搜索；只打开星图不算成功。
            if (globalSearchOverlay.visible) globalSearchOverlay.close()
            return true
        }
        return false
    }

    // 同一个根图 ID 不会触发根图变化信号，显式定位时由画布退出嵌套层。
    function openRootStarmapTarget(id, title) {
        var workspace = starmapWorkspaceLoader.item
        if (appController.inStarmap && appController.starmapId === id
                && workspace && !workspace.revealRootStarmap(id))
            return false
        appController.openRootStarmap(id, title)
        return true
    }

    // 写作区右栏内嵌星图的显式退出：用户主动离开写作区，进入完整星图页面
    // （route=starmap）。先等正文与编辑事实 durable（异步保存屏障），成功后
    // 再切 route；未保存、或等待期间作品/工作区已切换时保留原画面并提示。
    function exitWritingToStarmapPage(starmapId, title) {
        var id = String(starmapId || "")
        if (id === "" || !appController.inWriting)
            return false
        var projectId = String(appController.writingProjectId || "")
        var workspaceGeneration = window.currentWorkspaceGeneration()
        window.preSyncBarrier(function(saved) {
            if (!appController.inWriting
                    || String(appController.writingProjectId || "") !== projectId
                    || window.currentWorkspaceGeneration() !== workspaceGeneration)
                return
            if (!saved) {
                window.showPassiveNotification(
                    qsTr("正文尚未保存，无法退出到星图页面：%1")
                        .arg(window.manualSyncBarrierFailureReason
                             || qsTr("保存当前章节失败")), 6000)
                return
            }
            // 等待保存期间可能又开始节点编辑；切走前再确认提交一次。
            var writing = writingWorkspaceLoader.item
            if (writing && writing.flushEmbeddedStarmapEdit
                    && !writing.flushEmbeddedStarmapEdit())
                return
            appController.openRootStarmap(id, title)
        })
        return true
    }

    function revealAnnotationMapObject(owner, target) {
        var workspace = starmapWorkspaceLoader.item
        if (appController.inStarmap && workspace
                && workspace.activeStarmapId === owner.starmapId) {
            // 草稿保存失败时留在原路径，不再把当前子图打开为根图。
            return workspace.revealActiveSceneTarget(target)
        }
        if (!window.flushStarmapBeforeRouteChange()) return false
        window.pendingAnnotationMapTarget = {
            starmapId: owner.starmapId,
            target: target
        }
        appController.openRootStarmap(owner.starmapId, owner.title)
        window.applyPendingAnnotationMapTarget()
        return true
    }

    function navigateAnnotationTarget(target) {
        if (!target) return false
        var ref = target.objectRef || target
        if (!ref || !ref.kind) return false
        var projectId = String(ref.projectId || "")
        if (ref.kind === "namedEntry") {
            if (!projectId || !ref.objectId || !annotationBackend
                    || !annotationBackend.list_named_entries_json)
                return false
            var entryEnvelope = null
            try {
                entryEnvelope = JSON.parse(String(annotationBackend.list_named_entries_json(projectId) || "{}"))
            } catch (e) {}
            var entries = entryEnvelope && entryEnvelope.success === true
                ? (entryEnvelope.data || []) : []
            for (var e = 0; e < entries.length; ++e) {
                var entry = entries[e]
                if (entry && !entry.deletedAtMs
                        && String(entry.entryId) === String(ref.objectId)) {
                    annotationEntryDetailsDialog.entry = entry
                    annotationEntryDetailsDialog.open()
                    return true
                }
            }
            errorDialog.message = qsTr("登记名称目标已删除或不存在")
            errorDialog.open()
            return false
        }
        if (ref.kind === "textAnchor") {
            if (!projectId || !ref.objectId || !annotationBackend
                    || !annotationBackend.get_text_anchor_json) {
                errorDialog.message = qsTr("无法读取正文锚点位置")
                errorDialog.open()
                return false
            }
            var anchorEnvelope = null
            try {
                anchorEnvelope = JSON.parse(String(
                    annotationBackend.get_text_anchor_json(projectId, String(ref.objectId)) || "{}"))
            } catch (e) {}
            var anchor = anchorEnvelope && anchorEnvelope.success === true
                ? anchorEnvelope.data : null
            if (!anchor || anchor.deletedAtMs || !anchor.chapterId) {
                errorDialog.message = qsTr("正文锚点已删除或不存在")
                errorDialog.open()
                return false
            }
            if (!window.flushStarmapBeforeRouteChange()) return false
            window.pendingAnnotationChapter = {
                projectId: projectId,
                chapterId: String(anchor.chapterId),
                title: "",
                startByte: Number(anchor.startByte),
                endByte: Number(anchor.endByte)
            }
            appController.openWriting(projectId, window.projectTitleById(projectId) || qsTr("作品"))
            window.applyPendingAnnotationChapter()
            return true
        }
        if (ref.kind === "nodeAsset") {
            if (!projectId || !ref.objectId) return false
            // 共享素材在本项目任意星图里的一个实例；标注本身只保存 assetId。
            var assetOwner = window.findAnnotationStarmapOwner(
                projectId, "nodeAsset", String(ref.objectId))
            if (!assetOwner || !assetOwner.nodeId) {
                // 素材还没有画布实例，没有可定位的画布。
                console.warn("[annotation] nodeAsset has no canvas instance: "
                             + String(ref.objectId))
                return false
            }
            var assetTarget = assetOwner.embedId
                ? { embedId: assetOwner.embedId } : { nodeId: assetOwner.nodeId }
            return window.revealAnnotationMapObject(assetOwner, assetTarget)
        }
        if (ref.kind === "starMap") {
            if (!window.flushStarmapBeforeRouteChange()) return false
            var targetId = String(ref.objectId)
            var envelope = appController.parseJson(starmapBackend.get_starmap_json(targetId),
                                                   qsTr("无法读取星图目标"))
            var meta = envelope && envelope.success === true ? envelope.data : null
            return window.openRootStarmapTarget(targetId, meta ? meta.title : qsTr("星图"))
        }
        if (ref.kind === "nodeInstance" || ref.kind === "embedInstance"
                || ref.kind === "starMapNode" || ref.kind === "starMapEmbed") {
            if (!ref.objectId) return false
            var owner
            if (ref.kind === "nodeInstance" || ref.kind === "embedInstance") {
                // 画布实例用自身所属图定位，不从当前作品或共享素材反查。
                if (!ref.starmapId) return false
                var ownerId = String(ref.starmapId)
                var ownerEnvelope = appController.parseJson(
                    starmapBackend.get_starmap_json(ownerId), qsTr("无法读取星图目标"))
                if (!ownerEnvelope || ownerEnvelope.success !== true || !ownerEnvelope.data)
                    return false
                owner = { starmapId: ownerId, title: ownerEnvelope.data.title || qsTr("星图") }
            } else {
                owner = window.findAnnotationStarmapOwner(
                    projectId, String(ref.kind), String(ref.objectId))
            }
            if (!owner) return false
            var mapTarget = ref.kind === "nodeInstance" || ref.kind === "starMapNode"
                ? { nodeId: String(ref.objectId) } : { embedId: String(ref.objectId) }
            return window.revealAnnotationMapObject(owner, mapTarget)
        }
        if (ref.kind === "project" || ref.kind === "volume" || ref.kind === "chapter") {
            if (!projectId) return false
            if (!window.flushStarmapBeforeRouteChange()) return false
            if (ref.kind === "volume") {
                window.pendingAnnotationChapter = {
                    projectId: projectId, volumeId: String(ref.objectId), chapterId: ""
                }
            }
            appController.openWriting(projectId, window.projectTitleById(projectId) || qsTr("作品"))
            if (ref.kind === "volume")
                window.applyPendingAnnotationChapter()
            if (ref.kind === "chapter") {
                var chapter = null
                var tree = window.appState && window.appState.tree ? window.appState.tree : []
                for (var i = 0; i < tree.length; ++i) {
                    var node = tree[i]
                    if (node && node.type === "chapter" && String(node.id) === String(ref.objectId)
                            && String(node.projectId) === projectId) {
                        chapter = node
                        break
                    }
                }
                if (!chapter || !chapter.volumeId) return false
                window.pendingAnnotationChapter = {
                    projectId: projectId,
                    volumeId: String(chapter.volumeId),
                    chapterId: String(chapter.id),
                    title: String(chapter.title || "")
                }
                window.applyPendingAnnotationChapter()
            }
            return true
        }
        return false
    }

    // Annotation refs keep stable node/embed ids. Resolve the containing map
    // from the current project graph before opening the existing StarMap route.
    // nodeAsset 的 objectId 是共享素材 ID，必须先在 graph.nodes 里找到一个实例；
    // 旧数据（Core 归一成 nodeAsset、objectId 仍是实例 ID）按 node.id 兜底。
    function findAnnotationStarmapOwner(projectId, kind, objectId) {
        if (!starmapBackend || !projectId || !objectId) return null
        var mapsEnvelope = appController.parseJson(
            starmapBackend.list_starmaps_for_project_json(String(projectId)),
            qsTr("无法查找星图目标"))
        var maps = mapsEnvelope && mapsEnvelope.success === true
            ? (mapsEnvelope.data || []) : []
        var workspace = starmapWorkspaceLoader.item
        if (appController.inStarmap && workspace) {
            // 共享素材可放在多张图上，优先查找当前画布中的实例。
            for (var m = 1; m < maps.length; ++m) {
                if (maps[m] && maps[m].starmapId === workspace.activeStarmapId) {
                    maps.unshift(maps.splice(m, 1)[0])
                    break
                }
            }
        }
        for (var i = 0; i < maps.length; ++i) {
            var meta = maps[i]
            if (!meta || !meta.starmapId) continue
            var graphEnvelope = appController.parseJson(
                starmapBackend.get_starmap_graph_json(String(meta.starmapId)),
                qsTr("无法读取星图目标"))
            var graphData = graphEnvelope && graphEnvelope.success === true
                ? graphEnvelope.data : null
            var graph = graphData && graphData.graph ? graphData.graph : null
            if (!graph) continue
            if (kind === "nodeAsset") {
                var nodeInstance = window.findAnnotationNodeAssetInstance(
                    graph.nodes || [], objectId)
                if (nodeInstance) {
                    return {
                        starmapId: String(meta.starmapId),
                        title: String(meta.title || qsTr("星图")),
                        nodeId: String(nodeInstance.id),
                        embedId: nodeInstance.portal && nodeInstance.portal.destinationStarmapId
                            ? "legacy-portal:" + String(nodeInstance.id) : ""
                    }
                }
                continue
            }
            var objects = kind === "starMapNode" ? (graph.nodes || []) : (graph.embeds || [])
            for (var j = 0; j < objects.length; ++j) {
                var candidateId = kind === "starMapNode"
                    ? objects[j].id : objects[j].instanceId
                if (String(candidateId || "") === String(objectId)) {
                    return {
                        starmapId: String(meta.starmapId),
                        title: String(meta.title || qsTr("星图"))
                    }
                }
            }
        }
        return null
    }

    // 先按共享素材 identity 找实例，再兼容旧数据把 objectId 当实例 ID 的写法。
    function findAnnotationNodeAssetInstance(nodes, objectId) {
        for (var i = 0; i < nodes.length; ++i) {
            if (String(nodes[i].assetId || "") === String(objectId))
                return nodes[i]
        }
        for (var j = 0; j < nodes.length; ++j) {
            if (String(nodes[j].id || "") === String(objectId))
                return nodes[j]
        }
        return null
    }

    function applyPendingAnnotationMapTarget() {
        var pending = window.pendingAnnotationMapTarget
        var workspace = starmapWorkspaceLoader.item
        if (!pending || !workspace || !workspace.revealSearchTarget
                || String(workspace.starmapId || "") !== pending.starmapId)
            return false
        if (!workspace.revealSearchTarget(pending.target)) return false
        window.pendingAnnotationMapTarget = null
        return true
    }

    function applyPendingAnnotationChapter() {
        var pending = window.pendingAnnotationChapter
        var workspace = writingWorkspaceLoader.item
        if (!pending || !workspace || workspace.workspaceProjectId !== pending.projectId) return false
        if (!pending.chapterId) {
            if (!workspace.revealAnnotationVolume(pending.volumeId)) return false
            window.pendingAnnotationChapter = null
            return true
        }
        if (!pending.volumeId) {
            var tree = window.appState && window.appState.tree ? window.appState.tree : []
            for (var i = 0; i < tree.length; ++i) {
                var node = tree[i]
                if (node && node.type === "chapter"
                        && String(node.id) === pending.chapterId
                        && String(node.projectId) === pending.projectId
                        && node.volumeId) {
                    pending.volumeId = String(node.volumeId)
                    if (!pending.title) pending.title = String(node.title || "")
                    break
                }
            }
            if (!pending.volumeId) return false
        }
        workspace.openChapter(pending.projectId, pending.volumeId, pending.chapterId, pending.title)
        if (window.pendingAnnotationChapter === pending
                && pending.startByte !== undefined && pending.endByte !== undefined
                && workspace.requestSearchReveal
                && workspace.requestSearchReveal(pending.projectId, pending.volumeId,
                    pending.chapterId, pending.startByte, pending.endByte)) {
            window.pendingAnnotationChapter = null
        } else if (pending.startByte === undefined || pending.endByte === undefined) {
            window.pendingAnnotationChapter = null
        }
        return true
    }

    function handleStarmapSceneReady(starmapId, routeKey) {
        var annotationPending = window.pendingAnnotationMapTarget
        if (annotationPending && annotationPending.starmapId === String(starmapId || "")
                && window.applyPendingAnnotationMapTarget()) return
        var pending = window.pendingStarmapSearchTarget
        if (!pending || !pending.target) return
        if (pending.serial !== window.searchNavigationSerial) return
        if (pending.starmapId && starmapId && pending.starmapId !== starmapId) return
        if (window.applyPendingStarmapSearchTarget()) return
        window.cancelPendingSearchNavigation(qsTr("无法定位该星图目标，请重新搜索"))
        window.debugLog("search", "starmap_reveal_unavailable", String(routeKey || ""))
    }

    // Issue #984：窗口级统一离开星图入口。设置切工作区、同步冲突打开作品、
    // 全局搜索跳转等壳层动作都会让 starmapWorkspaceLoader 失活，必须先提交
    // 活动 Scene 的唯一节点编辑会话。失败时保留原图与草稿，由 Canvas 显示错误。
    function flushStarmapBeforeRouteChange() {
        if (!appController.inStarmap) return true
        var workspace = starmapWorkspaceLoader.item
        if (!workspace || typeof workspace.flushPendingNodeEdit !== "function")
            return true
        try {
            return workspace.flushPendingNodeEdit() === true
        } catch (e) {
            return false
        }
    }

    function navigateToSearchResult(result) {
        if (!result) return false
        window.invalidateSearchNavigation()
        var navigationSerial = window.searchNavigationSerial
        var workspaceGeneration = window.currentWorkspaceGeneration()
        if (!window.searchTargetExists(result)) {
            globalSearchOverlay.showMessage(qsTr("目标已不存在或已被删除"))
            return false
        }

        var target = result.target || ({})
        // Issue #984：从星图跳到章节、根图或工作区前，先提交当前节点编辑。
        // 失败时保留星图与编辑器，搜索浮层不关闭，也不能让 Loader 失活。
        if (!window.flushStarmapBeforeRouteChange()) {
            globalSearchOverlay.showMessage(qsTr("节点正文尚未保存，无法离开星图"))
            return false
        }
        // 离开或定位当前章节前先保存。保存失败时不跳转，搜索浮层保持打开。
        // Issue #1062 1.3：保存屏障异步续接，成功后才执行跳转。
        if (appController.inWriting) {
            try {
                window.preSyncBarrier(function(saved) {
                    // 保存完成前可能关闭搜索、点另一个结果或切换工作区。
                    if (navigationSerial !== window.searchNavigationSerial
                            || workspaceGeneration !== window.currentWorkspaceGeneration())
                        return
                    if (!saved) {
                        var reason = window.manualSyncBarrierFailureReason
                            || qsTr("当前章节尚未保存")
                        globalSearchOverlay.showMessage(qsTr("无法离开当前章节：%1").arg(reason))
                        return
                    }
                    window.performSearchNavigation(result, target)
                })
            } catch (e) {
                var exceptionReason = window.manualSyncBarrierFailureReason
                    || qsTr("当前章节尚未保存")
                globalSearchOverlay.showMessage(qsTr("无法离开当前章节：%1").arg(exceptionReason))
                return false
            }
            return true
        }
        return window.performSearchNavigation(result, target)
    }

    // Issue #1062 1.3：保存屏障通过后的搜索结果跳转。
    function performSearchNavigation(result, target) {
        if (target.chapterId) {
            var projectId = target.projectId || ""
            var volumeId = target.volumeId || ""
            var chapterId = target.chapterId
            appController.openWriting(
                projectId,
                window.projectTitleById(projectId) || result.title || qsTr("作品")
            )
            // 标题/备注同样要等目标章节打开，但不选中正文范围。
            window.schedulePendingSearchReveal(
                projectId,
                volumeId,
                chapterId,
                result.byteStart,
                result.byteEnd,
                result.scope === "chapterBody"
            )
            return true
        }

        if (target.starmapId) {
            var id = String(target.starmapId)
            var title = window.searchPathTail(result.path) || qsTr("星图")
            if ((target.nodeId || target.edgeId || target.embedId
                    || target.linkId)
                    && result.scope !== "starmapTitle") {
                appController.openRootStarmap(id, title)
                // 不立即关闭浮层：等目标真正选中并居中后再关闭；
                // 内部链接无法解析 owner 时保留搜索并提示，而不是只打开星图。
                window.schedulePendingStarmapSearchTarget(target)
            } else {
                if (!window.openRootStarmapTarget(id, title)) {
                    globalSearchOverlay.showMessage(qsTr("无法打开该星图"))
                    return false
                }
                globalSearchOverlay.close()
            }
            return true
        }

        if (target.settingKey || target.settingSection) {
            window.openSettingsDialog(target.settingSection || "", target.settingKey || "")
            globalSearchOverlay.close()
            return true
        }

        if (target.projectId) {
            appController.openWriting(
                target.projectId,
                window.projectTitleById(target.projectId) || result.title || qsTr("作品")
            )
            globalSearchOverlay.close()
            return true
        }

        globalSearchOverlay.showMessage(qsTr("该结果没有可导航的目标"))
        return false
    }

    function openConflictInProject(targetKind, projectId, path) {
        // Issue #902 第二十轮：App 冲突在 SyncPage 内部处理，不走 openWriting。
        if (targetKind === "app") return
        if (!projectId) return  // project target requires projectId
        // Issue #984：从星图打开冲突前必须先提交节点编辑；失败时不要关设置，
        // 也不要写 pendingConflict，避免污染下一次打开状态。
        if (!window.flushStarmapBeforeRouteChange()) return
        // 关闭设置页，让写作工作区可见。
        if (settingsDialogLoader.item) settingsDialogLoader.item.close()
        // Issue #770 评论 5842877986: 先写 pending（projectId + path）再切作品，
        // 等 WritingWorkspace projectReady 信号到来且 projectId 匹配时再消费。
        window.pendingConflictProjectId = projectId
        window.pendingConflictPath = path || ""
        appController.openWriting(projectId, window.projectTitleById(projectId))
        // 不要求这一轮同步先结束；打开作品与同步是否在跑互不影响。
        // 若 Loader 已存在且项目已切到位，立即消费；否则等 projectReady。
        window.applyPendingConflictPath()
    }

    function openSyncDialog() {
        // Issue #696 评论 5698002089: 不在此处 load_local_settings()。
        // 打开设置/同步界面只负责开窗；本地主题设置只能由工作区初始化
        // internal_open_data_root() -> load_local_settings() 或无工作区的
        // load_app_theme_mode() 加载。UI 打开动作重新加载全局本地设置会触发
        // settings_changed -> themeController.reload()，导致主题异常切换。
        // 同步配置刷新由 SettingsDialog.onOpened 的 syncBackendRef.load_sync_config() 负责。
        window.openSettingsDialog();
    }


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

    // Issue #982：全局搜索浮层与待定位结果。
    property bool globalSearchVisible: false
    property var globalSearchContext: ({})
    property var pendingSearchReveal: null
    property var pendingStarmapSearchTarget: null
    property var pendingAnnotationMapTarget: null
    property var pendingAnnotationChapter: null
    property int searchNavigationSerial: 0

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
        workspaceBackendRef: workspaceBackend
        projectBackendRef: projectBackend
        appBackendRef: appBackend
        starmapBackendRef: starmapBackend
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

    // Issue #1062 1.3：关窗流程先异步等待正文 durable 回执 + 同步前落盘，
    // 不允许在 GUI 线程同步等待保存。超时 / 失败按现有策略提示并拒绝关窗。
    property bool closeFlushInProgress: false
    property bool closeFlushPassed: false
    property int closeFlushSerial: 0

    Timer {
        id: closeFlushTimeoutTimer
        interval: 8000
        repeat: false
        onTriggered: {
            if (!window.closeFlushInProgress) return
            window.closeFlushInProgress = false
            window.closeFlushSerial += 1
            // 关窗被拒绝，恢复自动同步；下一次关窗重新等正文落盘。
            window.autoSyncShutdown = false
            window.showPassiveNotification(qsTr("正文保存超时，已取消关闭"), 8000)
        }
    }

    property bool closeAfterStarmapMove: false
    Connections {
        target: starmapBackend
        function onStarmap_scene_move_finished(key, requestId, resultJson, edgesJson) {
            var result = JSON.parse(resultJson)
            if (!result.success) {
                window.closeAfterStarmapMove = false
                window.showPassiveNotification(qsTr("星图") + "：" + qsTr("操作失败"), 5000)
            } else if (window.closeAfterStarmapMove && !starmapBackend.has_pending_scene_moves()) {
                window.closeAfterStarmapMove = false
                Qt.callLater(function() { window.close() })
            }
        }
    }

    onClosing: function(close) {
        // 嵌入写作侧栏的星图也走同一个退出屏障，不提前退出仍在写盘的 Core 任务。
        if (starmapBackend && starmapBackend.has_pending_scene_moves()) {
            close.accepted = false
            window.closeAfterStarmapMove = true
            return
        }
        // Issue #1047：退出前立即保存当前章节光标/滚动位置。
        if (appController.inWriting && writingWorkspaceLoader.item)
            writingWorkspaceLoader.item.saveActiveViewState()

        // Issue #1062 1.3：第一次关窗只发起异步 flush 并拒绝本次关闭；
        // 正文 durable 回执成功后再显式关窗进入统计收尾。
        if (!window.closeFlushPassed) {
            close.accepted = false
            if (window.closeFlushInProgress) return
            // 星图内联草稿属于当前画布；关窗和切图一样需要先提交它。
            if (!window.flushStarmapBeforeRouteChange()) return
            window.closeFlushInProgress = true
            window.closeFlushSerial += 1
            // 等待回执期间不再启动新的自动同步；被拒绝关窗时恢复。
            window.autoSyncShutdown = true
            var flushSerial = window.closeFlushSerial
            var proceed = function(ok, reason) {
                if (flushSerial !== window.closeFlushSerial) return
                closeFlushTimeoutTimer.stop()
                window.closeFlushInProgress = false
                if (!ok) {
                    window.autoSyncShutdown = false
                    window.showPassiveNotification(
                        qsTr("正文尚未保存，已取消关闭：%1")
                            .arg(reason || qsTr("保存当前章节失败")), 8000)
                    return
                }
                window.closeFlushPassed = true
                Qt.callLater(function() { window.close() })
            }
            closeFlushTimeoutTimer.start()
            try {
                window.preSyncBarrier(function(ok) {
                    proceed(ok, window.manualSyncBarrierFailureReason)
                })
            } catch (e) {
                proceed(false, e && e.toString ? e.toString() : "")
            }
            return
        }

        if (editorBackend) {
            // 先结算并正式结束计时会话、投递最后切片，再尽量等统计 writer 落盘。
            // Issue #1075：统计失败只提示/记日志，不再拒绝关窗或恢复关窗屏障；
            // 正文保存已经单独守卫，统计不能限制用户退出应用。
            var statsCloseError = editorBackend.close_writing_session_and_wait("close")
            if (statsCloseError && statsCloseError.length > 0) {
                console.warn("writing stats close flush failed:", statsCloseError)
                window.showPassiveNotification(qsTr("写作统计尚未保存：%1").arg(statsCloseError), 8000)
            }
        }
        // 真正要退出时才停自动同步。
        window.autoSyncShutdown = true
        if (autoSyncWakeTimer) autoSyncWakeTimer.stop()
        if (appController.inWriting) {
            editorBackend.flush_recent_edits();
        }
        // 应用关闭前 flush pending settings save
        if (settingsBackend) {
            settingsBackend.flush_pending_settings_save();
        }
    }

    // ── Issue #983：自动同步唤醒 Timer ──
    // 只做唤醒；后端按持久化配置、Core last_attempt_time 和本进程实际开始时间
    // 判断是否到期。设置关闭、无工作区、同步进行中或手动 pending 时后端返回 false。
    Timer {
        id: autoSyncWakeTimer
        interval: 30000
        repeat: true
        running: !window.autoSyncShutdown
        onTriggered: window.maybeStartAutoSync("timer")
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

    function applyState(state) {
        appController.applyState(state);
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
                        appController.starmapTitle = title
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
                        window.pendingAnnotationChapter = null
                    }
                }
                onChapterLoadFailed: function(projectId, volumeId, chapterId, reason) {
                    window.handleSearchChapterLoadFailed(projectId, volumeId, chapterId, reason)
                    if (window.pendingAnnotationChapter
                            && window.pendingAnnotationChapter.projectId === projectId
                            && window.pendingAnnotationChapter.chapterId === chapterId) {
                        window.pendingAnnotationChapter = null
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
    Rectangle {
        id: manualSyncFeedbackBanner
        readonly property bool bannerShown:
            window.manualSyncFeedbackVisible && window.manualSyncFeedbackText.length > 0
        property real bannerReveal: bannerShown ? 1 : 0
        visible: bannerShown || bannerReveal > 0.001
        opacity: bannerReveal
        transform: Translate { y: (1 - manualSyncFeedbackBanner.bannerReveal) * 8 }
        Behavior on bannerReveal {
            NumberAnimation { duration: motion.menuMs; easing.type: Easing.OutCubic }
        }
        z: 1000
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 16
        width: Math.min(parent.width - 32, 620)
        height: feedbackColumn.implicitHeight + 24
        radius: designTokens.radiusSm
        color: Kirigami.Theme.backgroundColor
        border.width: 1
        border.color: window.manualSyncFeedbackIsError
            ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.highlightColor

        ColumnLayout {
            id: feedbackColumn
            anchors.fill: parent
            anchors.margins: 12
            spacing: 6

            RowLayout {
                Layout.fillWidth: true
                Label {
                    Layout.fillWidth: true
                    text: window.manualSyncFeedbackIsError
                        ? (window.manualSyncOperationId ? qsTr("同步未完成") : qsTr("同步未开始"))
                        : qsTr("同步状态")
                    font.bold: true
                    color: window.manualSyncFeedbackIsError
                        ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
                }
                ToolButton {
                    text: qsTr("关闭")
                    onClicked: window.manualSyncFeedbackVisible = false
                }
            }

            Label {
                Layout.fillWidth: true
                Layout.maximumHeight: Math.max(80, Math.min(220, window.height * 0.32))
                text: window.manualSyncFeedbackText
                wrapMode: Text.Wrap
                maximumLineCount: 9
                elide: Text.ElideRight
                color: Kirigami.Theme.textColor
            }
        }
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


    MotionDialog {
        id: inputDialog
        property string actionType: ""
        property string projectId: ""
        property string volumeId: ""
        property string chapterId: ""
        property string defaultText: ""
        property string dialogTitle: qsTr("请输入")

        modal: true
        anchors.centerIn: Overlay.overlay
        width: 340
        title: inputDialog.dialogTitle

        ColumnLayout {
            width: parent.width
            spacing: Kirigami.Units.smallSpacing

            Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: {
                    if (inputDialog.actionType === "volume") return qsTr("卷名称");
                    if (inputDialog.actionType === "chapter") return qsTr("章节名称");
                    return qsTr("新名称");
                }
            }

            TextField {
                selectionColor: "transparent"
                selectedTextColor: color
                id: inputField
                Layout.fillWidth: true
                placeholderText: {
                    if (inputDialog.actionType === "volume") return qsTr("例如：第一卷");
                    if (inputDialog.actionType === "chapter") return qsTr("例如：第一章");
                    return qsTr("请输入新名称");
                }
                onAccepted: confirmInputButton.clicked()
                RoundedTextSelection {
                    target: parent
                }
            }
        }

        footer: DialogButtonBox {
            Button {
                text: qsTr("取消")
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
            Button {
                id: confirmInputButton
                text: qsTr("确定")
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
                onClicked: {
                    var title = inputField.text.trim();
                    // 章节允许空标题，后端会兜底生成默认标题
                    var allowEmpty = (inputDialog.actionType === "chapter");
                    if (title !== "" || allowEmpty) {
                        if (inputDialog.actionType === "volume") {
                            projectController.createVolume(inputDialog.projectId, title);
                        } else if (inputDialog.actionType === "chapter") {
                            projectController.createChapter(inputDialog.projectId, inputDialog.volumeId, title);
                        } else if (inputDialog.actionType === "rename_project") {
                            projectController.renameProject(inputDialog.projectId, title);
                        } else if (inputDialog.actionType === "rename_volume") {
                            projectController.renameVolume(inputDialog.projectId, inputDialog.volumeId, title);
                        } else if (inputDialog.actionType === "rename_chapter") {
                            projectController.renameChapter(inputDialog.projectId, inputDialog.volumeId, inputDialog.chapterId, title);
                        }
                    }
                    inputDialog.close();
                }
            }
        }

        onOpened: {
            inputField.text = inputDialog.defaultText;
        }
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
            window.globalSearchVisible = false
            window.invalidateSearchNavigation()
        }
    }
}
