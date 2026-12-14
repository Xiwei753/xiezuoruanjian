import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    id: fixture
    width: 850
    height: 680

    QtObject {
        id: backend
        property var requests: []
        signal results_ready(string request_id, string page_json, bool append, string error)
        function search(keyword, scope, limit, cursor, context, append) {
            const id = String(requests.length + 1)
            requests = requests.concat([{id: id, keyword: keyword, scope: scope, cursor: cursor, append: append}])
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
            fixture.width = 850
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

        function test_switching_filter_restarts_query_and_discards_old_page() {
            overlay.open({})
            const query = findField(overlay)
            tryCompare(query, "activeFocus", true)
            query.text = "关键词"
            keyClick(Qt.Key_Return)
            compare(backend.requests[0].scope, "all")
            backend.results_ready("1", page("old result", "old cursor"), false, "")
            overlay.executeSearch(true)
            compare(backend.requests[1].scope, "all")
            compare(backend.requests[1].cursor, "old cursor")

            const nodes = findChild(overlay, "searchScope-starmapNode")
            verify(nodes !== null)
            mouseClick(nodes)
            verify(nodes.checked)
            verify(query.activeFocus)
            compare(query.text, "关键词")
            compare(overlay.results.length, 0)
            compare(overlay.nextCursor, "")
            compare(backend.requests[2].scope, "starmapNode")
            compare(backend.requests[2].keyword, "关键词")
            compare(backend.requests[2].cursor, "")
            verify(!backend.requests[2].append)
            backend.results_ready("2", page("late old result", "late cursor"), true, "")
            compare(overlay.results.length, 0)

            backend.results_ready("3", page("node", "node cursor"), false, "")
            overlay.executeSearch(true)
            compare(backend.requests[3].scope, "starmapNode")
            compare(backend.requests[3].cursor, "node cursor")
            mouseClick(nodes)
            verify(nodes.checked)
            compare(backend.requests.length, 4)
        }

        function test_filters_are_named_and_keyboard_selectable() {
            overlay.open({})
            tryCompare(findField(overlay), "activeFocus", true)
            const options = [
                ["all", "全部"], ["starmaps", "星图"], ["starmapNode", "节点"],
                ["titles", "标题"], ["setting", "设置"], ["chapterBody", "正文"]
            ]
            const all = findChild(overlay, "searchScope-all")
            verify(all.checked)
            for (const option of options) {
                const button = findChild(overlay, "searchScope-" + option[0])
                verify(button !== null)
                compare(button.text, option[1])
                button.forceActiveFocus()
                keyClick(Qt.Key_Space)
                compare(overlay.selectedScope, option[0])
                verify(button.checked)
            }
            compare(backend.requests.length, 0)
            keyClick(Qt.Key_Escape)
            verify(!overlay.visible)
            overlay.open({})
            tryCompare(all, "checked", true)
            compare(overlay.selectedScope, "all")
        }

        function test_filters_fit_narrow_window() {
            fixture.width = 320
            overlay.open({})
            tryCompare(findField(overlay), "activeFocus", true)
            // Focus can settle before the next layout pass updates the wrapping.
            const first = findChild(overlay, "searchScope-all")
            const last = findChild(overlay, "searchScope-chapterBody")
            tryVerify(() => first.parent.width <= overlay.width && last.y > first.y)
            for (const key of ["all", "starmaps", "starmapNode", "titles", "setting", "chapterBody"]) {
                const button = findChild(overlay, "searchScope-" + key)
                const topLeft = button.mapToItem(overlay, 0, 0)
                verify(topLeft.x >= 0)
                verify(topLeft.x + button.width <= overlay.width)
            }
        }
    }
}
