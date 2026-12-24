// =============================================================================
// CreateProjectDialog.qml — 新建作品对话框
// =============================================================================
//
// 层级：Linux_qt UI 层（QML UI 组件）
// 职责：新建作品的输入对话框，收集作品标题
// 约束：
//   - 纯 UI 组件，创建操作通过 signal 传递给 main.qml
// Issue #900：迁移到 Breeze Controls（Controls.Dialog / Controls.Label /
// Controls.TextField / Controls.Button），不再自绘背景与 M3 字号。
// 公共 API（theme 属性 / submitProject 信号 / accept / reject）保持不变。
//
// 统一到 Breeze 对话框骨架：标题和底部按钮由 Breeze Dialog 提供（不再
// `header: null` + 自绘 Heading + 手排按钮），相对 Overlay 居中，宽度按
// Kirigami.Units.gridUnit 计算，字体缩放时不会挤坏。
// =============================================================================

import QtQuick
import Sujian 1.0
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

MotionDialog {
    id: root
    title: qsTr("新建作品")
    modal: true
    anchors.centerIn: Overlay.overlay
    width: Kirigami.Units.gridUnit * 22
    standardButtons: Dialog.NoButton

    property var theme: null
    signal submitProject(string title)

    contentItem: ColumnLayout {
        spacing: Kirigami.Units.smallSpacing

        Label {
            Layout.fillWidth: true
            text: qsTr("请输入作品名称：")
            elide: Text.ElideRight
        }

        TextField {
            selectionColor: "transparent"
            selectedTextColor: color
            id: titleField
            Layout.fillWidth: true
            placeholderText: qsTr("作品名称")
            onAccepted: {
                if (text.trim() !== "")
                    root.submitProject(text.trim())
            }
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
            text: qsTr("创建")
            highlighted: true
            enabled: titleField.text.trim() !== ""
            DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
            onClicked: {
                if (titleField.text.trim() !== "")
                    root.submitProject(titleField.text.trim())
            }
        }
    }

    onOpened: {
        titleField.text = "";
    }
}
