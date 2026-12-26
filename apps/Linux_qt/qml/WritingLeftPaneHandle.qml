// =============================================================================
// WritingLeftPaneHandle.qml - 写作工作区左章节栏的贴边折叠把手
// =============================================================================
//
// 从 WritingWorkspace.qml 拆出。只改 Qt UI 布局，不进入 Core 编辑事务——
// 编辑会话不受影响。点击后由宿主决定收起还是请求展开。
// =============================================================================

import QtQuick
import org.kde.kirigami as Kirigami

Rectangle {
    id: root

    property bool chapterNavigationShown: false
    property real sidebarRevealWidth: 0
    property real hostWidth: 0
    property real hostHeight: 0
    property real sidebarWidth: 0
    property int motionHoverMs: 0

    signal toggleRequested()

    z: 50
    width: Kirigami.Units.gridUnit
    height: Kirigami.Units.gridUnit * 3.5
    radius: width / 2
    color: leftPaneHandleHover.containsMouse || leftPaneHandleHover.pressed
               ? Kirigami.Theme.alternateBackgroundColor
               : Kirigami.Theme.backgroundColor
    border.color: leftPaneHandleHover.containsMouse
        ? Kirigami.Theme.focusColor
        : Kirigami.ColorUtils.linearInterpolation(Kirigami.Theme.backgroundColor, Kirigami.Theme.textColor, Kirigami.Theme.frameContrast)
    border.width: 1
    x: root.chapterNavigationShown || root.sidebarRevealWidth > 0.5
       ? Math.max(Kirigami.Units.smallSpacing,
                  Math.min(root.hostWidth - width - Kirigami.Units.smallSpacing,
                           root.sidebarWidth - width / 2))
       : Kirigami.Units.smallSpacing
    y: Math.round((root.hostHeight - height) / 2)

    Behavior on color { ColorAnimation { duration: root.motionHoverMs } }
    Behavior on border.color { ColorAnimation { duration: root.motionHoverMs } }

    Kirigami.Icon {
        anchors.centerIn: parent
        source: root.chapterNavigationShown ? "arrow-left" : "arrow-right"
        color: Kirigami.Theme.textColor
        implicitWidth: Kirigami.Units.iconSizes.smallMedium
        implicitHeight: Kirigami.Units.iconSizes.smallMedium
    }

    MouseArea {
        id: leftPaneHandleHover
        anchors.fill: parent
        anchors.margins: -Kirigami.Units.smallSpacing
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.toggleRequested()
    }
}
