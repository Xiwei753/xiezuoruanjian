// =============================================================================
// StarMapProofReplayDialog.qml — 星图创作记录 / 手写证明回放（Issue #1036）
// =============================================================================
//
// 层级：Linux_qt UI 层
// 职责：按 Core 返回的历史图状态逐帧显示星图从空白（或真实基线）到成型的
//   操作过程；播放/暂停、统一时间轴、逐步设备来源和画布焦点都在这里。
// 约束：不重算业务状态，不修改真实星图；图数据只来自 Core 回放帧。
// =============================================================================

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

MotionDialog {
    id: root
    modal: true
    title: qsTr("星图创作记录")
    // 写作侧栏只承载入口；回放要在整个窗口的 overlay 中居中显示。
    anchors.centerIn: Overlay.overlay
    margins: Kirigami.Units.gridUnit
    width: Math.max(1, Math.min(920, (Overlay.overlay ? Overlay.overlay.width : 0) - 2 * margins))
    height: Math.max(1, Math.min(660, (Overlay.overlay ? Overlay.overlay.height : 0) - 2 * margins))
    padding: 0

    required property var dt
    required property var starmapBackendRef
    property string historyRootId: ""
    readonly property string starmapId: String(root.frame.starmapId || root.historyRootId)
    property var frame: ({})
    // 节点卡片尺寸与边/链接端点共用，避免中心偏移量靠魔数维持。
    readonly property int nodeWidth: 96
    readonly property int nodeHeight: 44
    readonly property var focusPath: root.frame.focusPath || []
    readonly property string historyLabel: root.focusPath.map(function(step) {
        return step.label || qsTr("子星图")
    }).join(qsTr(" / "))
    property int position: 0
    property bool playing: false
    property real playbackSpeed: 1
    property real playbackBudget: 0
    readonly property int totalEvents: root.frame && root.frame.totalEvents
                                         ? root.frame.totalEvents : 0
    readonly property var graph:
        root.frame && root.frame.state && root.frame.state.graph
        ? root.frame.state.graph : ({ nodes: [], edges: [], embeds: [], links: [] })
    // 视图投影只依赖当前帧的 graph；不要在每次绘制/每个 delegate 里全表扫描。
    property var boundsCache: ({ minX: 0, minY: 0, maxX: 1, maxY: 1 })
    property real projectionScaleCache: 1

    function openFor(id) {
        root.historyRootId = String(id || "")
        root.errorText = ""
        root.position = 0
        root.playing = false
        root.playbackBudget = 0
        root.frame = ({})
        root.boundsCache = ({ minX: 0, minY: 0, maxX: 1, maxY: 1 })
        root.open()
    }

    function readFrame(pos, focusMap) {
        if (!root.starmapBackendRef || !root.historyRootId)
            return null
        var request = JSON.stringify({
            creationHistory: true,
            starmapId: root.historyRootId,
            targetPosition: Math.max(0, Math.floor(pos)),
            focusStarmapId: focusMap || ""
        })
        var res = null
        try {
            res = JSON.parse(root.starmapBackendRef.replay_starmap_proof_object(request))
        } catch (error) {
            // 无法解码的回执与缺失帧走同一个暂停和提示路径。
        }
        if (!res || res.rootStarmapId !== root.historyRootId || !res.state) {
            root.errorText = qsTr("无法读取星图创作记录")
            return null
        }
        return res
    }

    function showFrame(frame) {
        root.frame = frame
        root.position = Number(frame.position || 0)
        root.errorText = ""
        root.boundsCache = root.graphBounds()
        root.refreshProjectionScale()
        graphCanvas.requestPaint()
    }

    function requestFrame(pos, focusMap) {
        var frame = root.readFrame(pos, focusMap)
        if (!frame)
            return false
        root.showFrame(frame)
        return true
    }

    function openChildHistory(embed) {
        if (!embed.targetStarmapId)
            return false
        root.playing = false
        return root.requestFrame(root.position, embed.targetStarmapId)
    }

    function returnToParentHistory() {
        if (root.focusPath.length === 0)
            return false
        root.playing = false
        var parent = root.focusPath.length > 1 ? root.focusPath[root.focusPath.length - 2].starmapId
                                               : root.historyRootId
        return root.requestFrame(root.position, parent)
    }

    function deviceSource(event) {
        var platformNames = {harmony: qsTr("鸿蒙"), linux: "Linux", windows: "Windows", android: "Android", macos: "macOS"}
        var classNames = {desktop: qsTr("电脑"), tablet: qsTr("平板"), phone: qsTr("手机")}
        var id = String(event.deviceId || "")
        var name = platformNames[event.platform] || classNames[event.deviceClass] || qsTr("设备")
        return id ? qsTr("%1 · %2").arg(name).arg(id.length > 12 ? id.slice(-8) : id)
                  : qsTr("未知设备")
    }

    function stepSummary(event) {
        const actor = {human: qsTr("手动"), ai: qsTr("AI"), system: qsTr("系统")}
        const operations = {create: qsTr("新建"), update: qsTr("修改"), delete: qsTr("删除"),
                            move: qsTr("移动"), copy: qsTr("复制"), link: qsTr("连接"),
                            unlink: qsTr("移除引用"), rename: qsTr("重命名")}
        // ContributionObjectType uses snake_case when serialized.
        const objects = {star_map: qsTr("星图"), star_map_node: qsTr("节点"),
                         star_map_edge: qsTr("连线"), star_map_embed: qsTr("子星图入口"),
                         star_map_link: qsTr("链接")}
        const action = operations[event.operation] || qsTr("编辑")
        const name = objects[event.objectType] || qsTr("星图对象")
        return qsTr("%1 · %2 · %3%4").arg(deviceSource(event))
                                    .arg(actor[event.actor] || qsTr("未知来源"))
                                    .arg(action).arg(name)
    }

    property string errorText: ""

    onOpened: requestFrame(root.position)
    onClosed: root.playing = false

    onPlayingChanged: {
        if (!playing)
            playbackBudget = 0
    }

    Timer {
        id: playTimer
        interval: 32
        repeat: true
        running: root.playing && root.position < root.totalEvents
        onTriggered: {
            // 以固定 32ms 节拍累计应前进的事件数，避免高速档受
            // QML 定时器最小间隔限制而达不到滑块标称倍速。
            root.playbackBudget += root.playbackSpeed * playTimer.interval / 200
            var steps = Math.floor(root.playbackBudget)
            if (steps <= 0)
                return
            root.playbackBudget -= steps
            var next = Math.min(root.totalEvents, root.position + steps)
            if (!root.requestFrame(next) || next >= root.totalEvents)
                root.playing = false
        }
    }

    // 世界坐标 → 对话框坐标；只用于回放展示，不写回任何对象。
    function graphBounds() {
        var nodes = root.graph && root.graph.nodes ? root.graph.nodes : []
        var embeds = root.graph && root.graph.embeds ? root.graph.embeds : []
        var minX = 0, minY = 0, maxX = 1, maxY = 1, seen = false
        for (var i = 0; i < nodes.length; i++) {
            var n = nodes[i]
            if (!n.position) continue
            if (!seen) { minX = maxX = n.position.x; minY = maxY = n.position.y; seen = true }
            minX = Math.min(minX, n.position.x); maxX = Math.max(maxX, n.position.x)
            minY = Math.min(minY, n.position.y); maxY = Math.max(maxY, n.position.y)
        }
        for (var j = 0; j < embeds.length; j++) {
            var e = embeds[j]
            if (!e.position) continue
            if (!seen) { minX = maxX = e.position.x; minY = maxY = e.position.y; seen = true }
            minX = Math.min(minX, e.position.x); maxX = Math.max(maxX, e.position.x)
            minY = Math.min(minY, e.position.y); maxY = Math.max(maxY, e.position.y)
        }
        return { minX: minX, minY: minY, maxX: maxX, maxY: maxY }
    }

    // 历史帧只绘制当前图。跨图端点落在当前图内可见的第一段入口；
    // Core 原样返回路径枚举，变体里的 ID 字段使用 snake_case。
    function endpointWorld(path, nodeById, embedById) {
        if (!path)
            return null
        var segments = path.segments || []
        if (segments.length > 0) {
            var first = segments[0]
            var entry = first.type === "enterEmbed" ? embedById[first.instance_id]
                      : first.type === "enterPortal" ? nodeById[first.node_id] : null
            return entry && entry.position ? entry.position : null
        }
        var nodeId = path.target && path.target.node_id
        return nodeId && nodeById[nodeId] ? nodeById[nodeId].position : null
    }

    function refreshProjectionScale() {
        var b = root.boundsCache
        var spanX = Math.max(1, b.maxX - b.minX)
        var spanY = Math.max(1, b.maxY - b.minY)
        var width = graphCanvas.width
        var height = graphCanvas.height
        root.projectionScaleCache =
            Math.max(0.2, Math.min(Math.min((width - 120) / spanX,
                                            (height - 120) / spanY), 2.2))
    }

    function screenX(worldX, width, height) {
        var b = root.boundsCache
        return width / 2 + (worldX - (b.minX + b.maxX) / 2)
                * root.projectionScaleCache - root.nodeWidth / 2
    }

    function screenY(worldY, width, height) {
        var b = root.boundsCache
        return height / 2 + (worldY - (b.minY + b.maxY) / 2)
                * root.projectionScaleCache - root.nodeHeight / 2
    }

    background: Rectangle {
        color: root.dt.card
        radius: root.dt.dialogRadius
        border.color: root.dt.border
    }

    contentItem: ColumnLayout {
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.margins: 16
            spacing: 12

            Item { Layout.fillWidth: true }
            Label {
                visible: root.frame.historyComplete === false && root.frame.position > 0
                text: qsTr("此前历史不完整（从现有记录开始）")
                color: root.dt.textMuted
                font.pixelSize: 12
            }
            Button {
                text: qsTr("关闭")
                onClicked: root.close()
            }
        }

        RowLayout {
            visible: root.focusPath.length > 0 || root.errorText !== ""
            Layout.fillWidth: true
            Layout.leftMargin: 16
            Layout.rightMargin: 16

            Button {
                visible: root.focusPath.length > 0
                text: qsTr("返回上层记录")
                onClicked: root.returnToParentHistory()
            }
            Label {
                Layout.fillWidth: true
                elide: Text.ElideRight
                text: root.errorText || root.historyLabel
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 16
            clip: true
            color: root.dt.surfaceContainer
            radius: root.dt.radiusSm

            Canvas {
                id: graphCanvas
                anchors.fill: parent
                onWidthChanged: root.refreshProjectionScale()
                onHeightChanged: root.refreshProjectionScale()
                onPaint: {
                    var ctx = getContext("2d")
                    ctx.reset()
                    var edges = root.graph && root.graph.edges ? root.graph.edges : []
                    var nodes = root.graph && root.graph.nodes ? root.graph.nodes : []
                    var nodeById = ({})
                    for (var i = 0; i < nodes.length; i++)
                        nodeById[nodes[i].id] = nodes[i]
                    var embedsForEdges = root.graph && root.graph.embeds ? root.graph.embeds : []
                    var embedById = ({})
                    for (var b = 0; b < embedsForEdges.length; b++)
                        embedById[embedsForEdges[b].instanceId] = embedsForEdges[b]
                    ctx.strokeStyle = root.dt.border
                    ctx.lineWidth = 1.5
                    for (var j = 0; j < edges.length; j++) {
                        var edge = edges[j]
                        var from = root.endpointWorld(edge.from, nodeById, embedById)
                        var to = root.endpointWorld(edge.to, nodeById, embedById)
                        if (!from || !to) continue
                        ctx.beginPath()
                        ctx.moveTo(root.screenX(from.x, width, height) + root.nodeWidth / 2,
                                   root.screenY(from.y, width, height) + root.nodeHeight / 2)
                        ctx.lineTo(root.screenX(to.x, width, height) + root.nodeWidth / 2,
                                   root.screenY(to.y, width, height) + root.nodeHeight / 2)
                        ctx.stroke()
                    }
                    var links = root.graph && root.graph.links ? root.graph.links : []
                    ctx.strokeStyle = root.dt.accent
                    ctx.setLineDash([4, 4])
                    for (var k = 0; k < links.length; k++) {
                        var link = links[k]
                        var linkFrom = root.endpointWorld(link.source, nodeById, embedById)
                        var linkTo = root.endpointWorld(link.target, nodeById, embedById)
                        if (!linkFrom || !linkTo) continue
                        ctx.beginPath()
                        ctx.moveTo(root.screenX(linkFrom.x, width, height) + root.nodeWidth / 2,
                                   root.screenY(linkFrom.y, width, height) + root.nodeHeight / 2)
                        ctx.lineTo(root.screenX(linkTo.x, width, height) + root.nodeWidth / 2,
                                   root.screenY(linkTo.y, width, height) + root.nodeHeight / 2)
                        ctx.stroke()
                    }
                    ctx.setLineDash([])
                    // Embed 圆环只由下面的 Repeater 绘制，Canvas 不再叠画第二层。
                }
            }

            Repeater {
                model: root.graph && root.graph.nodes ? root.graph.nodes : []
                delegate: Rectangle {
                    required property var modelData
                    property bool active: root.frame && root.frame.event
                                          && root.frame.event.starmapId === root.starmapId
                                          && root.frame.event.objectId === modelData.id
                    x: root.screenX(modelData.position ? modelData.position.x : 0,
                                    graphCanvas.width, graphCanvas.height)
                    y: root.screenY(modelData.position ? modelData.position.y : 0,
                                    graphCanvas.width, graphCanvas.height)
                    width: root.nodeWidth
                    height: root.nodeHeight
                    radius: root.dt.radiusSm
                    color: active ? root.dt.accentSoft : root.dt.card
                    border.width: active ? 2 : 1
                    border.color: active ? root.dt.accent : root.dt.border
                    Label {
                        anchors.fill: parent
                        anchors.margins: 6
                        text: modelData.title || modelData.id
                        elide: Text.ElideRight
                        wrapMode: Text.Wrap
                        maximumLineCount: 2
                        font.pixelSize: 11
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                        color: root.dt.textPrimary
                    }
                }
            }

            Repeater {
                model: root.graph && root.graph.embeds ? root.graph.embeds : []
                delegate: Rectangle {
                    required property var modelData
                    x: root.screenX(modelData.position ? modelData.position.x : 0,
                                    graphCanvas.width, graphCanvas.height) + 22
                    y: root.screenY(modelData.position ? modelData.position.y : 0,
                                    graphCanvas.width, graphCanvas.height) - 4
                    width: 52
                    height: 52
                    radius: width / 2
                    color: "transparent"
                    border.width: 2
                    border.color: root.dt.accent
                    MouseArea {
                        id: childHit
                        anchors.fill: parent
                        enabled: !!modelData.targetStarmapId
                        hoverEnabled: enabled
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.openChildHistory(modelData)
                    }
                    ToolTip.visible: childHit.containsMouse
                    ToolTip.text: qsTr("进入子星图创作记录")
                    Label {
                        anchors.centerIn: parent
                        width: parent.width - 8
                        text: modelData.label || modelData.instanceId
                        elide: Text.ElideRight
                        maximumLineCount: 1
                        font.pixelSize: 9
                        horizontalAlignment: Text.AlignHCenter
                        color: root.dt.textSecondary
                    }
                }
            }

            Label {
                anchors.centerIn: parent
                visible: root.graph.nodes.length === 0 && root.totalEvents === 0
                         && root.errorText === ""
                text: qsTr("暂无星图操作记录")
                color: root.dt.textMuted
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 16
            Layout.rightMargin: 16
            Layout.bottomMargin: 16
            spacing: 8

            RowLayout {
                Layout.fillWidth: true
                spacing: 12

                Button {
                    text: root.playing ? qsTr("暂停") : qsTr("播放")
                    icon.name: root.playing ? "media-playback-pause" : "media-playback-start"
                    enabled: root.totalEvents > 0
                    onClicked: {
                        if (root.position >= root.totalEvents && !root.requestFrame(0))
                            return
                        root.playing = !root.playing
                    }
                }
                Label {
                    text: qsTr("速度")
                    color: root.dt.textSecondary
                }
                Slider {
                    Layout.preferredWidth: 120
                    from: 1
                    to: 32
                    stepSize: 1
                    snapMode: Slider.SnapAlways
                    value: root.playbackSpeed
                    onMoved: {
                        root.playbackSpeed = Math.round(value)
                    }
                }
                Label {
                    Layout.preferredWidth: 34
                    horizontalAlignment: Text.AlignRight
                    text: Math.round(root.playbackSpeed) + "x"
                }
                Slider {
                    Layout.fillWidth: true
                    from: 0
                    to: Math.max(1, root.totalEvents)
                    // History only has whole event positions, including with arrow keys.
                    stepSize: 1
                    snapMode: Slider.SnapAlways
                    enabled: root.totalEvents > 0
                    value: root.position
                    onMoved: {
                        root.playing = false
                        root.requestFrame(Math.round(value))
                    }
                }
                Label {
                    text: root.totalEvents > 0
                          ? (root.position + " / " + root.totalEvents)
                          : "0 / 0"
                    color: root.dt.textMuted
                    font.pixelSize: 12
                }
            }

            Label {
                Layout.fillWidth: true
                text: {
                    var event = root.frame ? root.frame.event : null
                    if (!event)
                        return qsTr("起始状态")
                    var kind = event.textInputKind === "object_commit" || event.textInputKind === "whole_save"
                               ? qsTr(" · 整段保存（非逐字）") : ""
                    return root.stepSummary(event) + kind
                }
                color: root.dt.textSecondary
                font.pixelSize: 12
                elide: Text.ElideRight
            }
        }
    }
}
