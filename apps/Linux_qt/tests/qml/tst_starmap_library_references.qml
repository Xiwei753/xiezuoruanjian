import QtQuick
import QtTest
import org.kde.kirigami as Kirigami
import "../../qml" as Sujian

Item {
    width: 720
    height: 560

    ListModel {
        id: fixtureModel
        property int refreshes: 0
        signal load_failed(string message)
        property string scopeJson: ""
        property bool expanded: true
        function set_scope_json(scope) { scopeJson = scope }
        function refresh() { refreshes += 1 }
        function index(row, column) { return row }
        function data(row, role) {
            const entry = get(row)
            if (!entry)
                return ""
            switch (role) {
            case 300: return entry.title
            case 302: return entry.rowKind
            case 303: return entry.assetId
            case 304: return entry.entryId
            case 306: return entry.scopeJson
            case 307: return entry.targetJson
            }
            return ""
        }
        function appendAsset(id, kind = "node") {
            append({ title: id, subtitle: "", rowKind: kind, assetId: id, entryId: id,
                     folderId: "", scopeJson: scopeJson, targetJson: JSON.stringify({assetId: id}),
                     depth: id === "b" ? 1 : 0, expanded: false, hasChildren: false })
        }
        function toggle_folder(id) {
            if (expanded) {
                remove(2)
                expanded = false
            } else {
                appendAsset("b")
                move(count - 1, 2, 1)
                expanded = true
            }
        }
        function resetRows() {
            clear()
            expanded = true
            appendAsset("a")
            append({ title: "文件夹", subtitle: "", rowKind: "folder", assetId: "",
                     entryId: "", folderId: "folder", scopeJson: scopeJson, targetJson: "",
                     depth: 0, expanded: true, hasChildren: true })
            appendAsset("b")
            appendAsset("c")
            appendAsset("d")
        }
    }

    QtObject {
        id: backend
        property string readReply: ""
        property string releaseReply: '{"success":true,"data":true}'
        property int scans: 0
        property int removes: 0
        property var removedIds: []
        function list_starmap_asset_references_json(target) {
            scans += 1
            return readReply
        }
        // Core 的删除素材是“释放”语义：已有引用由 Core 先改绑成独立本体，
        // 平台只确认整项成功；这里不再预检引用数量。
        function release_starmap_library_asset_json(target) {
            removes += 1
            if (releaseReply.indexOf('"success":true') < 0)
                return releaseReply
            removedIds = removedIds.concat(JSON.parse(target).assetId)
            return releaseReply
        }
    }

    Sujian.StarMapLibraryPanel {
        id: panel
        width: 320
        height: parent.height
        starmapBackendRef: backend
        libraryModel: fixtureModel
        onLibraryChanged: reload()
    }

    SignalSpy { id: changed; target: panel; signalName: "libraryChanged" }

    SignalSpy { id: opened; target: panel; signalName: "openAsset" }

    TestCase {
        name: "StarMapLibraryReferences"
        when: windowShown

        property string target: '{"assetId":"a"}'

        function dialog(isReference) {
            for (let i = 0; i < panel.data.length; ++i) {
                const child = panel.data[i]
                if (child.standardButtons !== undefined
                        && (isReference ? child.references !== undefined : child.text !== undefined))
                    return child
            }
            return null
        }

        function deleteDialog() { return findChild(panel, "deleteLibraryAssetsDialog") }

        function acceptDelete() {
            tryCompare(deleteDialog(), "visible", true)
            const button = findChild(deleteDialog(), "confirmDeleteLibraryAssets")
            verify(button !== null)
            compare(button.palette.buttonText, panel.Kirigami.Theme.negativeTextColor)
            mouseClick(button)
            tryCompare(panel, "deleteBatch", null)
        }

        function removeFixture() {
            panel.requestDelete(["a"])
            acceptDelete()
        }

        function clickRow(row, modifiers) {
            const list = findChild(panel, "libraryList")
            list.positionViewAtIndex(row, ListView.Contain)
            tryVerify(() => list.itemAtIndex(row) !== null)
            mouseClick(list.itemAtIndex(row), 120, 12, Qt.LeftButton, modifiers)
            wait(0)
        }

        function init() {
            panel.scopeJson = '{"kind":"global"}'
            panel.clearSelection()
            fixtureModel.resetRows()
            tryCompare(findChild(panel, "libraryList"), "count", 5)
            backend.readReply = '{"success":true,"data":[]}'
            backend.releaseReply = '{"success":true,"data":true}'
            backend.scans = 0
            backend.removes = 0
            backend.removedIds = []
            fixtureModel.refreshes = 0
            changed.clear()
            opened.clear()
        }

        function cleanup() {
            const info = dialog(true)
            const error = dialog(false)
            if (info) info.close()
            if (error) error.close()
            panel.clearSelection()
        }

        function test_delete_does_not_preflight_references() {
            backend.readReply = 'not json'
            removeFixture()
            compare(backend.removes, 1)
            compare(backend.scans, 0)
            compare(backend.removedIds, ["a"])
            compare(changed.count, 1)
        }

        function test_view_refs_distinguishes_failure_from_no_refs() {
            backend.readReply = '{"success":false,"rawError":"/private"}'
            panel.showReferences(target, "素材")
            verify(dialog(false) !== null)
            tryCompare(dialog(false), "visible", true)
            verify(dialog(true) !== null)
            compare(dialog(true).visible, false)
            dialog(false).close()

            backend.readReply = '{"success":true,"data":[]}'
            panel.showReferences(target, "素材")
            tryCompare(dialog(true), "visible", true)
            compare(dialog(true).references.length, 0)
        }

        function test_referenced_asset_delete_keeps_canvas_instances() {
            backend.readReply = '{"success":true,"data":[{"starmapId":"map","instanceId":"node","referenceType":"node","projectId":null}]}'
            removeFixture()
            compare(backend.scans, 0)
            compare(backend.removes, 1)
            compare(backend.removedIds, ["a"])
            compare(changed.count, 1)
            compare(dialog(true).visible, false)
        }

        function test_delete_feedback_does_not_show_raw_details() {
            backend.releaseReply = '{"success":false,"rawError":"IO: /private/local/path"}'
            removeFixture()
            compare(backend.removes, 1)
            compare(changed.count, 0)
            verify(dialog(false) !== null)
            verify(dialog(false).text.includes("删除失败"))
            verify(!dialog(false).text.includes("/private"))
        }

        function test_confirmed_delete_refreshes_once() {
            removeFixture()
            compare(backend.removes, 1)
            compare(backend.scans, 0)
            compare(fixtureModel.refreshes, 1)
            compare(changed.count, 1)
        }
        function test_mouse_and_keyboard_selection() {
            clickRow(0, Qt.NoModifier)
            compare(panel.selectedEntryIds, ["a"])
            compare(opened.count, 0)
            keyClick(Qt.Key_Return)
            compare(opened.count, 1)
            clickRow(3, Qt.ControlModifier)
            compare(panel.selectedEntryIds, ["a", "c"])
            clickRow(0, Qt.ControlModifier)
            compare(panel.selectedEntryIds, ["c"])
            clickRow(3, Qt.ShiftModifier)
            compare(panel.selectedEntryIds, ["a", "b", "c"])
            compare(opened.count, 1)
            keyClick(Qt.Key_Down, Qt.ShiftModifier)
            compare(panel.selectedEntryIds, ["a", "b", "c", "d"])
            keyClick(Qt.Key_Up)
            compare(panel.selectedEntryIds, ["c"])
        }

        function test_confirm_deletes_all_selected_items() {
            clickRow(0, Qt.NoModifier)
            clickRow(3, Qt.ShiftModifier)
            compare(panel.selectedEntryIds, ["a", "b", "c"])
            keyClick(Qt.Key_Delete)
            tryCompare(deleteDialog(), "visible", true)
            compare(backend.scans, 0)
            deleteDialog().reject()
            tryCompare(deleteDialog(), "visible", false)
            compare(backend.removes, 0)
            keyClick(Qt.Key_Delete)
            acceptDelete()
            compare(backend.removedIds, ["a", "b", "c"])
            compare(backend.scans, 0)
            compare(backend.removes, 3)
            compare(panel.selectedEntryIds, [])
            compare(changed.count, 1)
            compare(fixtureModel.refreshes, 1)
        }

        function test_collapsed_assets_are_not_deleted() {
            clickRow(0, Qt.NoModifier)
            clickRow(3, Qt.ShiftModifier)
            panel.toggleFolder("folder")
            tryCompare(panel, "selectedEntryIds", ["a", "c"])
            panel.requestDelete(["a", "b", "c"])
            acceptDelete()
            compare(backend.removedIds, ["a", "c"])
        }

        function test_mixed_nodes_and_graph_release_each() {
            fixtureModel.appendAsset("graph", "starmap")
            panel.requestDelete(["a", "c", "graph"])
            acceptDelete()
            compare(backend.scans, 0)
            compare(backend.removes, 3)
            compare(backend.removedIds, ["a", "c", "graph"])
            compare(changed.count, 1)
        }

        function test_failed_release_keeps_entries_and_hides_raw_error() {
            backend.releaseReply = '{"success":false,"rawError":"/private"}'
            panel.requestDelete(["a", "c"])
            acceptDelete()
            compare(backend.removes, 2)
            compare(backend.removedIds, [])
            compare(changed.count, 0)
            verify(dialog(false).text.includes("删除失败"))
            verify(!dialog(false).text.includes("/private"))
        }

        function test_context_menu_preserves_multi_selection_and_uses_danger_color() {
            clickRow(0, Qt.NoModifier)
            clickRow(3, Qt.ShiftModifier)
            const list = findChild(panel, "libraryList")
            mouseClick(list.itemAtIndex(3), 120, 12, Qt.RightButton)
            const action = findChild(panel, "deleteLibraryAssetsMenuItem")
            tryCompare(action, "visible", true)
            compare(action.text, "删除所选素材 (3)")
            compare(action.palette.text, panel.Kirigami.Theme.negativeTextColor)
            compare(action.palette.highlightedText, panel.Kirigami.Theme.negativeTextColor)
            mouseClick(action)
            tryCompare(deleteDialog(), "visible", true)
            compare(backend.scans, 0)
        }

        function test_identity_change_closes_old_context_menu_data() {
            return [{ tag: "scope", workspace: false },
                    { tag: "workspace generation with same scope", workspace: true }]
        }

        function test_identity_change_closes_old_context_menu(row) {
            const list = findChild(panel, "libraryList")
            mouseClick(list.itemAtIndex(0), 120, 12, Qt.RightButton)
            const action = findChild(panel, "deleteLibraryAssetsMenuItem")
            tryCompare(action, "visible", true)
            try {
                if (row.workspace)
                    panel.workspaceGeneration += 1
                else
                    panel.scopeJson = '{"kind":"project","projectId":"other-fixture"}'
                tryCompare(action, "visible", false, 450)
            } finally {
                if (action.visible)
                    keyClick(Qt.Key_Escape)
            }
        }

        function test_same_library_in_another_workspace_cancels_confirmation() {
            panel.requestDelete(["a"])
            tryCompare(deleteDialog(), "visible", true)
            panel.workspaceGeneration += 1
            tryCompare(deleteDialog(), "visible", false)
            compare(panel.selectedEntryIds.length, 0)
            compare(backend.removes, 0)
        }

        function test_scope_change_cancels_confirmation_and_selection() {
            clickRow(0, Qt.NoModifier)
            clickRow(3, Qt.ShiftModifier)
            keyClick(Qt.Key_Delete)
            tryCompare(deleteDialog(), "visible", true)
            panel.scopeJson = '{"kind":"project","projectId":"other-fixture"}'
            tryCompare(deleteDialog(), "visible", false)
            compare(panel.selectedEntryIds, [])
            compare(backend.scans, 0)
            compare(backend.removes, 0)
        }
    }
}
