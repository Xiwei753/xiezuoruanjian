// =============================================================================
// StarMapPage.qml — 星图列表页
// =============================================================================
//
// 层级：Linux_qt UI 层（QML 页面）
// 职责：星图列表展示、新建/重命名/删除操作，点击卡片进入星图工作区
// 约束：
//   - 纯展示层，业务逻辑通过 StarMapController 委托给后端
//   - 保留原有属性和信号，供其他 QML 文件引用
//   - 与作品页共用封面网格、卡片与新建入口
// =============================================================================

import QtQuick
import Sujian 1.0
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Rectangle {
    id: root
    required property var dt
    required property var starmapBackendRef
    property var starMapController: null
    property var appState: ({})
    property var addInk: null
    property var starmaps: []
    property string filterProjectId: ""
    property var annotationBackendRef: null

    signal openStarmap(string starmapId, string title)
    signal referenceTargetRequested(var target)

    function referenceRefForStarmap(starmapId) {
        var projectId = String(root.filterProjectId || "")
        for (var i = 0; i < root.starmaps.length; ++i) {
            var item = root.starmaps[i]
            if (item && String(item.starmapId) === String(starmapId)
                    && item.projectId) {
                projectId = String(item.projectId)
                break
            }
        }
        return { kind: "starMap", projectId: projectId !== "" ? projectId : null,
            objectId: String(starmapId) }
    }
    readonly property var referenceSelectionRefs: {
        var refs = []
        var ids = shelf.selectedIds || []
        for (var i = 0; i < ids.length; ++i)
            refs.push(root.referenceRefForStarmap(ids[i]))
        return refs
    }
    readonly property string referenceQuery: JSON.stringify(root.referenceSelectionRefs)
    readonly property var referenceNeighborRefs: referenceOverlay.rows.map(function(row) {
        return row.reference
    })
    readonly property var referenceAnchorRect: {
        var rect = shelf.selectedAnchorRect()
        if (!rect) return null
        var point = shelf.mapToItem(root, rect.x, rect.y)
        return { x: point.x, y: point.y, width: rect.width, height: rect.height }
    }

    color: Kirigami.Theme.backgroundColor

    function draggedStarmapId(dragOrDrop) {
        if (!dragOrDrop || !dragOrDrop.source || !dragOrDrop.source.starmapData)
            return ""
        return String(dragOrDrop.source.starmapData.starmapId || "")
    }

    // 首页把一张独立根星图拖到另一张根星图上：只发起一次 Core 组合操作，
    // 成功后刷新根星图列表；源/目标相同或缺少控制器时不接受放置。
    function dropStarmap(sourceStarmapId, hostStarmapId) {
        if (!sourceStarmapId || !hostStarmapId || sourceStarmapId === hostStarmapId)
            return
        if (!root.starMapController)
            return
        if (root.starMapController.embedExistingStarmap(sourceStarmapId, hostStarmapId))
            root.refreshStarmaps()
    }

    // 刷新星图列表：通过 StarMapController 拉取后端数据
    function refreshStarmaps() {
        if (!starMapController) return
        root.starmaps = starMapController.listStarmaps() || []
    }

    Component.onCompleted: refreshStarmaps()
    onVisibleChanged: if (visible) refreshStarmaps()
    onStarMapControllerChanged: refreshStarmaps()

    HubCoverShelf {
        id: shelf
        objectName: "hubCoverShelf"
        anchors.fill: parent

        // The create cover occupies a regular cell, even on an empty shelf.
        model: root.starmaps.concat([null])
        itemIds: root.starmaps.map(starmap => String(starmap.starmapId))
        referenceNeighborRefs: root.referenceNeighborRefs
        onDeleteRequested: function(ids) {
            deleteDialog.starmaps = root.starmaps.filter(starmap => ids.includes(String(starmap.starmapId)))
            deleteDialog.workspaceGeneration = root.starMapController.readWorkspaceGeneration()
            deleteDialog.open()
        }

        delegate: Loader {
            id: cardLoader
            required property var modelData
            width: shelf.cardWidth
            height: shelf.cardHeight
            sourceComponent: modelData === null ? createCover : mapCover

            Component {
                id: createCover
                HubCreateCard {
                    ink: root.addInk
                    title: qsTr("新建星图")
                    onClicked: {
                        createDialog.starmapTitle = ""
                        createDialog.open()
                    }
                }
            }

            Component {
                id: mapCover

                StarMapCard {
                    id: cover
                    starmapData: cardLoader.modelData
                    starMapController: root.starMapController
                    dropActive: dropArea.dropAllowed
                    selected: shelf.selectedIds.includes(starmapId)
                    referenceHighlighted: shelf.isReferenceHighlighted("starMap", starmapId)
                    onSelectionRequested: function(modifiers) { shelf.select(starmapId, modifiers) }
                    onDeleteSelectionRequested: shelf.deleteSelection()
                    onClicked: function(smId, smTitle) {
                        root.openStarmap(smId, smTitle)
                    }
                    onContextRequested: function(smId, smTitle) {
                        if (!selected)
                            shelf.select(smId, Qt.NoModifier)
                        starmapContextMenu.starmapId = smId
                        starmapContextMenu.starmapTitle = smTitle
                        starmapContextMenu.popup()
                    }
                    onProofRequested: function(smId, smTitle) {
                        starMapProofDialog.openFor(smId)
                    }

                    DropArea {
                        id: dropArea
                        anchors.fill: parent
                        keys: ["application/x-sujian-starmap-id"]
                        property bool dropAllowed: false

                        onEntered: function(drag) {
                            var sourceId = root.draggedStarmapId(drag)
                            dropAllowed = sourceId !== "" && sourceId !== cover.starmapId
                            if (dropAllowed)
                                drag.accept(Qt.MoveAction)
                        }
                        onExited: dropAllowed = false
                        onDropped: function(drop) {
                            var sourceId = root.draggedStarmapId(drop)
                            dropAllowed = false
                            if (!sourceId || sourceId === cover.starmapId)
                                return
                            drop.accept(Qt.MoveAction)
                            root.dropStarmap(sourceId, cover.starmapId)
                        }
                    }
                }
            }
        }
    }

    // 右键菜单：打开 / 重命名 / 删除
    Menu {
        id: starmapContextMenu
        property string starmapId: ""
        property string starmapTitle: ""

        MenuItem {
            text: qsTr("打开")
            onTriggered: root.openStarmap(starmapContextMenu.starmapId, starmapContextMenu.starmapTitle)
        }
        MenuSeparator {}
        MenuItem {
            text: qsTr("重命名")
            onTriggered: {
                renameDialog.starmapId = starmapContextMenu.starmapId
                renameDialog.currentTitle = starmapContextMenu.starmapTitle
                renameDialog.open()
            }
        }
        MenuItem {
            text: shelf.selectedIds.length > 1 ? qsTr("删除所选（%1）").arg(shelf.selectedIds.length) : qsTr("删除")
            palette.highlight: Qt.tint(Kirigami.Theme.backgroundColor, Qt.alpha(Kirigami.Theme.negativeTextColor, 0.15))
            palette.text: Kirigami.Theme.negativeTextColor
            palette.highlightedText: Kirigami.Theme.negativeTextColor
            onTriggered: shelf.deleteSelection()
        }
    }

    // 新建星图对话框
    Dialog {
        id: createDialog
        property string starmapTitle: ""
        modal: true
        width: 360
        height: 208
        anchors.centerIn: Overlay.overlay
        background: Rectangle { color: Kirigami.Theme.alternateBackgroundColor; border.color: Kirigami.Theme.disabledTextColor; radius: Kirigami.Units.cornerRadius; border.width: 1 }
        header: null
        ColumnLayout {
            anchors.fill: parent
            anchors.margins: Kirigami.Units.largeSpacing
            spacing: Kirigami.Units.smallSpacing

            Kirigami.Heading {
                level: 4
                text: qsTr("新建星图")
                color: Kirigami.Theme.textColor
            }
            TextField {
                selectionColor: "transparent"
                selectedTextColor: color
                id: createField
                Layout.fillWidth: true
                text: createDialog.starmapTitle
                placeholderText: qsTr("星图标题")
                onAccepted: createConfirmButton.clicked()
                RoundedTextSelection {
                    target: parent
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                Button {
                    text: qsTr("取消")
                    flat: true
                    onClicked: createDialog.close()
                }
                Button {
                    id: createConfirmButton
                    text: qsTr("确定")
                    highlighted: true
                    onClicked: {
                        var t = createField.text.trim()
                        if (t === "") return
                        if (root.starMapController && root.starMapController.createStarmap(t, "")) {
                            root.refreshStarmaps()
                        }
                        createDialog.close()
                    }
                }
            }
        }
        onOpened: {
            createField.text = createDialog.starmapTitle
            createField.forceActiveFocus()
        }
    }

    // 重命名对话框
    Dialog {
        id: renameDialog
        property string starmapId: ""
        property string currentTitle: ""
        modal: true
        width: 360
        height: 208
        anchors.centerIn: Overlay.overlay
        background: Rectangle { color: Kirigami.Theme.alternateBackgroundColor; border.color: Kirigami.Theme.disabledTextColor; radius: Kirigami.Units.cornerRadius; border.width: 1 }
        header: null
        ColumnLayout {
            anchors.fill: parent
            anchors.margins: Kirigami.Units.largeSpacing
            spacing: Kirigami.Units.smallSpacing

            Kirigami.Heading {
                level: 4
                text: qsTr("重命名星图")
                color: Kirigami.Theme.textColor
            }
            TextField {
                selectionColor: "transparent"
                selectedTextColor: color
                id: renameField
                Layout.fillWidth: true
                text: renameDialog.currentTitle
                placeholderText: qsTr("星图标题")
                onAccepted: renameConfirmButton.clicked()
                RoundedTextSelection {
                    target: parent
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                Button {
                    text: qsTr("取消")
                    flat: true
                    onClicked: renameDialog.close()
                }
                Button {
                    id: renameConfirmButton
                    text: qsTr("确定")
                    highlighted: true
                    onClicked: {
                        var t = renameField.text.trim()
                        if (t === "") return
                        if (root.starMapController && root.starMapController.renameStarmap(renameDialog.starmapId, t)) {
                            root.refreshStarmaps()
                        }
                        renameDialog.close()
                    }
                }
            }
        }
        onOpened: {
            renameField.text = renameDialog.currentTitle
            renameField.forceActiveFocus()
        }
    }

    // 删除确认对话框
    Dialog {
        id: deleteDialog
        objectName: "deleteStarMapsDialog"
        property var starmaps: []
        property int completed: 0
        property bool deleting: false
        property bool stopped: false
        property var workspaceGeneration
        modal: true
        closePolicy: deleting ? Popup.NoAutoClose : Popup.CloseOnEscape
        onClosed: {
            if (deleting)
                finishDelete(false)
            stopped = false
        }

        function finishDelete(rejected) {
            deleteStep.stop()
            deleting = false
            if (completed && root.starMapController && workspaceGeneration === root.starMapController.readWorkspaceGeneration())
                root.refreshStarmaps()
            stopped = rejected
            if (!rejected)
                close()
        }

        Timer {
            id: deleteStep
            interval: 16
            property var pendingIds: []
            property int next: 0
            onTriggered: {
                const id = pendingIds[next++]
                if (!root.visible || !root.starMapController
                        || deleteDialog.workspaceGeneration !== root.starMapController.readWorkspaceGeneration()) {
                    deleteDialog.finishDelete(false)
                    return
                }
                if (shelf.itemIds.includes(id)) {
                    if (!root.starMapController.deleteStarmap(id)) {
                        deleteDialog.finishDelete(true)
                        return
                    }
                    deleteDialog.completed++
                }
                if (next < pendingIds.length)
                    restart()
                else
                    deleteDialog.finishDelete(false)
            }
        }
        width: 360
        height: 180
        anchors.centerIn: Overlay.overlay
        background: Rectangle { color: Kirigami.Theme.alternateBackgroundColor; border.color: Kirigami.Theme.disabledTextColor; radius: Kirigami.Units.cornerRadius; border.width: 1 }
        header: null
        ColumnLayout {
            anchors.fill: parent
            anchors.margins: Kirigami.Units.largeSpacing
            spacing: Kirigami.Units.smallSpacing

            Kirigami.Heading {
                level: 4
                text: qsTr("删除星图")
                color: Kirigami.Theme.textColor
            }
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: deleteDialog.deleting
                    ? qsTr("正在删除（%1/%2）…").arg(deleteDialog.completed).arg(deleteStep.pendingIds.length)
                    : deleteDialog.stopped
                    ? qsTr("批量删除已停止。已删除 %1 张星图，其余 %2 张未删除。")
                          .arg(deleteDialog.completed).arg(deleteStep.pendingIds.length - deleteDialog.completed)
                    : deleteDialog.starmaps.length === 1
                    ? qsTr("确定删除「%1」吗？此操作不可撤销。").arg(deleteDialog.starmaps[0].title || qsTr("未命名星图"))
                    : qsTr("确定删除所选的 %1 张星图吗？此操作不可撤销。").arg(deleteDialog.starmaps.length)
                color: Kirigami.Theme.disabledTextColor
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                Button {
                    text: deleteDialog.stopped ? qsTr("关闭") : qsTr("取消")
                    flat: true
                    enabled: !deleteDialog.deleting
                    onClicked: deleteDialog.close()
                }
                Button {
                    objectName: "confirmDeleteStarMaps"
                    visible: !deleteDialog.stopped
                    enabled: !deleteDialog.deleting
                    text: qsTr("删除")
                    palette.buttonText: Kirigami.Theme.negativeTextColor
                    onClicked: {
                        const ids = deleteDialog.starmaps.map(starmap => String(starmap.starmapId))
                        deleteStep.pendingIds = shelf.itemIds.filter(id => ids.includes(id))
                        if (!deleteStep.pendingIds.length) {
                            deleteDialog.close()
                            return
                        }
                        deleteDialog.completed = 0
                        deleteDialog.deleting = true
                        deleteStep.next = 0
                        deleteStep.start()
                    }
                }
            }
        }
    }

    StarMapProofReplayDialog {
        id: starMapProofDialog
        dt: root.dt
        starmapBackendRef: root.starmapBackendRef
    }
    ReferenceOverlay {
        id: referenceOverlay
        anchors.fill: parent
        z: 80
        annotationBackendRef: root.annotationBackendRef
        query: root.referenceQuery
        anchorRect: root.referenceAnchorRect
        overviewMode: !root.referenceAnchorRect
        drawingAllowed: root.visible && shelf.selectedIds.length > 0
        onTargetActivated: function(target) {
            root.referenceTargetRequested(target)
        }
    }

}
