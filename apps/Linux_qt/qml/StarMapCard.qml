import QtQuick

HubCoverCard {
    id: root
    property var starmapData: ({})
    property var starMapController: null
    property var counts: null
    readonly property string starmapId: String(starmapData.starmapId || "")

    signal clicked(string starmapId, string title)
    signal contextRequested(string starmapId, string title)
    signal proofRequested(string starmapId, string title)

    title: starmapData.title || qsTr("未命名星图")
    subtitle: starmapData.isMainForProject ? qsTr("主星图")
              : starmapData.projectId ? qsTr("已绑定") : qsTr("独立星图")
    caption: counts ? qsTr("%1 关系 · %2 链接").arg(counts.edgeCount).arg(counts.linkCount) : ""
    metric: counts ? qsTr("%1 节点").arg(counts.nodeCount) : ""
    updatedAt: formatDate(starmapData.updatedAt)
    secondaryAction: qsTr("创作记录")

    function loadCounts() {
        counts = starMapController && starmapId
            ? starMapController.coverCounts(starmapId) : null
    }

    onStarmapDataChanged: {
        counts = null
        Qt.callLater(loadCounts)
    }
    onStarMapControllerChanged: Qt.callLater(loadCounts)
    Component.onCompleted: Qt.callLater(loadCounts)

    onActivated: clicked(starmapId, starmapData.title || "")
    onMenuRequested: contextRequested(starmapId, starmapData.title || "")
    onSecondaryActionRequested: proofRequested(starmapId, starmapData.title || "")

    // Native drag retains source identity without moving the card in the shelf.
    Drag.active: dragHandler.active
    Drag.source: root
    Drag.dragType: Drag.Automatic
    Drag.mimeData: ({ "application/x-sujian-starmap-id": root.starmapId })
    Drag.supportedActions: Qt.MoveAction
    Drag.hotSpot.x: root.width / 2
    Drag.hotSpot.y: root.height / 2

    DragHandler {
        id: dragHandler
        target: null
        acceptedButtons: Qt.LeftButton
        acceptedModifiers: Qt.NoModifier
    }
}
