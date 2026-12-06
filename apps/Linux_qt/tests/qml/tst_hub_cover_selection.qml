import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    id: fixture
    width: 1000
    height: 650

    readonly property var ids: ["a", "b", "c", "d"]

    Sujian.DesignTokens { id: tokens }

    Sujian.ProjectHomePage {
        id: projectPage
        anchors.fill: parent
        dt: tokens
        tree: fixture.ids.map(id => ({ id: id, title: id, type: "project" }))
    }

    Sujian.StarMapPage {
        id: starMapPage
        visible: false
        anchors.fill: parent
        dt: tokens
        starmapBackendRef: null
        starMapController: starmapBackend
    }

    QtObject {
        id: starmapBackend
        property var originalMaps: []
        property var deletedIds: []
        property var attemptedIds: []
        property string failOn: ""
        property int workspaceGeneration: 0
        function readWorkspaceGeneration() { return workspaceGeneration }
        property int refreshCount: 0
        function listStarmaps() {
            refreshCount++
            return originalMaps.filter(map => !deletedIds.includes(map.starmapId))
        }
        function coverCounts(id) { return null }
        function deleteStarmap(id) {
            attemptedIds = attemptedIds.concat([id])
            if (id === failOn)
                return false
            deletedIds = deletedIds.concat([id])
            return true
        }
    }

    SignalSpy { id: projectOpened; target: projectPage; signalName: "openProject" }
    SignalSpy { id: projectDeleteRequested; target: projectPage; signalName: "deleteProjectsRequested" }
    SignalSpy { id: mapOpened; target: starMapPage; signalName: "openStarmap" }

    TestCase {
        name: "HubCoverSelection"
        when: windowShown

        function shelf(page) {
            return findChild(page, "hubCoverShelf")
        }

        function card(page, index) {
            const grid = findChild(page, "hubCoverGrid")
            grid.positionViewAtIndex(index, GridView.Contain)
            tryVerify(() => grid.itemAtIndex(index) && grid.itemAtIndex(index).item)
            return grid.itemAtIndex(index).item
        }

        function cleanup() {
            findChild(starMapPage, "deleteStarMapsDialog").close()
            projectOpened.clear()
            projectDeleteRequested.clear()
            mapOpened.clear()
            projectPage.visible = true
            starMapPage.visible = false
            shelf(projectPage).selectedIds = []
            shelf(projectPage).anchorId = ""
            shelf(starMapPage).selectedIds = []
            shelf(starMapPage).anchorId = ""
        }

        function test_project_Ctrl_Shift_and_Delete_only_requests_selected_items() {
            mouseClick(card(projectPage, 0), 40, 130, Qt.LeftButton, Qt.ControlModifier)
            mouseClick(card(projectPage, 2), 40, 130, Qt.LeftButton, Qt.ControlModifier)
            compare(shelf(projectPage).selectedIds, ["a", "c"])
            mouseClick(card(projectPage, 0), 40, 130, Qt.LeftButton, Qt.ControlModifier)
            compare(shelf(projectPage).selectedIds, ["c"])
            mouseClick(card(projectPage, 1), 40, 130, Qt.LeftButton, Qt.ShiftModifier)
            compare(shelf(projectPage).selectedIds, ["a", "b"])
            compare(projectOpened.count, 0)
            compare(findChild(projectPage, "hubCoverGrid").anchors.topMargin, shelf(projectPage).pagePadding)

            keyClick(Qt.Key_Delete)
            compare(projectDeleteRequested.count, 1)
            compare(projectDeleteRequested.signalArguments[0][0].map(project => project.id), ["a", "b"])
        }

        function test_project_single_click_and_enter_open() {
            const first = card(projectPage, 0)
            mouseClick(first, 40, 130)
            compare(projectOpened.count, 1)
            compare(shelf(projectPage).selectedIds, [])
            keyClick(Qt.Key_Return)
            compare(projectOpened.count, 2)
        }

        function test_starmap_single_click_opens_without_selecting() {
            resetMaps()
            mouseClick(card(starMapPage, 0), 40, 130)
            compare(mapOpened.count, 1)
            compare(mapOpened.signalArguments[0][0], "a")
            compare(shelf(starMapPage).selectedIds, [])
        }

        function resetMaps() {
            starmapBackend.workspaceGeneration = 1
            starmapBackend.failOn = ""
            starmapBackend.attemptedIds = []
            starmapBackend.originalMaps = fixture.ids.map(id => ({ starmapId: id, title: id }))
            starmapBackend.deletedIds = []
            projectPage.visible = false
            starMapPage.visible = true
        }

        function test_starmap_does_not_delete_same_id_after_switching_workspace() {
            resetMaps()
            mouseClick(card(starMapPage, 0), 40, 130, Qt.LeftButton, Qt.ControlModifier)
            keyClick(Qt.Key_Delete)
            const dialog = findChild(starMapPage, "deleteStarMapsDialog")
            tryCompare(dialog, "visible", true)
            mouseClick(findChild(dialog, "confirmDeleteStarMaps"))
            starmapBackend.workspaceGeneration = 2
            tryCompare(dialog, "visible", false)
            compare(starmapBackend.attemptedIds, [])
        }

        function test_starmap_stops_batch_on_rejected_item() {
            resetMaps()
            starmapBackend.failOn = "b"
            mouseClick(card(starMapPage, 0), 40, 130, Qt.LeftButton, Qt.ControlModifier)
            mouseClick(card(starMapPage, 2), 40, 130, Qt.LeftButton, Qt.ShiftModifier)
            keyClick(Qt.Key_Delete)
            const dialog = findChild(starMapPage, "deleteStarMapsDialog")
            tryCompare(dialog, "visible", true)
            mouseClick(findChild(dialog, "confirmDeleteStarMaps"))
            compare(starmapBackend.attemptedIds, [])
            tryCompare(dialog, "stopped", true)
            compare(starmapBackend.attemptedIds, ["a", "b"])
            compare(starmapBackend.deletedIds, ["a"])
            compare(shelf(starMapPage).selectedIds, ["b", "c"])
        }

        function test_starmap_delete_confirms_and_revalidates_selection() {
            resetMaps()

            mouseClick(card(starMapPage, 0), 40, 130, Qt.LeftButton, Qt.ControlModifier)
            mouseClick(card(starMapPage, 2), 40, 130, Qt.LeftButton, Qt.ControlModifier)
            mouseClick(card(starMapPage, 3), 40, 130, Qt.LeftButton, Qt.ShiftModifier)
            compare(shelf(starMapPage).selectedIds, ["c", "d"])
            compare(mapOpened.count, 0)

            keyClick(Qt.Key_Delete)
            const dialog = findChild(starMapPage, "deleteStarMapsDialog")
            tryCompare(dialog, "visible", true)
            compare(starmapBackend.deletedIds, [])
            dialog.close()
            compare(starmapBackend.deletedIds, [])

            shelf(starMapPage).deleteSelection()
            tryCompare(dialog, "visible", true)
            // A sync changed the shelf while the modal was open.
            starmapBackend.originalMaps = starmapBackend.originalMaps.filter(map => map.starmapId !== "c")
            starMapPage.refreshStarmaps()
            const refreshesBeforeDelete = starmapBackend.refreshCount
            mouseClick(findChild(dialog, "confirmDeleteStarMaps"))
            tryCompare(starmapBackend, "deletedIds", ["d"])
            compare(starmapBackend.refreshCount, refreshesBeforeDelete + 1)
            compare(shelf(starMapPage).selectedIds, [])
        }
    }
}
