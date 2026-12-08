import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    width: 900
    height: 650
    Sujian.SyncPage { id: page }

    TestCase {
        name: "SyncPublishReport"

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
