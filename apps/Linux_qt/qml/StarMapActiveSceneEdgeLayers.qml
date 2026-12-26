// =============================================================================
// StarMapActiveSceneEdgeLayers.qml — 活动星图的连线原生批量绘制层
// =============================================================================
//
// 从 StarMapActiveScene.qml 拆出的两层 StarMapEdgeLayer：
//   - 静态边层（含 connect 预览的 existing 批次）
//   - 拖动预览层（只替换关联边）
//
// 相机 / 图数据 / 预览批次仍由宿主 StarMapActiveScene 与 GraphController 持有；
// 本文件只按宿主投影与屏幕口径常量绑定原生图层。
// =============================================================================

import QtQuick
import Sujian 1.0

Item {
    id: edgeLayers
    anchors.fill: parent
    z: 0

    property var host: null
    property var graphController: null

    // ── 连线：原生场景图批量三角形（Issue #1029）──
    // 普通边共用一个 QSGGeometryNode，高亮边共用另一个；不再为每条边
    // 创建全屏 Item + ShapePath。相机变化只触发这一层的顶点更新。
    StarMapEdgeLayer {
        anchors.fill: parent
        visible: host ? !host.viewportCoveredByCard : false
        z: 0
        edgesJson: host && host._livePreviewEdges
                ? JSON.stringify(host._livePreviewEdges.existing)
                : (graphController ? graphController.edgeRendersJson : "[]")
        // 原生图层已经按可见端点分批。拖动中把旧关联边放到透明批次，
        // 不重传整张边表；下方临时层只绘制随被拖端点移动的那部分。
        selectedEdgeId: graphController && graphController.dragAnchorId !== ""
                ? "" : (host ? host._selectedEdgeId : "")
        highlightedAnchorId: graphController
                ? (graphController.dragAnchorId
                   || (host ? host._highlightedAnchorId : ""))
                : (host ? host._highlightedAnchorId : "")
        zoomLevel: host ? host.zoomLevel : 1.0
        panX: host ? host.panX : 0
        panY: host ? host.panY : 0
        anchorX: host ? host._worldAnchorX : 0
        anchorY: host ? host._worldAnchorY : 0
        reveal: host ? host._reveal : 0
        normalWidthPx: host ? host._edgeNormalScreenWidth : 1.0
        selectedWidthPx: host ? host._edgeSelectedScreenWidth : 2.4
        normalAlpha: host ? host._edgeNormalAlpha : 0.55
        selectedAlpha: graphController && graphController.dragAnchorId !== ""
                ? 0 : (host ? host._edgeSelectedAlpha : 0.95)
        normalColorHex: host ? String(host._border) : ""
        selectedColorHex: host ? String(host._accent) : ""
    }

    // 拖动预览只替换关联边；静态边和静态标签不随每个指针事件重建。
    StarMapEdgeLayer {
        anchors.fill: parent
        visible: graphController && graphController.dragAnchorId !== ""
                && host && !host.viewportCoveredByCard
        z: 0
        edgesJson: graphController ? graphController.dragEdgesJson : "[]"
        selectedEdgeId: host ? host._selectedEdgeId : ""
        highlightedAnchorId: host ? host._highlightedAnchorId : ""
        zoomLevel: host ? host.zoomLevel : 1.0
        panX: host ? host.panX : 0
        panY: host ? host.panY : 0
        anchorX: host ? host._worldAnchorX : 0
        anchorY: host ? host._worldAnchorY : 0
        reveal: host ? host._reveal : 0
        normalWidthPx: host ? host._edgeNormalScreenWidth : 1.0
        selectedWidthPx: host ? host._edgeSelectedScreenWidth : 2.4
        normalAlpha: host ? host._edgeNormalAlpha : 0.55
        selectedAlpha: host ? host._edgeSelectedAlpha : 0.95
        normalColorHex: host ? String(host._border) : ""
        selectedColorHex: host ? String(host._accent) : ""
    }
}
