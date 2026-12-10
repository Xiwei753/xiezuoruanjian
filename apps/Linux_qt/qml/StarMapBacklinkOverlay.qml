import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

// Screen-space navigation overlay. The dashed guide is not a stored graph edge.
Item {
    id: root
    clip: true

    property var annotationBackendRef: null
    property string query: ""
    property var anchorRect: null
    property bool mapOverview: false
    property bool drawingAllowed: true
    property var rows: []
    property string requestId: ""
    property string errorText: ""

    signal targetActivated(var target)

    readonly property real margin: Kirigami.Units.smallSpacing * 2
    readonly property bool anchorOnScreen: anchorRect && anchorRect.x + anchorRect.width > 0
        && anchorRect.y + anchorRect.height > 0 && anchorRect.x < width && anchorRect.y < height
    readonly property real roomLeft: anchorRect ? anchorRect.x : 0
    readonly property real roomRight: anchorRect ? width - anchorRect.x - anchorRect.width : 0
    readonly property real roomAbove: anchorRect ? anchorRect.y : 0
    readonly property real roomBelow: anchorRect ? height - anchorRect.y - anchorRect.height : 0
    readonly property real gap: 2 * margin
    readonly property bool useRightSide: roomRight >= roomLeft
    readonly property bool useBottomSide: roomBelow >= roomAbove
    readonly property bool attachVertically: !mapOverview && anchorOnScreen
        && Math.max(roomLeft, roomRight) < panel.width + gap + margin

    function clamp(value, low, high) {
        return Math.max(low, Math.min(high, value))
    }

    function schedule() {
        requestId = ""
        rows = []
        errorText = ""
        if (annotationBackendRef && query && query !== "[]")
            debounce.restart()
        else
            debounce.stop()
    }

    onQueryChanged: schedule()
    onAnnotationBackendRefChanged: schedule()
    Component.onCompleted: schedule()

    Timer {
        id: debounce
        interval: 90
        onTriggered: root.requestId = root.annotationBackendRef.request_starmap_backlinks(root.query)
    }

    Connections {
        target: root.annotationBackendRef
        function onStarmap_backlinks_ready(id, rowsJson) {
            if (!root.requestId || id !== root.requestId) return
            root.requestId = ""
            var result = JSON.parse(rowsJson)
            root.rows = result.success ? result.data : []
        }
    }

    function activate(row) {
        var target = { objectRef: row.source }
        var result = JSON.parse(annotationBackendRef.resolve_link_json(JSON.stringify(target)))
        if (result.success && result.data.state === "exists") {
            errorText = ""
            targetActivated(target)
        } else {
            errorText = qsTr("链接来源已不存在或尚未下载")
        }
    }

    // Draw the elbow from the visible card edge, including when the panel
    // is clamped vertically near the bottom of the viewport.
    Item {
        id: guide
        visible: panel.visible && !root.mapOverview
        readonly property real startX: root.anchorRect ? root.clamp(root.attachVertically
            ? root.anchorRect.x + root.anchorRect.width / 2
            : (root.useRightSide ? root.anchorRect.x + root.anchorRect.width : root.anchorRect.x),
            0, root.width) : 0
        readonly property real endX: root.attachVertically
            ? root.clamp(startX, panel.x + root.margin, panel.x + panel.width - root.margin)
            : (root.useRightSide ? panel.x : panel.x + panel.width)
        readonly property real endY: root.attachVertically
            ? (root.useBottomSide ? panel.y : panel.y + panel.height)
            : panel.y + panel.headingHeight / 2
        readonly property real startY: root.anchorRect ? root.clamp(root.attachVertically
            ? (root.useBottomSide ? root.anchorRect.y + root.anchorRect.height : root.anchorRect.y)
            : root.clamp(endY, root.anchorRect.y, root.anchorRect.y + root.anchorRect.height),
            0, root.height) : 0
        readonly property real jointX: root.attachVertically ? startX : (startX + endX) / 2
        readonly property real jointY: root.attachVertically ? (startY + endY) / 2 : startY
        readonly property real lastX: root.attachVertically ? endX : jointX
        readonly property real lastY: root.attachVertically ? jointY : endY

        Repeater {
            model: [[guide.startX, guide.startY, guide.jointX, guide.jointY],
                [guide.jointX, guide.jointY, guide.lastX, guide.lastY],
                [guide.lastX, guide.lastY, guide.endX, guide.endY]]
            Rectangle {
                required property var modelData
                x: Math.min(modelData[0], modelData[2])
                y: Math.min(modelData[1], modelData[3])
                width: Math.max(1, Math.abs(modelData[2] - modelData[0]))
                height: Math.max(1, Math.abs(modelData[3] - modelData[1]))
                color: Kirigami.Theme.highlightColor
            }
        }
        Rectangle {
            x: guide.startX - width / 2
            y: guide.startY - height / 2
            width: 5
            height: 5
            radius: width / 2
            color: Kirigami.Theme.highlightColor
        }
    }

    Frame {
        id: panel
        objectName: "starMapBacklinks"
        visible: root.drawingAllowed && root.rows.length > 0
              && (root.mapOverview || root.anchorOnScreen)
        width: Math.min(235, Math.max(0, root.width - 2 * root.margin),
                        Math.max(140, root.width * 0.55))
        height: topPadding + bottomPadding + heading.implicitHeight
            + list.Layout.preferredHeight + Kirigami.Units.smallSpacing
            + (notice.visible ? notice.implicitHeight + Kirigami.Units.smallSpacing : 0)
        readonly property real headingHeight: heading.implicitHeight + topPadding
        x: root.mapOverview || !root.anchorRect ? root.margin : root.clamp(
            root.attachVertically ? guide.startX - width / 2
                : root.useRightSide ? root.anchorRect.x + root.anchorRect.width + root.gap
                                    : root.anchorRect.x - width - root.gap,
            root.margin, root.width - width - root.margin)
        y: root.mapOverview || !root.anchorRect ? root.margin : root.clamp(
            root.attachVertically ? (root.useBottomSide
                ? root.anchorRect.y + root.anchorRect.height + root.gap
                : root.anchorRect.y - height - root.gap) : root.anchorRect.y,
            root.margin, root.height - height - root.margin)
        padding: Kirigami.Units.smallSpacing
        background: Rectangle {
            color: Kirigami.Theme.alternateBackgroundColor
            border.color: Kirigami.Theme.highlightColor
            radius: Kirigami.Units.smallSpacing
        }

        contentItem: ColumnLayout {
            spacing: Kirigami.Units.smallSpacing
            Label {
                id: heading
                Layout.fillWidth: true
                text: root.mapOverview ? qsTr("链接到此星图") : qsTr("链接到此处")
                font.bold: true
                elide: Text.ElideRight
            }
            ListView {
                id: list
                Layout.fillWidth: true
                Layout.preferredHeight: Math.max(rowHeight, Math.min(
                    Math.min(5, root.rows.length) * rowHeight, root.height - 60))
                readonly property real rowHeight: Math.max(26, Kirigami.Units.gridUnit * 1.6)
                clip: true
                model: root.rows
                ScrollBar.vertical: ScrollBar {}
                delegate: ItemDelegate {
                    required property var modelData
                    required property int index
                    objectName: "starMapBacklink-" + index
                    width: list.width
                    height: list.rowHeight
                    text: modelData.title || qsTr("未命名")
                    icon.name: "insert-link"
                    Accessible.name: text
                    ToolTip.visible: hovered
                    ToolTip.text: text
                    ToolTip.delay: 500
                    onClicked: root.activate(modelData)
                }
            }
            Label {
                id: notice
                visible: root.errorText !== ""
                Layout.fillWidth: true
                text: root.errorText
                wrapMode: Text.Wrap
                color: Kirigami.Theme.negativeTextColor
            }
        }
    }
}
