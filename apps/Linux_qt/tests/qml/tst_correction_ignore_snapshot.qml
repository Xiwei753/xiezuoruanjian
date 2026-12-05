import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    QtObject {
        id: editor
        property double text_revision: 7
        property string plain_text: "typo other"
        signal text_changed()
        signal editor_change_applied(string cause, int insertedChars, int deletedChars,
            double baseRevision, double newRevision, string editRangesJson, string changesJson,
            int oldSelectionAnchor, int oldSelectionHead, int newSelectionAnchor, int newSelectionHead,
            string beforeTextSha256, string afterTextSha256)
    }

    QtObject {
        id: backend
        property var requests: []
        property bool ignoreSucceeds: true
        property string save_status: ""
        property int word_count: 0
        signal correction_check_ready(int requestId, double revision, string snapshotJson)
        signal correction_check_failed(int requestId, double revision, string message)
        signal correction_edits_applied(int requestId, string projectId, string chapterId,
            double revision, bool success, string message)
        function request_correction_snapshot(id, project, chapter, epoch, revision, text) {
            requests = requests.concat([{id, kind: "restore"}])
        }
        function request_correction_pending(id, project, chapter, epoch, revision, text) {
            requests = requests.concat([{id, kind: "scan"}])
        }
        function ignore_correction() {
            return JSON.stringify({success: ignoreSucceeds, data: {ignored: ignoreSucceeds}})
        }
        function remove_correction_ignore() {
            return JSON.stringify({success: true})
        }
    }

    Sujian.EditorController {
        id: controller
        dt: ({})
        editorBackendRef: backend
        targetEditorItem: editor
        projectId: "test-project"
        volumeId: "test-volume"
        chapterId: "test-chapter"
        editorDocumentProjectId: projectId
        editorDocumentVolumeId: volumeId
        editorDocumentChapterId: chapterId
    }

    TestCase {
        name: "CorrectionIgnoreSnapshot"
        property var ignoredSuggestion: ({ruleId: "typing", original: "typo",
            startByte: 0, endByte: 4, startUtf16: 0, endUtf16: 4, textRevision: 7})
        property var otherSuggestion: ({ruleId: "other", original: "other",
            startByte: 5, endByte: 10, startUtf16: 5, endUtf16: 10, textRevision: 7})

        function init() {
            controller.applicationForeground = false
            controller.invalidateCorrectionResults(true)
            backend.requests = []
            backend.ignoreSucceeds = true
            controller.syncCorrectionTracking(editor.plain_text, 7)
            controller.updateCorrectionSuggestions([ignoredSuggestion])
        }

        function respond(id, suggestions) {
            backend.correction_check_ready(id, 7, JSON.stringify({
                textRevision: 7, suggestions, checkedRanges: [], hasUncheckedSegments: false
            }))
        }

        function test_late_restore_cannot_reintroduce_ignored_suggestion() {
            controller.requestCorrectionSnapshot()
            const stale = backend.requests[0].id
            verify(controller.ignoreCorrection(ignoredSuggestion, "once"))
            compare(controller.correctionSuggestions.length, 0)
            respond(stale, [ignoredSuggestion, otherSuggestion])
            compare(controller.correctionSuggestions.length, 0)
            compare(backend.requests.length, 2)
            compare(backend.requests[1].kind, "restore")
            respond(backend.requests[1].id, [otherSuggestion])
            compare(controller.correctionSuggestions.length, 1)
            compare(controller.correctionSuggestions[0].original, "other")
            verify(!controller.correctionCheckPending)
        }

        function test_late_scan_failure_releases_single_flight_and_refreshes_cache() {
            controller.applicationForeground = true
            const initial = backend.requests[0].id
            respond(initial, [ignoredSuggestion])
            controller.correctionDirty = true
            verify(controller.requestCorrectionChapter())
            const stale = backend.requests[1].id
            verify(controller.ignoreCorrection(ignoredSuggestion, "permanent"))
            verify(controller.correctionScanRunning)
            backend.correction_check_failed(stale, 7, "stale diagnostic")
            verify(!controller.correctionScanRunning)
            compare(controller.correctionError, "")
            compare(backend.requests.length, 3)
            compare(backend.requests[2].kind, "restore")
            respond(backend.requests[2].id, [])
            verify(!controller.correctionCheckPending)
        }

        function test_restore_preference_refreshes_after_old_snapshot() {
            controller.updateCorrectionSuggestions([])
            controller.requestCorrectionSnapshot()
            verify(controller.removeCorrectionIgnore("permanent", ignoredSuggestion))
            respond(backend.requests[0].id, [])
            compare(backend.requests.length, 2)
            compare(backend.requests[1].kind, "restore")
            respond(backend.requests[1].id, [ignoredSuggestion])
            compare(controller.correctionSuggestions[0].original, "typo")
        }

        function test_pending_manual_scan_still_runs_after_ignore() {
            controller.applicationForeground = true
            respond(backend.requests[0].id, [ignoredSuggestion])
            controller.correctionDirty = true
            verify(controller.requestCorrectionChapter())
            verify(!controller.requestCorrectionChapter())
            verify(controller.ignoreCorrection(ignoredSuggestion, "rule"))
            respond(backend.requests[1].id, [ignoredSuggestion])
            compare(controller.correctionSuggestions.length, 0)
            compare(backend.requests.length, 3)
            compare(backend.requests[2].kind, "scan")
            respond(backend.requests[2].id, [otherSuggestion])
            compare(controller.correctionSuggestions[0].original, "other")
            verify(!controller.correctionScanRunning)
        }

        function test_failed_ignore_does_not_discard_valid_snapshot() {
            controller.requestCorrectionSnapshot()
            backend.ignoreSucceeds = false
            verify(!controller.ignoreCorrection(ignoredSuggestion, "once"))
            respond(backend.requests[0].id, [ignoredSuggestion, otherSuggestion])
            compare(controller.correctionSuggestions.length, 2)
            compare(backend.requests.length, 1)
        }
    }
}
