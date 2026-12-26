// =============================================================================
// StarMapGraphEdgePreview.js — 星图拖动期间的边预览几何
// =============================================================================
//
// 从 StarMapGraphController 拆出的拖动临时预览：
//   - 拖动层不改正式几何：每次手势只查一次关联边，只发布这部分临时边；
//   - 保留未移动一端和中间折线，拖动期间只做临时伸缩；
//   - 进度状态仍由 GraphController 持有（dragAnchorId / dragEdgesJson /
//     dragEdgeLabels / _dragIncidentEdges / _dragOriginX / _dragOriginY）。
// =============================================================================

.pragma library

function clearDragEdgePreview(ctx) {
    if (ctx.dragAnchorId === "")
        return
    ctx.dragAnchorId = ""
    ctx.dragEdgesJson = "[]"
    ctx.dragEdgeLabels = []
    ctx._dragIncidentEdges = []
}

function updateDragEdgePreview(ctx, move) {
    var anchorId = move.kind + ":" + move.id
    if (ctx.dragAnchorId !== anchorId) {
        var object = move.kind === "node" ? ctx.getNode(move.id) : ctx.getEmbed(move.id)
        if (!object) {
            ctx.clearDragEdgePreview()
            return
        }
        var incident = []
        for (var i = 0; i < ctx.edgeRenders.length; i++) {
            var edge = ctx.edgeRenders[i]
            if (edge.fromAnchorId === anchorId || edge.toAnchorId === anchorId)
                incident.push(edge)
        }
        ctx._dragOriginX = object.x
        ctx._dragOriginY = object.y
        ctx._dragIncidentEdges = incident
        ctx.dragAnchorId = anchorId
    }
    var dx = move.x - ctx._dragOriginX
    var dy = move.y - ctx._dragOriginY
    var preview = []
    var labels = []
    for (var j = 0; j < ctx._dragIncidentEdges.length; j++) {
        var base = ctx._dragIncidentEdges[j]
        var from = base.fromAnchorId === anchorId
        var to = base.toAnchorId === anchorId
        var edge = Object.assign({}, base)
        var fx = from ? dx : 0
        var fy = from ? dy : 0
        var tx = to ? dx : 0
        var ty = to ? dy : 0
        edge.startX += fx
        edge.startY += fy
        edge.endX += tx
        edge.endY += ty
        edge.fromCx += fx
        edge.fromCy += fy
        edge.toCx += tx
        edge.toCy += ty
        edge.arrowTipX += tx
        edge.arrowTipY += ty
        edge.arrowLeftX += tx
        edge.arrowLeftY += ty
        edge.arrowRightX += tx
        edge.arrowRightY += ty
        // 保留未移动一端和中间折线。拖动期间只做临时伸缩；
        // 障碍绕行、标签避让及正式命中都由松手后的原路由重新计算。
        var points = base.points || []
        if (points.length >= 2) {
            var tail = points.length - 1
            edge.points = points.slice()
            if (from && to) {
                edge.points = points.map(function(p) { return { x: p.x + dx, y: p.y + dy } })
                edge.labelX += dx
                edge.labelY += dy
            } else {
                var k = from ? 0 : tail
                edge.points[k] = { x: points[k].x + (from ? dx : tx),
                                   y: points[k].y + (from ? dy : ty) }
                // 原撞点在中间折线上的标签继续贴着折线，直线则跟踪两端中点。
                if (points.length === 2) {
                    edge.labelX += dx / 2
                    edge.labelY += dy / 2
                }
            }
        } else {
            edge.labelX += (fx + tx) / 2
            edge.labelY += (fy + ty) / 2
        }
        preview.push(edge)
        if (edge.label)
            labels.push(edge)
    }
    ctx.dragEdgesJson = JSON.stringify(preview)
    ctx.dragEdgeLabels = labels
}
