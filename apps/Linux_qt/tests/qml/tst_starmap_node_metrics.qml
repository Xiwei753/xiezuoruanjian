import QtQuick
import QtTest
import "../../qml" as Sujian
import "../../qml/StarMapNodeMetrics.js" as Metrics

Item {
    Sujian.StarMapNodeMeasurer {
        id: measurer
    }

    TestCase {
        name: "StarMapNodeMetrics"

        function test_batch_text_cache_preserves_layout_and_refreshes_edited_nodes() {
            const nodes = [
                { id: "one", title: "短标题", content: { type: "inline", body: "前\n\n后 🌟" } },
                { id: "two", title: "一段很长而且会换行的标题".repeat(8),
                  content: { type: "inline", body: "前\n\n后 🌟" } },
                { id: "three", title: "短标题", content: { type: "inline", body: "正文".repeat(80) } }
            ]
            let calls = 0
            let measuredPass = null
            function measure(node, pass) {
                calls++
                measuredPass = pass
                return measurer.measureNode(node, pass)
            }
            const id = "node-metrics-geometry"
            const sizes = Metrics.snapshotFor(id, nodes, measure)
            compare(calls, 3)
            compare(measuredPass.titles.size, 2)
            compare(measuredPass.bodies.size, 2)
            for (const node of nodes)
                compare(sizes[node.id], measurer.measureNode(node))
            verify(sizes.one.height < sizes.three.height)

            calls = 0
            nodes[0].position = { x: 400, y: 20 }
            const same = Metrics.snapshotFor(id, nodes, measure)
            compare(calls, 0)
            compare(same.one, sizes.one)
            nodes[0].content = { type: "inline", body: "较长的正文".repeat(80) }
            const updated = Metrics.snapshotFor(id, nodes, measure)
            compare(calls, 1)
            compare(updated.one, measurer.measureNode(nodes[0]))
            verify(updated.one.height > same.one.height)
        }
    }
}
