// =============================================================================
// StarMapActiveScenePaths.js — 活动星图的路径比较 / 对象定位工具
// =============================================================================
//
// 从 StarMapActiveScene.qml 拆出的无状态路径与对象查询：
//   - Core DTO 路径段的语义比较（null 字段不影响相等）
//   - nodePath / sourcePathOwner / linkOwner / listLinksForSource
//   - 本画布可操作对象（node / embed / edge）坐标查询
// =============================================================================

.pragma library

.import "StarMapPathPlanner.js" as StarMapPathPlanner

// ── 路径比较（Core DTO 的 null 字段不影响语义相等）──
function sameSegment(a, b) {
    if (!a || !b || a.type !== b.type)
        return false
    if (a.type === "enterEmbed")
        return (a.instanceId || "") === (b.instanceId || "")
    if (a.type === "enterPortal")
        return (a.nodeId || "") === (b.nodeId || "")
    return false
}

function sameSegments(a, b) {
    if (!a || !b || a.length !== b.length)
        return false
    for (var i = 0; i < a.length; i++) {
        if (!sameSegment(a[i], b[i]))
            return false
    }
    return true
}

function nodePath(host, nodeId) {
    // 从根星图出发的绝对路径：rootStarmapId + 本画布完整 segments + 目标。
    return {
        starmapId: host.rootStarmapId,
        segments: (host.pathSegments || []).slice(0),
        target: { type: "node", nodeId: nodeId }
    }
}

// Link 没有独立位置：把 source path 解析成真正可画、可选的
// 宿主对象（node 或 embed）。返回 null 表示该来源不是本画布可定位对象。
function sourcePathOwner(sourcePath) {
    if (!sourcePath)
        return null
    var target = sourcePath.target || {}
    if (target.type === "node" && target.nodeId)
        return { kind: "node", id: target.nodeId }
    if (target.type === "anchor" && target.nodeId)
        return { kind: "node", id: target.nodeId }
    var segments = sourcePath.segments || []
    for (var i = segments.length - 1; i >= 0; i--) {
        if (segments[i].type === "enterEmbed" && segments[i].instanceId)
            return { kind: "embed", id: segments[i].instanceId }
    }
    return null
}

function linkOwner(graphController, linkId) {
    var items = graphController.listLinks()
    for (var i = 0; i < items.length; i++) {
        if (items[i].linkId === linkId)
            return sourcePathOwner(items[i].source)
    }
    return null
}

function hitEdge(graphController, edgeId) {
    for (var i = 0; i < graphController.edgesModel.length; i++) {
        if (graphController.edgesModel[i].id === edgeId)
            return graphController.edgesModel[i]
    }
    return null
}

// 连线没有独立 item；用 Core 渲染后的两端世界坐标取中点。
function edgeCenterScene(graphController, edgeId) {
    var renders = graphController.edgeRenders || []
    for (var i = 0; i < renders.length; i++) {
        if (renders[i].edgeId === edgeId) {
            return {
                x: renders[i].labelX,
                y: renders[i].labelY
            }
        }
    }
    return null
}

function itemOf(graphController, kind, id) {
    return kind === "node" ? graphController.getNode(id) : graphController.getEmbed(id)
}

// 命中对象在本画布 world 坐标里的中心 / 矩形（scene 坐标 == world 坐标）。
function itemCenterScene(graphController, kind, id) {
    if (kind === "edge")
        return edgeCenterScene(graphController, id)
    var item = itemOf(graphController, kind, id)
    if (!item)
        return null
    return { x: item.x + item.width / 2, y: item.y + item.height / 2 }
}

function itemSceneRect(graphController, kind, id) {
    var item = itemOf(graphController, kind, id)
    if (!item)
        return null
    return { x: item.x, y: item.y, width: item.width, height: item.height }
}

// 宿主感知的 Link 列表：本画布的 Link source 是 host-relative（segments 相对
// starmapId），转成从根出发的绝对路径再与调用方的 sourcePath 比较。
function listLinksForSource(host, graphController, sourcePath) {
    var out = []
    var items = graphController.listLinks()
    for (var i = 0; i < items.length; i++) {
        var absSource = {
            starmapId: host.rootStarmapId,
            segments: (host.pathSegments || []).concat(items[i].source.segments || []),
            target: items[i].source.target
        }
        if (StarMapPathPlanner.isSameTargetPath(absSource, sourcePath))
            out.push({ link: items[i], hostOwner: host })
    }
    return out
}
