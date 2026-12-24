import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    id: page

    readonly property string hash: "content-v1:" + "0".repeat(64)

    QtObject {
        id: editor
        signal text_changed()
        signal editor_change_applied()
        property string chapterText: ""
        property int text_revision: 0
        readonly property int plain_text_length: chapterText.length

        function load_document_text(text) {
            chapterText = text
            text_revision = 0
            text_changed()
        }
        function reload_plain_text(text) { load_document_text(text) }
        function clear_undo_stack() {}
        function typeText(text) {
            chapterText = text
            text_revision++
            text_changed()
        }
        function get_save_snapshot() {
            return JSON.stringify({
                content: chapterText, textRevision: text_revision,
                authoritativeRevision: text_revision, contentSha256: page.hash
            })
        }
    }

    QtObject {
        id: backend
        signal correction_check_ready()
        signal correction_check_failed()
        signal correction_edits_applied()
        signal chapter_switch_ready(int requestId, string resultJson)
        property int word_count: 0
        property string save_status: ""
        property int countCalls: 0
        property int draftCalls: 0
        property string openText: ""

        function calculate_word_count(text) {
            countCalls++
            word_count = text.replace(/\s/g, "").length
        }
        function update_chapter_draft_text() { draftCalls++ }
        function sync_editor_session_state() {}

        function begin_chapter_switch(requestId, projectId, volumeId, chapterId) {
            chapter_switch_ready(requestId, open_chapter(projectId, volumeId, chapterId))
            return 1
        }
        function complete_chapter_switch_save(ok) {}

        function open_chapter(projectId, volumeId, chapterId) {
            return JSON.stringify({
                success: true,
                data: {
                    projectId, volumeId, chapterId, content: openText,
                    version: {
                        objectGeneration: "synthetic", revision: 1,
                        contentSha256: "0".repeat(64)
                    }
                }
            })
        }
    }

    Sujian.EditorController {
        id: controller
        dt: ({})
        targetEditorItem: editor
        editorBackendRef: backend

        function requestChapterSave(reason, callback) {
            Qt.callLater(function() { callback({status: "ok"}) })
            return 1
        }
    }

    Sujian.WritingStatusBar {
        id: footer
        dt: ({})
        chapterOpen: controller.chapterId !== ""
        chapterWordCount: controller.chapterWordCount
    }

    TestCase {
        name: "ChapterWordCount"
        when: windowShown

        function init() {
            controller.settingsSaveGuardActive = false
            controller.clearActiveChapter()
            backend.word_count = 0
            backend.countCalls = 0
            backend.draftCalls = 0
        }

        function openChapter(id, text) {
            backend.openText = text
            controller.loadChapterContentWithIds("book", "volume", id, function(result) {
                verify(result && result.success)
                controller.projectId = result.data.projectId
                controller.volumeId = result.data.volumeId
                controller.chapterId = result.data.chapterId
            })
            tryCompare(controller, "chapterId", id)
        }

        function test_open_reload_switch_and_clear() {
            openChapter("one", "测试 文本")
            tryCompare(footer, "chapterWordCount", 4)
            openChapter("one", "重载")
            tryCompare(footer, "chapterWordCount", 2)
            openChapter("two", "")
            tryCompare(footer, "chapterWordCount", 0)
            openChapter("three", "三")
            tryCompare(footer, "chapterWordCount", 1)
            controller.clearActiveChapter()
            compare(footer.chapterOpen, false)
            compare(footer.chapterWordCount, 0)
        }

        function test_debounces_committed_edit_and_counts_without_save() {
            openChapter("one", "")
            const countCallsAtOpen = backend.countCalls
            editor.typeText("甲")
            editor.typeText("甲 乙")
            tryCompare(footer, "chapterWordCount", 2)
            compare(backend.countCalls, countCallsAtOpen + 1)
            compare(backend.draftCalls, 1)
            editor.typeText("")
            tryCompare(footer, "chapterWordCount", 0)
        }

        function test_settings_save_guard_does_not_freeze_counter() {
            openChapter("one", "")
            controller.settingsSaveGuardActive = true
            editor.typeText("可见")
            tryCompare(footer, "chapterWordCount", 2)
            compare(backend.draftCalls, 0)
            controller.settingsSaveGuardActive = false
        }
    }
}
