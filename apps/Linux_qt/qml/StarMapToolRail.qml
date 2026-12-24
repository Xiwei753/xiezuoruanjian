import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Rectangle {
    id: root
    required property var dt
    MotionTokens { id: motion }
    property real railWidth: 56
    property string selectedTool: ""
    property bool drawerOpen: false
    property bool aiAvailable: false
    property bool aiEnabled: false
    // Issue #1016：AI 入口的真实可用性来自当前选中的本机 Agent。
    property bool agentAvailable: false

    signal toolRequested(string toolKey)
    signal drawerToggled()

    color: Kirigami.Theme.alternateBackgroundColor

    ColumnLayout {
        anchors.fill: parent
        anchors.topMargin: Kirigami.Units.smallSpacing
        anchors.bottomMargin: Kirigami.Units.smallSpacing
        spacing: Kirigami.Units.smallSpacing

        Repeater {
            model: [
                { key: "ai", label: qsTr("AI"), icon: "tools-wizard", enabled: true },
                { key: "library", label: qsTr("素材库"), icon: "folder", enabled: true },
                { key: "tags", label: qsTr("标签"), icon: "tag", enabled: true }
            ]
            ItemDelegate {
                id: railDelegate
                required property var modelData
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: Math.round(root.railWidth - Kirigami.Units.smallSpacing)
                Layout.preferredHeight: Math.max(Kirigami.Units.gridUnit * 2.4, implicitHeight)
                text: modelData.label
                icon.name: modelData.icon
                icon.width: Kirigami.Units.iconSizes.smallMedium
                icon.height: Kirigami.Units.iconSizes.smallMedium
                display: AbstractButton.TextUnderIcon
                highlighted: root.selectedTool === modelData.key && root.drawerOpen
                enabled: true
                opacity: modelData.enabled ? 1.0 : 0.65
                transformOrigin: Item.Center
                scale: down ? 0.96 : 1.0
                Behavior on scale {
                    NumberAnimation {
                        duration: motion.pressMs
                        easing.type: Easing.OutCubic
                    }
                }
                ToolTip.visible: hovered
                ToolTip.text: modelData.key === "ai"
                    ? (root.agentAvailable ? qsTr("打开 AI 会话") : qsTr("管理本机 Agent"))
                    : modelData.label
                onClicked: root.toolRequested(modelData.key)

                // 选中态的窄指示条淡入淡出，不改变原有高亮与点击行为。
                Rectangle {
                    anchors.left: parent.left
                    anchors.verticalCenter: parent.verticalCenter
                    z: 1
                    width: 2
                    height: Math.round(parent.height * 0.5)
                    radius: 1
                    color: Kirigami.Theme.highlightColor
                    opacity: railDelegate.highlighted ? 1 : 0
                    Behavior on opacity {
                        NumberAnimation {
                            duration: motion.hoverMs
                            easing.type: Easing.OutCubic
                        }
                    }
                }
            }
        }

        Item { Layout.fillHeight: true }

        ToolButton {
            Layout.alignment: Qt.AlignHCenter
            Layout.preferredWidth: Math.round(root.railWidth - Kirigami.Units.smallSpacing)
            icon.name: root.drawerOpen ? "go-next" : "go-previous"
            icon.source: root.drawerOpen ? "qrc:/icons/starmap-chevron-right.svg"
                                         : "qrc:/icons/starmap-chevron-left.svg"
            icon.color: Kirigami.Theme.textColor
            display: AbstractButton.IconOnly
            transformOrigin: Item.Center
            scale: down ? 0.96 : 1.0
            Behavior on scale {
                NumberAnimation {
                    duration: motion.pressMs
                    easing.type: Easing.OutCubic
                }
            }
            ToolTip.visible: hovered
            ToolTip.text: root.drawerOpen ? qsTr("收起工具面板") : qsTr("展开工具面板")
            onClicked: root.drawerToggled()
        }
    }
}
