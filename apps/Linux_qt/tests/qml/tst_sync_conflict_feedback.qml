import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    width: 850
    height: 470
    readonly property string firstPath: "volumes/v1/chapters/c1/chapter.md"
    readonly property string secondPath: "volumes/v1/chapters/c2/chapter.md"

    QtObject {
        id: backend
        property string previewReply: ""
        property string resolutionReply: ""
        property var calls: []
        function load_sync_conflict_preview(kind, project, path) {
            calls = calls.concat([{kind, project, path, action: "preview"}])
            return previewReply
        }
        function resolve_conflict_take_remote(kind, project, path) {
            calls = calls.concat([{kind, project, path, action: "take_remote"}])
            return resolutionReply
        }
    }

    Sujian.SyncConflictPanel {
        id: panel
        anchors.fill: parent
        dt: ({})
        syncBackendRef: backend
        projectId: "synthetic"
        conflicts: []
    }

    SignalSpy {
        id: resolvedSpy
        target: panel
        signalName: "conflictsResolved"
    }

    TestCase {
        name: "SyncConflictFeedback"
        when: windowShown

        function init() {
            panel.conflicts = []
            panel.targetKind = "project"
            backend.calls = []
            backend.resolutionReply = JSON.stringify({success: true, data: {resolved: false}})
            backend.previewReply = validPreview("", false)
            resolvedSpy.clear()
        }

        function validPreview(remoteContent, deleted) {
            return JSON.stringify({success: true, data: {preview: {
                localContent: "", remoteContent, remoteDeleted: deleted
            }}})
        }

        function test_failed_preview_is_visible_and_can_retry() {
            backend.previewReply = JSON.stringify({success: false, messageKey: "error.io",
                rawError: "/private/snapshot/path"})
            panel.conflicts = [{localPath: firstPath, kind: "both_changed"}]
            compare(panel.preview, null)
            const error = findChild(panel, "conflictPreviewFailure")
            verify(error !== null && error.visible)
            verify(error.text.indexOf("/private/") < 0)
            backend.previewReply = validPreview("", false)
            const retry = findChild(panel, "retryConflictPreview")
            verify(retry !== null && retry.visible)
            mouseClick(retry)
            compare(backend.calls.length, 2)
            compare(panel.preview.remoteContent, "")
            verify(panel.remoteTextAvailable)
            verify(!error.visible)
        }

        function test_missing_remote_preview_is_not_empty_or_deleted() {
            backend.previewReply = validPreview(null, false)
            panel.conflicts = [{localPath: firstPath, kind: "both_changed"}]
            verify(!panel.remoteTextAvailable)
            verify(!panel.remoteDeleted)
            const hint = findChild(panel, "missingRemoteConflictPreview")
            verify(hint !== null && hint.visible)

            backend.previewReply = validPreview(null, true)
            panel.loadPreview()
            verify(panel.remoteDeleted)
            verify(!hint.visible)
        }

        function test_app_conflict_skips_preview_and_malformed_reply_reports_failure() {
            panel.targetKind = "app"
            panel.conflicts = [{localPath: "settings.sync.json"}]
            compare(backend.calls.length, 0)
            verify(!findChild(panel, "conflictPreviewFailure").visible)
            backend.resolutionReply = "not JSON"
            panel.resolveAction("take_remote")
            const failure = findChild(panel, "conflictResolutionFailure")
            verify(failure.visible)
            verify(failure.text.indexOf("not JSON") < 0)
            compare(resolvedSpy.count, 0)
        }

        function test_failed_resolution_is_visible_and_keeps_conflict_selected() {
            panel.conflicts = [{localPath: firstPath}, {localPath: secondPath}]
            backend.resolutionReply = JSON.stringify({success: false, messageKey: "error.io",
                rawError: "/private/working-copy", message: "raw diagnostic"})
            panel.resolveAction("take_remote")
            const failure = findChild(panel, "conflictResolutionFailure")
            verify(failure !== null && failure.visible)
            verify(failure.text.indexOf("读写") >= 0)
            verify(failure.text.indexOf("/private/") < 0 && failure.text.indexOf("raw") < 0)
            compare(resolvedSpy.count, 0)
            compare(panel.selectedConflictPath, firstPath)
            panel.selectIndex(1)
            verify(!failure.visible)
            compare(panel.selectedConflictPath, secondPath)
            backend.resolutionReply = JSON.stringify({success: true, data: {resolved: false}})
            panel.resolveAction("take_remote")
            compare(resolvedSpy.count, 1)
            verify(!failure.visible)
        }
    }
}
