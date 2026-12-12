import QtQuick
import QtTest
import "../../qml"

Item {
    id: suite
    width: 660
    height: 240

    QtObject {
        id: mockEditor
        signal text_changed()
        property int text_revision: 1
        property int selection_start_byte: 0
        property int selection_end_byte: 0
        property bool replaced: false
        property int batchCalls: 0

        function chapter_matches(query) {
            return !replaced && query === "狐" ? "[[0,3],[8,11]]" : "[]"
        }
        function reveal_text_match(start, end, query, revision) {
            if (revision !== text_revision || query !== "狐")
                return false
            selection_start_byte = start
            selection_end_byte = end
            return true
        }
        function replace_all_text_matches(query, replacement, revision) {
            if (revision !== text_revision || query !== "狐" || replacement !== "")
                return false
            batchCalls++
            replaced = true
            text_revision++
            text_changed()
            return true
        }
    }

    ChapterFindBar {
        id: bar
        width: suite.width
        editor: mockEditor
        ready: true
        chapterIdentity: "chapter-one"
    }

    TestCase {
        name: "ChapterFindBar"
        when: windowShown
        function test_match_navigation_replace_all_and_switch() {
            bar.openFind(true)
            let input = findChild(bar, "chapterFindQuery")
            verify(input.activeFocus)
            verify(bar.activeFocus)
            input.text = "狐"
            compare(bar.matches.length, 2)
            compare(mockEditor.selection_start_byte, 0)

            keyClick(Qt.Key_Return)
            compare(mockEditor.selection_start_byte, 8)
            keyClick(Qt.Key_Return, Qt.ShiftModifier)
            compare(mockEditor.selection_start_byte, 0)

            let replaceAll = findChild(bar, "chapterReplaceAll")
            verify(replaceAll.enabled)
            mouseClick(replaceAll)
            compare(mockEditor.batchCalls, 1)
            compare(bar.matches.length, 0)
            verify(!replaceAll.enabled)

            bar.forceActiveFocus()
            keyClick(Qt.Key_Escape)
            verify(!bar.visible)
            bar.openFind(true)
            bar.chapterIdentity = "chapter-two"
            verify(!bar.visible)
            compare(mockEditor.batchCalls, 1)
        }
    }
}
