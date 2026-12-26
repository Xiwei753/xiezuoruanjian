// =============================================================================
// StarMapWorkspaceTreeController.qml — 星图工作区目录树的确认与增删改
// =============================================================================
//
// 从 StarMapWorkspace.qml 抽出的目录树重命名 / 删除 / 冲突确认逻辑。
// 宿主仍持有待确认行与后端引用，本组件只操作宿主状态并调用画布接口。
// =============================================================================

import QtQuick

QtObject {
    id: controller
    property var host: null
    property var canvas: null
    property var navigationPane: null
    property var dialogs: null
    property var toolDrawer: null

    function treeRowForConfirmation(rowInfo) {
        if (!rowInfo || !host.starmapBackendRef || rowInfo.rowKind === "root")
            return rowInfo
        // 拖动和正文保存不会重载整个目录。只在确认操作前读取这一行所属的图，
        // 用显示确认框时的版本做校验，弹框之后发生的更改仍会报冲突。
        var result = host.backendEnvelope(
            host.starmapBackendRef.get_starmap_graph_json(rowInfo.parentStarmapId))
        var graph = result && result.success && result.data ? result.data.graph : null
        var isEmbed = rowInfo.rowKind === "embed"
        var objects = graph ? (isEmbed ? graph.embeds : graph.nodes) : []
        var current = objects.find(function(item) {
            return isEmbed ? item.instanceId === rowInfo.instanceId : item.id === rowInfo.nodeId
        })
        if (!current) {
            controller.canvas.routeError = qsTr("找不到这个星图对象，请刷新目录后重试")
            controller.navigationPane.reloadTree()
            return null
        }
        var missingDefinition = !isEmbed && (result.data.missingNodeDefinitionIds || []).includes(current.id)
        var title = isEmbed ? current.label : missingDefinition ? qsTr("节点内容缺失") : current.title
        return Object.assign({}, rowInfo, {
            title: title || rowInfo.title,
            revision: current.updatedAt,
            definitionRevision: current.definitionRevision
        })
    }

    function finishTreeMutation(raw, fallback) {
        var result = host.backendEnvelope(raw)
        if (result && result.success) {
            controller.canvas.routeError = ""
            return true
        }
        if (result && result.errorCode === "CONFLICT") {
            controller.canvas.routeError = qsTr("这个星图对象已更新，请重新确认后再试")
            controller.navigationPane.reloadTree()
        } else {
            controller.canvas.routeError = fallback
        }
        return false
    }

    function renameTreeRow(rowInfo, title) {
        if (!rowInfo || !host.starmapBackendRef)
            return
        var trimmed = String(title || "").trim()
        if (!trimmed)
            return
        var raw = ""
        if (rowInfo.rowKind === "root") {
            raw = host.starmapBackendRef.rename_starmap_json(rowInfo.starmapId, trimmed)
        } else if (rowInfo.rowKind === "embed") {
            raw = host.starmapBackendRef.update_starmap_embed_json(
                        rowInfo.parentStarmapId, rowInfo.instanceId,
                        JSON.stringify({ label: trimmed, expectedRevision: rowInfo.revision }))
        } else if (rowInfo.rowKind === "portal" || rowInfo.rowKind === "node") {
            raw = host.starmapBackendRef.update_starmap_node_json(
                        rowInfo.parentStarmapId, rowInfo.nodeId,
                        JSON.stringify({ title: trimmed,
                                         expectedRevision: rowInfo.revision,
                                         expectedDefinitionRevision: rowInfo.definitionRevision }))
        }
        if (!controller.finishTreeMutation(raw, qsTr("重命名星图对象失败")))
            return
        controller.navigationPane.reloadTree()
        if (controller.toolDrawer)
            controller.toolDrawer.refreshReferenceTitles()
    }

    function activeEntranceIndex(rowInfo, route) {
        var isEmbed = rowInfo.rowKind === "embed"
        if (!isEmbed && rowInfo.rowKind !== "portal")
            return -1
        function matches(segment) {
            return isEmbed
                ? segment.type === "enterEmbed" && segment.instanceId === rowInfo.instanceId
                : segment.type === "enterPortal" && segment.nodeId === rowInfo.nodeId
        }
        if (!route.segments.some(matches))
            return -1
        // 同一入口可能出现在目录的多个路径上；删的是所属画布里的实例。
        var location = host.backendEnvelope(host.starmapBackendRef.resolve_starmap_navigation(
                        route.rootStarmapId, JSON.stringify(route.segments)))
        if (!location || !location.success)
            return -1
        var owners = location.data.traversedStarmapIds
        return route.segments.findIndex(function(segment, index) {
            return owners[index] === rowInfo.parentStarmapId && matches(segment)
        })
    }

    function deleteTreeRow(rowInfo) {
        if (!rowInfo || !host.starmapBackendRef)
            return
        var activeRoute = controller.canvas.currentRoute
        var entranceIndex = controller.activeEntranceIndex(rowInfo, activeRoute)
        var deletingActiveRoot = rowInfo.rowKind === "root"
                && activeRoute.rootStarmapId === rowInfo.rootStarmapId
        var activeRouteRemoved = deletingActiveRoot || entranceIndex >= 0
        // 祖先入口删除后原路由就无法解析。先处理活动层的草稿，再删除入口。
        if (activeRouteRemoved && !controller.canvas.flushPendingNodeEdit())
            return
        var raw = ""
        if (rowInfo.rowKind === "root") {
            raw = host.starmapBackendRef.delete_starmap_json(rowInfo.starmapId)
        } else if (rowInfo.rowKind === "embed") {
            raw = host.starmapBackendRef.delete_starmap_embed_json(
                        rowInfo.parentStarmapId, rowInfo.instanceId,
                        Number(rowInfo.revision || 0))
        } else if (rowInfo.rowKind === "portal" || rowInfo.rowKind === "node") {
            raw = host.starmapBackendRef.delete_starmap_node_json(
                        rowInfo.parentStarmapId, rowInfo.nodeId,
                        Number(rowInfo.revision || 0))
        }
        if (!controller.finishTreeMutation(raw, qsTr("删除星图对象失败")))
            return

        // 目录删除已经落盘。如果对象就在活动画布，立刻同步画布与其命中状态。
        var scene = controller.canvas.activeScene()
        if (!activeRouteRemoved && scene && scene.starmapId === rowInfo.parentStarmapId)
            scene.reloadActiveGraph(true)

        // 普通节点不是可导航画布：删除它只需要刷新树，不能按 routeKey
        // 把当前画布错误地导航到父级。
        if (rowInfo.rowKind === "node") {
            controller.navigationPane.reloadTree()
            return
        }
        if (activeRouteRemoved) {
            if (rowInfo.rowKind === "root") {
                host.backClicked()
                return
            }
            controller.canvas.navigateToTreeRoute(activeRoute.rootStarmapId,
                                       JSON.stringify(activeRoute.segments.slice(0, entranceIndex)), "")
        }
        controller.navigationPane.reloadTree()
    }

    function beginRenameTreeRow(rowInfo) {
        host.pendingTreeRow = controller.treeRowForConfirmation(rowInfo)
        if (!host.pendingTreeRow)
            return
        if (controller.dialogs)
            controller.dialogs.openTreeRename(host.pendingTreeRow)
    }

    function beginDeleteTreeRow(rowInfo) {
        host.pendingTreeRow = controller.treeRowForConfirmation(rowInfo)
        if (host.pendingTreeRow && controller.dialogs)
            controller.dialogs.openTreeDelete()
    }
}
