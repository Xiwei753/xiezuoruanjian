// =============================================================================
// StarMapWorkspaceLibraryPanels.qml — 星图工作区素材库面板组
// =============================================================================
//
// 从 StarMapWorkspace.qml 右栏的 materialPanels 抽出的全局库 / 当前作品库 /
// 当前星图素材列表。素材数据与操作仍由宿主 StarMapWorkspace 持有。
// =============================================================================

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

ColumnLayout {
    id: panelsRoot
    property var host: null
    Layout.fillWidth: true
    Layout.fillHeight: true
    spacing: 0

    function reloadPanels() {
        globalLibraryPanel.reload()
        projectLibraryPanel.reload()
    }

    function showGlobalReferences(targetJson, title) {
        globalLibraryPanel.showReferences(targetJson, title)
    }

    StarMapLibraryPanel {
        id: globalLibraryPanel
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.preferredHeight: 1
        starmapBackendRef: panelsRoot.host ? panelsRoot.host.starmapBackendRef : null
        annotationBackendRef: panelsRoot.host ? panelsRoot.host.annotationBackendRef : null
        libraryModel: panelsRoot.host ? panelsRoot.host.globalLibraryModelRef : null
        header: qsTr("全局素材库")
        emptyText: qsTr("全局库暂无素材")
        workspaceGeneration: panelsRoot.host ? panelsRoot.host.workspaceGeneration : 0
        scopeJson: panelsRoot.host ? panelsRoot.host.globalLibraryScopeJson : ""
        otherScopeJson: panelsRoot.host ? panelsRoot.host.projectLibraryScopeJson : ""
        onAssetActivated: function(kind, assetId, title, scopeJson, targetJson) {
            if (panelsRoot.host)
                panelsRoot.host.insertLibraryAsset(kind, assetId, title, scopeJson, targetJson)
        }
        onOpenAsset: function(kind, assetId, title, scopeJson, targetJson) {
            if (panelsRoot.host)
                panelsRoot.host.openLibraryAsset(kind, assetId, title, scopeJson, targetJson)
        }
        onReferenceJumpRequested: function(reference) {
            if (panelsRoot.host && panelsRoot.host.jumpLibraryReference(reference))
                globalLibraryPanel.closeReferences()
        }
        onReferenceTargetActivated: function(target) {
            if (panelsRoot.host && panelsRoot.host.flushPendingNodeEdit())
                panelsRoot.host.annotationTargetRequested(target)
        }
        onCopyRequested: function(targetJson, scopeJson, title) {
            if (panelsRoot.host)
                panelsRoot.host.copyLibraryAsset(targetJson, scopeJson, title)
        }
        onLibraryChanged: {
            if (panelsRoot.host)
                panelsRoot.host.reloadLibraryPanels()
        }
    }

    Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: 1
        color: Kirigami.Theme.disabledTextColor
        opacity: 0.25
    }

    StarMapLibraryPanel {
        id: projectLibraryPanel
        visible: panelsRoot.host && panelsRoot.host.libraryProjectId !== ""
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.preferredHeight: 1
        starmapBackendRef: panelsRoot.host ? panelsRoot.host.starmapBackendRef : null
        annotationBackendRef: panelsRoot.host ? panelsRoot.host.annotationBackendRef : null
        libraryModel: panelsRoot.host ? panelsRoot.host.projectLibraryModelRef : null
        header: qsTr("当前作品素材库")
        emptyText: qsTr("作品库暂无素材")
        workspaceGeneration: panelsRoot.host ? panelsRoot.host.workspaceGeneration : 0
        scopeJson: panelsRoot.host ? panelsRoot.host.projectLibraryScopeJson : ""
        otherScopeJson: panelsRoot.host ? panelsRoot.host.globalLibraryScopeJson : ""
        onAssetActivated: function(kind, assetId, title, scopeJson, targetJson) {
            if (panelsRoot.host)
                panelsRoot.host.insertLibraryAsset(kind, assetId, title, scopeJson, targetJson)
        }
        onOpenAsset: function(kind, assetId, title, scopeJson, targetJson) {
            if (panelsRoot.host)
                panelsRoot.host.openLibraryAsset(kind, assetId, title, scopeJson, targetJson)
        }
        onReferenceJumpRequested: function(reference) {
            if (panelsRoot.host && panelsRoot.host.jumpLibraryReference(reference))
                projectLibraryPanel.closeReferences()
        }
        onReferenceTargetActivated: function(target) {
            if (panelsRoot.host && panelsRoot.host.flushPendingNodeEdit())
                panelsRoot.host.annotationTargetRequested(target)
        }
        onCopyRequested: function(targetJson, scopeJson, title) {
            if (panelsRoot.host)
                panelsRoot.host.copyLibraryAsset(targetJson, scopeJson, title)
        }
        onLibraryChanged: {
            if (panelsRoot.host)
                panelsRoot.host.reloadLibraryPanels()
        }
    }

    ColumnLayout {
        visible: panelsRoot.host && panelsRoot.host.libraryProjectId === ""
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.preferredHeight: 1
        Label {
            Layout.leftMargin: 10
            Layout.topMargin: 6
            text: qsTr("当前星图素材")
            font.bold: true
        }
        Label {
            Layout.leftMargin: 10
            visible: panelsRoot.host ? panelsRoot.host.activeMaterialRows.length === 0 : true
            text: qsTr("当前星图暂无素材引用")
        }
        ListView {
            id: activeMaterialList
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            model: panelsRoot.host ? panelsRoot.host.activeMaterialRows : []
            delegate: ItemDelegate {
                required property var modelData
                width: activeMaterialList.width
                text: modelData.title || qsTr("未命名")
                onClicked: {
                    if (panelsRoot.host)
                        panelsRoot.host.revealActiveSceneTarget(modelData.target)
                }
            }
        }
    }
}
