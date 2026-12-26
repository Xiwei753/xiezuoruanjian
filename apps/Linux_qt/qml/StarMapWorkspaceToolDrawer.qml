// =============================================================================
// StarMapWorkspaceToolDrawer.qml — 星图工作区右栏工具抽屉
// =============================================================================
//
// 从 StarMapWorkspace.qml 抽出的工具抽屉实例与素材面板入口；抽屉状态与
// 工具轨仍由宿主 StarMapWorkspace 维护，本组件通过 host 读取状态并回调操作。
// =============================================================================

import QtQuick

StarMapToolDrawer {
    id: toolDrawer
    property var host: null
    property var dialogs: null

    function reloadLibraryPanels() {
        libraryPanels.reloadPanels()
    }

    function showGlobalLibraryReferences(targetJson, title) {
        libraryPanels.showGlobalReferences(targetJson, title)
    }

    isOpen: visible
    selectedTool: host ? host.selectedTool : "tags"
    aiAvailable: host ? host.aiAvailable : false
    aiEnabled: host ? host.aiEnabled : false
    agentCliBackendRef: host ? host.agentCliBackendRef : null
    agentRuntimeBackendRef: host ? host.agentRuntimeBackendRef : null
    // 绑定作品的星图与写作页共用同一作品会话；未绑定时
    // 以星图身份作为上下文 key，历史仍由 Core 保存。
    workspaceProjectId: host && host.annotationProjectId !== ""
        ? host.annotationProjectId : (host ? host.workspaceProjectId : "")
    workspaceProjectTitle: host && host.workspaceProjectTitle !== ""
        ? host.workspaceProjectTitle : (host ? host.starmapTitle : "")
    aiContextLabel: host ? host.starmapTitle : ""
    starmapRootId: host ? host.aiStarmapRootId : ""
    starmapActiveId: host ? host.aiStarmapActiveId : ""
    starmapPathJson: host ? host.aiStarmapPathJson : "[]"
    starmapRouteKey: host ? host.aiStarmapRouteKey : ""
    // 只有当前工作区可见且 AI 工具真正打开时才声明 scope。
    scopeActive: host ? host.toolContentOpen && host.selectedTool === "ai" : false
    scopeOwner: host ? host.aiScopeOwner : ""
    annotationBackendRef: host ? host.annotationBackendRef : null
    searchBackendRef: host ? host.searchBackendRef : null
    projectId: host ? host.annotationProjectId : ""
    targetRef: host ? host.annotationTargetRef : null
    targetLabel: host && host.annotationTargetRef
        ? (host.annotationTargetKindLabel(host.annotationTargetRef.kind)
           || host.starmapTitle)
        : qsTr("星图对象")
    materialPanels: [
        StarMapWorkspaceLibraryPanels {
            id: libraryPanels
            host: toolDrawer.host
        }
    ]
    onCloseRequested: {
        if (toolDrawer.host)
            toolDrawer.host.closeRightPane()
    }
    onTargetActivated: function(target) {
        if (toolDrawer.host)
            toolDrawer.host.annotationTargetRequested(target)
    }
    onLinkPickerRequested: function(sourceRef, link) {
        if (!toolDrawer.host)
            return
        toolDrawer.host.pendingLinkSource = sourceRef
        toolDrawer.host.pendingLinkId = link ? String(link.linkId || "") : ""
        toolDrawer.host.pendingLinkTarget = link ? link.target : null
        if (toolDrawer.dialogs)
            toolDrawer.dialogs.openAnnotationLink()
    }
}
