// =============================================================================
// StarMapWorkspaceLibraryController.qml — 星图工作区的素材库操作
// =============================================================================
//
// 从 StarMapWorkspace.qml 抽出的素材登记、引用查询与库面板刷新逻辑。
// 业务状态与公开入口仍由宿主 StarMapWorkspace 持有，本组件只操作宿主状态
// 并调用画布 / 弹窗 / 工具抽屉的既有接口。
// =============================================================================

import QtQuick

QtObject {
    id: controller
    property var host: null
    property var canvas: null
    property var dialogs: null
    property var toolDrawer: null

    function insertLibraryAsset(kind, assetId, title, scopeJson, targetJson) {
        void title
        void scopeJson
        void targetJson
        if (!host || !host.starmapBackendRef)
            return
        controller.canvas.insertLibraryAssetAtScreen(kind, assetId)
    }

    // 右键显式登记素材；scopeJson 由当前根图的真实作品归属决定。
    function registerLibraryAsset(kind, assetId, scopeJson) {
        if (!host || !host.starmapBackendRef || !assetId || !scopeJson)
            return
        var targetJson = JSON.stringify({ kind: kind, assetId: assetId })
        var shown = host.backendEnvelope(
            host.starmapBackendRef.show_starmap_library_asset_json(targetJson))
        if (!shown || shown.success !== true || !shown.data) {
            controller.showLibraryError(qsTr("注册素材失败"),
                                        qsTr("无法将该对象注册为素材。"))
            return
        }
        var entry = shown.data
        if (!host.sameLibraryScope(scopeJson, entry.scope || {})) {
            var moved = host.backendEnvelope(
                host.starmapBackendRef.move_starmap_library_entry_json(
                    String(entry.entryId || ""), scopeJson, ""))
            if (!moved || moved.success !== true) {
                controller.showLibraryError(qsTr("注册素材失败"),
                                            qsTr("无法把素材归入目标素材库。"))
                return
            }
        }
        controller.reloadLibraryPanels()
        host.requestToolPane("library")
    }

    function registerTreeAsset(rowInfo, scopeJson) {
        if (!rowInfo || !rowInfo.assetId)
            return
        const kind = rowInfo.rowKind === "root" || rowInfo.rowKind === "embed"
            ? "starMap" : "node"
        controller.registerLibraryAsset(kind, rowInfo.assetId, scopeJson)
    }

    // 单个画布实例改绑到独立本体；素材本身、其它引用和库归属都不动。
    function detachNodeInstance(starmapId, instanceId) {
        if (!host || !host.starmapBackendRef || !starmapId || !instanceId)
            return
        var envelope = host.backendEnvelope(
            host.starmapBackendRef.detach_starmap_node_instance_json(
                starmapId, instanceId))
        if (!envelope || envelope.success !== true) {
            controller.showLibraryError(qsTr("取消同步失败"),
                                        qsTr("无法让该节点独立，请刷新后重试。"))
            return
        }
        controller.canvas.refreshAfterAssetBinding()
        host.refreshRegisteredAssets()
    }

    function showLibraryError(title, text) {
        if (controller.dialogs)
            controller.dialogs.showLibraryError(title, text)
    }

    function copyLibraryAsset(targetJson, scopeJson, title) {
        if (!host || !host.starmapBackendRef || !scopeJson)
            return
        host.starmapBackendRef.copy_starmap_library_asset_json(
                    targetJson, scopeJson, title)
        controller.reloadLibraryPanels()
    }

    function libraryReferences(targetJson) {
        if (!host || !host.starmapBackendRef)
            return []
        try {
            var value = JSON.parse(String(
                        host.starmapBackendRef.list_starmap_asset_references_json(
                            targetJson) || "{}"))
            if (value && value.success === true && Array.isArray(value.data))
                return value.data
        } catch (e) {
        }
        return []
    }

    function openLibraryAsset(kind, assetId, title, scopeJson, targetJson) {
        void scopeJson
        if (kind === "starmap") {
            controller.canvas.navigateToTreeRoute(assetId, "[]", "")
            return
        }
        var refs = controller.libraryReferences(targetJson)
        for (var i = 0; i < refs.length; ++i) {
            if (String(refs[i].starmapId || "") === controller.canvas.currentStarmapId) {
                controller.jumpLibraryReference(refs[i])
                return
            }
        }
        if (controller.toolDrawer)
            controller.toolDrawer.showGlobalLibraryReferences(targetJson, title)
    }

    function jumpLibraryReference(reference) {
        if (!reference || !reference.starmapId || !reference.instanceId)
            return false
        var id = reference.instanceId
        var target
        switch (reference.referenceType) {
        case "node": case "portal": target = { nodeId: id }; break
        case "embed": target = { embedId: id }; break
        case "edge": target = { edgeId: id }; break
        case "link": target = { linkId: id }; break
        default: return false
        }
        return controller.canvas.revealLibraryReference(reference.starmapId, target)
    }

    function reloadLibraryPanels() {
        if (controller.toolDrawer)
            controller.toolDrawer.reloadLibraryPanels()
        host.refreshRegisteredAssets()
    }
}
