// Portrait cover used by the Works and Star Map shelves.
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Shapes
import org.kde.kirigami as Kirigami

Rectangle {
    id: root
    property string title
    property string subtitle
    property string caption
    property string metric
    property string updatedAt
    property string secondaryAction
    property bool dropActive: false
    property bool selected: false
    // 引用关系对端描边；与选中态不同，不改变打开语义。
    property bool referenceHighlighted: false
    // 自动引用高亮使用独立于选中强调色的主题色。
    property color referenceHighlightColor: Kirigami.Theme.highlightColor

    signal selectionRequested(int modifiers)
    signal deleteSelectionRequested()

    signal activated()
    signal menuRequested()
    signal secondaryActionRequested()

    readonly property int inset: Kirigami.Units.largeSpacing
    readonly property int foldSize: 18
    readonly property int actionSize: 40
    readonly property real bodySize: Math.max(10, Kirigami.Theme.defaultFont.pointSize) + 1
    readonly property color accent: pointer.containsMouse || activeFocus || dropActive
                                     ? Kirigami.Theme.focusColor
                                     : Kirigami.ColorUtils.linearInterpolation(
                                           Kirigami.Theme.backgroundColor,
                                           Kirigami.Theme.textColor,
                                           Kirigami.Theme.frameContrast)

    radius: Kirigami.Units.cornerRadius
    // hover 背景按 Kirigami 卡片做法：在卡片底色上叠 10% 高亮色，
    // 不直接用 hoverColor（它是装饰色，铺满整张卡会过饱和）。
    color: root.selected ? Kirigami.Theme.highlightColor
          : pointer.containsMouse
            ? Kirigami.ColorUtils.tintWithAlpha(Kirigami.Theme.alternateBackgroundColor, Kirigami.Theme.highlightColor, 0.1)
            : Kirigami.Theme.alternateBackgroundColor
    readonly property color foreground: root.selected ? Kirigami.Theme.highlightedTextColor : Kirigami.Theme.textColor
    border.color: referenceHighlighted ? referenceHighlightColor : accent
    border.width: dropActive || referenceHighlighted ? 2 : 1
    activeFocusOnTab: true
    Accessible.role: Accessible.Button
    Accessible.name: title
    Accessible.onPressAction: root.activated()

    Keys.onReturnPressed: root.activated()
    Keys.onEnterPressed: root.activated()
    Keys.onSpacePressed: function(event) { root.selectionRequested(event.modifiers) }
    Keys.onDeletePressed: root.deleteSelectionRequested()
    Keys.onMenuPressed: root.menuRequested()

    MouseArea {
        id: pointer
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        onClicked: function(mouse) {
            root.forceActiveFocus(Qt.MouseFocusReason)
            if (mouse.button === Qt.RightButton)
                root.menuRequested()
            else if (mouse.modifiers & (Qt.ControlModifier | Qt.ShiftModifier))
                root.selectionRequested(mouse.modifiers)
            else
                root.activated()
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: root.inset
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true
            Layout.rightMargin: root.foldSize / 2
            spacing: Kirigami.Units.smallSpacing

            Label {
                Layout.fillWidth: true
                text: root.title
                color: root.foreground
                font.pointSize: root.bodySize + 1
                font.weight: Font.DemiBold
                elide: Text.ElideRight
                maximumLineCount: 2
                wrapMode: Text.Wrap
            }

            ToolButton {
                Layout.preferredWidth: root.actionSize
                Layout.preferredHeight: root.actionSize
                icon.name: "overflow-menu"
                display: AbstractButton.IconOnly
                Accessible.name: qsTr("更多操作")
                ToolTip.text: qsTr("更多操作")
                ToolTip.visible: hovered
                onClicked: root.menuRequested()
            }
        }

        Kirigami.Separator {
            Layout.fillWidth: true
            Layout.rightMargin: root.foldSize / 2
        }

        Label {
            Layout.fillWidth: true
            visible: text !== ""
            text: root.subtitle
            color: root.foreground
            font.pointSize: root.bodySize
            elide: Text.ElideRight
        }

        Label {
            Layout.fillWidth: true
            visible: text !== ""
            text: root.caption
            color: root.foreground
            font.pointSize: root.bodySize
            elide: Text.ElideRight
        }

        Item { Layout.fillHeight: true }

        Label {
            Layout.fillWidth: true
            visible: text !== ""
            horizontalAlignment: Text.AlignRight
            text: root.metric
            color: root.foreground
            font.pointSize: root.bodySize + 1
            font.weight: Font.Medium
            elide: Text.ElideRight
        }

        Label {
            Layout.fillWidth: true
            visible: text !== ""
            text: root.updatedAt
            color: root.foreground
            font.pointSize: root.bodySize
            elide: Text.ElideRight
        }

        ToolButton {
            Layout.fillWidth: true
            Layout.preferredHeight: root.actionSize
            visible: root.secondaryAction !== ""
            text: root.secondaryAction
            font.pointSize: root.bodySize
            onClicked: root.secondaryActionRequested()
        }
    }

    Shape {
        width: root.foldSize
        height: root.foldSize
        anchors.top: parent.top
        anchors.right: parent.right

        ShapePath {
            strokeWidth: 0
            fillColor: root.accent
            startX: 0
            startY: 0
            PathLine { x: root.foldSize; y: 0 }
            PathLine { x: root.foldSize; y: root.foldSize }
            PathLine { x: 0; y: 0 }
        }
    }

    function formatDate(iso) {
        if (!iso) return ""
        const date = new Date(iso)
        if (isNaN(date.getTime())) return ""
        const day = String(date.getFullYear()).slice(-2) + "/" + (date.getMonth() + 1) + "/" + date.getDate()
        return day + " " + String(date.getHours()).padStart(2, "0")
                  + ":" + String(date.getMinutes()).padStart(2, "0")
    }
}
