import QtQuick

HubCoverCard {
    id: root
    property var starmapData: ({})
    readonly property string starmapId: String(starmapData.starmapId || "")

    signal clicked(string starmapId, string title)
    signal contextRequested(string starmapId, string title)
    signal proofRequested(string starmapId, string title)

    title: starmapData.title || qsTr("未命名星图")
    subtitle: starmapData.isMainForProject ? qsTr("主星图")
              : starmapData.projectId ? qsTr("已绑定") : qsTr("独立星图")
    caption: qsTr("%1 关系 · %2 链接").arg(starmapData.edgeCount || 0)
                                     .arg(starmapData.linkedChapterCount || 0)
    metric: qsTr("%1 节点").arg(starmapData.nodeCount || 0)
    updatedAt: formatDate(starmapData.updatedAt)
    secondaryAction: qsTr("创作记录")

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
    }
}
