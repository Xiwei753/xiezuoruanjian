import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    width: 720
    height: 500

    QtObject {
        id: backend
        signal starmap_backlinks_ready(string id, string rowsJson)
        property int issued: 0
        property var latestRefs: []
        property bool missing: false

        function request_starmap_backlinks(query) {
            issued += 1
            latestRefs = JSON.parse(query)
            return String(issued)
        }

        function resolve_link_json(target) {
            return JSON.stringify({ success: true,
                data: { state: missing ? "missing" : "exists", target: JSON.parse(target) } })
        }

        function answer(request, source, title) {
            starmap_backlinks_ready(request,
                JSON.stringify({ success: true, data: [{ source: source, title: title }] }))
        }
    }

    Sujian.StarMapBacklinkOverlay {
        id: overlay
        anchors.fill: parent
        annotationBackendRef: backend
        anchorRect: ({ x: 85, y: 115, width: 100, height: 56 })
    }

    SignalSpy { id: navigation; target: overlay; signalName: "targetActivated" }

    TestCase {
        name: "StarMapBacklinks"
        when: windowShown

        function init() {
            overlay.query = ""
            overlay.mapOverview = false
            overlay.drawingAllowed = true
            overlay.anchorRect = { x: 85, y: 115, width: 100, height: 56 }
            backend.missing = false
            navigation.clear()
        }

        function test_stale_selection_does_not_draw_or_navigate() {
            const chapter = {kind: "chapter", projectId: "work", objectId: "chapter"}
            overlay.query = JSON.stringify([{kind: "nodeInstance", starmapId: "map", objectId: "first"}])
            tryVerify(() => overlay.requestId !== "")
            const first = overlay.requestId
            overlay.query = JSON.stringify([{kind: "nodeInstance", starmapId: "map", objectId: "second"}])
            tryVerify(() => overlay.requestId !== "" && overlay.requestId !== first)
            backend.answer(first, chapter, "Old source")
            compare(overlay.rows.length, 0)
            backend.answer(overlay.requestId, chapter, "Second chapter")
            const panel = findChild(overlay, "starMapBacklinks")
            tryCompare(panel, "visible", true)
            verify(panel.x > overlay.anchorRect.x + overlay.anchorRect.width)
            overlay.anchorRect = {x: 130, y: 115, width: 100, height: 56}
            tryVerify(() => panel.x > 230)
            const row = findChild(overlay, "starMapBacklink-0")
            mouseClick(row)
            compare(navigation.count, 1)
            compare(navigation.signalArguments[0][0].objectRef, chapter)
            overlay.anchorRect = {x: 130, y: 115, width: 470, height: 56}
            tryVerify(() => panel.y > 171)
            overlay.anchorRect = {x: -180, y: 115, width: 100, height: 56}
            tryCompare(panel, "visible", false)
        }

        function test_map_overview_and_deleted_link_source() {
            overlay.mapOverview = true
            overlay.anchorRect = null
            overlay.query = JSON.stringify([{kind: "starMap", objectId: "independent"}])
            tryVerify(() => overlay.requestId !== "")
            backend.answer(overlay.requestId, {kind: "chapter", projectId: "work", objectId: "gone"}, "Removed")
            const panel = findChild(overlay, "starMapBacklinks")
            tryCompare(panel, "visible", true)
            compare(panel.x, overlay.margin)
            backend.missing = true
            const row = findChild(overlay, "starMapBacklink-0")
            mouseClick(row)
            compare(navigation.count, 0)
            verify(overlay.errorText.length > 0)
            overlay.drawingAllowed = false
            tryCompare(panel, "visible", false)
        }
    }
}
