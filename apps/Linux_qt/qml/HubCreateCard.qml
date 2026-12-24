// The create action is the last cover on either shelf, including when empty.
import QtQuick
import QtQuick.Controls
import org.kde.kirigami as Kirigami

Rectangle {
    id: root

    required property string title

    property var ink: null
    property bool hovered: false
    property bool pressVisual: false

    signal clicked()

    radius: Kirigami.Units.cornerRadius
    // Issue #827 评论 5：和真实作品卡同面色。透明卡在浅灰页面上会退化成
    // 「很淡的空框 + 很淡的加号」，而草图里它和作品封面是同一等级的一张卡。
    color: hovered
        ? Kirigami.ColorUtils.tintWithAlpha(Kirigami.Theme.alternateBackgroundColor, Kirigami.Theme.highlightColor, 0.1)
        : Kirigami.Theme.alternateBackgroundColor
    // 1px 实线边框：这是一张还没写上名字的封面，而不是一个工具按钮。
    border.color: hovered || activeFocus ? Kirigami.Theme.focusColor : Kirigami.ColorUtils.linearInterpolation(Kirigami.Theme.backgroundColor, Kirigami.Theme.textColor, Kirigami.Theme.frameContrast)
    border.width: 1
    activeFocusOnTab: true
    Accessible.role: Accessible.Button
    Accessible.name: title
    Accessible.onPressAction: root.clicked()
    Keys.onReturnPressed: root.clicked()
    Keys.onSpacePressed: root.clicked()

    MotionTokens { id: motion }

    scale: pressVisual ? 0.985 : (hovered ? 1.01 : 1.0)

    Behavior on border.color { ColorAnimation { duration: motion.hoverMs } }
    Behavior on color { ColorAnimation { duration: motion.hoverMs } }
    Behavior on scale {
        NumberAnimation {
            duration: motion.hoverMs
            easing.type: Easing.OutCubic
        }
    }

    Column {
        anchors.centerIn: parent
        width: Math.max(0, parent.width - Kirigami.Units.largeSpacing * 2)
        spacing: Kirigami.Units.smallSpacing

        Kirigami.Icon {
            visible: !root.ink
            anchors.horizontalCenter: parent.horizontalCenter
            source: "list-add"
            fallback: Qt.resolvedUrl("qrc:/icons/starmap-add.svg")
            width: Kirigami.Units.iconSizes.huge
            height: width
            color: root.hovered ? Kirigami.Theme.highlightColor : Kirigami.Theme.textColor
        }

        HanddrawnCanvas {
            visible: !!root.ink
            anchors.horizontalCenter: parent.horizontalCenter
            width: Kirigami.Units.iconSizes.huge
            height: width
            frame: root.ink
            foreground: root.hovered ? Kirigami.Theme.highlightColor : Kirigami.Theme.textColor
            accent: Kirigami.Theme.highlightColor
        }

        Label {
            width: parent.width
            text: root.title
            font.bold: true
            font.pointSize: Math.max(10, Kirigami.Theme.defaultFont.pointSize) + 1
            color: Kirigami.Theme.textColor
            horizontalAlignment: Text.AlignHCenter
            elide: Text.ElideRight
        }
    }

    MouseArea {
        anchors.fill: parent
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton
        onContainsMouseChanged: root.hovered = containsMouse
        onPressed: root.pressVisual = true
        onReleased: root.pressVisual = false
        onCanceled: root.pressVisual = false
        onClicked: function(mouse) {
            if (mouse.button === Qt.LeftButton) root.clicked();
        }
    }
}
