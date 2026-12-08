import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    width: 850
    height: 680

    QtObject {
        id: backend
        property var requests: []
        signal results_ready(string request_id, string page_json, bool append, string error)
        function search(keyword, scope, limit, cursor, context, append) {
            const id = String(requests.length + 1)
            requests = requests.concat([{id: id, keyword: keyword, cursor: cursor, append: append}])
            return id
        }
    }

    TextEdit {
        id: editor
        width: 300
        height: 50
    }

    TextEdit {
        id: destination
        y: 55
        width: 300
        height: 50
    }

    Sujian.GlobalSearchOverlay {
        id: overlay
        searchBackendRef: backend
    }

    TestCase {
        name: "GlobalSearchQueryScope"
        when: windowShown

        function findField(item) {
            if (item.placeholderText && item.placeholderText.startsWith("搜索作品"))
                return item
            for (const child of item.children) {
                const found = findField(child)
                if (found)
                    return found
            }
            return null
        }

        function cleanup() {
            overlay.close()
            backend.requests = []
        }

        function page(title, cursor) {
            return JSON.stringify({items: [{title: title}], nextCursor: cursor})
        }

        function test_escape_returns_keyboard_to_previous_editor() {
            editor.clear()
            editor.forceActiveFocus()
            verify(editor.activeFocus)
            overlay.open({})
            const query = findField(overlay)
            tryCompare(query, "activeFocus", true)
            keyClick(Qt.Key_Escape)
            compare(overlay.visible, false)
            tryCompare(editor, "activeFocus", true, 400)
            keyClick(Qt.Key_A)
            compare(editor.text, "a")
        }

        function test_navigation_close_does_not_steal_target_focus() {
            destination.clear()
            editor.forceActiveFocus()
            overlay.open({})
            tryCompare(findField(overlay), "activeFocus", true)
            destination.forceActiveFocus()
            overlay.close()
            verify(destination.activeFocus)
            keyClick(Qt.Key_B)
            compare(destination.text, "b")
        }

        function test_reopen_keeps_original_focus_for_escape() {
            editor.forceActiveFocus()
            overlay.open({})
            tryCompare(findField(overlay), "activeFocus", true)
            overlay.open({})
            tryCompare(findField(overlay), "activeFocus", true)
            keyClick(Qt.Key_Escape)
            verify(editor.activeFocus)
        }

        function test_labels_follow_object_type() {
            compare(overlay.resultTypeLabel({scope: "setting", field: "title"}), "设置")
            compare(overlay.resultTypeLabel({scope: "setting", field: "body"}), "设置")
            compare(overlay.resultTypeLabel({scope: "starmapTitle", field: "title"}), "星图")
            compare(overlay.resultTypeLabel({scope: "starmapNode", field: "title"}), "星图 · 节点")
            compare(overlay.resultTypeLabel({scope: "starmapNode", field: "body"}), "星图 · 节点")
            compare(overlay.resultTypeLabel({scope: "starmapEdgeLabel", field: "body"}), "星图 · 连线")
            compare(overlay.resultTypeLabel({scope: "chapterTitle", field: "title"}), "章节标题")
            compare(overlay.resultTypeLabel({scope: "chapterBody", field: "body"}), "正文")
        }

        function test_keeps_pagination_inside_active_query() {
            overlay.open({})
            const query = findField(overlay)
            verify(query !== null)
            query.text = "old"
            overlay.executeSearch(false)
            backend.results_ready("1", page("old result", "old cursor"), false, "")
            compare(overlay.results.length, 1)
            overlay.executeSearch(true)
            compare(backend.requests[1].cursor, "old cursor")
            verify(overlay.loadingMore)

            query.text = "new"
            compare(overlay.results.length, 0)
            compare(overlay.nextCursor, "")
            compare(overlay.loadingMore, false)
            backend.results_ready("2", page("late old result", "old cursor 2"), true, "")
            compare(overlay.results.length, 0)
            overlay.executeSearch(true)
            compare(backend.requests.length, 2)

            overlay.executeSearch(false)
            compare(backend.requests[2].keyword, "new")
            compare(backend.requests[2].cursor, "")
            backend.results_ready("3", page("new result", "new cursor"), false, "")
            compare(overlay.results[0].title, "new result")
            overlay.executeSearch(true)
            compare(backend.requests[3].cursor, "new cursor")
            backend.results_ready("4", page("new result 2", ""), true, "")
            compare(overlay.results.length, 2)
            compare(overlay.results[1].title, "new result 2")
        }
    }
}
