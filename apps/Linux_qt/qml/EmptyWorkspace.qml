// =============================================================================
// EmptyWorkspace.qml — 空工作区引导页
// =============================================================================
//
// 层级：Linux_qt UI 层（QML UI 组件）
// 职责：工作区为空时的引导页面，提示用户创建工作区
// 约束：
//   - 纯展示组件，创建操作通过 signal 传递给 main.qml
// Issue #900：视觉迁移到 KDE/Breeze（Controls.Label / Controls.Button /
// Kirigami.Heading / Kirigami.Icon），颜色与间距统一取 Kirigami.Theme /
// Kirigami.Units，不再读 DesignTokens 的 M3 字段。
// 公共 API（workspaceBackendRef / 三个信号）保持不变。
// =============================================================================

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs as Dialogs
import org.kde.kirigami as Kirigami

Item {
    id: root
    required property var dt

    property var workspaceBackendRef: null

    signal createWorkspaceWithPath(string path)
    signal openWorkspaceWithPath(string path)
    signal initFromGithub()


    Dialogs.FolderDialog {
        id: createWorkspaceDialog
        title: qsTr("选择或创建空文件夹作为新工作区")
        onAccepted: {
            const path = root.workspaceBackendRef.local_folder_path(selectedFolder)
            if (path.length > 0)
                root.createWorkspaceWithPath(path)
        }
    }

    Dialogs.FolderDialog {
        id: openWorkspaceDialog
        title: qsTr("选择已有工作区文件夹")
        onAccepted: {
            const path = root.workspaceBackendRef.local_folder_path(selectedFolder)
            if (path.length > 0)
                root.openWorkspaceWithPath(path)
        }
    }

    Rectangle {
        anchors.fill: parent
        color: Kirigami.Theme.backgroundColor
    }

    // 统一用 Kirigami.PlaceholderMessage 空态：图标/标题/说明/主操作由 Breeze 组件
    // 排版；「打开工作区」作为次级操作放在主操作下方。
    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: Math.min(parent.width - Kirigami.Units.gridUnit * 4,
                        Kirigami.Units.gridUnit * 26)
        icon.name: "folder-open"
        text: qsTr("未打开工作区")
        explanation: qsTr("选择或创建工作区后开始写作")

        helpfulAction: Kirigami.Action {
            icon.name: "document-new"
            text: qsTr("新建工作区")
            onTriggered: createWorkspaceDialog.open()
        }

        Button {
            Layout.alignment: Qt.AlignHCenter
            Layout.preferredWidth: Kirigami.Units.gridUnit * 12
            text: qsTr("打开工作区")
            onClicked: openWorkspaceDialog.open()
        }
    }
}
