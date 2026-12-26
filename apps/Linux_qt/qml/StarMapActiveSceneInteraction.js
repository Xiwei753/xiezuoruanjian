// =============================================================================
// StarMapActiveSceneInteraction.js — 活动星图的瞬时交互几何辅助
// =============================================================================
//
// 从 StarMapActiveScene.qml 拆出的无状态交互辅助：
//   - 拖动中的 renderedMove override 与边重绘
//   - connect 预览线几何刷新
//
// 输入状态机与业务提交仍在 StarMapActiveScene.qml（由 Router 调用）。
// =============================================================================

.pragma library

function currentMoveOverride(host, graphController) {
    // ── 边重绘：本画布 edgeRenders 只画本画布连线；瞬时 move 用共享状态机 override ──
    if (graphController.pendingSceneMove)
        return graphController.pendingSceneMove
    if (!host.interactionController)
        return null
    var ic = host.interactionController
    if (ic.pointerMode !== "move" || ic.moveScenePathKey !== host.scenePathKey)
        return null
    if (ic.moveKind !== "" && ic.moveId !== "")
        return { kind: ic.moveKind, id: ic.moveId, x: ic.moveX, y: ic.moveY }
    return null
}

function refreshEdges(host, graphController) {
    graphController.computeEdgeRenders(currentMoveOverride(host, graphController))
}

function refreshAllEdges(graphController) {
    if (!graphController.pendingSceneMove)
        graphController.computeEdgeRenders(null)
}

// connect 预览线与正式边共用同一套几何真相（Core edge render）。
function refreshConnectPreview(host, graphController) {
    var ic = host.interactionController
    if (!ic || ic.pointerMode !== "connect" || ic.connectFromKind === "")
        return
    ic.connectPreviewEndX = ic.connectMouseX
    ic.connectPreviewEndY = ic.connectMouseY

    var hit = host.connectTargetAtWorld(ic.connectMouseX, ic.connectMouseY)
    if (hit && (hit.kind === "node" || hit.kind === "embed")) {
        var plan = host.planCrossLayerConnection(ic.connectFromPath, hit.targetPath)
        if (host._planHostIsCurrent(plan)) {
            var batch = host.prospectiveEdgeRenderForPlan(plan)
            if (batch && batch.candidate) {
                if (host._previewEdgeBatch !== batch)
                    host._previewEdgeBatch = batch
                ic.connectPreviewPoints = batch.candidate.points
                ic.connectFromSceneX = batch.candidate.startX
                ic.connectFromSceneY = batch.candidate.startY
                ic.connectPreviewEndX = batch.candidate.endX
                ic.connectPreviewEndY = batch.candidate.endY
                return
            }
        }
    }

    host._previewEdgeBatch = null
    ic.connectPreviewPoints = null
    // 退回：源对象边界朝当前鼠标方向（本层 world 坐标）。
    var item = ic.connectFromKind === "node"
            ? graphController.getNode(ic.connectFromId)
            : graphController.getEmbed(ic.connectFromId)
    if (!item)
        return
    var boundary = host.boundaryPointWorld(item.x, item.y, item.width, item.height,
                                           ic.connectFromKind === "embed",
                                           ic.connectMouseX, ic.connectMouseY)
    ic.connectFromSceneX = boundary.x
    ic.connectFromSceneY = boundary.y
}
