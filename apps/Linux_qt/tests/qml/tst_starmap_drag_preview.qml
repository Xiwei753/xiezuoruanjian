import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    QtObject {
        id: backend
        property int routingCalls: 0
        function create_scene_instance_id() { return "drag-preview-test" }
        function release_scene_cache(key) {}
        function sync_starmap_scene(key, data, nodes, embeds) { return { success: true } }
        function compute_scene_edge_renders(key, kind, id, x, y, moved) {
            routingCalls++
            return { success: true, data: [root.edge("out", "node:move", "node:stay"),
                                          root.edge("in", "node:stay", "node:move"),
                                          root.edge("loop", "node:move", "node:move"),
                                          root.edge("portal", "embed:legacy-portal:portal", "node:stay"),
                                          root.edge("unaffected", "node:stay", "node:other")] }
        }
    }

    id: root
    function edge(id, from, to) {
        return { edgeId: id, fromAnchorId: from, toAnchorId: to,
                 fromCx: 0, fromCy: 0, toCx: 150, toCy: 0,
                 startX: 5, startY: 10, endX: 145, endY: 10,
                 arrowTipX: 145, arrowTipY: 10, arrowLeftX: 140, arrowLeftY: 5,
                 arrowRightX: 140, arrowRightY: 15,
                 points: [{x: 5, y: 10}, {x: 70, y: 5}, {x: 145, y: 10}],
                 labelX: 70, labelY: 5, label: id, labelFits: true }
    }

    Sujian.StarMapGraphController {
        id: graph
        starmapId: "qa"
        starmapBackendRef: backend
        observeWorkspaceChanges: false
    }

    TestCase {
        name: "StarMapDragPreview"
        function test_drag_keeps_official_layout_and_routes_once_after_preview() {
            graph.graphData = { nodes: [], edges: [], embeds: [] }
            graph.nodesModel.append({ id: "move", x: 10, y: 20, width: 220, height: 64 })
            graph.embedsModel = [{ instanceId: "legacy-portal:portal", x: 20, y: 40 }]
            graph.computeEdgeRenders(null)
            const canonical = graph.edgeRendersJson
            const before = backend.routingCalls
            graph.computeEdgeRenders({ kind: "node", id: "move", x: 40, y: 50 })
            compare(backend.routingCalls, before)
            compare(graph.edgeRendersJson, canonical)
            const first = JSON.parse(graph.dragEdgesJson)
            compare(first.map(e => e.edgeId), ["out","in","loop"])
            compare(first[0].points[0], { x: 35, y: 40 })
            compare(first[0].points[1], { x: 70, y: 5 })
            compare(first[0].points[2], { x: 145, y: 10 })
            compare(first[1].points[2], { x: 175, y: 40 })
            compare(first[2].points[1], { x: 100, y: 35 })
            compare(graph.dragEdgeLabels.length, 3)

            graph.computeEdgeRenders({ kind: "node", id: "move", x: 50, y: 60 })
            compare(graph.edgeRendersJson, canonical)
            compare(JSON.parse(graph.dragEdgesJson)[0].startX, 45)
            compare(backend.routingCalls, before)

            graph.clearDragEdgePreview()
            compare(graph.dragAnchorId, "")
            compare(graph.dragEdgesJson, "[]")
            compare(graph.edgeRendersJson, canonical)
            compare(backend.routingCalls, before)

            graph.computeEdgeRenders({ kind: "embed", id: "legacy-portal:portal", x: 40, y: 50 })
            compare(JSON.parse(graph.dragEdgesJson).map(e => e.edgeId), ["portal"])
            graph.computeEdgeRenders(null)
            compare(graph.dragAnchorId, "")
            compare(graph.edgeRendersJson, canonical)
            compare(backend.routingCalls, before + 1)
        }
    }
}
