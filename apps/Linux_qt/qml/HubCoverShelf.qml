// Both Hub pages use the same left-aligned, virtualized portrait-card shelf.
import QtQuick
import QtQuick.Controls
import org.kde.kirigami as Kirigami

Item {
    id: root
    property alias model: grid.model
    property alias delegate: grid.delegate

    readonly property int pagePadding: Math.min(Kirigami.Units.largeSpacing * 2,
                                                Math.floor(width / 10))
    readonly property int cardWidth: Math.max(0, Math.min(216, Math.floor(width) - 2 * pagePadding))
    readonly property int cardHeight: Math.max(248, Math.round(cardWidth * 4 / 3))
    readonly property int gap: Kirigami.Units.largeSpacing

    GridView {
        id: grid
        anchors.fill: parent
        anchors.leftMargin: root.pagePadding
        anchors.topMargin: root.pagePadding
        // A cell includes a trailing gap, but the shelf's last visible card does not.
        anchors.rightMargin: root.pagePadding - root.gap
        anchors.bottomMargin: root.pagePadding - root.gap
        cellWidth: root.cardWidth + root.gap
        cellHeight: root.cardHeight + root.gap
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        // Keep mouse drags available to star-map cards; wheel and touch still scroll.
        acceptedButtons: Qt.NoButton

        ScrollBar.vertical: ScrollBar {}
    }
}
