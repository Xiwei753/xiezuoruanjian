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

    function screenToWorldX(x) { return (x - 28) / zoom }
    function screenToWorldY(y) { return (y + 36) / zoom }
    function hasActiveNodeEdit() { return false }
    function logPointerPress() {}
    function logInteraction() {}
    function cancelViewportMotion() {}
    function hideTouchPreview() {}
    function notePointerDevice() {}
    function openHitContextMenu() { menus++ }

    function hitTargetAtScreen(x, y) {
        if (x < 100 && y < 110)
            return {
                owner: scene, kind: "node", id: "source", scenePathKey: "root",
                targetPath: { starmapId: "map", segments: [],
                              target: {type: "node", nodeId: "source"} }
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
        }

        function test_left_hold_keeps_pointer_separate_from_source_anchor() {
            fixture.zoom = 2
            mousePress(fixture, 78, 82, Qt.LeftButton)
            tryCompare(interaction, "pointerMode", "connect", 2000)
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
