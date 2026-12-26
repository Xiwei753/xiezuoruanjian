// =============================================================================
// ProjectInputDialog.qml — 新建/重命名卷与章节的文本输入对话框
// =============================================================================

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

MotionDialog {
    id: root

    property var projectControllerRef: null
    property string actionType: ""
    property string projectId: ""
    property string volumeId: ""
    property string chapterId: ""
    property string defaultText: ""
    property string dialogTitle: qsTr("请输入")

    modal: true
    anchors.centerIn: Overlay.overlay
    width: 340
    title: root.dialogTitle

    ColumnLayout {
        width: parent.width
        spacing: Kirigami.Units.smallSpacing

        Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: {
                if (root.actionType === "volume") return qsTr("卷名称");
                if (root.actionType === "chapter") return qsTr("章节名称");
                return qsTr("新名称");
            }
        }

        TextField {
            selectionColor: "transparent"
            selectedTextColor: color
            id: inputField
            Layout.fillWidth: true
            placeholderText: {
                if (root.actionType === "volume") return qsTr("例如：第一卷");
                if (root.actionType === "chapter") return qsTr("例如：第一章");
                return qsTr("请输入新名称");
            }
            onAccepted: confirmInputButton.clicked()
            RoundedTextSelection {
                target: parent
            }
        }
    }

    footer: DialogButtonBox {
        Button {
            text: qsTr("取消")
            DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
        }
        Button {
            id: confirmInputButton
            text: qsTr("确定")
            DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            onClicked: {
                var title = inputField.text.trim();
                // 章节允许空标题，后端会兜底生成默认标题
                var allowEmpty = (root.actionType === "chapter");
                if ((title !== "" || allowEmpty) && root.projectControllerRef) {
                    if (root.actionType === "volume") {
                        root.projectControllerRef.createVolume(root.projectId, title);
                    } else if (root.actionType === "chapter") {
                        root.projectControllerRef.createChapter(root.projectId, root.volumeId, title);
                    } else if (root.actionType === "rename_project") {
                        root.projectControllerRef.renameProject(root.projectId, title);
                    } else if (root.actionType === "rename_volume") {
                        root.projectControllerRef.renameVolume(root.projectId, root.volumeId, title);
                    } else if (root.actionType === "rename_chapter") {
                        root.projectControllerRef.renameChapter(root.projectId, root.volumeId, root.chapterId, title);
                    }
                }
                root.close();
            }
        }
    }

    onOpened: {
        inputField.text = root.defaultText;
    }
}
