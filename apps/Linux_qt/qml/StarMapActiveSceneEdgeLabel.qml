// =============================================================================
// StarMapActiveSceneEdgeLabel.qml — 活动星图的原生边标签视觉项
// =============================================================================
//
// 从 StarMapActiveScene.qml 的内联 EdgeLabelVisual 拆出。坐标、选中 / 悬停
// 强调与可见性都继续从宿主活动星图与 GraphController 当前的投影状态派生，
// 不在本组件保存任何业务状态。
// =============================================================================

import QtQuick

Item {
    id: edgeLabelItem
    property var host: null
    property var graphController: null
    required property var modelData
    property bool dragPreview: false
    readonly property bool replacedByDrag: !dragPreview
        && graphController !== null && graphController !== undefined
        && graphController.dragAnchorId !== ""
        && (render.fromAnchorId === graphController.dragAnchorId
            || render.toAnchorId === graphController.dragAnchorId)

    readonly property var render: modelData
    readonly property real screenX: host ? host.worldToScreenX(render.labelX) : 0
    readonly property real screenY: host ? host.worldToScreenY(render.labelY) : 0
    readonly property bool directlySelected:
        render.edgeId === (host ? host._selectedEdgeId : "")
    readonly property bool incident: host && host._highlightedAnchorId !== ""
            && (render.fromAnchorId === host._highlightedAnchorId
                || render.toAnchorId === host._highlightedAnchorId)
    readonly property bool highlighted: directlySelected || incident
    readonly property bool labelVisible: (directlySelected
            || (render.labelFits && host && host._safeZoom >= 0.4))
            && host && host.screenRectVisible(x, y, width, height, 64)

    x: screenX - width / 2
    y: screenY - height / 2
    width: edgeLabelText.implicitWidth + 10
    height: edgeLabelText.implicitHeight + 4
    visible: !replacedByDrag && labelVisible && host
            && !host.viewportCoveredByCard && !host.overviewDotsOnly
    opacity: host ? host._reveal : 0
    z: directlySelected ? 0.8 : highlighted ? 0.6 : 0.5

    Rectangle {
        anchors.fill: parent
        radius: 3
        border.width: edgeLabelItem.highlighted ? 1 : 0
        border.color: host ? host._accent : "transparent"
        // 实底遮住穿过文字的线段；线、箭头和标签描边共用强调色。
        color: host ? host._surfaceContainer : "transparent"
    }

    // Native graph text: preserve the metrics and rendering of the canvas typography.
    Text {
        id: edgeLabelText
        anchors.centerIn: parent
        text: edgeLabelItem.render.label || ""
        color: host ? host._textPrimary : "transparent"
        font.pointSize: host ? host.dt.fontSmPt * host._textScale : 9
        renderType: Text.CurveRendering
    }
}
