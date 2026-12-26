// =============================================================================
// StarMapActiveSceneGeometry.js — 活动星图的命中 / 几何 / 创建落点工具
// =============================================================================
//
// 从 StarMapActiveScene.qml 拆出的无状态几何算法：
//   - 子星图入口圆壳 / 标题带 / 边框环与 chrome / 内容区命中
//   - 连线源形状边界交点（与 Rust edge_render 的 line_rect_entry /
//     line_circle_entry 同一套语义）
//   - 空白处新建的落点搜索与重叠检测
//   - 节点卡片完全覆盖视口时的显示层判定
//
// 约束：
//   - 不持有状态；宿主状态通过参数传入，模型通过 ListModel / 数组传入；
//   - 不改变 authored world 几何，只做纯函数计算。
// =============================================================================

.pragma library

.import "StarMapNodeMetrics.js" as StarMapNodeMetrics

function _embedCircle(e) {
    return { cx: e.x + e.width / 2, cy: e.y + e.height / 2,
             radius: Math.min(e.width, e.height) / 2 }
}

function _insideEmbedCircle(e, wx, wy) {
    var c = _embedCircle(e)
    var dx = wx - c.cx
    var dy = wy - c.cy
    return dx * dx + dy * dy <= c.radius * c.radius
}

// chrome 的几何阈值按屏幕口径折算成 world（activity canvas 里圆可以很大）。
function _embedTitleBandWorld(e, safeZoom) {
    return Math.min(24 / safeZoom, Math.min(e.width, e.height) * 0.4)
}

function _embedBorderRingWorld(e, safeZoom) {
    return Math.min(6 / safeZoom, Math.min(e.width, e.height) * 0.25)
}

function findEmbedChromeAt(embeds, wx, wy, safeZoom) {
    for (var i = 0; i < embeds.length; i++) {
        var e = embeds[i]
        if (!_insideEmbedCircle(e, wx, wy))
            continue
        if (wy <= e.y + _embedTitleBandWorld(e, safeZoom))
            return e
        var c = _embedCircle(e)
        var dx = wx - c.cx
        var dy = wy - c.cy
        var inner = c.radius - _embedBorderRingWorld(e, safeZoom)
        if (dx * dx + dy * dy >= inner * inner)
            return e
    }
    return null
}

function findEmbedContentAt(embeds, wx, wy, safeZoom) {
    for (var i = 0; i < embeds.length; i++) {
        var e = embeds[i]
        if (!_insideEmbedCircle(e, wx, wy))
            continue
        if (wy <= e.y + _embedTitleBandWorld(e, safeZoom))
            continue
        var c = _embedCircle(e)
        var dx = wx - c.cx
        var dy = wy - c.cy
        var inner = c.radius - _embedBorderRingWorld(e, safeZoom)
        if (dx * dx + dy * dy >= inner * inner)
            continue
        return e
    }
    return null
}

function embedAtWorld(embeds, wx, wy) {
    for (var i = 0; i < embeds.length; i++) {
        var e = embeds[i]
        if (_insideEmbedCircle(e, wx, wy))
            return e
    }
    return null
}

// 源形状朝目标点的边界交点（world 坐标）。与 Rust edge_render 的
// line_rect_entry / line_circle_entry 同一套语义。
function boundaryPointWorld(x, y, width, height, isEmbed, tx, ty) {
    var cx = x + width / 2
    var cy = y + height / 2
    var dx = tx - cx
    var dy = ty - cy
    var len = Math.sqrt(dx * dx + dy * dy)
    if (len < 1e-6 || !(width > 0) || !(height > 0))
        return { x: cx, y: cy }
    var ux = dx / len
    var uy = dy / len
    if (isEmbed) {
        var radius = Math.min(width, height) / 2
        return { x: cx + ux * radius, y: cy + uy * radius }
    }
    var txMin = -Infinity
    var txMax = Infinity
    if (Math.abs(ux) > 1e-6) {
        var ax = (x - cx) / ux
        var bx = (x + width - cx) / ux
        txMin = Math.min(ax, bx)
        txMax = Math.max(ax, bx)
    }
    var tyMin = -Infinity
    var tyMax = Infinity
    if (Math.abs(uy) > 1e-6) {
        var ay = (y - cy) / uy
        var by = (y + height - cy) / uy
        tyMin = Math.min(ay, by)
        tyMax = Math.max(ay, by)
    }
    var tMin = Math.max(txMin, tyMin)
    var tMax = Math.min(txMax, tyMax)
    if (tMax < Math.max(tMin, 0))
        return { x: cx, y: cy }
    var t = tMin >= 0 ? tMin : tMax
    return { x: cx + t * ux, y: cy + t * uy }
}

function overlapsExistingNode(nodes, x, y, w, h, padding) {
    for (var i = 0; i < nodes.count; i++) {
        var n = nodes.get(i)
        var nx = n.x - padding
        var ny = n.y - padding
        var nw = n.width + padding * 2
        var nh = n.height + padding * 2
        if (x < nx + nw && x + w > nx && y < ny + nh && y + h > ny)
            return true
    }
    return false
}

// ── 空白右键新建（无限画布：不做安全区 clamp）──
function findFreeSpawnPoint(nodes, wx, wy) {
    var step = 24
    var candidates = [{ x: wx, y: wy }]
    for (var ring = 1; ring <= 8; ring++) {
        for (var dx = -ring; dx <= ring; dx++) {
            candidates.push({ x: wx + dx * step, y: wy - ring * step })
            candidates.push({ x: wx + dx * step, y: wy + ring * step })
        }
        for (var dy = -ring + 1; dy <= ring - 1; dy++) {
            candidates.push({ x: wx - ring * step, y: wy + dy * step })
            candidates.push({ x: wx + ring * step, y: wy + dy * step })
        }
    }
    for (var i = 0; i < candidates.length; i++) {
        // Issue #984：新建节点也用统一卡片度量，不写死旧尺寸。
        if (!overlapsExistingNode(nodes, candidates[i].x, candidates[i].y,
                                  StarMapNodeMetrics.defaultNodeWidth(),
                                  StarMapNodeMetrics.defaultNodeHeight(), 12))
            return candidates[i]
    }
    return { x: wx, y: wy }
}

function _rectTouches(rect, left, right, top, bottom, fringe) {
    return rect.x < right + fringe && rect.x + rect.width > left - fringe
        && rect.y < bottom + fringe && rect.y + rect.height > top - fringe
}

function cardInteriorFillsViewport(host, nodeRects, embedRects,
                                   cornerRadius, closingSnapshot) {
    if (!host.ready || !host.interactive || host.viewportTransitionActive
            || host.overviewDotsOnly || host.ringVisible
            || host.editingNodeId !== "" || closingSnapshot
            || host.renderedMove
            || !(host.width > 0 && host.height > 0)
            || StarMapNodeMetrics.CARD_WIDTH * host._safeZoom <= host.width)
        return false

    var left = host.screenToWorldX(0)
    var right = host.screenToWorldX(host.width)
    var top = host.screenToWorldY(0)
    var bottom = host.screenToWorldY(host.height)
    var fringe = 4 / host._safeZoom // 覆盖原生描边与抗锯齿的屏幕余量。
    var corner = cornerRadius
    var cover = false
    function touches(rect) {
        return _rectTouches(rect, left, right, top, bottom, fringe)
    }
    for (var i = 0; i < nodeRects.length; ++i) {
        var node = nodeRects[i]
        if (!touches(node))
            continue
        // 任何第二张可见卡片都保留原生层的叠放和抗锯齿顺序。
        if (cover)
            return false
        var inset = Math.min(corner, node.width / 2, node.height / 2) + fringe
        if (node.x + inset > left || node.x + node.width - inset < right
                || node.y + inset > top || node.y + node.height - inset < bottom)
            return false
        cover = true
    }
    if (!cover)
        return false
    for (var j = 0; j < embedRects.length; ++j) {
        if (touches(embedRects[j]))
            return false
    }
    // 视口完全位于唯一可见卡片的纯色内部，无圆角、描边或其他对象可见。
    return true
}
