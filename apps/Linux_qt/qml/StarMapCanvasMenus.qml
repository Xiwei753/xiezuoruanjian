// =============================================================================
// StarMapCanvasMenus.qml — 星图画布右键 / 长按上下文菜单
// =============================================================================
//
// 从 StarMapCanvas.qml 抽出的四个上下文菜单（画布空白 / 节点 / 连线 / 子星图入口）。
// 菜单归属、选中项、菜单坐标等状态仍由宿主 StarMapCanvas 持有，本文件只负责菜单
// 视觉与触发动作转发；创建、重命名、内部链接弹窗由宿主打开
// （StarMapCanvasDialogs.qml）。本文件不做几何命中，也不保存业务状态。
// =============================================================================

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Item {
    id: menusRoot
    property var host: null

    readonly property var dt: host ? host.dt : null
    readonly property color _card: host ? host._card : "transparent"
    readonly property color _border: host ? host._border : "transparent"
    readonly property color _accent: host ? host._accent : "transparent"
    readonly property color _accentSoft: host ? host._accentSoft : "transparent"
    readonly property color _accentHover: host ? host._accentHover : "transparent"
    readonly property color _dangerContainer: host ? host._dangerContainer : "transparent"
    readonly property color _surfaceContainer: host ? host._surfaceContainer : "transparent"
    readonly property int _radiusXs: host ? host._radiusXs : 0
    readonly property int _radiusSm: host ? host._radiusSm : 0

    // 只读镜像宿主状态；菜单归属与选中项仍由 Canvas 的公开属性持有。
    readonly property string libraryProjectScopeJson: host ? host.libraryProjectScopeJson : ""
    readonly property string currentStarmapId: host ? host.currentStarmapId : ""
    readonly property var menuOwnerContent: host ? host.menuOwnerContent : null
    readonly property var selectedNodeForMenu: host ? host.selectedNodeForMenu : null
    readonly property var selectedEdgeForMenu: host ? host.selectedEdgeForMenu : null
    readonly property var selectedEmbedForMenu: host ? host.selectedEmbedForMenu : null
    readonly property real contextMenuSceneX: host ? host.contextMenuSceneX : 0
    readonly property real contextMenuSceneY: host ? host.contextMenuSceneY : 0
    readonly property var interaction: host ? host.sharedInteraction : null

    function nodeAssetIdForMenu() {
        return host ? host.nodeAssetIdForMenu() : ""
    }

    function nodeIsRegisteredAsset(instanceId) {
        return host ? host.nodeIsRegisteredAsset(instanceId) : false
    }

    function requestAnnotationAction(action, kind, objectId, title) {
        if (host)
            host.requestAnnotationAction(action, kind, objectId, title)
    }

    function assetRegistrationRequested(kind, assetId, scopeJson) {
        if (host)
            host.assetRegistrationRequested(kind, assetId, scopeJson)
    }

    function nodeDetachRequested(starmapId, instanceId) {
        if (host)
            host.nodeDetachRequested(starmapId, instanceId)
    }

    // 宿主菜单分发函数调用这些入口；弹窗本身在 StarMapCanvasDialogs.qml。
    function popupBlank(screenX, screenY) {
        bgContextMenu.popup(screenX, screenY)
    }

    function popupNode(screenX, screenY) {
        nodeContextMenu.popup(screenX, screenY)
    }

    function popupEdge(screenX, screenY) {
        edgeContextMenu.popup(screenX, screenY)
    }

    function popupEmbed(screenX, screenY) {
        embedContextMenu.popup(screenX, screenY)
    }

    MotionMenu {
        id: bgContextMenu

        background: Rectangle {
            implicitWidth: 150
            color: _card
            border.color: _border
            border.width: 1
            radius: _radiusSm
        }

        MenuItem {
            id: bgMenuItem1
            text: qsTr("新建节点")
            contentItem: Label {
                text: bgMenuItem1.text
                color: bgMenuItem1.hovered ? _accent : Kirigami.Theme.textColor
                font.pointSize: dt.labelPt
                font.bold: true
                verticalAlignment: Text.AlignVCenter
                leftPadding: 12
            }
            background: Rectangle {
                color: bgMenuItem1.hovered ? _accentSoft : "transparent"
                radius: _radiusXs
            }
            onTriggered: host.openCreateDialogAt("node", contextMenuSceneX, contextMenuSceneY)
        }

        MenuItem {
            id: bgMenuItem2
            text: qsTr("新建子星图")
            contentItem: Label {
                text: bgMenuItem2.text
                color: bgMenuItem2.hovered ? _accent : Kirigami.Theme.textColor
                font.pointSize: dt.labelPt
                font.bold: true
                verticalAlignment: Text.AlignVCenter
                leftPadding: 12
            }
            background: Rectangle {
                color: bgMenuItem2.hovered ? _accentSoft : "transparent"
                radius: _radiusXs
            }
            onTriggered: host.openCreateDialogAt("starmap", contextMenuSceneX, contextMenuSceneY)
        }

        MenuSeparator {}
        MenuItem {
            text: qsTr("注册为当前作品素材")
            visible: libraryProjectScopeJson !== ""
            enabled: currentStarmapId !== ""
            onTriggered: assetRegistrationRequested("starMap", currentStarmapId,
                                                     libraryProjectScopeJson)
        }
        MenuItem {
            text: qsTr("注册为全局素材")
            enabled: currentStarmapId !== ""
            onTriggered: assetRegistrationRequested("starMap", currentStarmapId,
                                                     "{\"kind\":\"global\"}")
        }
        MenuSeparator {}
        MenuItem {
            text: qsTr("标签与引用")
            onTriggered: requestAnnotationAction("tags", "starMap", currentStarmapId, "")
        }
        MenuItem {
            text: qsTr("添加超链接")
            onTriggered: requestAnnotationAction("link", "starMap", currentStarmapId, "")
        }
        MenuItem {
            text: qsTr("查看引用")
            onTriggered: requestAnnotationAction("viewReferences", "starMap", currentStarmapId, "")
        }
    }

    MotionMenu {
        id: nodeContextMenu

        background: Rectangle {
            implicitWidth: 150
            color: _card
            border.color: _border
            border.width: 1
            radius: _radiusSm
        }

        // Issue #822: 节点标题编辑就在节点框内（TextInput 内联），
        // 这里只负责把光标放进节点框，不再打开外部编辑 Popup。
        MenuItem {
            id: nodeMenuItemEdit
            text: qsTr("编辑")
            contentItem: Label {
                text: nodeMenuItemEdit.text
                color: nodeMenuItemEdit.hovered ? _accent : Kirigami.Theme.textColor
                font.pointSize: dt.labelPt
                verticalAlignment: Text.AlignVCenter
                leftPadding: 12
            }
            background: Rectangle {
                color: nodeMenuItemEdit.hovered ? _accentSoft : "transparent"
                radius: _radiusXs
            }
            onTriggered: {
                if (selectedNodeForMenu && menuOwnerContent)
                    menuOwnerContent.beginInlineEdit(selectedNodeForMenu.id)
            }
        }

        MenuSeparator {}
        MenuItem {
            text: qsTr("注册为当前作品素材")
            visible: libraryProjectScopeJson !== ""
            enabled: selectedNodeForMenu !== null && nodeAssetIdForMenu() !== ""
            onTriggered: assetRegistrationRequested("node", nodeAssetIdForMenu(),
                                                     libraryProjectScopeJson)
        }
        MenuItem {
            text: qsTr("注册为全局素材")
            enabled: selectedNodeForMenu !== null && nodeAssetIdForMenu() !== ""
            onTriggered: assetRegistrationRequested("node", nodeAssetIdForMenu(),
                                                     "{\"kind\":\"global\"}")
        }
        MenuItem {
            text: qsTr("取消同步")
            visible: selectedNodeForMenu !== null
                && nodeIsRegisteredAsset(selectedNodeForMenu.id)
            onTriggered: nodeDetachRequested(currentStarmapId, selectedNodeForMenu.id)
        }
        MenuSeparator {}
        MenuItem {
            text: qsTr("标签与引用")
            onTriggered: requestAnnotationAction("tags", "starMapNode",
                                                   selectedNodeForMenu ? selectedNodeForMenu.id : "", "")
        }
        MenuItem {
            text: qsTr("添加超链接")
            onTriggered: requestAnnotationAction("link", "starMapNode",
                                                   selectedNodeForMenu ? selectedNodeForMenu.id : "", "")
        }
        MenuItem {
            text: qsTr("查看引用")
            onTriggered: requestAnnotationAction("viewReferences", "starMapNode",
                                                   selectedNodeForMenu ? selectedNodeForMenu.id : "", "")
        }

        MenuItem {
            id: nodeMenuItemMove
            text: qsTr("移动")
            contentItem: Label {
                text: nodeMenuItemMove.text
                color: nodeMenuItemMove.hovered ? _accent : Kirigami.Theme.textColor
                font.pointSize: dt.labelPt
                verticalAlignment: Text.AlignVCenter
                leftPadding: 12
            }
            background: Rectangle {
                color: nodeMenuItemMove.hovered ? _accentSoft : "transparent"
                radius: _radiusXs
            }
            onTriggered: {
                // 菜单已确定目标，直接进 move，不经过 pressPending 仲裁；
                // 完整身份（kind/id/targetPath/scenePathKey）与手势路径同源。
                if (selectedNodeForMenu && menuOwnerContent) {
                    var item = menuOwnerContent.hitNode(selectedNodeForMenu.id)
                    if (!item)
                        return
                    interaction.beginMove("node", item.id,
                                          menuOwnerContent.nodePath(item.id),
                                          menuOwnerContent.scenePathKey,
                                          item.x, item.y)
                }
            }
        }

        MenuItem {
            id: nodeMenuItemLink
            text: qsTr("内部链接")
            contentItem: Label {
                text: nodeMenuItemLink.text
                color: nodeMenuItemLink.hovered ? _accent : Kirigami.Theme.textColor
                font.pointSize: dt.labelPt
                verticalAlignment: Text.AlignVCenter
                leftPadding: 12
            }
            background: Rectangle {
                color: nodeMenuItemLink.hovered ? _accentSoft : "transparent"
                radius: _radiusXs
            }
            onTriggered: {
                // Issue #834：节点内部链接菜单（StarMapLink，内部跳转）。
                if (selectedNodeForMenu && menuOwnerContent)
                    host.openLinkDialog("node", selectedNodeForMenu.id, menuOwnerContent,
                                    menuOwnerContent.nodePath(selectedNodeForMenu.id))
            }
        }

        MenuItem {
            id: nodeMenuItemConnect
            text: qsTr("连线")
            contentItem: Label {
                text: nodeMenuItemConnect.text
                color: nodeMenuItemConnect.hovered ? _accent : Kirigami.Theme.textColor
                font.pointSize: dt.labelPt
                verticalAlignment: Text.AlignVCenter
                leftPadding: 12
            }
            background: Rectangle {
                color: nodeMenuItemConnect.hovered ? _accentSoft : "transparent"
                radius: _radiusXs
            }
            onTriggered: {
                // Issue #834：菜单发起连线。source 已知，进 connectArmed 等点 target。
                if (selectedNodeForMenu && menuOwnerContent) {
                    var center = menuOwnerContent.itemCenterScene("node", selectedNodeForMenu.id)
                    if (center)
                        interaction.beginConnectFromMenu("node", selectedNodeForMenu.id,
                                menuOwnerContent.nodePath(selectedNodeForMenu.id),
                                menuOwnerContent.scenePathKey, center.x, center.y)
                }
            }
        }

        MenuItem {
            id: nodeMenuItemDelete
            text: qsTr("删除")
            contentItem: Label {
                text: nodeMenuItemDelete.text
                color: nodeMenuItemDelete.hovered ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
                font.pointSize: dt.labelPt
                verticalAlignment: Text.AlignVCenter
                leftPadding: 12
            }
            background: Rectangle {
                color: nodeMenuItemDelete.hovered ? _dangerContainer : "transparent"
                radius: _radiusXs
            }
            onTriggered: {
                if (selectedNodeForMenu && menuOwnerContent)
                    menuOwnerContent.deleteNode(selectedNodeForMenu.id)
            }
        }
    }

    MotionMenu {
        id: edgeContextMenu

        background: Rectangle {
            implicitWidth: 150
            color: _card
            border.color: _border
            border.width: 1
            radius: _radiusSm
        }

        MenuItem {
            id: edgeMenuItem1
            text: qsTr("重命名连线")
            contentItem: Label {
                text: edgeMenuItem1.text
                color: edgeMenuItem1.hovered ? _accent : Kirigami.Theme.textColor
                font.pointSize: dt.labelPt
                verticalAlignment: Text.AlignVCenter
                leftPadding: 12
            }
            background: Rectangle {
                color: edgeMenuItem1.hovered ? _accentSoft : "transparent"
                radius: _radiusXs
            }
            onTriggered: {
                if (selectedEdgeForMenu) {
                    host.openRenameDialog("edge", selectedEdgeForMenu.id)
                }
            }
        }

        MenuItem {
            id: edgeMenuItem2
            text: qsTr("删除连线")
            contentItem: Label {
                text: edgeMenuItem2.text
                color: edgeMenuItem2.hovered ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
                font.pointSize: dt.labelPt
                verticalAlignment: Text.AlignVCenter
                leftPadding: 12
            }
            background: Rectangle {
                color: edgeMenuItem2.hovered ? _dangerContainer : "transparent"
                radius: _radiusXs
            }
            onTriggered: {
                if (selectedEdgeForMenu && menuOwnerContent)
                    menuOwnerContent.deleteEdge(selectedEdgeForMenu.id)
            }
        }
    }

    // Issue #796 评论 5886483653: Embed 右键菜单：编辑名称 / 移动 / 删除
    MotionMenu {
        id: embedContextMenu

        background: Rectangle {
            implicitWidth: 150
            color: _card
            border.color: _border
            border.width: 1
            radius: _radiusSm
        }

        MenuItem {
            id: embedMenuItemRename
            text: qsTr("编辑名称")
            contentItem: Label {
                text: embedMenuItemRename.text
                color: embedMenuItemRename.hovered ? _accent : Kirigami.Theme.textColor
                font.pointSize: dt.labelPt
                verticalAlignment: Text.AlignVCenter
                leftPadding: 12
            }
            background: Rectangle {
                color: embedMenuItemRename.hovered ? _accentSoft : "transparent"
                radius: _radiusXs
            }
            onTriggered: {
                if (selectedEmbedForMenu) {
                    host.openRenameDialog("embed", selectedEmbedForMenu.instanceId)
                }
            }
        }

        MenuSeparator {}
        MenuItem {
            text: qsTr("标签与引用")
            onTriggered: requestAnnotationAction("tags", "starMapEmbed",
                selectedEmbedForMenu ? selectedEmbedForMenu.instanceId : "", "")
        }
        MenuItem {
            text: qsTr("添加超链接")
            onTriggered: requestAnnotationAction("link", "starMapEmbed",
                selectedEmbedForMenu ? selectedEmbedForMenu.instanceId : "", "")
        }
        MenuItem {
            text: qsTr("查看引用")
            onTriggered: requestAnnotationAction("viewReferences", "starMapEmbed",
                selectedEmbedForMenu ? selectedEmbedForMenu.instanceId : "", "")
        }

        MenuSeparator {}
        MenuItem {
            text: qsTr("注册为当前作品素材")
            visible: libraryProjectScopeJson !== ""
            enabled: selectedEmbedForMenu !== null
                && String(selectedEmbedForMenu.targetStarmapId || "") !== ""
            onTriggered: assetRegistrationRequested("starMap",
                                                     selectedEmbedForMenu.targetStarmapId,
                                                     libraryProjectScopeJson)
        }
        MenuItem {
            text: qsTr("注册为全局素材")
            enabled: selectedEmbedForMenu !== null
                && String(selectedEmbedForMenu.targetStarmapId || "") !== ""
            onTriggered: assetRegistrationRequested("starMap",
                                                     selectedEmbedForMenu.targetStarmapId,
                                                     "{\"kind\":\"global\"}")
        }

        MenuSeparator {}

        MenuItem {
            id: embedMenuItemMove
            text: qsTr("移动")
            contentItem: Label {
                text: embedMenuItemMove.text
                color: embedMenuItemMove.hovered ? _accent : Kirigami.Theme.textColor
                font.pointSize: dt.labelPt
                verticalAlignment: Text.AlignVCenter
                leftPadding: 12
            }
            background: Rectangle {
                color: embedMenuItemMove.hovered ? _accentSoft : "transparent"
                radius: _radiusXs
            }
            onTriggered: {
                if (selectedEmbedForMenu && menuOwnerContent) {
                    var item = menuOwnerContent.hitEmbed(selectedEmbedForMenu.instanceId)
                    if (!item)
                        return
                    interaction.beginMove("embed", item.instanceId,
                                          menuOwnerContent.embedPath(item.instanceId),
                                          menuOwnerContent.scenePathKey,
                                          item.x, item.y)
                }
            }
        }

        MenuItem {
            id: embedMenuItemLink
            text: qsTr("内部链接")
            contentItem: Label {
                text: embedMenuItemLink.text
                color: embedMenuItemLink.hovered ? _accent : Kirigami.Theme.textColor
                font.pointSize: dt.labelPt
                verticalAlignment: Text.AlignVCenter
                leftPadding: 12
            }
            background: Rectangle {
                color: embedMenuItemLink.hovered ? _accentSoft : "transparent"
                radius: _radiusXs
            }
            onTriggered: {
                // Issue #834：子星图入口内部链接菜单（StarMapLink，内部跳转）。
                if (selectedEmbedForMenu && menuOwnerContent)
                    host.openLinkDialog("embed", selectedEmbedForMenu.instanceId, menuOwnerContent,
                                    menuOwnerContent.embedPath(selectedEmbedForMenu.instanceId))
            }
        }

        MenuItem {
            id: embedMenuItemConnect
            text: qsTr("连线")
            contentItem: Label {
                text: embedMenuItemConnect.text
                color: embedMenuItemConnect.hovered ? _accent : Kirigami.Theme.textColor
                font.pointSize: dt.labelPt
                verticalAlignment: Text.AlignVCenter
                leftPadding: 12
            }
            background: Rectangle {
                color: embedMenuItemConnect.hovered ? _accentSoft : "transparent"
                radius: _radiusXs
            }
            onTriggered: {
                // Issue #834：菜单发起连线。source 已知，进 connectArmed 等点 target。
                if (selectedEmbedForMenu && menuOwnerContent) {
                    var center = menuOwnerContent.itemCenterScene("embed", selectedEmbedForMenu.instanceId)
                    if (center)
                        interaction.beginConnectFromMenu("embed", selectedEmbedForMenu.instanceId,
                                menuOwnerContent.embedPath(selectedEmbedForMenu.instanceId),
                                menuOwnerContent.scenePathKey, center.x, center.y)
                }
            }
        }

        MenuItem {
            id: embedMenuItemDelete
            text: qsTr("删除")
            contentItem: Label {
                text: embedMenuItemDelete.text
                color: embedMenuItemDelete.hovered ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
                font.pointSize: dt.labelPt
                verticalAlignment: Text.AlignVCenter
                leftPadding: 12
            }
            background: Rectangle {
                color: embedMenuItemDelete.hovered ? _dangerContainer : "transparent"
                radius: _radiusXs
            }
            onTriggered: {
                if (selectedEmbedForMenu && menuOwnerContent)
                    menuOwnerContent.deleteEmbed(selectedEmbedForMenu.instanceId)
            }
        }
    }
}
