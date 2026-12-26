// =============================================================================
// SyncUiController.qml — 同步 / 前台计时 / 关窗前保存屏障的 QML 事务协调层
// =============================================================================
//
// 层级：Linux_qt UI 层（由 main.qml 实例化）
// 职责：30 秒唤醒自动同步、手动同步请求与反馈状态机、写作计时前台切片、
//       工作区切换屏障；业务判断和实际同步仍在 Rust SyncBackend。
// 约束：不渲染界面；只调用 backend 并维护同步反馈所需的展示状态。
// =============================================================================

import QtQuick
import QtQuick.Window

QtObject {
    id: controller

    property var windowRef: null
    property var appControllerRef: null
    property var syncBackendRef: null
    property var editorBackendRef: null
    property var settingsBackendRef: null
    property var appBackendRef: null
    property bool rootHasWorkspaceValue: false
    property var workspaceLoader: null

    // Issue #981：正文页 + 应用/窗口前台才允许累计写作计时。离开正文、切应用、
    // 锁屏、最小化或隐藏窗口立即结束当前切片；回到前台只解除暂停，不补算离开时间。
    readonly property bool writingSessionApplicationActive: Qt.application.state === Qt.ApplicationActive
    readonly property bool writingSessionForeground: rootHasWorkspaceValue
        && appControllerRef && (appControllerRef.inWriting || appControllerRef.inStarmap)
        && writingSessionApplicationActive
        && windowRef && windowRef.active
        && windowRef.visibility !== Window.Minimized
        && windowRef.visibility !== Window.Hidden

    function syncWritingSessionLifecycle() {
        if (!editorBackendRef || !appControllerRef) return
        if (!appControllerRef.inWriting && !appControllerRef.inStarmap) {
            editorBackendRef.close_writing_session("leftEditor")
            return
        }
        if (!writingSessionApplicationActive) {
            editorBackendRef.pause_writing_session("background")
        } else if (!windowRef || !windowRef.active || windowRef.visibility === Window.Minimized
                || windowRef.visibility === Window.Hidden) {
            editorBackendRef.pause_writing_session("windowInactive")
        } else {
            editorBackendRef.resume_writing_session()
        }
    }

    property var windowConnections: Connections {
        target: controller.windowRef
        function onActiveChanged() { controller.syncWritingSessionLifecycle() }
        function onVisibilityChanged() {
            controller.syncWritingSessionLifecycle()
            controller.noteWindowForegroundState()
        }
    }
    onWritingSessionForegroundChanged: syncWritingSessionLifecycle()

    property var appControllerConnections: Connections {
        target: controller.appControllerRef
        function onInWritingChanged() {
            // 视口快照已由 AppController.beforeLeaveWriting 在路由改变前保存。
            controller.syncWritingSessionLifecycle()
        }
    }

    // Issue #981：写作中每 30 秒把已经测量的前台切片交给 Core；没有输入也继续
    // 计时（思考时间不能因为“最近没按键”被扣掉）。
    property var writingSessionHeartbeatTimer: Timer {
        interval: 30000
        repeat: true
        running: writingSessionForeground
        onTriggered: {
            if (editorBackendRef) editorBackendRef.writing_session_heartbeat()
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
            if (editorBackendRef) {
                editorBackendRef.flush_recent_edits()
            }
            if (settingsBackendRef) {
                if (!settingsBackendRef.flush_pending_settings_save()) {
                    finish(false, qsTr("保存应用设置失败"))
                    return
                }
            }
            finish(true, "")
        }
        if (appControllerRef && appControllerRef.inWriting && workspaceLoader && workspaceLoader.item) {
            var workspace = workspaceLoader.item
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
        if (!appBackendRef || typeof appBackendRef.log_qml !== "function") return
        try {
            appBackendRef.log_qml(level, "sync", event, message)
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
            operationId = String(syncBackendRef.start_auto_sync(trigger) || "").trim()
        } catch (e) {
            logAutoSyncEvent("warn", "auto_sync_dispatch_failed",
                                    "trigger=" + trigger + ", error=" + e)
            return
        }
        if (operationId.length > 0) {
            logAutoSyncEvent("info", "auto_sync_started",
                                    "trigger=" + trigger + ", operation_id=" + operationId)
            return
        }
        logAutoSyncEvent("info", "auto_sync_not_started",
                                "trigger=" + trigger + ", reason=backend_recheck")
    }

    function maybeStartAutoSync(trigger) {
        if (autoSyncShutdown || !syncBackendRef || typeof syncBackendRef.auto_sync_due !== "function")
            return false
        var due = false
        try {
            due = syncBackendRef.auto_sync_due(trigger) === true
        } catch (e) {
            logAutoSyncEvent("warn", "auto_sync_due_failed",
                                    "trigger=" + trigger + ", error=" + e)
            return false
        }
        if (!due) return false

        // Issue #1065：Core 账本里没有待上传的已落盘变更、且当前不在写作会话中时，
        // 本轮只做轻量探测（Core 只读 HEAD/版本 checkpoint），不进入写作区保存
        // 屏障；写作会话期间仍先保存再发布，避免下载覆盖正在编辑的正文。
        var hasPending = true
        try {
            if (typeof syncBackendRef.has_pending_sync_mutations === "function") {
                hasPending = syncBackendRef.has_pending_sync_mutations() === true
            }
        } catch (e) {
            hasPending = true
        }
        if (!hasPending && !appControllerRef.inWriting) {
            autoSyncLastPreflightFailureReason = ""
            dispatchAutoSync(trigger)
            return true
        }

        // Issue #1062 1.3：屏障异步完成后才发起同步；等待期间若窗口已进入
        // 退出流程则放弃本次自动同步。
        preSyncBarrier(function(barrierPassed) {
            if (autoSyncShutdown) return
            if (!barrierPassed) {
                var reason = manualSyncBarrierFailureReason || qsTr("保存失败")
                // 同一失败原因不每 30 秒重复刷日志；原因变化时再记一次。
                if (reason !== autoSyncLastPreflightFailureReason) {
                    autoSyncLastPreflightFailureReason = reason
                    logAutoSyncEvent("warn", "auto_sync_preflight_failed",
                                            "trigger=" + trigger + ", reason=" + reason)
                }
                return
            }
            autoSyncLastPreflightFailureReason = ""
            dispatchAutoSync(trigger)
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
        if (!windowRef) return
        if (windowRef.visibility === Window.Minimized || windowRef.visibility === Window.Hidden) {
            windowInBackground = true
            return
        }
        if (!windowInBackground) return
        windowInBackground = false
        if (!rootHasWorkspaceValue) return
        Qt.callLater(function() {
            maybeStartAutoSync("handoff")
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
        if (!appBackendRef || typeof appBackendRef.log_qml !== "function") return
        try {
            appBackendRef.log_qml("info", "sync", event, message)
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
        if (!syncBackendRef) return null
        var raw = syncBackendRef.sync_operation_state || ""
        if (raw === "") return null
        try { return JSON.parse(raw) } catch (e) { return null }
    }

    function manualSyncStateFeedback(state) {
        var status = state.statusCode || ""
        var pending = syncBackendRef && syncBackendRef.manual_sync_pending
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
        if (!syncBackendRef || !syncBackendRef.sync_in_progress) return null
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

        if (!syncBackendRef)
            return showManualSyncNotStarted(qsTr("同步服务当前不可用"), "manual_sync_backend_unavailable")

        logManualSyncEvent("manual_sync_requested",
            "source=" + manualSyncSource + " phase=entry")

        try {
            manualSyncRequestId = String(syncBackendRef.record_manual_sync_request(manualSyncSource) || "").trim()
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
            preSyncBarrier(function(barrierPassed) {
                if (requestSerial !== manualSyncRequestSerial) return
                try {
                    continueManualSyncAfterBarrier(barrierPassed)
                } finally {
                    manualSyncPreparing = false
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
            returnedOperationId = String(syncBackendRef.perform_sync(manualSyncSource, manualSyncRequestId) || "").trim()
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
        var syncIsInProgress = Boolean(syncBackendRef.sync_in_progress)
        var manualSyncIsPending = Boolean(syncBackendRef.manual_sync_pending)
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

    // Issue #983：自动同步唤醒 Timer。只做唤醒；后端按持久化配置、
    // Core last_attempt_time 和本进程实际开始时间判断是否到期。
    property var autoSyncWakeTimer: Timer {
        interval: 30000
        repeat: true
        running: !controller.autoSyncShutdown
        onTriggered: controller.maybeStartAutoSync("timer")
    }
}
