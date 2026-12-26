// =============================================================================
// SyncFeedbackBanner.qml — 手动/自动同步的非模态状态反馈条
// =============================================================================

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Rectangle {
    id: root

    property var designTokensRef: null
    property var motionRef: null
    property string feedbackText: ""
    property bool feedbackVisible: false
    property bool feedbackIsError: false
    property string operationId: ""
    property real availableHeight: 0

    signal dismissRequested()

    readonly property bool bannerShown: feedbackVisible && feedbackText.length > 0
    property real bannerReveal: bannerShown ? 1 : 0

    visible: bannerShown || bannerReveal > 0.001
    opacity: bannerReveal
    transform: Translate { y: (1 - root.bannerReveal) * 8 }
    Behavior on bannerReveal {
        NumberAnimation {
            duration: root.motionRef ? root.motionRef.menuMs : 0
            easing.type: Easing.OutCubic
        }
    }
    z: 1000
    anchors.horizontalCenter: parent.horizontalCenter
    anchors.bottom: parent.bottom
    anchors.bottomMargin: 16
    width: Math.min(parent.width - 32, 620)
    height: feedbackColumn.implicitHeight + 24
    radius: designTokensRef ? designTokensRef.radiusSm : 0
    color: Kirigami.Theme.backgroundColor
    border.width: 1
    border.color: feedbackIsError
        ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.highlightColor

    ColumnLayout {
        id: feedbackColumn
        anchors.fill: parent
        anchors.margins: 12
        spacing: 6

        RowLayout {
            Layout.fillWidth: true
            Label {
                Layout.fillWidth: true
                text: root.feedbackIsError
                    ? (root.operationId ? qsTr("同步未完成") : qsTr("同步未开始"))
                    : qsTr("同步状态")
                font.bold: true
                color: root.feedbackIsError
                    ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
            }
            ToolButton {
                text: qsTr("关闭")
                onClicked: root.dismissRequested()
            }
        }

        Label {
            Layout.fillWidth: true
            Layout.maximumHeight: Math.max(80, Math.min(220, root.availableHeight * 0.32))
            text: root.feedbackText
            wrapMode: Text.Wrap
            maximumLineCount: 9
            elide: Text.ElideRight
            color: Kirigami.Theme.textColor
        }
    }
}
