// Works and star maps share the same left-aligned shelf and portrait card geometry.
import QtQuick
import QtQuick.Controls
import org.kde.kirigami as Kirigami

Flickable {
    id: root
    default property alias cards: flow.data

    readonly property int pagePadding: Math.min(Kirigami.Units.largeSpacing * 2,
                                                Math.floor(width / 10))
    readonly property int cardWidth: Math.max(0, Math.min(216, Math.floor(width) - 2 * pagePadding))
    readonly property int cardHeight: Math.max(248, Math.round(cardWidth * 4 / 3))

    contentWidth: width
    contentHeight: flow.implicitHeight + 2 * pagePadding
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    // Keep mouse drags available for star-map cards. The shelf still scrolls by wheel or touch.
    acceptedButtons: Qt.NoButton

    ScrollBar.vertical: ScrollBar {}

    flickableData: [
        Flow {
            id: flow
            x: root.pagePadding
            y: root.pagePadding
            width: Math.max(0, root.width - 2 * root.pagePadding)
            spacing: Kirigami.Units.largeSpacing
        }
    ]
}
