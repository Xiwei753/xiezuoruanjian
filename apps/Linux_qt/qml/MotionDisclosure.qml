import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Item {
    id: root

    // 本组件把子对象默认收进 contentLayout，动画 token 不能作为默认子项，
    // 因此挂在一个普通属性上。
    property MotionTokens motion: MotionTokens {}

    default property alias contentData: contentLayout.data
    property bool expanded: true
    property real revealProgress: expanded ? 1 : 0

    implicitWidth: contentLayout.implicitWidth
    implicitHeight: contentLayout.implicitHeight * revealProgress
    clip: true
    enabled: expanded

    Behavior on revealProgress {
        NumberAnimation {
            duration: motion.dialogMs
            easing.type: Easing.OutCubic
        }
    }

    ColumnLayout {
        id: contentLayout
        x: 0
        y: 0
        width: root.width
        height: implicitHeight
        spacing: Kirigami.Units.smallSpacing
    }
}
