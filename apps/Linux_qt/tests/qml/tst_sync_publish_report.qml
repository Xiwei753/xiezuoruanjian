import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    width: 900
    height: 650
    Sujian.SyncPage { id: page }
    QtObject {
        id: backend
        signal sync_action_completed()
        signal sync_status_changed()
        signal sync_config_changed()
        readonly property bool sync_enabled: true
        readonly property bool sync_can_run: true
        readonly property bool has_sync_token: false
        readonly property bool manual_sync_pending: false
        readonly property string sync_remote_url: ""
        readonly property string sync_branch: "main"
        readonly property string sync_username: ""
        readonly property string sync_block_reason: ""
        readonly property string last_manual_sync_request: ""
    }


    TestCase {
        name: "SyncPublishReport"

        function init() {
            page.resultText = ""
            page.lastFullSyncState = ""
            page.lastSyncReport = ""
            page.syncBackendRef = null
            page.activeOperationId = ""
            page.activeOperationKind = ""
            page.currentSyncOperationState = ""
            page.currentSyncInProgress = false
        }

        function setHistory(attempt, status, targets, report) {
            page.lastFullSyncState = JSON.stringify({
                last_attempt_time: attempt, overall_status: status, failed_targets: targets
            })
            page.lastSyncReport = report ? JSON.stringify(report) : ""
        }

        function test_previous_success_one_second_earlier_is_not_latest_report() {
            setHistory(101, "recoverable_error", ["private-group"],
                       {attempted_at: 100, completed_groups: 2, failures: []})
            page.updatePersistedSyncReportText()
            verify(page.resultText.includes("最近一次实际开始：" + new Date(101000).toLocaleString()))
            verify(page.resultText.includes("同步失败"))
            verify(page.resultText.includes("1 个数据组未同步"))
            verify(!page.resultText.includes("同步完成"))
            verify(!page.resultText.includes("private-group"))
        }

        function test_same_second_success_does_not_override_failed_state() {
            setHistory(100, "recoverable_error", [],
                       {attempted_at: 100, completed_groups: 2, failures: []})
            page.updatePersistedSyncReportText()
            verify(page.resultText.includes("同步失败"))
            verify(!page.resultText.includes("同步完成"))
        }

        function test_missing_report_shows_failure_without_group_details() {
            setHistory(100, "recoverable_error", [], null)
            page.updatePersistedSyncReportText()
            verify(page.resultText.includes("这次同步没有留下完整报告"))
        }

        function test_current_operation_precedes_history_but_other_kind_does_not() {
            page.syncBackendRef = backend
            setHistory(100, "success", [], {attempted_at: 100, completed_groups: 2, failures: []})
            page.currentSyncOperationState = JSON.stringify({
                operationId: "run", operationKind: "sync", summaryKey: "sync.status.already_running"
            })
            page.currentSyncInProgress = true
            page.updateSyncResultText()
            compare(page.resultText, "正在同步...")

            page.currentSyncInProgress = false
            page.updateSyncResultText()
            verify(page.resultText.includes("同步完成"))

            page.activeOperationId = "run"
            page.activeOperationKind = "diagnose"
            page.updateSyncResultText()
            verify(page.resultText.includes("同步完成"))

            page.activeOperationKind = "sync"
            page.updateSyncResultText()
            compare(page.resultText, "同步正在运行中")
        }

        function test_groups_render_localized_counts_without_internal_fields() {
            setHistory(100, "partial_conflict", ["private-group"], {
                attempted_at: 100, completed_groups: 2, failed_groups: 1, pending_groups: 0,
                failures: [{target_kind: "project", error_category: "conflict",
                            group_id: "private-group", path: "private-path", detail: "private-detail"}]
            })
            page.updatePersistedSyncReportText()
            verify(page.resultText.includes("成功 2 组，失败 1 组"))
            verify(page.resultText.includes("冲突：1 组"))
            verify(!page.resultText.includes("private-"))
        }


        function test_global_publish_failure_does_not_look_complete() {
            page.lastFullSyncState = JSON.stringify({last_attempt_time: 100, overall_status: "recoverable_error"})
            page.lastSyncReport = JSON.stringify({
                attempted_at: 100,
                completed_groups: 151, failed_groups: 0, pending_groups: 0,
                failures: [{target_kind: "global", phase: "remote_publish", error_category: "remote_publish_network"}]
            })
            page.updatePersistedSyncReportText()
            verify(page.resultText.includes("同步未完成"))
            verify(page.resultText.includes("已处理 151 组"))
            verify(page.resultText.includes("未能确认上传到远端"))
            verify(!page.resultText.includes("同步完成"))
        }
    }
}
