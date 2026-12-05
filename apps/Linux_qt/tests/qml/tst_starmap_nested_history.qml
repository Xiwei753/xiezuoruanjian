import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    id: fixture
    width: 850
    height: 620

    QtObject {
        id: backend
        function replay_starmap_proof_object(raw) {
            const request = JSON.parse(raw)
            const map = request.starmapId
            const isRoot = map === "parent"
            const isChild = map === "child"
            // The root prefers another device. The matching device branch exists
            // inside its child but has no edits in the grandchild.
            const branches = isRoot ? ["device-a", "device-b"]
                                    : isChild ? ["device-b", "device-a"] : ["device-c"]
            const device = request.deviceId || branches[0]
            const position = Math.min(request.targetPosition, 8)
            const child = isRoot ? "child" : isChild ? "grandchild" : ""
            return JSON.stringify({
                starmapId: map,
                deviceId: device,
                position: position,
                totalEvents: 8,
                branches: branches.map(id => ({deviceId: id, eventCount: 8})),
                historyComplete: true,
                valid: true,
                state: {graph: {nodes: [], embeds: position > 0 && child ? [{
                    targetStarmapId: child, label: child,
                    instanceId: map + "-embed", position: {x: 0, y: 0}
                }] : []}}
            })
        }
    }

    Sujian.StarMapProofReplayDialog {
        id: dialog
        starmapBackendRef: backend
    }

    TestCase {
        name: "StarMapNestedHistory"
        when: windowShown

        function find(item, match) {
            if (match(item))
                return item
            for (let child of item.children) {
                const found = find(child, match)
                if (found)
                    return found
            }
            return null
        }

        function enterShownEmbed(instance) {
            const embed = find(dialog.contentItem,
                               item => item.modelData && item.modelData.instanceId === instance)
            verify(embed !== null)
            mouseClick(embed, embed.width / 2, embed.height / 2)
        }

        function returnToParent() {
            const button = find(dialog.contentItem, item =>
                item.visible && item.text === "返回上层记录")
            verify(button !== null)
            mouseClick(button, button.width / 2, button.height / 2)
        }

        function test_drill_down_and_restore_parent_position() {
            dialog.openFor("parent")
            tryCompare(dialog, "totalEvents", 8)
            compare(dialog.graph.embeds.length, 0)
            dialog.requestFrame(7)
            enterShownEmbed("parent-embed")
            compare(dialog.starmapId, "child")
            compare(dialog.deviceId, "device-a")
            compare(dialog.position, 0)
            compare(dialog.selectedBranchIndex, 1)

            dialog.requestFrame(4)
            enterShownEmbed("child-embed")
            compare(dialog.starmapId, "grandchild")
            compare(dialog.deviceId, "device-c")
            compare(dialog.position, 0)

            returnToParent()
            compare(dialog.starmapId, "child")
            compare(dialog.position, 4)
            compare(dialog.deviceId, "device-a")
            returnToParent()
            compare(dialog.starmapId, "parent")
            compare(dialog.position, 7)
            compare(dialog.deviceId, "device-a")

            dialog.openFor("child")
            compare(dialog.historyStack.length, 0)
            compare(dialog.position, 0)
            dialog.close()
        }
    }
}
