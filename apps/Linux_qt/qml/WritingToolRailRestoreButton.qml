// =============================================================================
// WritingToolRailRestoreButton.qml - 隐藏右侧工具栏后的恢复按钮
// =============================================================================
//
// 从 WritingWorkspace.qml 拆出。只发恢复请求，由宿主决定工具轨显示状态。
// =============================================================================

import QtQuick
import QtQuick.Controls
import org.kde.kirigami as Kirigami

ToolButton {
    id: root

    property bool railHidden: false
    property int railWidth: 0

    signal restoreRequested()

    objectName: "writingToolRailRestore"
    visible: root.railHidden
    anchors.right: parent.right
    anchors.verticalCenter: parent.verticalCenter
    // 与工具轨内竖直居中的缩回钮使用同一坐标与尺寸。
    anchors.rightMargin: Math.round(Kirigami.Units.smallSpacing / 2)
    z: 50
    width: Math.round(root.railWidth - Kirigami.Units.smallSpacing)
    height: Math.max(Kirigami.Units.gridUnit * 2.4, implicitHeight)
    text: qsTranslate("WritingWorkspace", "显示右侧工具栏")
    display: AbstractButton.IconOnly
    icon.name: "go-previous"
    icon.source: "qrc:/icons/starmap-chevron-left.svg"
    icon.color: Kirigami.Theme.textColor
    icon.width: Kirigami.Units.iconSizes.smallMedium
    icon.height: Kirigami.Units.iconSizes.smallMedium
    ToolTip.visible: hovered
    ToolTip.text: text
    onClicked: root.restoreRequested()
}
