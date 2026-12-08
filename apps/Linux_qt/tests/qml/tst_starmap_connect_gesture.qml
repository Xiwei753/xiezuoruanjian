import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    id: fixture
    width: 640
    height: 450
    property real zoom: 1
    property alias sharedInteraction: interaction
    property point preview: Qt.point(0, 0)
    property var released: null
    property int releases: 0
    property int menus: 0
    property string selection: ""
    property string previewedNode: ""
    property int moveCommits: 0
    property point moveDelta: Qt.point(0, 0)
    property bool editing: false
    property var openedEdit: null
    property bool saveAllowed: true
    property int saveAttempts: 0
    property point zoomAnchor: Qt.point(0, 0)
    property int zoomChanges: 0
    property real zoomTargetLevel: 1
    readonly property real zoomLevel: zoom
    readonly property real _zoomFactor: 1.6
    readonly property string starmapId: "child"
    readonly property string sourceRoute: "root/child"
    readonly property var sourcePath: ({
        starmapId: "map",
        segments: [{type: "enterEmbed", instanceId: "child"}],
        target: {type: "node", nodeId: "source"}
    })

    function screenToWorldX(x) { return (x - 28) / zoom }
    function screenToWorldY(y) { return (y + 36) / zoom }
    function hasActiveNodeEdit() { return editing }
    function isInsideNodeEditor(x, y) { return editing && x < 100 && y < 110 }
    function activeScene() { return scene }
    function hasNodePreview() { return previewedNode !== "" }
    function dismissNodePreview() { previewedNode = "" }
    function commitNodeEditForOutsideGesture() {
        saveAttempts++
        if (saveAllowed)
            editing = false
        return saveAllowed
    }
    function zoomAt(x, y, requestedZoom) {
        zoomAnchor = Qt.point(x, y)
        zoomTargetLevel = requestedZoom
        zoomChanges++
    }
    function logPointerPress() {}
    function logInteraction() {}
    function cancelViewportMotion() {}
    function hideTouchPreview() {}
    function notePointerDevice() {}
    function openHitContextMenu() { menus++ }

    function hitTargetAtScreen(x, y) {
        if (x < 100 && y < 110)
            return {
                owner: scene, kind: "node", id: "source", scenePathKey: fixture.sourceRoute,
                localX: screenToWorldX(x), localY: screenToWorldY(y),
                targetPath: fixture.sourcePath
            }
        if (x > 180 && x < 270 && y < 110)
            return {
                owner: scene, kind: "embed", id: "child", scenePathKey: "root/child",
                targetPath: { starmapId: "map", segments: [],
                              target: {type: "embed", instanceId: "child"} }
            }
        return null
    }

    Sujian.StarMapInteractionController { id: interaction }

    QtObject {
        id: scene
        function itemCenterScene() {
            // The press is intentionally off center.
            return Qt.point(fixture.screenToWorldX(62), fixture.screenToWorldY(73))
        }
        function logInteraction() {}
        function worldToScreenX(x) { return x * fixture.zoom + 28 }
        function worldToScreenY(y) { return y * fixture.zoom - 36 }
        function beginInlineEdit(id, gesture, button, hitPoint) {
            fixture.openedEdit = {id: id, gesture: gesture, button: button, point: hitPoint}
            fixture.editing = true
        }
        function showNodePreview(id) { fixture.previewedNode = id }
        function selectNode(id) { fixture.selection = "node:" + id }
        function selectEmbed(id) { fixture.selection = "embed:" + id }
        function itemOf() { return {x: 17, y: 34} }
        function refreshEdges() {}
        function applyMoveDelta(dx, dy) {
            fixture.moveDelta = Qt.point(fixture.moveDelta.x + dx, fixture.moveDelta.y + dy)
        }
        function finishMove() {
            fixture.moveCommits++
            interaction.endMove()
        }
        function refreshConnectPreview() {
            fixture.preview = Qt.point(interaction.connectMouseX, interaction.connectMouseY)
        }
        function finishConnect() {
            fixture.released = Qt.point(interaction.connectMouseX, interaction.connectMouseY)
            fixture.releases++
            interaction.endConnect()
        }
    }

    Sujian.StarMapInputRouter {
        id: router
        anchors.fill: parent
        canvas: fixture
    }

    TestCase {
        name: "StarMapConnectGesture"
        when: windowShown

        function init() {
            fixture.preview = Qt.point(0, 0)
            fixture.released = null
            fixture.releases = 0
            fixture.menus = 0
            fixture.selection = ""
            fixture.previewedNode = ""
            fixture.moveCommits = 0
            fixture.moveDelta = Qt.point(0, 0)
            fixture.editing = false
            fixture.openedEdit = null
            fixture.saveAttempts = 0
            fixture.saveAllowed = true
            fixture.zoomAnchor = Qt.point(0, 0)
            fixture.zoomChanges = 0
            fixture.zoomTargetLevel = 1
        }

        function test_single_click_selects_node_or_embed_data() {
            return [
                {tag: "node", x: 78, y: 82, selection: "node:source", preview: "source"},
                {tag: "child map", x: 240, y: 82, selection: "embed:child", preview: ""}
            ]
        }

        function test_single_click_selects_node_or_embed(row) {
            mouseClick(fixture, row.x, row.y, Qt.LeftButton)
            tryCompare(fixture, "selection", row.selection)
            compare(fixture.previewedNode, row.preview)
            compare(fixture.releases, 0)
            compare(fixture.moveCommits, 0)
        }

        function test_double_click_opens_node_editor_at_pointer() {
            fixture.zoom = 2
            // Exercise the router action directly; QtTest mouse sequences do not
            // produce the passive TapHandler double-tap reliably offscreen.
            mouseClick(fixture, 78, 82, Qt.LeftButton)
            compare(fixture.previewedNode, "source")
            verify(!fixture.editing)
            router.handleDoubleTap({position: Qt.point(78, 82)}, "mouse")
            verify(fixture.editing)
            compare(fixture.openedEdit.id, "source")
            verify(fixture.openedEdit.gesture > 0)
            compare(fixture.openedEdit.button, "left")
            compare(fixture.openedEdit.point, Qt.point(78, 82))
        }

        function test_right_click_opens_menu_without_connecting() {
            mouseClick(fixture, 78, 82, Qt.RightButton)
            tryCompare(fixture, "menus", 1)
            compare(fixture.releases, 0)
            compare(interaction.pointerMode, "idle")
        }

        function verifyNestedSourceIsPressed() {
            tryCompare(interaction, "pointerMode", "pressPending")
            compare(interaction.pressScenePathKey, fixture.sourceRoute)
            compare(interaction.pressKind, "node")
            compare(interaction.pressId, "source")
            compare(interaction.pressTargetPath, fixture.sourcePath)
            verify(interaction.isPressedTarget(fixture.sourceRoute, "node", "source"))
            verify(!interaction.isPressedTarget("root/other", "node", "source"))
        }

        function test_quick_drag_moves_instead_of_connecting() {
            mousePress(fixture, 78, 82, Qt.LeftButton)
            verifyNestedSourceIsPressed()
            mouseMove(fixture, 130, 115, 0, Qt.LeftButton)
            mouseMove(fixture, 170, 145, 0, Qt.LeftButton)
            mouseMove(fixture, 220, 180, 0, Qt.LeftButton)
            tryCompare(interaction, "pointerMode", "move")
            compare(interaction.moveScenePathKey, fixture.sourceRoute)
            compare(interaction.moveKind, "node")
            compare(interaction.moveId, "source")
            compare(interaction.moveTargetPath, fixture.sourcePath)
            verify(interaction.isMovingTarget(fixture.sourceRoute, "node", "source"))
            verify(!interaction.isMovingTarget("root/other", "node", "source"))
            verify(fixture.moveDelta.x > 0 && fixture.moveDelta.y > 0)
            mouseRelease(fixture, 220, 180, Qt.LeftButton)
            tryCompare(fixture, "moveCommits", 1)
            compare(interaction.pointerMode, "idle")
            compare(fixture.releases, 0)
            compare(fixture.selection, "")
        }

        function test_editor_claims_inside_click_and_rejected_save_blocks_outside_click() {
            fixture.editing = true
            fixture.saveAllowed = false
            mouseClick(fixture, 78, 82, Qt.RightButton)
            compare(fixture.menus, 0)
            compare(fixture.saveAttempts, 0)
            mouseClick(fixture, 240, 82, Qt.RightButton)
            compare(fixture.menus, 0)
            compare(fixture.editing, true)
            compare(fixture.saveAttempts, 1)
            fixture.saveAllowed = true
            mouseClick(fixture, 240, 82, Qt.RightButton)
            tryCompare(fixture, "menus", 1)
            compare(fixture.saveAttempts, 2)
            compare(fixture.editing, false)
        }

        function test_wheel_zooms_about_pointer_outside_editor() {
            fixture.editing = true
            mouseWheel(fixture, 78, 82, 0, 120)
            compare(fixture.zoomChanges, 0)
            mouseWheel(fixture, 240, 82, 0, 120)
            tryCompare(fixture, "zoomChanges", 1)
            compare(fixture.zoomAnchor, Qt.point(240, 82))
            verify(fixture.zoomTargetLevel > 1)
            mouseWheel(fixture, 240, 82, 0, -120)
            tryCompare(fixture, "zoomChanges", 2)
            fuzzyCompare(fixture.zoomTargetLevel, 1, 0.001)
        }

        function test_left_hold_keeps_pointer_separate_from_source_anchor() {
            fixture.zoom = 2
            mousePress(fixture, 78, 82, Qt.LeftButton)
            verifyNestedSourceIsPressed()
            tryCompare(interaction, "pointerMode", "connect", 2000)
            compare(interaction.connectFromScenePathKey, fixture.sourceRoute)
            compare(interaction.connectFromKind, "node")
            compare(interaction.connectFromId, "source")
            compare(interaction.connectFromPath, fixture.sourcePath)
            verify(interaction.isPressedTarget(fixture.sourceRoute, "node", "source"))
            verify(!interaction.isPressedTarget("root/other", "node", "source"))
            compare(fixture.preview, Qt.point(fixture.screenToWorldX(78),
                                               fixture.screenToWorldY(82)))
            mouseMove(fixture, 225, 140, 0, Qt.LeftButton)
            mouseMove(fixture, 298, 188, 0, Qt.LeftButton)
            compare(fixture.preview, Qt.point(fixture.screenToWorldX(298),
                                               fixture.screenToWorldY(188)))
            mouseRelease(fixture, 298, 188, Qt.LeftButton)
            tryCompare(fixture, "releases", 1)
            compare(fixture.released, fixture.preview)
            compare(interaction.pointerMode, "idle")
        }

        function test_right_drag_tracks_pointer_data() {
            return [{tag: "zoomed out", zoom: 0.5}, {tag: "zoomed in", zoom: 2}]
        }

        function test_right_drag_tracks_pointer(row) {
            fixture.zoom = row.zoom
            mousePress(fixture, 78, 82, Qt.RightButton)
            mouseMove(fixture, 165, 122, 0, Qt.RightButton)
            mouseMove(fixture, 290, 195, 0, Qt.RightButton)
            tryCompare(interaction, "pointerMode", "connect")
            compare(fixture.preview, Qt.point(fixture.screenToWorldX(290),
                                             fixture.screenToWorldY(195)))
            mouseMove(fixture, 235, 214, 0, Qt.RightButton)
            compare(fixture.preview, Qt.point(fixture.screenToWorldX(235),
                                             fixture.screenToWorldY(214)))
            mouseRelease(fixture, 235, 214, Qt.RightButton)
            tryCompare(fixture, "releases", 1)
            compare(fixture.released, fixture.preview)
            compare(interaction.pointerMode, "idle")
            compare(fixture.menus, 0)
        }
    }
}
