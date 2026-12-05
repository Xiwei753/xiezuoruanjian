import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    width: 620
    height: 500

    Sujian.AnnotationLinkPicker {
        id: picker
        anchors.fill: parent
        dt: ({})
        projectId: "writing-project"
    }

    TestCase {
        name: "AnnotationLinkIdentity"
        when: windowShown

        function init() {
            picker.initialTargets = []
        }

        function nodeResult(mapId, nodeId) {
            return {
                scope: "starmapNode",
                objectId: "starmap_node:" + mapId + ":" + nodeId,
                target: {projectId: null, starmapId: mapId, nodeId: nodeId}
            }
        }

        function test_search_hit_keeps_exact_canvas_instance() {
            const target = picker.targetForResult(nodeResult("target-map", "same-instance"))
            compare(target.objectRef, {kind: "nodeInstance", starmapId: "target-map", objectId: "same-instance"})
            const anotherMap = picker.targetForResult(nodeResult("another-map", "same-instance"))
            verify(!picker.sameTarget(target, anotherMap))
        }

        function test_node_reselection_uses_identity_not_wire_field_order() {
            picker.initialTargets = [{
                objectRef: {kind: "nodeInstance", projectId: null, starmapId: "target-map",
                            objectId: "same-instance", anchorId: null}
            }]
            const target = picker.targetForResult(nodeResult("target-map", "same-instance"))
            verify(picker.isSelected(target))
            picker.toggleTarget(target, true)
            compare(picker.selectedTargets.length, 1)
            picker.toggleTarget(target, false)
            compare(picker.selectedTargets.length, 0)
        }

        function test_independent_map_keeps_its_own_global_scope() {
            const target = picker.targetForResult({
                scope: "starmapTitle",
                objectId: "starmap:independent-map",
                target: {projectId: null, starmapId: "independent-map"}
            })
            compare(target.objectRef, {kind: "starMap", projectId: null, objectId: "independent-map"})
            picker.initialTargets = [{
                objectRef: {kind: "starMap", projectId: null, starmapId: null,
                            objectId: "independent-map", anchorId: null}
            }]
            verify(picker.isSelected(target))
            picker.toggleTarget(target, true)
            compare(picker.selectedTargets.length, 1)
        }

        function test_map_keeps_other_work_owner_and_does_not_merge_scopes() {
            const target = picker.targetForResult({
                objectId: "starmap:bound-map",
                target: {projectId: "target-work", starmapId: "bound-map"}
            })
            compare(target.objectRef, {kind: "starMap", projectId: "target-work", objectId: "bound-map"})
            verify(!picker.sameTarget(target, {objectRef: {
                kind: "starMap", projectId: "writing-project", objectId: "bound-map"
            }}))
            verify(!picker.sameTarget(target, {objectRef: {
                kind: "starMap", projectId: null, objectId: "bound-map"
            }}))
        }

        function test_explicit_asset_and_embed_keep_own_identity() {
            const result = nodeResult("target-map", "one-instance")
            result.target.projectId = "owning-project"
            result.target.assetId = "one-asset"
            compare(picker.targetForResult(result).objectRef,
                    {kind: "nodeAsset", objectId: "one-asset", projectId: "owning-project"})
            const embed = picker.targetForResult({target: {starmapId: "parent-map", embedId: "entrance"}})
            compare(embed.objectRef, {kind: "embedInstance", starmapId: "parent-map", objectId: "entrance"})
            verify(!picker.sameTarget(embed, {objectRef: {kind: "nodeInstance", starmapId: "parent-map", objectId: "entrance"}}))
        }
    }
}
