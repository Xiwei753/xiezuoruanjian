// =============================================================================
// StarMapWorkspaceDialogs.qml — 星图工作区的素材错误 / 目录重命名删除 / 标注链接弹窗
// =============================================================================
//
// 从 StarMapWorkspace.qml 抽出的弹窗视觉与输入收集；待处理链接与待处理目录行
// 等状态仍由宿主 StarMapWorkspace 持有，本文件只负责打开弹窗并回调宿主方法。
// =============================================================================

import QtQuick
import QtQuick.Controls
import org.kde.kirigami as Kirigami

Item {
    id: dialogsRoot
    property var host: null
    property var toolDrawer: null

    function showLibraryError(title, text) {
        libraryError.title = title
        libraryError.text = text
        libraryError.open()
    }

    function openTreeRename(rowInfo) {
        treeRenameField.text = String(rowInfo.title || "")
        treeRenameDialog.open()
    }

    function openTreeDelete() {
        treeDeleteDialog.open()
    }

    function openAnnotationLink() {
        annotationLinkPicker.open()
    }

    function closeAnnotationLink() {
        annotationLinkPicker.close()
    }

    function refreshToolDrawer() {
        if (toolDrawer)
            toolDrawer.refresh()
    }

    MotionPopup {
        id: annotationLinkPicker
        modal: true
        anchors.centerIn: Overlay.overlay
        width: Math.min(620, Overlay.overlay ? Overlay.overlay.width - 48 : 620)
        height: Math.min(560, Overlay.overlay ? Overlay.overlay.height - 48 : 560)
        padding: 0
        contentItem: AnnotationLinkPicker {
            dt: dialogsRoot.host ? dialogsRoot.host.dt : null
            searchBackendRef: dialogsRoot.host ? dialogsRoot.host.searchBackendRef : null
            projectId: dialogsRoot.host ? dialogsRoot.host.annotationProjectId : ""
            sourceRef: dialogsRoot.host ? dialogsRoot.host.pendingLinkSource : null
            initialTargets: dialogsRoot.host && dialogsRoot.host.pendingLinkTarget
                ? [dialogsRoot.host.pendingLinkTarget] : []
            onCancelled: dialogsRoot.closeAnnotationLink()
            onTargetsSelected: function(targets) {
                if (!dialogsRoot.host || !dialogsRoot.host.annotationBackendRef
                        || !dialogsRoot.host.pendingLinkSource)
                    return
                var hostRef = dialogsRoot.host
                for (var i = 0; i < targets.length; ++i) {
                    if (i === 0 && hostRef.pendingLinkId) {
                        hostRef.annotationBackendRef.update_link_json(
                            String(hostRef.pendingLinkSource.projectId), hostRef.pendingLinkId,
                            JSON.stringify(hostRef.pendingLinkSource), JSON.stringify(targets[i]))
                    } else {
                        hostRef.annotationBackendRef.create_link_json(
                            JSON.stringify(hostRef.pendingLinkSource), JSON.stringify(targets[i]))
                    }
                }
                hostRef.pendingLinkId = ""
                hostRef.pendingLinkTarget = null
                dialogsRoot.closeAnnotationLink()
                Qt.callLater(dialogsRoot.refreshToolDrawer)
            }
        }
    }

    MotionDialog {
        id: libraryError
        property string text: qsTr("无法将该对象注册为素材。")
        title: qsTr("素材操作失败")
        modal: true
        anchors.centerIn: Overlay.overlay
        implicitWidth: 20 * Kirigami.Units.gridUnit
        standardButtons: Dialog.Ok
        contentItem: Label {
            text: libraryError.text
            wrapMode: Text.Wrap
        }
    }

    MotionDialog {
        id: treeRenameDialog
        title: qsTr("重命名")
        modal: true
        anchors.centerIn: Overlay.overlay
        standardButtons: Dialog.Ok | Dialog.Cancel
        contentItem: TextField {
            selectionColor: "transparent"
            selectedTextColor: color
            id: treeRenameField
            placeholderText: qsTr("名称")
            onAccepted: treeRenameDialog.accept()
            RoundedTextSelection {
                target: parent
            }
        }
        onOpened: {
            treeRenameField.forceActiveFocus()
            treeRenameField.selectAll()
        }
        onAccepted: {
            if (dialogsRoot.host) {
                dialogsRoot.host.renameTreeRow(dialogsRoot.host.pendingTreeRow,
                                               treeRenameField.text)
                dialogsRoot.host.pendingTreeRow = null
            }
        }
    }

    MotionDialog {
        id: treeDeleteDialog
        title: qsTr("删除")
        modal: true
        anchors.centerIn: Overlay.overlay
        width: Math.min(420, Math.max(200,
            (dialogsRoot.host ? dialogsRoot.host.width : 0) - 32))
        standardButtons: Dialog.Ok | Dialog.Cancel
        contentItem: Label {
            text: dialogsRoot.host && dialogsRoot.host.pendingTreeRow
                ? qsTr("确定删除“%1”？").arg(String(dialogsRoot.host.pendingTreeRow.title || ""))
                : ""
            wrapMode: Text.Wrap
        }
        onAccepted: {
            if (dialogsRoot.host) {
                dialogsRoot.host.deleteTreeRow(dialogsRoot.host.pendingTreeRow)
                dialogsRoot.host.pendingTreeRow = null
            }
        }
    }
}
