// =============================================================================
// StarMapActiveSceneReferences.js — 活动星图的自动引用高亮目标解析
// =============================================================================
//
// 从 StarMapActiveScene.qml 拆出的引用对端查询：
//   - 素材引用反查所属星图集合（只读 JSON 查询后端）
//   - 当前画布的子星图入口是否包含目标引用节点
//
// 高亮矩形的拼装与选中态剔除仍留在 StarMapActiveScene.qml，依赖活动画布的
// 投影快照与 activeSelection 绑定。
// =============================================================================

.pragma library

function collectAssetReferenceStarmaps(targets, assetId, backendRef) {
    if (!assetId || !backendRef
            || !backendRef.list_starmap_asset_references_json)
        return
    try {
        var value = JSON.parse(String(
            backendRef.list_starmap_asset_references_json(
                JSON.stringify({ kind: "node", assetId: String(assetId) })) || "{}"))
        var rows = value && value.success === true && Array.isArray(value.data)
                ? value.data : []
        for (var i = 0; i < rows.length; ++i) {
            var row = rows[i]
            var type = String(row && row.referenceType || "")
            if (!row || !row.starmapId) continue
            if (type !== "node" && type !== "portal") continue
            targets[String(row.starmapId)] = true
        }
    } catch (e) {
    }
}

function referenceEmbedTargets(host, graphController) {
    var targets = host._referenceTargetStarmapIds
    var result = ({})
    var hasTarget = false
    for (var key in targets) {
        if (targets[key]) {
            hasTarget = true
            break
        }
    }
    if (!hasTarget)
        return result
    var embeds = graphController ? (graphController.embedsModel || []) : []
    var memo = ({})
    for (var i = 0; i < embeds.length; ++i) {
        var embed = embeds[i]
        if (!embed || !embed.instanceId) continue
        var targetId = String(embed.targetStarmapId || "")
        if (!targetId) continue
        var matched = !!targets[targetId]
        if (!matched) {
            matched = host.starmapSubtreeContainsAny(
                targetId, targets, memo, ({}))
        }
        if (matched)
            result[String(embed.instanceId)] = true
    }
    return result
}
