// =============================================================================
// StarMapActiveScenePreview.js — 活动星图的子星图预览快照请求状态机
// =============================================================================
//
// 从 StarMapActiveScene.qml 拆出的预览生命周期逻辑（Issue #1032）：
//   - 目标图集合收集 / 标脏 / 后台请求发出与过期结果丢弃
//   - 后台先返回图数据 → GUI 用节点测量器实测排版 → 回填 layout
//   - 后台返回快照后按目标图 + graphRevision 替换
//   - 子图入口进入连续性信息与入口内边映射
//
// 状态仍由宿主 StarMapActiveScene 持有（previewSnapshots / previewDirty /
// previewGenerations / previewRequestGenerations / previewRequests /
// previewSignalsReady / previewRequestSerial），这里只做事件路由。
// =============================================================================

.pragma library

.import "StarMapNodeMetrics.js" as StarMapNodeMetrics
.import "StarMapPathPlanner.js" as StarMapPathPlanner

function internalEdges(host, graphController, starmapId) {
    // 有些旧关系存放在父图，但两个点都是同一个入口内的节点。
    // 按入口实例附加给预览；同一目标图的其他入口仍只用自己的共享快照。
    var byInstance = ({})
    var edges = graphController.graphData ? graphController.graphData.edges : []
    for (var i = 0; i < edges.length; ++i) {
        var edge = edges[i]
        var from = edge.from, to = edge.to
        if (from.starmapId !== starmapId || to.starmapId !== starmapId
                || from.segments.length !== 1 || to.segments.length !== 1
                || !from.target.nodeId || !to.target.nodeId)
            continue
        var instanceId = StarMapPathPlanner.uiInstanceIdOfSegment(from.segments[0])
        if (!instanceId || instanceId !== StarMapPathPlanner.uiInstanceIdOfSegment(to.segments[0]))
            continue
        if (!byInstance[instanceId]) byInstance[instanceId] = []
        byInstance[instanceId].push({ id: edge.id, fromId: from.target.nodeId, toId: to.target.nodeId })
    }
    return byInstance
}

// ── 子图入口的进入连续性信息（Canvas 穿越子画布时用）──
// fitScale 是概览按当前父镜头把子图压进圆内接安全区的比例；
// 它同时就是"进入该子图后的子画布 zoom"，切画布前后画面连续。
//
// Issue #1032：预览快照由 Rust 固定后台队列共享构建；这里不在 GUI
// 同步读目标图 / 猜排版。QML 只用 StarMapNodeMeasurer 在数据加载阶段
// 实测一次整图布局，再交给后台算边与 bounds。
function _childEntryFacts(host, targetStarmapId, diameterPx) {
    if (!targetStarmapId)
        return { loaded: false, bounds: null, fitScale: 0 }
    var snapshot = host.previewSnapshots[targetStarmapId]
    if (!snapshot || host.previewDirty[targetStarmapId]) {
        host.syncPreviewTargets(false)
        return { loaded: false, bounds: null, fitScale: 0 }
    }
    var bounds = snapshot.bounds
    return {
        loaded: true,
        bounds: bounds,
        fitScale: bounds
                ? StarMapNodeMetrics.embedFitScale(bounds, diameterPx) : 0
    }
}

function previewTargetIds(graphController) {
    var seen = {}
    var out = []
    var model = graphController.embedsModel || []
    for (var i = 0; i < model.length; i++) {
        var target = model[i] ? model[i].targetStarmapId : ""
        if (!target || seen[target])
            continue
        seen[target] = true
        out.push(target)
    }
    return out
}

function isPreviewTarget(host, starmapId, graphController) {
    var id = String(starmapId || "")
    if (id === "") return false
    var targets = previewTargetIds(graphController)
    for (var i = 0; i < targets.length; i++)
        if (targets[i] === id) return true
    return false
}

function syncPreviewTargets(host, graphController, force) {
    if (host.frozenRenderState || !host.previewSignalsReady || !host.starmapBackendRef)
        return
    var targets = previewTargetIds(graphController)
    for (var i = 0; i < targets.length; i++) {
        var target = targets[i]
        if (!force && host.previewSnapshots[target] && !host.previewDirty[target])
            continue
        if (host.previewRequests[target] !== undefined)
            continue
        host.previewRequestSerial += 1
        if (host.previewRequestSerial > 2147483000) host.previewRequestSerial = 1
        var requestId = host.previewRequestSerial
        host.previewRequests[target] = requestId
        host.previewRequestGenerations[target] =
            Number(host.previewGenerations[target] || 0)
        host.starmapBackendRef.request_starmap_preview(requestId, target)
    }
}

// QML 只做事件路由：按 event.starmapId / revision 精确标脏。后台服务收到
// invalidate 后递增该图 epoch；在途旧任务即使晚到也不会被当成当前几何。
function invalidatePreviewTargets(host, events) {
    if (!host.starmapBackendRef || !events)
        return
    var seen = ({})
    for (var i = 0; i < events.length; i++) {
        var event = events[i]
        if (!event) continue
        var id = String(event.starmapId || "")
        if (id === "") continue
        var revision = Number(event.revision || 0)
        // 同一目标 + 同一修订在一个事件批次里只标脏一次；服务端再用
        // 事件对象 / 时间身份去重多个 Scene 对同一事件的重复上报。
        var dirtyKey = id + "\u001f" + String(revision)
        if (seen[dirtyKey]) continue
        seen[dirtyKey] = true
        var eventKey = dirtyKey
                + "\u001f" + String(event.kind || "")
                + "\u001f" + String(event.objectType || "")
                + "\u001f" + String(event.objectId || "")
                + "\u001f" + String(event.occurredAtMs || 0)
        host.starmapBackendRef.invalidate_starmap_preview(id, revision, eventKey)
    }
}

function discardStalePreviewRequest(host, graphController, starmapId) {
    delete host.previewRequests[starmapId]
    // dirty 保留到新快照真正就绪，避免旧 bounds 被当成当前几何。
    syncPreviewTargets(host, graphController, false)
}

// 后台先返回图数据；这里用 Qt 唯一真实的文本排版测量整张目标图。
function receiveStarmapPreviewGraphReady(host, graphController, nodeMeasurer,
                                         requestId, starmapId, graphRevision,
                                         graphJson) {
    if (host.previewRequests[starmapId] !== requestId)
        return
    if (Number(host.previewRequestGenerations[starmapId] || 0)
            !== Number(host.previewGenerations[starmapId] || 0)) {
        discardStalePreviewRequest(host, graphController, starmapId)
        return
    }
    var graph = null
    try { graph = JSON.parse(String(graphJson || "{}")) } catch (error) {}
    if (!graph || !graph.nodes) {
        delete host.previewRequests[starmapId]
        return
    }
    var sizes = StarMapNodeMetrics.snapshotFor(
        starmapId, graph.nodes, nodeMeasurer.measureNode)
    var layouts = []
    for (var i = 0; i < graph.nodes.length; i++) {
        var node = graph.nodes[i]
        if (!node || !node.id) continue
        var size = StarMapNodeMetrics.sizeFor(sizes, node)
        layouts.push({
            id: String(node.id),
            width: Number(size.width),
            height: Number(size.height)
        })
    }
    host.starmapBackendRef.finalize_starmap_preview(
        requestId, starmapId, String(graphRevision), JSON.stringify(layouts))
}

function receiveStarmapPreviewReady(host, graphController, requestId,
                                    starmapId, graphRevision, snapshotJson) {
    if (host.previewRequests[starmapId] !== requestId)
        return
    if (Number(host.previewRequestGenerations[starmapId] || 0)
            !== Number(host.previewGenerations[starmapId] || 0)) {
        discardStalePreviewRequest(host, graphController, starmapId)
        return
    }
    delete host.previewRequests[starmapId]
    delete host.previewRequestGenerations[starmapId]
    var snapshot = null
    try { snapshot = JSON.parse(String(snapshotJson || "{}")) } catch (error) {}
    if (!snapshot || (snapshot.starmapId && snapshot.starmapId !== starmapId))
        return
    if (!snapshot.graphRevision)
        snapshot.graphRevision = graphRevision
    var current = host.previewSnapshots[starmapId]
    if (current && current.graphRevision === snapshot.graphRevision) {
        delete host.previewDirty[starmapId]
        return
    }
    delete host.previewDirty[starmapId]
    var next = {}
    for (var key in host.previewSnapshots)
        next[key] = host.previewSnapshots[key]
    next[starmapId] = snapshot
    host.previewSnapshots = next
}

function receiveStarmapPreviewFailed(host, requestId, starmapId, message) {
    if (host.previewRequests[starmapId] === requestId) {
        delete host.previewRequests[starmapId]
        delete host.previewRequestGenerations[starmapId]
        // 保留 dirty，确保旧 bounds 不会在失败后重新被当成当前几何。
    }
}

function receiveStarmapPreviewInvalidated(host, graphController,
                                          starmapId, revision) {
    if (!isPreviewTarget(host, starmapId, graphController))
        return
    host.previewDirty[starmapId] = Number(revision || 0)
    host.previewGenerations[starmapId] =
        Number(host.previewGenerations[starmapId] || 0) + 1
    // 已有快照先保留显示，但下一次请求必须重新读图；在途请求由完成
    // 回调检查 dirty 后丢弃并重发。
    if (host.previewRequests[starmapId] === undefined)
        syncPreviewTargets(host, graphController, false)
}

function embedEntryInfo(host, graphController, instanceId) {
    var m = graphController.getEmbed(instanceId)
    if (!m)
        return null
    // 刷新时可以继续画旧概览；进入动画只能用未失效的几何。
    var facts = _childEntryFacts(host, m.targetStarmapId,
                                 Math.min(m.width, m.height) * host._safeZoom)
    return {
        instanceId: instanceId,
        targetStarmapId: m.targetStarmapId,
        width: m.width,
        height: m.height,
        centerX: m.x + m.width / 2,
        centerY: m.y + m.height / 2,
        loaded: facts.loaded,
        bounds: facts.bounds,
        fitScale: facts.fitScale
    }
}
