// =============================================================================
// StarMapLibraryPanel.qml — 全局 / 当前作品素材库
// =============================================================================
//
// 层级：Linux_qt UI 层
// 职责：显示一个 scope 的素材库目录。单击素材定位，拖到画布插入引用。
//   右键复制、移动归属、查看全部引用或删除本体。
//
// 边界：归属、复制、引用保护全部由 Core 决定；此文件只发请求并刷新目录。
// =============================================================================

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Rectangle {
    id: root

    required property var dt
    property var starmapBackendRef: null
    property var annotationBackendRef: null
    property string scopeJson: "{\"kind\":\"global\"}"
    property string otherScopeJson: ""
    property string header: qsTr("素材库")
    // Issue #1072：模型由调用方按作用域传入（全局库 / 作品库各一个实例）。
    required property var libraryModel
    property string emptyText: qsTr("暂无素材")
    property string newFolderParentId: ""

    signal openAsset(string kind, string assetId, string title, string scopeJson, string targetJson)
    signal assetActivated(string kind, string assetId, string title, string scopeJson, string targetJson)
    signal copyRequested(string targetJson, string scopeJson, string title)
    signal referenceJumpRequested(var reference)
    signal libraryChanged()

    // Issue #1048：拖拽只移动独立的 ghost 代理，真实 ListView delegate 永远留在原位。
    // payload 在按住时快照，避免拖动过程中模型刷新导致 ghost 读取到别的行。
    property var libraryDragSource: null
    property var libraryDragPayload: null
    property string libraryDragTitle: ""
    property bool libraryDragActive: false

    function positionLibraryDragGhost(area, x, y) {
        var origin = area.mapToItem(assetDragGhost.parent, x, y)
        assetDragGhost.x = origin.x - assetDragGhost.Drag.hotSpot.x
        assetDragGhost.y = origin.y - assetDragGhost.Drag.hotSpot.y
    }

    function finishLibraryDrag(source, dropped) {
        if (root.libraryDragSource !== source)
            return
        if (dropped && root.libraryDragActive)
            assetDragGhost.Drag.drop()
        root.libraryDragActive = false
        root.libraryDragSource = null
        root.libraryDragPayload = null
        root.libraryDragTitle = ""
    }

    implicitHeight: contentColumn.implicitHeight
    color: "transparent"

    // 拖拽可视代理：只有它跟随鼠标，且只在按住拖动时存在。
    Rectangle {
        id: assetDragGhost
        parent: Overlay.overlay
        readonly property var starmapAssetPayload: root.libraryDragPayload
        z: 1000
        width: Math.min(root.width - 8, ghostLabel.implicitWidth + 18)
        height: 24
        radius: Kirigami.Units.cornerRadius
        color: Kirigami.Theme.highlightColor
        opacity: 0.92
        visible: root.libraryDragActive

        // 仅在本窗口内传递素材身份，不启动系统级 MIME 拖拽。
        Drag.active: root.libraryDragActive
        Drag.source: assetDragGhost
        Drag.keys: ["application/x-sujian-starmap-asset"]
        Drag.hotSpot: Qt.point(8, height / 2)

        Label {
            id: ghostLabel
            anchors.centerIn: parent
            width: parent.width - 16
            text: root.libraryDragTitle
            elide: Text.ElideRight
            font.pixelSize: 11
            color: Kirigami.Theme.highlightedTextColor
        }
    }

    function reload() {
        libraryModel.set_scope_json(root.scopeJson)
        libraryModel.refresh()
    }

    // Issue #1072 复审：素材库读取失败时保留当前行，只把真实错误文本提示出来。
    Connections {
        target: libraryModel
        function onLoad_failed(message) {
            messageDialog.text = String(message || qsTr("素材库读取失败"))
            messageDialog.open()
        }
    }

    Component.onCompleted: reload()

    onScopeJsonChanged: reload()
    onStarmapBackendRefChanged: reload()

    function envelopeData(raw) {
        try {
            var value = JSON.parse(String(raw || "{}"))
            if (value && value.success === true)
                return value.data
        } catch (e) {
        }
        return null
    }

    function readReferences(targetJson) {
        var refs = root.envelopeData(
                    root.starmapBackendRef.list_starmap_asset_references_json(targetJson))
        if (Array.isArray(refs))
            return refs
        root.showLibraryError(qsTr("无法读取素材引用，请刷新后重试"))
        return null
    }

    function showLibraryError(message) {
        messageDialog.text = message
        messageDialog.open()
    }

    function showReferences(targetJson, title) {
        if (!root.starmapBackendRef)
            return
        var refs = root.readReferences(targetJson)
        if (refs !== null)
            root.showReferenceList(refs, title)
    }

    function showReferenceList(refs, title) {
        var requests = []
        for (const ref of refs) {
            requests.push(ref.projectId
                ? { kind: "project", projectId: ref.projectId, objectId: ref.projectId } : null)
            requests.push({ kind: "starMap", projectId: ref.projectId, objectId: ref.starmapId })
            var kind = ref.referenceType === "embed" ? "embedInstance"
                     : ref.referenceType === "node" || ref.referenceType === "portal"
                       ? "nodeInstance" : ""
            requests.push(kind ? { kind: kind, starmapId: ref.starmapId,
                                   objectId: ref.instanceId } : null)
        }
        var names = root.annotationBackendRef && requests.length
            ? root.envelopeData(root.annotationBackendRef.annotation_reference_titles_json(
                                    JSON.stringify(requests))) || [] : []
        referencesDialog.references = refs.map(function(ref, i) {
            var scope = ref.projectId ? names[3 * i] || qsTr("作品") : qsTr("全局")
            var mapTitle = names[3 * i + 1] || qsTr("星图")
            var objectTitle = names[3 * i + 2] || root.referenceTypeLabel(ref.referenceType)
            return { reference: ref, caption: qsTr("%1 / %2 / %3").arg(scope).arg(mapTitle).arg(objectTitle) }
        })
        referencesDialog.referenceTitle = title
        referencesDialog.open()
    }

    function referenceTypeLabel(kind) {
        switch (kind) {
        case "node": return qsTr("节点")
        case "portal": return qsTr("传送门")
        case "embed": return qsTr("子星图")
        case "edge": return qsTr("连线")
        case "link": return qsTr("链接")
        }
        return qsTr("引用")
    }

    function closeReferences() {
        referencesDialog.close()
    }

    function removeAsset(targetJson, title) {
        if (!root.starmapBackendRef)
            return
        var refs = root.readReferences(targetJson)
        // 只把成功返回的空列表当成零引用；读取失败时不发送删除。
        if (refs === null)
            return
        if (refs.length > 0) {
            root.showReferenceList(refs, title)
            return
        }
        var raw = root.starmapBackendRef.delete_starmap_library_asset_json(targetJson)
        if (root.envelopeData(raw) !== true) {
            root.showLibraryError(qsTr("删除素材失败，请刷新后重试"))
            return
        }
        reload()
        root.libraryChanged()
    }

    ColumnLayout {
        id: contentColumn
        anchors.fill: parent
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 10
            Layout.rightMargin: 6
            Layout.topMargin: 6

            Label {
                text: root.header
                font.bold: true
                Layout.fillWidth: true
                elide: Text.ElideRight
                color: Kirigami.Theme.textColor
            }
            ToolButton {
                text: "+"
                font.bold: true
                implicitWidth: 24
                implicitHeight: 24
                ToolTip.text: qsTr("新建文件夹")
                ToolTip.visible: hovered
                onClicked: {
                    root.newFolderParentId = ""
                    newFolderDialog.open()
                }
            }
        }

        ListView {
            id: libraryList
            // Issue #1048 复审：素材条目拖出画布由独立 assetDragGhost 承担；
            // 关闭父列表的左键拖动，避免鼠标拖拽同时被 Flickable 解释为滑动。
            acceptedButtons: Qt.NoButton
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: count > 0
            clip: true
            model: libraryModel

            delegate: Rectangle {
                id: delegateRoot
                required property int index
                required property string title
                required property string subtitle
                required property string rowKind
                required property string assetId
                required property string entryId
                required property string folderId
                required property string scopeJson
                required property string targetJson
                required property int depth
                required property bool expanded
                required property bool hasChildren

                width: ListView.view.width
                height: 26
                color: dragArea.containsMouse
                       ? Kirigami.Theme.hoverColor : "transparent"

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 4 + Math.max(0, depth) * 14
                    anchors.rightMargin: 4
                    spacing: 3

                    ToolButton {
                        visible: delegateRoot.rowKind === "folder"
                                 && delegateRoot.hasChildren
                        text: delegateRoot.expanded ? "▾" : "▸"
                        font.pixelSize: 11
                        implicitWidth: 18
                        implicitHeight: 18
                        onClicked: libraryModel.toggle_folder(delegateRoot.folderId)
                    }
                    Item {
                        visible: delegateRoot.rowKind !== "folder"
                                 || !delegateRoot.hasChildren
                        Layout.preferredWidth: 18
                    }
                    Label {
                        Layout.fillWidth: true
                        text: delegateRoot.title
                        elide: Text.ElideRight
                        font.pixelSize: 12
                        color: Kirigami.Theme.textColor
                    }
                    Label {
                        visible: delegateRoot.subtitle !== ""
                        text: delegateRoot.subtitle
                        font.pixelSize: 10
                        opacity: 0.55
                        color: Kirigami.Theme.textColor
                    }
                }

                MouseArea {
                    id: dragArea
                    anchors.fill: parent
                    hoverEnabled: true
                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                    // 文件夹只展开/右键；素材行拖动时移动的是 ghost，不是 delegate。
                    drag.target: delegateRoot.rowKind === "folder"
                                 ? null : assetDragGhost
                    drag.onActiveChanged: {
                        if (drag.active && root.libraryDragSource === dragArea)
                            root.libraryDragActive = true
                    }

                    onPressed: function(mouse) {
                        if (delegateRoot.rowKind === "folder"
                                || mouse.button !== Qt.LeftButton)
                            return
                        root.libraryDragSource = dragArea
                        root.libraryDragTitle = delegateRoot.title
                        root.libraryDragPayload = {
                            kind: delegateRoot.rowKind,
                            assetId: delegateRoot.assetId,
                            entryId: delegateRoot.entryId,
                            scopeJson: delegateRoot.scopeJson
                        }
                        // 热点从按下位置起步，放置坐标跟着指针而非素材行的左边缘。
                        root.positionLibraryDragGhost(dragArea, mouse.x, mouse.y)
                    }

                    onReleased: function(mouse) {
                        if (root.libraryDragSource !== dragArea)
                            return
                        if (!root.libraryDragActive) {
                            root.finishLibraryDrag(dragArea, false)
                            return
                        }
                        // 投递前先用松手位置更新命中，Qt 的移动事件可能还在队列里。
                        root.positionLibraryDragGhost(dragArea, mouse.x, mouse.y)
                        Qt.callLater(root.finishLibraryDrag, dragArea, true)
                    }
                    onCanceled: root.finishLibraryDrag(dragArea, false)

                    onClicked: function(mouse) {
                        if (delegateRoot.rowKind === "folder") {
                            if (mouse.button === Qt.LeftButton) {
                                libraryModel.toggle_folder(delegateRoot.folderId)
                            } else if (mouse.button === Qt.RightButton) {
                                contextMenu.rowKind = "folder"
                                contextMenu.folderId = delegateRoot.folderId
                                contextMenu.entryId = delegateRoot.entryId
                                contextMenu.popup()
                            }
                            return
                        }
                        if (mouse.button === Qt.LeftButton) {
                            // 单击是“打开/定位素材本体”；插入引用只通过拖拽或右键菜单。
                            root.openAsset(delegateRoot.rowKind,
                                           delegateRoot.assetId,
                                           delegateRoot.title,
                                           delegateRoot.scopeJson,
                                           delegateRoot.targetJson)
                        } else if (mouse.button === Qt.RightButton) {
                            contextMenu.rowKind = delegateRoot.rowKind
                            contextMenu.assetId = delegateRoot.assetId
                            contextMenu.assetTitle = delegateRoot.title
                            contextMenu.targetJson = delegateRoot.targetJson
                            contextMenu.scopeJson = delegateRoot.scopeJson
                            contextMenu.entryId = delegateRoot.entryId
                            contextMenu.folderId = ""
                            contextMenu.popup()
                        }
                    }

                    onDoubleClicked: {
                        if (delegateRoot.rowKind !== "folder") {
                            root.openAsset(delegateRoot.rowKind,
                                           delegateRoot.assetId,
                                           delegateRoot.title,
                                           delegateRoot.scopeJson,
                                           delegateRoot.targetJson)
                        }
                    }
                }
            }
        }

        Label {
            visible: libraryList.count === 0
            Layout.fillWidth: true
            Layout.leftMargin: 12
            Layout.bottomMargin: 4
            text: root.emptyText
            font.pixelSize: 11
            opacity: 0.55
            color: Kirigami.Theme.textColor
        }

        Item {
            visible: libraryList.count === 0
            Layout.fillHeight: true
        }
    }

    DropArea {
        anchors.fill: parent
        keys: ["application/x-sujian-starmap-asset"]
        onDropped: function(drop) {
            if (!root.starmapBackendRef || root.scopeJson === "")
                return
            var payload = drop.source ? drop.source.starmapAssetPayload : null
            if (!payload || !payload.entryId || !payload.scopeJson)
                return
            var targetFolderId = ""
            var local = libraryList.mapFromItem(root, drop.x, drop.y)
            var rowIndex = libraryList.indexAt(local.x, local.y)
            if (rowIndex >= 0) {
                var modelIndex = libraryModel.index(rowIndex, 0)
                if (String(libraryModel.data(modelIndex, 302) || "") === "folder")
                    targetFolderId = String(libraryModel.data(modelIndex, 305) || "")
            }
            // 同库拖放只用于移入/移出文件夹；跨库拖放同时改变归属 scope。
            if (payload.scopeJson === root.scopeJson && targetFolderId === "")
                return
            if (!root.envelopeData(root.starmapBackendRef.move_starmap_library_entry_json(
                        String(payload.entryId), root.scopeJson, targetFolderId)))
                return
            drop.accept(Qt.MoveAction)
            root.reload()
            root.libraryChanged()
        }
    }

    Menu {
        id: contextMenu
        property string rowKind: ""
        property string assetId: ""
        property string assetTitle: ""
        property string targetJson: ""
        property string scopeJson: ""
        property string entryId: ""
        property string folderId: ""

        MenuItem {
            text: qsTr("新建子文件夹")
            visible: contextMenu.rowKind === "folder"
            onTriggered: {
                root.newFolderParentId = contextMenu.folderId
                newFolderDialog.open()
            }
        }
        MenuItem {
            text: qsTr("插入当前画布")
            visible: contextMenu.rowKind !== "folder"
            onTriggered: root.assetActivated(contextMenu.rowKind,
                                              contextMenu.assetId,
                                              contextMenu.assetTitle,
                                              contextMenu.scopeJson,
                                              contextMenu.targetJson)
        }
        MenuItem {
            text: qsTr("复制")
            visible: contextMenu.rowKind !== "folder"
            onTriggered: root.copyRequested(contextMenu.targetJson,
                                            contextMenu.scopeJson,
                                            contextMenu.assetTitle)
        }
        MenuItem {
            text: root.otherScopeJson === "" ? qsTr("移动归属")
                                             : qsTr("移动到另一素材库")
            visible: contextMenu.rowKind !== "folder"
            enabled: root.otherScopeJson !== ""
                     && contextMenu.targetJson !== ""
            onTriggered: {
                if (!root.starmapBackendRef || root.otherScopeJson === "")
                    return
                root.starmapBackendRef.move_starmap_library_entry_json(
                            contextMenu.entryId, root.otherScopeJson, "")
                root.reload()
                root.libraryChanged()
            }
        }
        MenuItem {
            text: qsTr("查看全部引用")
            visible: contextMenu.rowKind !== "folder"
            onTriggered: root.showReferences(contextMenu.targetJson, contextMenu.assetTitle)
        }
        MenuSeparator {
            visible: contextMenu.rowKind !== "folder"
        }
        MenuItem {
            text: qsTr("删除素材本体")
            visible: contextMenu.rowKind !== "folder"
            onTriggered: root.removeAsset(contextMenu.targetJson, contextMenu.assetTitle)
        }
    }

    Dialog {
        id: newFolderDialog
        title: qsTr("新建文件夹")
        modal: true
        anchors.centerIn: Overlay.overlay
        standardButtons: Dialog.Ok | Dialog.Cancel
        onAccepted: {
            if (!root.starmapBackendRef)
                return
            root.starmapBackendRef.create_starmap_library_folder_json(
                        root.scopeJson, root.newFolderParentId, nameField.text)
            nameField.text = ""
            root.newFolderParentId = ""
            root.reload()
        }
        TextField {
            id: nameField
            placeholderText: qsTr("文件夹名称")
        }
    }

    Dialog {
        id: referencesDialog
        property string referenceTitle: ""
        property var references: []
        title: referenceTitle
        modal: true
        anchors.centerIn: Overlay.overlay
        standardButtons: Dialog.Close
        width: Math.min(520, Overlay.overlay ? Overlay.overlay.width - 48 : 520)
        contentItem: ListView {
            implicitHeight: Math.max(60, contentHeight)
            clip: true
            model: referencesDialog.references
            footer: Label {
                visible: referencesDialog.references.length === 0
                width: ListView.view ? ListView.view.width : 0
                text: qsTr("没有画布引用")
                wrapMode: Text.Wrap
            }
            delegate: ItemDelegate {
                width: ListView.view.width
                text: modelData.caption
                ToolTip.visible: hovered
                ToolTip.text: text
                onClicked: root.referenceJumpRequested(modelData.reference)
            }
        }
    }

    Dialog {
        id: messageDialog
        property string text: ""
        modal: true
        anchors.centerIn: Overlay.overlay
        standardButtons: Dialog.Close
        Label {
            text: messageDialog.text
            wrapMode: Text.Wrap
        }
    }
}
