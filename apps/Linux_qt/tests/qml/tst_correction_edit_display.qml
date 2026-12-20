import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    QtObject {
        id: editor
        property double text_revision: 17
        property string plain_text: ""
        property var decorations: []
        signal text_changed()
        signal editor_change_applied()
        function set_text_decorations_json(payload) { decorations = JSON.parse(payload) }
        function reveal_text_match(start, end, original, revision) {
            return controller.suggestionIsCurrent({startByte: start, endByte: end,
                original: original, textRevision: revision})
        }
    }

    QtObject {
        id: backend
        property string save_status: ""
        property int word_count: 0
        property int scans: 0
        property int edits: 0
        signal correction_check_ready(int id, double revision, string snapshot)
        signal correction_check_failed(int id, double revision, string error)
        signal correction_edits_applied(int id, string project, string chapter, double revision,
            bool success, string error)
        function request_correction_snapshot() {}
        function request_correction_pending() { scans++ }
        function apply_correction_edits() { edits++ }
        function log_qml(level, area, event, message) { console.info(event + ": " + message) }
    }

    Sujian.EditorController {
        id: controller
        dt: ({})
        editorBackendRef: backend
        targetEditorItem: editor
        projectId: "test"
        volumeId: "volume"
        chapterId: "chapter"
        editorDocumentProjectId: projectId
        editorDocumentVolumeId: volumeId
        editorDocumentChapterId: chapterId
        applicationForeground: false
    }

    TestCase {
        name: "CorrectionEditDisplay"
        property string before: ("山路向前一直延伸。".repeat(48) + "\n").repeat(80)
        property string marker: "错字"
        property string after: "\n" + ("桥下的水慢慢流过。".repeat(48) + "\n").repeat(80)
        property real markByte: 0

        function init() {
            controller.invalidateCorrectionResults(true)
            editor.plain_text = before + marker + after
            editor.text_revision = 17
            controller.syncCorrectionTracking(17)
            backend.scans = 0
            backend.edits = 0
            markByte = before.length * 3 - 160
            const req = 777
            controller.pendingCorrectionRequestId = req
            controller.registerCorrectionRequest(req)
            backend.correction_check_ready(req, 17, JSON.stringify({
                textRevision: 17, checkedRanges: [], hasUncheckedSegments: false,
                suggestions: [{startByte: markByte, endByte: markByte + 6, original: marker,
                    replacement: "正文", severity: "error", ruleId: "demo", textRevision: 17}]
            }))
            compare(editor.decorations.length, 1)
        }

        function apply(text, ranges) {
            const base = editor.text_revision
            editor.plain_text = text
            editor.text_revision = base + 1
            controller.reconcileCorrectionEdit(base, base + 1, JSON.stringify(ranges))
        }

        function test_many_keystrokes_in_other_paragraphs_keep_mark_and_jump() {
            // Mixed UTF-8 / UTF-16, including an astral-plane character.
            controller.annotationDecorations = [{startByte: 0, endByte: 3,
                textRevision: 17, severity: "manualLink"}]
            for (let i = 0; i < 80; ++i) {
                apply("字😀" + editor.plain_text, [[0, 0, 0, 7]])
                compare(editor.decorations.length, 1)
                compare(editor.decorations[0].startByte, markByte + (i + 1) * 7)
                compare(editor.decorations[0].textRevision, editor.text_revision)
            }
            for (let j = 0; j < 64; ++j) {
                const at = markByte + 80 * 7 + 6 + j * 3
                // Insert in the following paragraph, after its newline.
                apply(editor.plain_text.slice(0, before.length + 242 + j)
                    + "甲" + editor.plain_text.slice(before.length + 242 + j),
                    [[at + 1, at + 1, at + 1, at + 4]])
                compare(editor.decorations.length, 1)
            }
            verify(controller.jumpToCorrection(controller.correctionSuggestions[0]))
            compare(backend.edits, 144)
            compare(backend.scans, 0)
        }

        function test_insertion_before_mark_keeps_suggestion_shifted() {
            apply(before + "新" + marker + after, [[markByte, markByte, markByte, markByte + 3]])
            compare(editor.decorations.length, 1)
            compare(editor.decorations[0].startByte, markByte + 3)
            compare(editor.decorations[0].endByte, markByte + 9)
            compare(controller.correctionSuggestions.length, 1)
            verify(controller.jumpToCorrection(controller.correctionSuggestions[0]))
        }

        function test_deleting_preceding_newline_keeps_merged_paragraph_suggestion() {
            apply(before.slice(0, -1) + marker + after, [[markByte - 1, markByte, markByte - 1, markByte - 1]])
            compare(editor.decorations.length, 1)
            compare(editor.decorations[0].startByte, markByte - 1)
            compare(editor.decorations[0].endByte, markByte + 5)
            verify(controller.jumpToCorrection(controller.correctionSuggestions[0]))
        }

        function test_edit_inside_original_removes_suggestion() {
            apply(before + "别字" + after, [[markByte, markByte + 6, markByte, markByte + 6]])
            compare(editor.decorations.length, 0)
            compare(controller.correctionSuggestions.length, 0)
            verify(controller.correctionDirty)
        }

        function test_stale_action_does_not_clear_other_marks() {
            const stale = controller.correctionSuggestions[0]
            apply("字" + editor.plain_text, [[0, 0, 0, 3]])
            verify(!controller.acceptCorrection(stale))
            compare(editor.decorations.length, 1)
        }
    }
}
