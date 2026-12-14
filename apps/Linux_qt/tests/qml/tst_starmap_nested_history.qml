import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    id: fixture
    width: 850
    height: 620

    QtObject {
        id: backend
        property string readFailure: ""
        property int failedReads: 0
        function replay_starmap_proof_object(raw) {
            const request = JSON.parse(raw)
            if (readFailure && request.targetPosition === 1) {
                failedReads++
                return readFailure === "truncated" ? "{" : JSON.stringify({valid: false})
            }
            if (!request.creationHistory || request.deviceId !== undefined)
                return "{}"
            const position = Math.min(request.targetPosition, 8)
            const maps = ["parent", "parent", "child", "grandchild", "sibling",
                          "parent", "child", "grandchild", "parent"]
            const source = ["", "device-a", "device-b", "device-c", "device-a",
                            "device-b", "device-a", "device-c", "device-b"]
            const map = request.focusStarmapId || maps[position]
            const path = map === "parent" ? []
                : map === "grandchild" ? [{starmapId: "child", label: "child"},
                                           {starmapId: "grandchild", label: "grandchild"}]
                : [{starmapId: map, label: map}]
            const targets = map === "parent" ? ["child", "sibling"]
                          : map === "child" ? ["grandchild"] : []
            return JSON.stringify({
                rootStarmapId: request.starmapId, starmapId: map, position: position,
                totalEvents: 8, focusPath: path, historyComplete: true,
                event: position ? {deviceId: source[position], objectId: map,
                                   actor: "human", entrypoint: "editor",
                                   operation: "create", objectType: "starMapNode"} : undefined,
                state: {graph: {nodes: [], links: [], edges: [],
                    embeds: position > 0 ? targets.map((child, index) => ({
                        targetStarmapId: child, label: child,
                        instanceId: map + "-" + child, position: {x: index * 240, y: 0}
                    })) : []}}
            })
        }
    }

    Sujian.DesignTokens {
        id: tokens
    }

    Sujian.StarMapProofReplayDialog {
        id: dialog
        dt: tokens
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

        function cleanup() {
            dialog.close()
            tryVerify(() => !dialog.visible)
            dialog.playbackSpeed = 1
            backend.readFailure = ""
            backend.failedReads = 0
        }

        function test_timeline_arrow_moves_one_event() {
            dialog.openFor("parent")
            tryCompare(dialog, "totalEvents", 8)
            const timeline = find(dialog.contentItem, item =>
                item.from === 0 && item.to === 8 && typeof item.valueAt === "function")
            verify(timeline !== null)
            timeline.forceActiveFocus()
            keyClick(Qt.Key_Right)
            compare(dialog.position, 1)
            keyClick(Qt.Key_Right)
            compare(dialog.position, 2)
            compare(dialog.starmapId, "child")
            keyClick(Qt.Key_Left)
            compare(dialog.position, 1)
            compare(dialog.starmapId, "parent")
        }

        function test_stops_at_unreadable_frame_data() {
            return [{tag: "error-response", failure: "error"},
                    {tag: "truncated-json", failure: "truncated"}]
        }

        function test_stops_at_unreadable_frame(data) {
            backend.readFailure = data.failure
            dialog.playbackSpeed = 8
            dialog.openFor("parent")
            tryCompare(dialog, "totalEvents", 8)
            const previous = dialog.frame
            const playButton = find(dialog.contentItem, item => item.text === "播放")
            verify(playButton !== null)
            mouseClick(playButton, playButton.width / 2, playButton.height / 2)
            tryCompare(backend, "failedReads", 1)
            wait(120)
            compare(dialog.playing, false)
            compare(backend.failedReads, 1)
            compare(dialog.position, 0)
            compare(dialog.frame, previous)
            compare(dialog.errorText, "无法读取星图创作记录")

            backend.readFailure = ""
            mouseClick(playButton, playButton.width / 2, playButton.height / 2)
            tryVerify(() => dialog.position > 0)
            compare(dialog.errorText, "")
        }

        function test_draws_deep_edge_on_historical_canvas() {
            dialog.openFor("parent")
            tryVerify(() => dialog.opened)
            dialog.showFrame({
                starmapId: "parent", deviceId: "device-a", position: 1,
                branches: [], totalEvents: 1, historyComplete: true, valid: true,
                event: {objectId: "local"},
                state: {graph: {
                    nodes: [{id: "local", position: {x: -120, y: 0}}],
                    embeds: [{instanceId: "outer", position: {x: 120, y: 0}}],
                    edges: [{
                        from: {starmapId: "parent", segments: [],
                               target: {type: "node", node_id: "local"}},
                        to: {starmapId: "parent", segments: [
                                {type: "enterEmbed", instance_id: "outer"},
                                {type: "enterPortal", node_id: "inner"}
                            ], target: {type: "node", node_id: "destination"}}
                    }], links: []
                }}
            })
            const canvas = find(dialog.contentItem, item => typeof item.getContext === "function")
            verify(canvas !== null)
            tryVerify(() => {
                if (!canvas.available)
                    return false
                const context = canvas.getContext("2d")
                if (!context)
                    return false
                const x = Math.floor(canvas.width / 2)
                const y = Math.floor(canvas.height / 2)
                return context.getImageData(x, y, 1, 1).data[3] > 0
                    && context.getImageData(x, y + 8, 1, 1).data[3] === 0
            })
        }

        function test_historical_endpoint_uses_first_visible_entry() {
            const nodes = {
                "local": {position: {x: 2, y: 3}},
                "outer-portal": {position: {x: 5, y: 7}},
                "inner-portal": {position: {x: 900, y: 900}}
            }
            const embeds = {"outer-embed": {position: {x: 11, y: 13}}}
            const node = {type: "node", node_id: "local"}
            const anchor = {type: "anchor", node_id: "local", anchor_id: "a"}
            const embed = {type: "enterEmbed", instance_id: "outer-embed"}
            const portal = {type: "enterPortal", node_id: "outer-portal"}
            const inner = {type: "enterPortal", node_id: "inner-portal"}
            function path(segments, target) {
                return dialog.endpointWorld({starmapId: "parent",
                                             segments: segments, target: target},
                                            nodes, embeds)
            }

            compare(path([embed, inner], anchor), embeds["outer-embed"].position)
            compare(path([portal, embed], node), nodes["outer-portal"].position)
            compare(path([embed], node), embeds["outer-embed"].position)
            compare(path([portal], anchor), nodes["outer-portal"].position)
            compare(path([], node), nodes.local.position)
            compare(path([], anchor), nodes.local.position)
            compare(path([{type: "enterEmbed", instance_id: "missing"}, inner],
                         node), null)
        }

        function test_shared_timeline_follows_edit_into_child_deep_and_sibling() {
            dialog.openFor("parent")
            tryCompare(dialog, "totalEvents", 8)
            compare(dialog.starmapId, "parent")
            const playButton = find(dialog.contentItem, item => item.text === "播放")
            verify(playButton !== null)
            dialog.playbackSpeed = 0.8
            mouseClick(playButton, playButton.width / 2, playButton.height / 2)
            tryCompare(dialog, "starmapId", "child")
            compare(dialog.position, 2)
            compare(dialog.frame.event.deviceId, "device-b")
            verify(find(dialog.contentItem, item => item.text
                        && item.text.indexOf("device-b") >= 0) !== null)
            tryCompare(dialog, "starmapId", "grandchild")
            compare(dialog.historyLabel, "child / grandchild")
            tryCompare(dialog, "starmapId", "sibling")
            compare(dialog.frame.event.deviceId, "device-a")

            dialog.playing = false
            verify(dialog.requestFrame(1))
            compare(dialog.starmapId, "parent")
            compare(dialog.frame.event.deviceId, "device-a")
            verify(dialog.requestFrame(0))
            compare(dialog.historyLabel, "")
            compare(dialog.graph.embeds.length, 0)
        }

        function test_manual_inspection_keeps_same_timeline_position() {
            dialog.openFor("parent")
            tryCompare(dialog, "totalEvents", 8)
            verify(dialog.requestFrame(5))
            enterShownEmbed("parent-child")
            compare(dialog.starmapId, "child")
            compare(dialog.position, 5)
            enterShownEmbed("child-grandchild")
            compare(dialog.starmapId, "grandchild")
            compare(dialog.position, 5)
            returnToParent()
            compare(dialog.starmapId, "child")
            compare(dialog.position, 5)
            returnToParent()
            compare(dialog.starmapId, "parent")
            compare(dialog.position, 5)
        }
    }
}
