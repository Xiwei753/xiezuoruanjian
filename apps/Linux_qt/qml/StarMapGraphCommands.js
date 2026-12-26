// =============================================================================
// StarMapGraphCommands.js — 星图图编辑命令与链接操作
// =============================================================================
//
// 从 StarMapGraphController 拆出的写命令：
//   - 节点 / 连线 / 子星图入口（含旧 portal Node 身份分流）的增删改
//   - 子星图原子创建、拖动落盘排队与回执合并
//   - 内部链接（StarMapLink）的增删改查
//
// 约束：
//   - 所有状态与后端对象都通过 ctx（StarMapGraphController 实例）访问，
//     本模块不持有状态；
//   - 翻译上下文保持 "StarMapGraphController"，与原 QML 内 qsTr 一致；
//   - 调用顺序、错误处理与信号触发由调用方/本模块按原实现保持。
// =============================================================================

.pragma library

function revisionOfNode(ctx, nodeId) {
    var nodes = ctx.graphData && ctx.graphData.nodes ? ctx.graphData.nodes : []
    for (var i = 0; i < nodes.length; i++)
        if (nodes[i].id === nodeId) return nodes[i].updatedAt
    return undefined
}

function revisionOfEdge(ctx, edgeId) {
    var edges = ctx.graphData && ctx.graphData.edges ? ctx.graphData.edges : []
    for (var i = 0; i < edges.length; i++)
        if (edges[i].id === edgeId) return edges[i].updatedAt
    return undefined
}

function revisionOfEmbed(ctx, instanceId) {
    var embeds = ctx.graphData && ctx.graphData.embeds ? ctx.graphData.embeds : []
    for (var i = 0; i < embeds.length; i++)
        if (embeds[i].instanceId === instanceId) return embeds[i].updatedAt
    return undefined
}

function revisionOfLink(ctx, linkId) {
    var links = ctx.graphData && ctx.graphData.links ? ctx.graphData.links : []
    for (var i = 0; i < links.length; i++)
        if (links[i].linkId === linkId) return links[i].updatedAt
    return undefined
}

function withExpectedRevision(ctx, patch, revision) {
    var next = ctx.copyObject(patch || {})
    if (revision !== undefined && next.expectedRevision === undefined)
        next.expectedRevision = revision
    return next
}

// 用 Core 返回的完整对象替换 graphData 中的规范对象。
// 只改显示模型会留下旧的 updatedAt，下一次 expectedRevision 会误报冲突。
function replaceGraphObject(ctx, collection, idKey, objectId, updated) {
    if (!ctx.graphData || !ctx.graphData[collection] || !updated) return false
    var source = ctx.graphData[collection]
    var nextItems = []
    var replaced = false
    for (var i = 0; i < source.length; i++) {
        var item = source[i]
        if (item && item[idKey] === objectId) {
            nextItems.push(ctx.copyObject(updated))
            replaced = true
        } else {
            nextItems.push(item)
        }
    }
    if (!replaced) return false
    var nextGraph = ctx.copyObject(ctx.graphData)
    nextGraph[collection] = nextItems
    ctx.graphData = nextGraph
    if (ctx.graphDataCache)
        ctx.graphDataCache[ctx.starmapId] = { graph: nextGraph, contentKey: ctx._graphContentKey, stamp: {} }
    ctx._sceneCacheDirty = true
    ctx.invalidatePreviewCache()
    return true
}

// Issue #793 评论 5884923277: createNode 接收 title，不再写死"新节点"。
function createNode(ctx, title, wx, wy, kind, body) {
    if (!ctx.ensureBackend()) return false;
    const raw = (kind && kind !== "Note") || body
        ? ctx.starmapBackendRef.create_starmap_node_json(ctx.starmapId, title, kind || "Note", body || "", wx, wy)
        : ctx.starmapBackendRef.create_starmap_node(ctx.starmapId, title, "Note", wx, wy)
    var res = ctx.normalizeBackendResult(raw, qsTranslate("StarMapGraphController", "创建节点失败"));
    if (res.success) {
        ctx.clearError();
        ctx.noteHumanActivity();
        ctx.loadGraph(true);
        ctx.selectNode(res.data.id);
        ctx.structureChanged();
        return true;
    } else {
        ctx.setError(ctx.backendErrorText(res, qsTranslate("StarMapGraphController", "创建节点失败")));
        return false;
    }
}

// Issue #796 评论 5887280405: 用 fromPath/toPath 建边（path 版），
// 支持 Node 和 Embed 作为端点。fromPath/toPath 是 StarMapTargetPathDto 的 JS 对象，
// 由 StarMapCanvas.nodePath()/embedPath() 构造，这里 JSON.stringify 后传给后端。
// Issue #814 评论 5945557717 问题 3: createEdgeWithPaths 返回 true/false，
// Canvas 的 connect_end.success 必须使用这个真实后端结果，不再无条件写 true。
function createEdgeWithPaths(ctx, fromPath, toPath, reservedId) {
    if (!ctx.ensureBackend()) return false;
    var res = ctx.normalizeBackendResult(
        ctx.starmapBackendRef.create_starmap_edge_with_paths(
            ctx.starmapId,
            JSON.stringify(fromPath),
            JSON.stringify(toPath),
            "RelatedTo",
            "",
            reservedId
        ),
        qsTranslate("StarMapGraphController", "创建连线失败")
    );
    if (res.success) {
        ctx.clearError();
        ctx.noteHumanActivity();
        ctx.loadGraph(true);
        return true;
    } else {
        ctx.setError(ctx.backendErrorText(res, qsTranslate("StarMapGraphController", "创建连线失败")));
        return false;
    }
}

// Issue #984：patch 原样交给后端（content 也是 patch 的一部分）。
// 成功后把 Core 返回的更新后 StarMapNodeDto 合并回 graphData，再按稳定
// 行身份刷新模型；delegate 不会因为一次保存被销毁，场景级编辑器可以
// 在拿到 success 后再退出。
// 返回 { success, message }：编辑层只有拿到 success 才退出，失败保留草稿。
function updateNode(ctx, nodeId, patch) {
    if (!ctx.ensureBackend())
        return { success: false, message: ctx.errorMessage }
    var res = ctx.normalizeBackendResult(ctx.starmapBackendRef.update_starmap_node(ctx.starmapId, nodeId,
            JSON.stringify(ctx.withExpectedRevision(patch, revisionOfNode(ctx, nodeId)))),
            qsTranslate("StarMapGraphController", "更新节点失败"));
    if (res.success) {
        ctx.clearError();
        ctx.noteHumanActivity();
        var updated = res.data;
        if (!updated || updated.id !== nodeId) {
            // 返回结构不可用时退回全量加载，仍然不能只改 title。
            ctx.noteHumanActivity();
            ctx.loadGraph(true);
            if (ctx.graphData === null)
                return { success: false, message: ctx.errorMessage || qsTranslate("StarMapGraphController", "更新节点失败") }
            ctx.structureChanged()
            return { success: true }
        }

        // graphData 是节点内容、边渲染与子图概览的事实输入，先替换为完整 DTO。
        if (!replaceGraphObject(ctx, "nodes", "id", nodeId, updated)) {
            ctx.loadGraph(true)
            if (ctx.graphData === null)
                return { success: false, message: ctx.errorMessage || qsTranslate("StarMapGraphController", "更新节点失败") }
            ctx.structureChanged()
            return { success: true }
        }

        // 内容签名变化的节点会在 buildModels 里被重新排版测量；
        // 模型只 set 对应 row，Repeater delegate 保持稳定。
        ctx.buildModels();
        ctx.computeEdgeRenders(null);
        ctx.structureChanged()
        return { success: true }
    } else {
        ctx.setError(ctx.backendErrorText(res, qsTranslate("StarMapGraphController", "更新节点失败")));
        return { success: false, message: ctx.errorMessage }
    }
}

function deleteNode(ctx, nodeId) {
    if (!ctx.ensureBackend()) return;
    var res = ctx.normalizeBackendResult(ctx.starmapBackendRef.delete_starmap_node(ctx.starmapId, nodeId,
            revisionOfNode(ctx, nodeId) || 0),
            qsTranslate("StarMapGraphController", "删除节点失败"));
    if (res.success) {
        ctx.clearError();
        ctx.noteHumanActivity();
        ctx.clearSelection();
        ctx.pollWorkspaceChanges(true);
    } else {
        ctx._reloadOnConflict(res);
        ctx.setError(ctx.backendErrorText(res, qsTranslate("StarMapGraphController", "删除节点失败")));
    }
}

function updateEdge(ctx, edgeId, patch) {
    if (!ctx.ensureBackend()) return;
    var res = ctx.normalizeBackendResult(ctx.starmapBackendRef.update_starmap_edge(ctx.starmapId, edgeId,
            JSON.stringify(ctx.withExpectedRevision(patch, revisionOfEdge(ctx, edgeId)))),
            qsTranslate("StarMapGraphController", "更新连线失败"));
    if (res.success) {
        ctx.clearError();
        var updated = res.data;
        if (!updated || updated.id !== edgeId
                || !replaceGraphObject(ctx, "edges", "id", edgeId, updated)) {
            ctx.noteHumanActivity();
            ctx.loadGraph(true);
            return;
        }
        var nextEdges = [];
        for (var i = 0; i < ctx.edgesModel.length; i++) {
            var e = ctx.copyObject(ctx.edgesModel[i]);
            if (e.id === edgeId) {
                e.label = updated.label;
                e.kind = updated.kind;
            }
            nextEdges.push(e);
        }
        ctx.edgesModel = nextEdges;
        ctx.computeEdgeRenders(null);
        ctx.graphChanged();
    } else {
        ctx._reloadOnConflict(res);
        ctx.setError(ctx.backendErrorText(res, qsTranslate("StarMapGraphController", "更新连线失败")));
    }
}

function deleteEdge(ctx, edgeId) {
    if (!ctx.ensureBackend()) return;
    var res = ctx.normalizeBackendResult(ctx.starmapBackendRef.delete_starmap_edge(ctx.starmapId, edgeId,
            revisionOfEdge(ctx, edgeId) || 0),
            qsTranslate("StarMapGraphController", "删除连线失败"));
    if (res.success) {
        ctx.clearError();
        ctx.noteHumanActivity();
        ctx.loadGraph(true);
        ctx.clearSelection();
    } else {
        ctx._reloadOnConflict(res);
        ctx.setError(ctx.backendErrorText(res, qsTranslate("StarMapGraphController", "删除连线失败")));
    }
}

// Issue #796 评论 5886483653: Embed 增删改（后端 create_starmap_embed /
// update_starmap_embed / delete_starmap_embed 由 Canvas 在 createSubStarmapAt
// 里直接调，这里提供 update/delete 供右键菜单复用）。
function updateEmbed(ctx, instanceId, patch) {
    if (!ctx.ensureBackend()) return;
    // Issue #801 评论 5896594591: 旧 portal 真实身份是 Node，操作分流到 Node API。
    var embed = ctx.getEmbed(instanceId);
    if (embed && embed.legacyPortalNodeId) {
        var nodePatch = {};
        if (patch.label !== undefined) nodePatch.title = patch.label;
        if (patch.position !== undefined) nodePatch.position = patch.position;
        if (patch.expectedRevision !== undefined) nodePatch.expectedRevision = patch.expectedRevision;
        if (patch.expectedDefinitionRevision !== undefined) nodePatch.expectedDefinitionRevision = patch.expectedDefinitionRevision;
        var nodeRes = ctx.normalizeBackendResult(
                ctx.starmapBackendRef.update_starmap_node(ctx.starmapId, embed.legacyPortalNodeId,
                        JSON.stringify(ctx.withExpectedRevision(nodePatch, revisionOfNode(ctx, embed.legacyPortalNodeId)))),
                qsTranslate("StarMapGraphController", "更新节点失败"));
        if (nodeRes.success) {
            ctx.clearError();
            ctx.noteHumanActivity();
            var updatedNode = nodeRes.data;
            if (!updatedNode || updatedNode.id !== embed.legacyPortalNodeId
                    || !replaceGraphObject(ctx, "nodes", "id", embed.legacyPortalNodeId, updatedNode)) {
                // Core 已保存成功；即使返回 DTO 不完整、无法原地替换，
                // 重新载入图后也必须通知左栏刷新标题。
                ctx.noteHumanActivity();
                ctx.loadGraph(true);
                ctx.structureChanged();
                return;
            }
            var nextEmbeds = [];
            for (var i = 0; i < ctx.embedsModel.length; i++) {
                var em = ctx.copyObject(ctx.embedsModel[i]);
                if (em.instanceId === instanceId) {
                    if (updatedNode.title !== undefined) em.label = updatedNode.title;
                    if (updatedNode.position !== undefined) {
                        em.x = updatedNode.position.x;
                        em.y = updatedNode.position.y;
                    }
                }
                nextEmbeds.push(em);
            }
            ctx.embedsModel = nextEmbeds;
            ctx.publishObjectGeometry();
            ctx.computeEdgeRenders(null);
            ctx.graphChanged();
            ctx.structureChanged();
        } else {
            ctx._reloadOnConflict(nodeRes);
            ctx.setError(ctx.backendErrorText(nodeRes, qsTranslate("StarMapGraphController", "更新节点失败")));
        }
        return;
    }
    // 正式 Embed 继续走 Embed API（原逻辑不变）
    var res = ctx.normalizeBackendResult(ctx.starmapBackendRef.update_starmap_embed(ctx.starmapId, instanceId,
            JSON.stringify(ctx.withExpectedRevision(patch, revisionOfEmbed(ctx, instanceId)))),
            qsTranslate("StarMapGraphController", "更新子星图入口失败"));
    if (res.success) {
        ctx.clearError();
        var updated = res.data;
        if (!updated || updated.instanceId !== instanceId
                || !replaceGraphObject(ctx, "embeds", "instanceId", instanceId, updated)) {
            // 正式 Embed 同样已在 Core 保存成功，重载后补发结构变更。
            ctx.noteHumanActivity();
            ctx.loadGraph(true);
            ctx.structureChanged();
            return;
        }
        var nextEmbeds = [];
        for (var j = 0; j < ctx.embedsModel.length; j++) {
            var em = ctx.copyObject(ctx.embedsModel[j]);
            if (em.instanceId === instanceId) {
                if (updated.label !== undefined) em.label = updated.label;
                if (updated.position !== undefined) {
                    em.x = updated.position.x;
                    em.y = updated.position.y;
                }
            }
            nextEmbeds.push(em);
        }
        ctx.embedsModel = nextEmbeds;
        ctx.publishObjectGeometry();
        ctx.computeEdgeRenders(null);
        ctx.graphChanged();
        ctx.structureChanged();
    } else {
        ctx._reloadOnConflict(res);
        ctx.setError(ctx.backendErrorText(res, qsTranslate("StarMapGraphController", "更新子星图入口失败")));
    }
}

function deleteEmbed(ctx, instanceId) {
    if (!ctx.ensureBackend()) return;
    // Issue #801 评论 5896594591: 旧 portal 走 Node API。
    var embed = ctx.getEmbed(instanceId);
    if (embed && embed.legacyPortalNodeId) {
        var nodeRes = ctx.normalizeBackendResult(ctx.starmapBackendRef.delete_starmap_node(
            ctx.starmapId, embed.legacyPortalNodeId, revisionOfNode(ctx, embed.legacyPortalNodeId) || 0),
            qsTranslate("StarMapGraphController", "删除节点失败"));
        if (nodeRes.success) {
            ctx.clearError();
            ctx.noteHumanActivity();
            ctx.loadGraph(true);
            ctx.clearSelection();
            ctx.structureChanged();
        } else {
            ctx._reloadOnConflict(nodeRes);
            ctx.setError(ctx.backendErrorText(nodeRes, qsTranslate("StarMapGraphController", "删除节点失败")));
        }
        return;
    }
    // 正式 Embed 继续走 Embed API（原逻辑不变）
    var res = ctx.normalizeBackendResult(ctx.starmapBackendRef.delete_starmap_embed(
        ctx.starmapId, instanceId, revisionOfEmbed(ctx, instanceId) || 0),
        qsTranslate("StarMapGraphController", "删除子星图入口失败"));
    if (res.success) {
        ctx.clearError();
        ctx.noteHumanActivity();
        ctx.loadGraph(true);
        ctx.clearSelection();
        ctx.structureChanged();
    } else {
        ctx._reloadOnConflict(res);
        ctx.setError(ctx.backendErrorText(res, qsTranslate("StarMapGraphController", "删除子星图入口失败")));
    }
}

// Issue #798: 从 StarMapCanvas 移入，Controller 成为图操作唯一入口。
// Issue #805 评论 5907045450 第 5 部分：改走 Core 原子接口
// create_starmap_child_embed，不再用 create_starmap → create_starmap_embed →
// 失败时 delete_starmap 的非原子拼接。Core 侧通过 starmap_child_embed
// journal 保证 crash-safe，QML 不再需要回滚。
function createSubStarmapAt(ctx, title, wx, wy) {
    if (!ctx.ensureBackend()) return;
    // 原子创建子星图并嵌入当前图，Core 一次性完成 meta + embed + history。
    var res = ctx.normalizeBackendResult(
        ctx.starmapBackendRef.create_starmap_child_embed(ctx.starmapId, title, wx, wy),
        qsTranslate("StarMapGraphController", "创建子星图失败")
    );
    if (!res.success) {
        ctx.setError(ctx.backendErrorText(res, qsTranslate("StarMapGraphController", "创建子星图失败")));
        return;
    }
    var instanceId = res.data && res.data.embed && res.data.embed.instanceId
        ? res.data.embed.instanceId : "";
    // 成功，reload graph 并选中新 Embed
    ctx.clearError();
    ctx.noteHumanActivity();
    ctx.loadGraph(true);
    if (instanceId) {
        ctx.selectEmbed(instanceId);
    }
    ctx.structureChanged();
}

// 保留抬手位置的临时预览，直到后台收到真实写盘回执和正式排线路径。
function queueSceneMove(ctx, kind, id, x, y, trajectory) {
    if (ctx.pendingSceneMove || !ctx.ensureBackend())
        return false
    var embed = kind === "embed" ? ctx.getEmbed(id) : null
    var portal = embed && embed.legacyPortalNodeId
    var objectId = portal || id
    var objectType = kind === "node" || portal ? "starmap_node" : "starmap_embed"
    var revision = objectType === "starmap_node" ? revisionOfNode(ctx, objectId) : revisionOfEmbed(ctx, objectId)
    var patch = { position: { x: x, y: y } }
    if (trajectory && trajectory.length > 0)
        patch.trajectory = trajectory
    ctx._nextMoveRequest = ctx._nextMoveRequest >= 2147483647 ? 1 : ctx._nextMoveRequest + 1
    var request = { requestId: ctx._nextMoveRequest, sceneKey: ctx.sceneCacheKey,
                    kind: kind, id: id, x: x, y: y,
                    objectId: objectId, objectType: objectType }
    if (!ctx.starmapBackendRef.request_scene_move(ctx.sceneCacheKey, request.requestId, ctx.starmapId, kind, id,
            JSON.stringify(ctx.withExpectedRevision(patch, revision)))) {
        ctx.setError(kind === "embed"
            ? qsTranslate("StarMapGraphController", "更新子星图入口失败")
            : qsTranslate("StarMapGraphController", "更新节点位置失败"))
        ctx.clearDragEdgePreview()
        return false
    }
    ctx.pendingSceneMove = request
    return true
}

function applySavedSceneMove(ctx, move, updated) {
    var isNode = move.objectType === "starmap_node"
    if (!updated || !updated.position || !replaceGraphObject(ctx,
            isNode ? "nodes" : "embeds", isNode ? "id" : "instanceId", move.objectId, updated))
        return false
    var pos = updated.position
    if (move.kind === "node") {
        var row = ctx._nodeRowIndex(move.id)
        if (row >= 0) {
            ctx.nodesModel.setProperty(row, "x", pos.x)
            ctx.nodesModel.setProperty(row, "y", pos.y)
        }
        ctx._nodeRenderRows = ctx._nodeRenderRows.map(function(node) {
            return node.id === move.id ? Object.assign({}, node, { x: pos.x, y: pos.y }) : node
        })
    } else {
        ctx.embedsModel = ctx.embedsModel.map(function(embed) {
            return embed.instanceId === move.id
                ? Object.assign({}, embed, { x: pos.x, y: pos.y }) : embed
        })
    }
    ctx.publishObjectGeometry()
    return true
}

// ---------------------------------------------------------------------------
// Issue #834：内部链接（StarMapLink）菜单（add/update/delete/list）。
// Link 是星图内部跳转（source/target 都是 StarMapTargetPathDto）。
// 后端 bridge 已注册 add/update/delete/list_starmap_link
// （starmap_backend/links.rs），这里只做 ensureBackend/normalizeBackendResult 包装。
// ---------------------------------------------------------------------------
function addLink(ctx, sourcePath, targetPath, label) {
    if (!ctx.ensureBackend()) return null;
    // bridge 层 StarMapLinkCreateInput（camelCase）：{source, target, label?}
    var body = { source: sourcePath, target: targetPath, label: label || null };
    var res = ctx.normalizeBackendResult(
        ctx.starmapBackendRef.add_starmap_link(ctx.starmapId, JSON.stringify(body)),
        qsTranslate("StarMapGraphController", "添加内部链接失败")
    );
    if (res.success) {
        ctx.clearError();
        return res.data;
    }
    ctx.setError(ctx.backendErrorText(res, qsTranslate("StarMapGraphController", "添加内部链接失败")));
    return null;
}

// patch 遵循 StarMapLinkPatchInputDto（camelCase）：{source?, target?, label?, clearLabel}。
// 清空 label 由调用方传 clearLabel:true（不在此处隐式构造）。
function updateLink(ctx, linkId, patch) {
    if (!ctx.ensureBackend()) return false;
    var res = ctx.normalizeBackendResult(
        ctx.starmapBackendRef.update_starmap_link(ctx.starmapId, linkId,
                JSON.stringify(ctx.withExpectedRevision(patch, revisionOfLink(ctx, linkId)))),
        qsTranslate("StarMapGraphController", "更新内部链接失败")
    );
    if (res.success) {
        ctx.clearError();
        var updated = res.data;
        if (!updated || updated.linkId !== linkId
                || !replaceGraphObject(ctx, "links", "linkId", linkId, updated)) {
            ctx.noteHumanActivity();
            ctx.loadGraph(true);
            return true;
        }
        ctx.graphChanged();
        return true;
    }
    ctx._reloadOnConflict(res);
    ctx.setError(ctx.backendErrorText(res, qsTranslate("StarMapGraphController", "更新内部链接失败")));
    return false;
}

function deleteLink(ctx, linkId) {
    if (!ctx.ensureBackend()) return false;
    var res = ctx.normalizeBackendResult(
        ctx.starmapBackendRef.delete_starmap_link(ctx.starmapId, linkId,
                revisionOfLink(ctx, linkId) || 0),
        qsTranslate("StarMapGraphController", "删除内部链接失败")
    );
    if (res.success) {
        ctx.clearError();
        ctx.noteHumanActivity();
        ctx.loadGraph(true);
        return true;
    }
    ctx._reloadOnConflict(res);
    ctx.setError(ctx.backendErrorText(res, qsTranslate("StarMapGraphController", "删除内部链接失败")));
    return false;
}

// 返回 StarMapLinkDto 数组（list_starmap_links 返回
// StarMapLinkListWithDiagnosticsDto，取 items）。
function listLinks(ctx) {
    if (!ctx.ensureBackend()) return [];
    var res = ctx.normalizeBackendResult(
        ctx.starmapBackendRef.list_starmap_links(ctx.starmapId),
        qsTranslate("StarMapGraphController", "列出内部链接失败")
    );
    if (res.success && res.data && res.data.items) {
        ctx.clearError();
        return res.data.items;
    }
    return [];
}

// Issue #834：与 createEdgeWithPaths 命名对称的 Link 版本，供
// SceneContent.commitLinkWithPaths 调用。label 暂留空，后续可在菜单补编辑。
function createLinkWithPaths(ctx, fromPath, toPath) {
    var link = addLink(ctx, fromPath, toPath, "");
    if (link !== null) {
        ctx.noteHumanActivity();
        ctx.loadGraph(true);
        return true;
    }
    return false;
}
