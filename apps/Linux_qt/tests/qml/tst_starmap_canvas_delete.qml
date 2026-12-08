import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    width: 480
    height: 260

    QtObject {
        id: fakeCanvas
        property int deleteRequests: 0
        property bool editable: false
        property bool canDeleteSelectedNode: true
        property QtObject sharedInteraction: QtObject {
            property bool linkArmed: false
            property bool connectArmed: false
            property string pointerMode: "idle"
            property int longPressInterval: 800
        }
        function hasActiveNodeEdit() { return editable }
        function hasNodePreview() { return false }
        function deleteSelectedNode() { deleteRequests++ }
    }

    Sujian.StarMapInputRouter {
        id: router
        anchors.fill: parent
        canvas: fakeCanvas
    }

    QtObject {
        id: graphBackend
        property int reads: 0
        property bool deleted: false
        property var deleteArguments: []
        function create_scene_instance_id() { return "test-graph" }
        function release_scene_cache(key) {}
        function sync_starmap_scene(key, data, nodes, embeds) { return { success: true } }
        function compute_scene_edge_renders(key, kind, id, x, y, moved) {
            return { success: true, data: [] }
        }
        function get_starmap_graph(id) {
            reads++
            const node = { id: "instance", assetId: "asset-placeholder", title: "asset-placeholder",
                           kind: "Note", updatedAt: 9, position: { x: 0, y: 0 } }
            return { success: true, data: { missingNodeDefinitionIds: deleted ? [] : ["instance"],
                     graph: { nodes: deleted ? [] : [node], edges: [], embeds: [],
                              links: [], packageRevision: deleted ? 10 : 9 } } }
        }
        function delete_starmap_node(mapId, nodeId, revision) {
            deleteArguments = [mapId, nodeId, revision]
            deleted = true
            return { success: true }
        }
        function workspace_changes_since_json(offset) {
            const events = deleted && offset === 0
                ? [{ kind: "starmap", starmapId: "test-map", objectType: "starmap_node", revision: 0 }]
                : []
            return { success: true, data: { events: events, nextOffset: deleted ? 1 : 0 } }
        }
    }

    Sujian.StarMapGraphController {
        id: graph
        starmapId: "test-map"
        starmapBackendRef: graphBackend
        textMeasurer: QtObject {
            function measureNode(node) { return { width: 120, height: 48 } }
        }
        observeWorkspaceChanges: false
    }

    TestCase {
        name: "StarMapCanvasDelete"
        when: windowShown

        function test_delete_targets_only_a_selection_outside_text_editing() {
            router.forceActiveFocus()
            verify(router.activeFocus)
            keyClick(Qt.Key_Delete)
            compare(fakeCanvas.deleteRequests, 1)

            fakeCanvas.editable = true
            keyClick(Qt.Key_Delete)
            compare(fakeCanvas.deleteRequests, 1)

            fakeCanvas.editable = false
            fakeCanvas.canDeleteSelectedNode = false
            keyClick(Qt.Key_Delete)
            compare(fakeCanvas.deleteRequests, 1)
        }

        function test_missing_definition_can_be_deleted_and_refreshes_once() {
            graph.loadGraph(true)
            const readsBefore = graphBackend.reads
            const missing = graph.getNode("instance")
            verify(missing)
            compare(missing.title, "节点内容缺失")
            verify(missing.missingDefinition)
            compare(graph.graphData.nodes[0].title, "asset-placeholder")

            graph.deleteNode("instance")
            compare(graphBackend.deleteArguments, ["test-map", "instance", 9])
            compare(graph.getNode("instance"), null)
            compare(graphBackend.reads, readsBefore + 1)

            graph.pollWorkspaceChanges()
            compare(graphBackend.reads, readsBefore + 1)
        }
    }
}
