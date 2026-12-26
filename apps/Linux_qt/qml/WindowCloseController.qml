// =============================================================================
// WindowCloseController.qml — 窗口关闭保存屏障与星图延迟关闭
// =============================================================================

import QtQuick

QtObject {
    id: controller

    property var windowRef: null
    property var appControllerRef: null
    property var starmapBackendRef: null
    property var writingWorkspaceLoaderRef: null
    property var editorBackendRef: null
    property var settingsBackendRef: null
    property var syncUiRef: null

    // Issue #1062 1.3：关窗流程先异步等待正文 durable 回执 + 同步前落盘，
    // 不允许在 GUI 线程同步等待保存。超时 / 失败按现有策略提示并拒绝关窗。
    property bool closeFlushInProgress: false
    property bool closeFlushPassed: false
    property int closeFlushSerial: 0

    property var closeFlushTimeoutTimer: Timer {
        interval: 8000
        repeat: false
        onTriggered: {
            if (!controller.closeFlushInProgress) return
            controller.closeFlushInProgress = false
            controller.closeFlushSerial += 1
            // 关窗被拒绝，恢复自动同步；下一次关窗重新等正文落盘。
            controller.syncUiRef.autoSyncShutdown = false
            controller.windowRef.showPassiveNotification(qsTr("正文保存超时，已取消关闭"), 8000)
        }
    }

    property bool closeAfterStarmapMove: false
    property var starmapConnections: Connections {
        target: controller.starmapBackendRef
        function onStarmap_scene_move_finished(key, requestId, resultJson, edgesJson) {
            var result = JSON.parse(resultJson)
            if (!result.success) {
                controller.closeAfterStarmapMove = false
                controller.windowRef.showPassiveNotification(qsTr("星图") + "：" + qsTr("操作失败"), 5000)
            } else if (controller.closeAfterStarmapMove && !controller.starmapBackendRef.has_pending_scene_moves()) {
                controller.closeAfterStarmapMove = false
                Qt.callLater(function() { controller.windowRef.close() })
            }
        }
    }

    function handleClosing(close) {
        // 嵌入写作侧栏的星图也走同一个退出屏障，不提前退出仍在写盘的 Core 任务。
        if (starmapBackendRef && starmapBackendRef.has_pending_scene_moves()) {
            close.accepted = false
            controller.closeAfterStarmapMove = true
            return
        }
        // Issue #1047：退出前立即保存当前章节光标/滚动位置。
        if (appControllerRef.inWriting && writingWorkspaceLoaderRef.item)
            writingWorkspaceLoaderRef.item.saveActiveViewState()

        // Issue #1062 1.3：第一次关窗只发起异步 flush 并拒绝本次关闭；
        // 正文 durable 回执成功后再显式关窗进入统计收尾。
        if (!controller.closeFlushPassed) {
            close.accepted = false
            if (controller.closeFlushInProgress) return
            // 星图内联草稿属于当前画布；关窗和切图一样需要先提交它。
            if (!windowRef.flushStarmapBeforeRouteChange()) return
            controller.closeFlushInProgress = true
            controller.closeFlushSerial += 1
            // 等待回执期间不再启动新的自动同步；被拒绝关窗时恢复。
            syncUiRef.autoSyncShutdown = true
            var flushSerial = controller.closeFlushSerial
            var proceed = function(ok, reason) {
                if (flushSerial !== controller.closeFlushSerial) return
                controller.closeFlushTimeoutTimer.stop()
                controller.closeFlushInProgress = false
                if (!ok) {
                    syncUiRef.autoSyncShutdown = false
                    windowRef.showPassiveNotification(
                        qsTr("正文尚未保存，已取消关闭：%1")
                            .arg(reason || qsTr("保存当前章节失败")), 8000)
                    return
                }
                controller.closeFlushPassed = true
                Qt.callLater(function() { windowRef.close() })
            }
            controller.closeFlushTimeoutTimer.start()
            try {
                windowRef.preSyncBarrier(function(ok) {
                    proceed(ok, windowRef.manualSyncBarrierFailureReason)
                })
            } catch (e) {
                proceed(false, e && e.toString ? e.toString() : "")
            }
            return
        }

        if (editorBackendRef) {
            // 先结算并正式结束计时会话、投递最后切片，再尽量等统计 writer 落盘。
            // Issue #1075：统计失败只提示/记日志，不再拒绝关窗或恢复关窗屏障；
            // 正文保存已经单独守卫，统计不能限制用户退出应用。
            var statsCloseError = editorBackendRef.close_writing_session_and_wait("close")
            if (statsCloseError && statsCloseError.length > 0) {
                console.warn("writing stats close flush failed:", statsCloseError)
                windowRef.showPassiveNotification(qsTr("写作统计尚未保存：%1").arg(statsCloseError), 8000)
            }
        }
        // 真正要退出时才停自动同步。
        syncUiRef.autoSyncShutdown = true
        if (syncUiRef.autoSyncWakeTimer) syncUiRef.autoSyncWakeTimer.stop()
        if (appControllerRef.inWriting) {
            editorBackendRef.flush_recent_edits();
        }
        // 应用关闭前 flush pending settings save
        if (settingsBackendRef) {
            settingsBackendRef.flush_pending_settings_save();
        }
    }

}
