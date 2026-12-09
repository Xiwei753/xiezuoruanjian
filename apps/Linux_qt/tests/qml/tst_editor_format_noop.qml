import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    QtObject {
        id: editor
        signal text_changed()
        signal editor_change_applied()
        property string chapterText: "Already formatted."
        property int text_revision: 1
        property int reloads: 0
        property int undoClears: 0

        function reload_plain_text(text) {
            chapterText = text
            reloads++
        }
        function clear_undo_stack() { undoClears++ }
    }

    QtObject {
        id: backend
        property bool appendPeriod: false
        signal correction_check_ready()
        signal correction_check_failed()
        signal correction_edits_applied()
        property int word_count: 0
        property string save_status: ""
        function calculate_word_count(text) { word_count = text.replace(/\s/g, "").length }
        function format_plain_text(text) { return appendPeriod ? text + "." : text }
    }

    Sujian.EditorController {
        id: controller
        dt: ({})
        targetEditorItem: editor
        editorBackendRef: backend
        property int savesAfterFormat: 0

        function readCommittedEditorSnapshot(reason) {
            return { ok: true, text: editor.chapterText, suspiciousEmpty: false }
        }
        function requestChapterSave(reason, callback) {
            Qt.callLater(function() { callback({status: "ok"}) })
            return 1
        }
        function saveCurrentChapter(onDone) { savesAfterFormat++ }
    }

    TestCase {
        name: "EditorFormatPreservesUndo"
        when: windowShown

        function init() {
            editor.chapterText = "Already formatted."
            editor.reloads = 0
            editor.undoClears = 0
            backend.appendPeriod = false
            controller.savesAfterFormat = 0
        }
        function test_identical_output_keeps_undo_and_does_not_save_again() {
            controller.formatText()
            tryCompare(controller, "formatTextInFlight", false)
            compare(editor.reloads, 0)
            compare(editor.undoClears, 0)
            compare(controller.savesAfterFormat, 0)
        }
        function test_changed_output_still_reloads_and_saves() {
            editor.chapterText = "Add punctuation"
            backend.appendPeriod = true
            controller.formatText()
            tryCompare(controller, "formatTextInFlight", false)
            compare(editor.chapterText, "Add punctuation.")
            compare(editor.reloads, 1)
            compare(backend.word_count, 15)
            compare(editor.undoClears, 1)
            compare(controller.savesAfterFormat, 1)
        }
    }
}
