// =============================================================================
// StarMapGraphModel.js — 星图图数据的显示模型与几何工具
// =============================================================================
//
// 从 StarMapGraphController 拆出的纯数据转换 / 几何计算：
//   - graphData → nodes / edges / embeds 显示模型（含旧 portal Node 归一）
//   - 稳定行身份同步、世界锚点、对象几何快照
//   - 边端点 layout 条目、拖动预览用的本地几何
//
// 约束：
//   - 不持有跨调用状态，状态由调用方（GraphController）通过参数传入；
//   - 不直接读写 QML 属性，只操作传入的 ListModel / 数组 / 图数据；
//   - 普通节点宽高继续来自 StarMapNodeMetrics 的图级布局快照。
// =============================================================================

.pragma library

.import "StarMapNodeMetrics.js" as StarMapNodeMetrics

function buildModelData(graphData, starmapId, textMeasurer, embedDiameter,
                        missingTitle, unnamedLabel) {
    // graph.nodes[].position 是节点位置唯一真相，直接从 graph 派生平台显示模型。
    // Issue #984：普通节点是「名称 + 正文」文字卡片，宽高统一由图级
    // 布局快照提供；快照由平台文本排版器测量整张图（包括尚未打开的
    // 子图），绘制 / 命中 / 连线 / Embed 概览共用这一份。
    var desiredNodes = [];
    // Issue #801 评论 5895625744: newEmbeds 提前声明，旧 portal Node 也往这里归一。
    var newEmbeds = [];
    var graphNodes = graphData && graphData.nodes ? graphData.nodes : [];
    var missing = new Set(graphData && graphData.missingNodeDefinitionIds || []);
    if (missing.size > 0) {
        graphNodes = graphNodes.map(function(node) {
            return missing.has(node.id)
                    ? Object.assign({}, node, { title: missingTitle }) : node;
        });
    }
    var layoutSizes = textMeasurer
            ? StarMapNodeMetrics.snapshotFor(starmapId, graphNodes, textMeasurer.measureNode)
            : StarMapNodeMetrics.snapshotSizes(starmapId);
    for (var i = 0; i < graphNodes.length; i++) {
        var gn = graphNodes[i];
        var pos = gn.position || { x: 0, y: 0 };
        // Issue #801 评论 5895625744: 旧 portal Node 在模型转换层归一到 Embed，
        // 不作为普通 Node 下发给活动画布 delegate。保留旧节点的位置、标题和目标 starmap。
        // Canvas 以后只有一种子星图语义：Embed。
        if (gn.portal && gn.portal.destinationStarmapId) {
            // Issue #801 评论 5896594591: 旧 portal 真实身份是 Node，操作必须走 Node API。
            // instanceId 加前缀仅作 UI 唯一 key（不与真实 Embed instanceId 冲突），
            // legacyPortalNodeId 保存真实 Node ID 供操作分流。
            newEmbeds.push({
                instanceId: "legacy-portal:" + gn.id,
                legacyPortalNodeId: gn.id,
                legacyPortalAssetId: gn.assetId || "",
                targetStarmapId: gn.portal.destinationStarmapId,
                label: gn.title || unnamedLabel,
                x: pos.x,
                y: pos.y,
                width: embedDiameter,
                height: embedDiameter,
                hostPath: null
            });
        } else {
            var size = StarMapNodeMetrics.sizeFor(layoutSizes, gn);
            desiredNodes.push({
                id: gn.id,
                title: gn.title,
                missingDefinition: missing.has(gn.id),
                kind: gn.kind,
                // Issue #984：完整 content（type/summary/body 等）必须带给
                // delegate 与度量函数，不能只留标题。
                content: gn.content || { type: "empty" },
                x: pos.x,
                y: pos.y,
                width: size.width,
                height: size.height,
                // Issue #1060：节点不再携带 tags；标签由 annotations 关系查询投影。
                assetId: gn.assetId || "",
                definitionRevision: gn.definitionRevision || 0
            });
        }
    }

    var newEdges = [];
    var graphEdges = graphData && graphData.edges ? graphData.edges : [];
    for (var j = 0; j < graphEdges.length; j++) {
        var ge = graphEdges[j];
        // from/to 现在是 StarMapTargetPathDto 路径对象，保留完整路径供 Core 统一解析。
        newEdges.push({ id: ge.id, fromPath: ge.from, toPath: ge.to, kind: ge.kind, label: ge.label });
    }

    // Issue #796 评论 5886483653: 从 graphData.embeds 构造 embedsModel。
    // 位置只读 embed.position，宽高继续属于 Linux 显示层（用默认值，和 node 一致）。
    // Issue #801 评论 5895625744: 不再用"子星图"当 label fallback，改用未命名占位，
    // 不再把对象类型当标题显示。newEmbeds 已在上方声明（旧 portal Node 也往里归一）。
    var graphEmbeds = graphData && graphData.embeds ? graphData.embeds : [];
    for (var k = 0; k < graphEmbeds.length; k++) {
        var gem = graphEmbeds[k];
        var epos = gem.position || { x: 0, y: 0 };
        newEmbeds.push({
            instanceId: gem.instanceId,
            targetStarmapId: gem.targetStarmapId || "",
            label: gem.label || unnamedLabel,
            x: epos.x,
            y: epos.y,
            width: embedDiameter,
            height: embedDiameter,
            hostPath: gem.hostPath || null
        });
    }

    return { nodes: desiredNodes, edges: newEdges, embeds: newEmbeds };
}

function sameNodeRow(rowNode, desired) {
    return rowNode.id === desired.id
            && rowNode.missingDefinition === desired.missingDefinition
            && rowNode.title === desired.title
            && rowNode.kind === desired.kind
            && rowNode.x === desired.x
            && rowNode.y === desired.y
            && rowNode.width === desired.width
            && rowNode.height === desired.height
            && JSON.stringify(rowNode.content) === JSON.stringify(desired.content)
            // Issue #1060：素材本体内容变化只失效对应 asset 的实例视图。
            && rowNode.assetId === desired.assetId
            && rowNode.definitionRevision === desired.definitionRevision;
}

// 稳定行身份同步：已有节点只更新 row 的字段，只有新增/删除才增删行。
// 这样 Repeater 的 delegate 在编辑保存、拖动落盘、文本重测时不会被重建。
function syncNodeRows(nodesModel, desiredNodes) {
    var seen = new Set();
    var indexById = new Map();
    for (var index = 0; index < nodesModel.count; index++)
        indexById.set(nodesModel.get(index).id, index);
    var added = [];
    for (var i = 0; i < desiredNodes.length; i++) {
        var node = desiredNodes[i];
        seen.add(node.id);
        var row = indexById.get(node.id);
        if (row !== undefined) {
            if (!sameNodeRow(nodesModel.get(row), node))
                nodesModel.set(row, node);
        } else {
            added.push(node);
        }
    }
    for (var j = nodesModel.count - 1; j >= 0; j--) {
        var existingId = nodesModel.get(j).id;
        if (!seen.has(existingId))
            nodesModel.remove(j);
    }
    if (added.length > 0)
        nodesModel.append(added);
}

function worldAnchor(nodesModel, embedsModel) {
    var minX = Infinity
    var minY = Infinity
    var maxX = -Infinity
    var maxY = -Infinity
    for (var i = 0; i < nodesModel.count; i++) {
        var n = nodesModel.get(i)
        var nw = n.width !== undefined ? n.width : 0
        var nh = n.height !== undefined ? n.height : 0
        minX = Math.min(minX, n.x)
        minY = Math.min(minY, n.y)
        maxX = Math.max(maxX, n.x + nw)
        maxY = Math.max(maxY, n.y + nh)
    }
    for (var j = 0; j < embedsModel.length; j++) {
        var e = embedsModel[j]
        var ew = e.width !== undefined ? e.width : 0
        var eh = e.height !== undefined ? e.height : 0
        minX = Math.min(minX, e.x)
        minY = Math.min(minY, e.y)
        maxX = Math.max(maxX, e.x + ew)
        maxY = Math.max(maxY, e.y + eh)
    }
    if (!isFinite(minX) || !isFinite(minY) || !isFinite(maxX) || !isFinite(maxY))
        return null
    return { x: (minX + maxX) / 2, y: (minY + maxY) / 2 }
}

// Issue #1035：对象几何是完整 world 事实，和相机变换彻底分离。
// 只有几何 JSON 真正变化时才返回值，调用方再发布一次并发出信号。
function objectGeometry(nodesModel, embedsModel, currentGeometryJson) {
    var nodes = []
    for (var i = 0; i < nodesModel.count; i++) {
        var n = nodesModel.get(i)
        nodes.push({
            id: n.id,
            x: n.x,
            y: n.y,
            width: n.width,
            height: n.height
        })
    }
    var embeds = []
    for (var j = 0; j < embedsModel.length; j++) {
        var e = embedsModel[j]
        embeds.push({
            instanceId: e.instanceId,
            x: e.x,
            y: e.y,
            width: e.width,
            height: e.height
        })
    }
    var next = JSON.stringify({ nodes: nodes, embeds: embeds })
    if (next === currentGeometryJson)
        return null
    return {
        geometryJson: next,
        nodesJson: JSON.stringify(nodes),
        embedsJson: JSON.stringify(embeds)
    }
}

function _embedEntry(embedsModel, instanceId) {
    for (var i = 0; i < embedsModel.length; i++) {
        if (embedsModel[i].instanceId === instanceId) return embedsModel[i]
    }
    return null
}

// 边端点解析用的本层 node layout（含旧 portal 归一条目）。
// computeEdgeRenders 与候选边预览共用同一份几何，避免两处拼装漂移。
function nodeLayoutEntries(nodesModel, embedsModel, graphData, moveOverride) {
    var nodePos = [];
    for (var j = 0; j < nodesModel.count; j++) {
        var n = nodesModel.get(j);
        var nx = n.x, ny = n.y;
        if (moveOverride && moveOverride.kind === "node" && moveOverride.id === n.id) {
            nx = moveOverride.x; ny = moveOverride.y;
        }
        nodePos.push({ id: n.id, x: nx, y: ny, width: n.width, height: n.height });
    }
    // Issue #801 评论 5895709352: 旧 portal Node 已归一到 embedsModel，不再出现在
    // nodesModel，但边端点解析仍按 node id 查 layout（本地 Node 目标走
    // node_layout_center，EnterPortal 段也要求 portal 节点在 layout 里）。
    // 不补这份几何，连到旧 portal 节点的边会整条消失（LocalNodeMissing/PortalMissing）。
    // 位置读归一条目，拖动中的位置用 embed move override 对齐。
    var canonicalNodes = graphData && graphData.nodes ? graphData.nodes : [];
    for (var p = 0; p < canonicalNodes.length; p++) {
        var pn = canonicalNodes[p];
        if (!pn.portal || !pn.portal.destinationStarmapId) continue;
        var portalEntry = _embedEntry(embedsModel, "legacy-portal:" + pn.id);
        if (!portalEntry) continue;
        var px = portalEntry.x, py = portalEntry.y;
        if (moveOverride && moveOverride.kind === "embed" && moveOverride.id === portalEntry.instanceId) {
            px = moveOverride.x; py = moveOverride.y;
        }
        nodePos.push({ id: pn.id, x: px, y: py, width: portalEntry.width, height: portalEntry.height });
    }
    return nodePos;
}

function embedLayoutEntries(embedsModel, moveOverride) {
    var embedPos = [];
    for (var k = 0; k < embedsModel.length; k++) {
        var em = embedsModel[k];
        var ex = em.x, ey = em.y;
        if (moveOverride && moveOverride.kind === "embed" && moveOverride.id === em.instanceId) {
            ex = moveOverride.x; ey = moveOverride.y;
        }
        embedPos.push({ instanceId: em.instanceId, x: ex, y: ey, width: em.width, height: em.height });
    }
    return embedPos;
}
