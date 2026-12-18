import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    QtObject {
        id: backend
        property int routingCalls: 0
        property int requestedMoves: 0
        property int workspacePolls: 0
        property var expectedEvent: null
        signal starmap_scene_move_finished(string key, int requestId, string resultJson, string edgesJson)
        function request_scene_move(key, requestId, mapId, kind, id, patch) {
            requestedMoves++
            return true
        }
        function workspace_changes_since_json(offset) {
            workspacePolls++
            return {success: true, data: {nextOffset: offset + 1,
                events: expectedEvent ? [expectedEvent] : []}}
        }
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
        function test_release_waits_for_write_receipt_and_keeps_exact_routes() {
            graph.nodesModel.clear()
            graph.graphData = { nodes: [{id: "move", updatedAt: 9,
                position: {x: 10, y: 20}}], edges: [], embeds: [] }
            graph.nodesModel.append({ id: "move", x: 10, y: 20, width: 220, height: 64 })
            graph.computeEdgeRenders(null)
            const initial = backend.routingCalls
            graph.computeEdgeRenders({ kind: "node", id: "move", x: 40, y: 50 })
            verify(graph.queueSceneMove("node", "move", 40, 50, []))
            verify(!graph.queueSceneMove("node", "move", 60, 70, []))
            compare(backend.requestedMoves, 1)
            compare(graph.graphData.nodes[0].position.x, 10)
            graph.pollWorkspaceChanges()
            compare(backend.workspacePolls, 0)
            const key = graph.sceneCacheKey
            const id = graph.pendingSceneMove.requestId
            const payload = JSON.stringify({success: true, data: {id: "move", updatedAt: 10,
                position: {x: 40, y: 50}}})
            const routes = JSON.stringify([root.edge("confirmed", "node:move", "node:stay")])
            backend.starmap_scene_move_finished(key, id + 1, payload, routes)
            compare(graph.graphData.nodes[0].position.x, 10)
            backend.starmap_scene_move_finished(key, id, payload, routes)
            compare(graph.pendingSceneMove, null)
            compare(graph.graphData.nodes[0].position.x, 40)
            compare(graph.edgeRendersJson, routes)
            compare(graph.dragAnchorId, "")
            compare(backend.routingCalls, initial)
            backend.expectedEvent = {kind: "starmap", starmapId: "qa", objectType: "starmap_node",
                                     objectId: "move", revision: 10}
            graph.pollWorkspaceChanges()
            compare(backend.workspacePolls, 1)
            compare(backend.routingCalls, initial)
            backend.expectedEvent = null

            graph.computeEdgeRenders({ kind: "node", id: "move", x: 60, y: 70 })
            verify(graph.queueSceneMove("node", "move", 60, 70, []))
            backend.starmap_scene_move_finished(key, graph.pendingSceneMove.requestId,
                JSON.stringify({success: false, rawError: "write failed"}), "")
            compare(graph.pendingSceneMove, null)
            compare(graph.graphData.nodes[0].position.x, 40)
            compare(graph.edgeRendersJson, routes)
            compare(graph.dragAnchorId, "")
            compare(backend.routingCalls, initial)
            graph.nodesModel.clear()
        }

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
