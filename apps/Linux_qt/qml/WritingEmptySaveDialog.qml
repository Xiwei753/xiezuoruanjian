// =============================================================================
// WritingEmptySaveDialog.qml - 空内容保存被阻止提示
// =============================================================================
//
// 从 WritingWorkspace.qml 拆出。只负责提示文案与关闭，不决定保存规则。
// =============================================================================

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

MotionDialog {
    id: root
    modal: true
    width: 360
    height: 180
    anchors.centerIn: parent
    header: null

    function showMessage(msg) {
        emptySaveDialogText.text = msg
        root.open()
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.largeSpacing
        Kirigami.Heading {
            level: 4
            text: qsTranslate("WritingWorkspace", "保存被阻止")
        }
        Label {
            id: emptySaveDialogText
            Layout.fillWidth: true
            text: qsTranslate("WritingWorkspace", "空内容保存被阻止，请输入内容后重试")
            color: Kirigami.Theme.textColor
            wrapMode: Text.Wrap
        }
        Button {
            text: qsTranslate("WritingWorkspace", "确定")
            highlighted: true
            Layout.alignment: Qt.AlignRight
            onClicked: root.close()
        }
    }
}
