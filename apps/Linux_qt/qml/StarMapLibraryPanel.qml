// =============================================================================
// StarMapLibraryPanel.qml — 全局 / 当前作品素材库
// =============================================================================
//
// 层级：Linux_qt UI 层
// 职责：显示一个 scope 的素材库目录。单击选中，双击或按回车定位，拖到画布插入引用。
//   右键复制、移动归属、查看全部引用或删除素材。
//
// 边界：归属、复制与删除语义全部由 Core 决定；此文件只发请求并刷新目录。
// =============================================================================

import QtQuick
import Sujian 1.0
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Rectangle {
    id: root

    // 本组件没有消费设计 token 的地方（字号仍是既有裸值 10/11/12），
    // 因此不声明 dt，调用方也不需要再传。
    property var starmapBackendRef: null
    property var annotationBackendRef: null
    property string scopeJson: "{\"kind\":\"global\"}"
    property var workspaceGeneration: 0
    property string otherScopeJson: ""
    property string header: qsTr("素材库")
    // Issue #1072：模型由调用方按作用域传入（全局库 / 作品库各一个实例）。
    required property var libraryModel
    property string emptyText: qsTr("暂无素材")
    property string newFolderParentId: ""
    // 用目录条目 ID 选中，不把易变的行号或 ListView delegate 当成身份。
    property var selectedEntryIds: []
    property string selectionAnchorId: ""
    property string selectionCursorId: ""
    property var deleteBatch: null
    property int visibleRowsRevision: 0

    signal openAsset(string kind, string assetId, string title, string scopeJson, string targetJson)
    signal assetActivated(string kind, string assetId, string title, string scopeJson, string targetJson)
    signal copyRequested(string targetJson, string scopeJson, string title)
    signal referenceJumpRequested(var reference)
    signal referenceTargetActivated(var target)
    signal libraryChanged()

    function logDelete(phase, fields) {
        if (root.starmapBackendRef && root.starmapBackendRef.record_interaction)
            root.starmapBackendRef.record_interaction("library_delete_" + phase, "", "",
                                                      "", "", JSON.stringify(fields))
    }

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

    readonly property string referenceQuery: {
        // 显式依赖选区与模型刷新，避免模型变化后仍用旧引用身份。
        if (root.selectedEntryIds.length === 0) return "[]"
        return root.visibleRowsRevision >= 0
            ? JSON.stringify(root.selectedReferenceRefs()) : "[]"
    }
    readonly property var referenceNeighborRefs: referenceOverlay.rows.map(function(row) {
        return row.reference
    })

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

    onScopeJsonChanged: {
        clearSelection()
        reload()
    }
    onStarmapBackendRefChanged: {
        clearSelection()
        reload()
    }
    onLibraryModelChanged: clearSelection()
    onWorkspaceGenerationChanged: clearSelection()
    onVisibleChanged: {
        if (!visible)
            clearSelection()
    }

    function clearSelection() {
        selectedEntryIds = []
        selectionAnchorId = ""
        selectionCursorId = ""
        // 菜单缓存旧条目的身份，不能跨素材库或工作区继续操作。
        contextMenu.close()
        deleteDialog.close()
        if (deleteBatch !== null) {
            deleteNext.stop()
            finishDelete(deleteBatch, false)
        }
    }

    function assetAt(row) {
        const modelIndex = libraryModel.index(row, 0)
        // StarmapLibraryModel::ROLE_*，只处理当前模型中可见的素材行。
        const id = String(libraryModel.data(modelIndex, 304) || "")
        const scope = String(libraryModel.data(modelIndex, 306) || "")
        const target = String(libraryModel.data(modelIndex, 307) || "")
        if (!id || scope !== root.scopeJson || !target)
            return null
        return { entryId: id, title: String(libraryModel.data(modelIndex, 300) || ""),
                 targetJson: target, kind: libraryModel.data(modelIndex, 302),
                 assetId: String(libraryModel.data(modelIndex, 303) || "") }
    }

    function visibleAssets() {
        const assets = []
        for (let i = 0; i < libraryList.count; ++i) {
            const asset = root.assetAt(i)
            if (asset !== null) {
                asset.row = i
                assets.push(asset)
            }
        }
        return assets
    }

    function reconcileSelection() {
        if (selectedEntryIds.length === 0 && !selectionAnchorId && !selectionCursorId)
            return
        const present = new Set(visibleAssets().map(asset => asset.entryId))
        const remaining = selectedEntryIds.filter(id => present.has(id))
        if (remaining.length !== selectedEntryIds.length)
            selectedEntryIds = remaining
        if (!present.has(selectionAnchorId))
            selectionAnchorId = ""
        if (!present.has(selectionCursorId))
            selectionCursorId = ""
    }

    Connections {
        target: libraryModel
        function onModelReset() { root.libraryRowsChanged() }
        function onRowsRemoved() { root.libraryRowsChanged() }
        function onRowsInserted() { root.libraryRowsChanged() }
        function onDataChanged() { root.libraryRowsChanged() }
    }

    function libraryRowsChanged() {
        visibleRowsRevision += 1
        Qt.callLater(root.reconcileSelection)
    }

    function scopeProjectId() {
        try {
            var scope = JSON.parse(String(root.scopeJson || "{}"))
            if (scope && scope.kind === "project" && scope.projectId)
                return String(scope.projectId)
        } catch (e) {}
        return ""
    }

    function referenceRefForAsset(asset) {
        if (!asset || !asset.targetJson || !asset.assetId) return null
        var target = null
        try { target = JSON.parse(String(asset.targetJson)) } catch (e) {}
        if (!target) return null
        var kind = String(target.kind || "")
        var projectId = root.scopeProjectId()
        if (kind === "node")
            return { kind: "nodeAsset", projectId: projectId || null,
                objectId: String(asset.assetId) }
        if (kind === "starMap" || kind === "starmap")
            return { kind: "starMap", projectId: projectId || null,
                objectId: String(asset.assetId) }
        return null
    }

    function selectedReferenceRefs() {
        var rows = visibleAssets()
        var refs = []
        var seen = ({})
        for (var i = 0; i < rows.length; ++i) {
            if (!root.selectedEntryIds.includes(rows[i].entryId)) continue
            var ref = root.referenceRefForAsset(rows[i])
            if (!ref) continue
            var key = JSON.stringify(ref)
            if (seen[key]) continue
            seen[key] = true
            refs.push(ref)
        }
        return refs
    }

    function selectedAnchorRect() {
        var rows = visibleAssets()
        var selectedRow = null
        for (var i = rows.length - 1; i >= 0; --i) {
            if (root.selectedEntryIds.includes(rows[i].entryId)) {
                selectedRow = rows[i]
                break
            }
        }
        if (!selectedRow) return null
        var item = libraryList.itemAtIndex(selectedRow.row)
        if (!item) return null
        var point = item.mapToItem(root, 0, 0)
        return { x: point.x, y: point.y, width: item.width, height: item.height }
    }

    function isReferenceAsset(rowKind, assetId) {
        var kind = rowKind === "starmap" ? "starMap" : "nodeAsset"
        var neighbors = root.referenceNeighborRefs || []
        for (var i = 0; i < neighbors.length; ++i) {
            var row = neighbors[i]
            var ref = row && row.reference ? row.reference : row
            if (!ref || ref.kind !== kind) continue
            if (String(ref.objectId) === String(assetId))
                return true
        }
        return false
    }

    function selectAsset(asset, modifiers, assets) {
        const id = asset.entryId
        if (modifiers & Qt.ShiftModifier) {
            const rows = assets || visibleAssets()
            const current = rows.findIndex(row => row.entryId === id)
            const anchor = rows.findIndex(row => row.entryId === selectionAnchorId)
            if (anchor >= 0 && current >= 0) {
                selectedEntryIds = rows.slice(Math.min(anchor, current), Math.max(anchor, current) + 1)
                                      .map(row => row.entryId)
            } else {
                selectionAnchorId = id
                selectedEntryIds = [id]
            }
        } else {
            selectionAnchorId = id
            if (modifiers & Qt.ControlModifier) {
                selectedEntryIds = selectedEntryIds.includes(id)
                    ? selectedEntryIds.filter(item => item !== id)
                    : selectedEntryIds.concat(id)
            } else {
                selectedEntryIds = [id]
            }
        }
        selectionCursorId = id
    }

    function moveSelection(direction, modifiers) {
        const rows = visibleAssets()
        if (rows.length === 0)
            return false
        const cursor = rows.findIndex(asset => asset.entryId === selectionCursorId)
        const next = cursor < 0 ? (direction > 0 ? 0 : rows.length - 1)
                   : Math.max(0, Math.min(rows.length - 1, cursor + direction))
        const asset = rows[next]
        selectAsset(asset, modifiers & Qt.ShiftModifier, rows)
        libraryList.positionViewAtIndex(asset.row, ListView.Contain)
        return true
    }

    function openSelectedAsset() {
        if (selectedEntryIds.length !== 1)
            return false
        const asset = visibleAssets().find(row => row.entryId === selectedEntryIds[0])
        if (!asset)
            return false
        const index = libraryModel.index(asset.row, 0)
        root.openAsset(String(libraryModel.data(index, 302)),
                       String(libraryModel.data(index, 303)),
                       asset.title, root.scopeJson, asset.targetJson)
        return true
    }

    function toggleFolder(folderId) {
        libraryModel.toggle_folder(folderId)
        reconcileSelection()
    }

    function envelopeData(raw) {
        try {
            var value = JSON.parse(String(raw || "{}"))
            if (value && value.success === true)
                return value.data
        } catch (e) {
        }
        return null
    }

    function envelopeErrorCode(raw) {
        try {
            const value = JSON.parse(String(raw || "{}"))
            return value.success === true ? "" : String(value.errorCode || "INVALID_RESULT")
        } catch (e) {
            return "INVALID_RESULT"
        }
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

    function requestDelete(entryIds) {
        if (!root.starmapBackendRef || !root.visible || root.deleteBatch !== null)
            return
        const ids = new Set(entryIds)
        const assets = visibleAssets().filter(asset => ids.has(asset.entryId))
        if (assets.length === 0)
            return
        deleteDialog.assets = assets
        deleteDialog.scope = root.scopeJson
        deleteDialog.open()
    }

    function deleteConfirmed(assets, scope) {
        if (!root.starmapBackendRef || root.scopeJson !== scope || !root.visible
                || root.deleteBatch !== null)
            return
        // 删除只撤销素材登记：本体与画布引用保持共享，不再通知工作区重载。
        root.logDelete("confirmed", { count: assets.length })
        root.deleteBatch = { assets: assets, total: assets.length,
                             scope: scope, backend: root.starmapBackendRef, revision: -1,
                             visible: null, index: 0, removed: new Set(),
                             failures: [] }
        deleteNext.start()
    }

    function processDeleteNext() {
        const batch = root.deleteBatch
        if (!batch)
            return
        if (root.scopeJson !== batch.scope || !root.visible || root.starmapBackendRef !== batch.backend) {
            root.finishDelete(batch, false)
            return
        }
        if (batch.revision !== visibleRowsRevision) {
            batch.visible = new Map(visibleAssets().map(asset => [asset.entryId, asset.targetJson]))
            batch.revision = visibleRowsRevision
        }
        const asset = batch.assets[batch.index++]
        if (batch.visible.get(asset.entryId) !== asset.targetJson) {
            batch.failures.push(qsTr("%1：已不在当前列表").arg(asset.title))
        } else {
            // Core 只写归属 tombstone：节点与星图本体、画布引用都保持不变。
            const response = batch.backend.release_starmap_library_asset_json(asset.targetJson)
            const ok = root.envelopeData(response) === true
            root.logDelete("result", { kind: asset.kind, success: ok,
                                       errorCode: root.envelopeErrorCode(response) })
            if (ok) {
                batch.removed.add(asset.entryId)
            } else
                batch.failures.push(qsTr("%1：删除失败").arg(asset.title))
        }
        if (batch.index === batch.assets.length)
            root.finishDelete(batch, true)
        else
            deleteNext.start()
    }

    function finishDelete(batch, showFailures) {
        root.deleteBatch = null
        if (batch.removed.size > 0) {
            if (root.scopeJson === batch.scope)
                selectedEntryIds = selectedEntryIds.filter(id => !batch.removed.has(id))
            // 工作区统一刷新两个库，批量操作成功后只通知一次。
            root.libraryChanged()
            reconcileSelection()
            root.logDelete("refresh", { removed: batch.removed.size })
        }
        if (showFailures && batch.failures.length > 0)
            root.showLibraryError(qsTr("已删除 %1 项，保留 %2 项：\n%3")
                                  .arg(batch.removed.size).arg(batch.failures.length)
                                  .arg(batch.failures.join("\n")))
    }

    // 删除按项归还事件循环，避免大库一次卡住界面。
    Timer {
        id: deleteNext
        interval: 1
        onTriggered: root.processDeleteNext()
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
                text: qsTr("删除所选 (%1)").arg(root.selectedEntryIds.length)
                visible: root.selectedEntryIds.length > 1
                enabled: root.deleteBatch === null
                palette.buttonText: Kirigami.Theme.negativeTextColor
                onClicked: root.requestDelete(root.selectedEntryIds)
            }
            ToolButton {
                text: "+"
                enabled: root.deleteBatch === null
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
            objectName: "libraryList"
            keyNavigationEnabled: false
            enabled: root.deleteBatch === null
            Keys.onUpPressed: function(event) {
                event.accepted = root.moveSelection(-1, event.modifiers)
            }
            Keys.onDownPressed: function(event) {
                event.accepted = root.moveSelection(1, event.modifiers)
            }
            Keys.onReturnPressed: function(event) { event.accepted = root.openSelectedAsset() }
            Keys.onEnterPressed: function(event) { event.accepted = root.openSelectedAsset() }
            Keys.onDeletePressed: function(event) {
                event.accepted = root.selectedEntryIds.length > 0
                if (event.accepted)
                    root.requestDelete(root.selectedEntryIds)
            }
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

                readonly property bool selected: rowKind !== "folder"
                                                  && root.selectedEntryIds.includes(entryId)
                readonly property bool referenceHighlighted: rowKind !== "folder"
                    && root.isReferenceAsset(rowKind, assetId)

                width: ListView.view.width
                height: 26
                color: selected ? Kirigami.Theme.highlightColor
                       : dragArea.containsMouse ? Kirigami.Theme.hoverColor : "transparent"
                border.color: Kirigami.Theme.highlightColor
                border.width: referenceHighlighted ? 2 : 0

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
                        onClicked: root.toggleFolder(delegateRoot.folderId)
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
                        color: delegateRoot.selected ? Kirigami.Theme.highlightedTextColor
                               : Kirigami.Theme.textColor
                    }
                    Label {
                        visible: delegateRoot.subtitle !== ""
                        text: delegateRoot.subtitle
                        font.pixelSize: 10
                        opacity: 0.55
                        color: delegateRoot.selected ? Kirigami.Theme.highlightedTextColor
                               : Kirigami.Theme.textColor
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
                        libraryList.forceActiveFocus()
                        if (delegateRoot.rowKind === "folder"
                                || mouse.button !== Qt.LeftButton
                                || (mouse.modifiers & (Qt.ControlModifier | Qt.ShiftModifier)))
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
                            if (mouse.button === Qt.LeftButton
                                    && !(mouse.modifiers & (Qt.ControlModifier | Qt.ShiftModifier))) {
                                root.toggleFolder(delegateRoot.folderId)
                            } else if (mouse.button === Qt.RightButton) {
                                contextMenu.entryIds = []
                                contextMenu.rowKind = "folder"
                                contextMenu.folderId = delegateRoot.folderId
                                contextMenu.entryId = delegateRoot.entryId
                                contextMenu.popup()
                            }
                            return
                        }
                        if (mouse.button === Qt.LeftButton) {
                            root.selectAsset({ entryId: delegateRoot.entryId }, mouse.modifiers)
                        } else if (mouse.button === Qt.RightButton) {
                            root.reconcileSelection()
                            if (!root.selectedEntryIds.includes(delegateRoot.entryId))
                                root.selectAsset({ entryId: delegateRoot.entryId }, Qt.NoModifier)
                            contextMenu.entryIds = root.selectedEntryIds.slice()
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

                    onDoubleClicked: function(mouse) {
                        if (delegateRoot.rowKind !== "folder"
                                && !(mouse.modifiers & (Qt.ControlModifier | Qt.ShiftModifier))) {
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

    MotionMenu {
        id: contextMenu
        property var entryIds: []
        readonly property bool singleAsset: rowKind !== "folder" && entryIds.length === 1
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
            visible: contextMenu.singleAsset
            onTriggered: root.assetActivated(contextMenu.rowKind,
                                              contextMenu.assetId,
                                              contextMenu.assetTitle,
                                              contextMenu.scopeJson,
                                              contextMenu.targetJson)
        }
        MenuItem {
            text: qsTr("复制")
            visible: contextMenu.singleAsset
            onTriggered: root.copyRequested(contextMenu.targetJson,
                                            contextMenu.scopeJson,
                                            contextMenu.assetTitle)
        }
        MenuItem {
            text: root.otherScopeJson === "" ? qsTr("移动归属")
                                             : qsTr("移动到另一素材库")
            visible: contextMenu.singleAsset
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
            visible: contextMenu.singleAsset
            onTriggered: root.showReferences(contextMenu.targetJson, contextMenu.assetTitle)
        }
        MenuSeparator {
            visible: contextMenu.singleAsset
        }
        MenuItem {
            id: deleteMenuItem
            objectName: "deleteLibraryAssetsMenuItem"
            text: contextMenu.entryIds.length > 1
                  ? qsTr("删除所选素材 (%1)").arg(contextMenu.entryIds.length)
                  : qsTr("删除素材")
            visible: contextMenu.entryIds.length > 0
            palette.text: Kirigami.Theme.negativeTextColor
            palette.highlightedText: Kirigami.Theme.negativeTextColor
            background: Rectangle {
                implicitHeight: 24
                radius: Kirigami.Units.cornerRadius
                color: Qt.alpha(Kirigami.Theme.negativeTextColor, 0.10)
                visible: deleteMenuItem.hovered || deleteMenuItem.highlighted || deleteMenuItem.down
            }
            onTriggered: root.requestDelete(contextMenu.entryIds)
        }
    }

    MotionDialog {
        id: deleteDialog
        objectName: "deleteLibraryAssetsDialog"
        property var assets: []
        property string scope: ""
        title: qsTr("从素材库移除")
        modal: true
        anchors.centerIn: Overlay.overlay
        width: Math.min(440, Overlay.overlay ? Overlay.overlay.width - 48 : 440)
        readonly property bool singleStarMap: assets.length === 1
            && String(assets[0].kind || "") === "starmap"
        onAccepted: root.deleteConfirmed(assets, scope)
        contentItem: Label {
            text: {
                if (deleteDialog.singleStarMap)
                    return qsTr("从素材库移除「%1」？星图本身和已有入口都会保留。")
                        .arg(deleteDialog.assets[0].title)
                if (deleteDialog.assets.length === 1)
                    return qsTr("从素材库移除「%1」？画布中的引用会保留并继续共享。")
                        .arg(deleteDialog.assets[0].title)
                return qsTr("从素材库移除所选 %1 项素材？画布中的引用会保留并继续共享。")
                    .arg(deleteDialog.assets.length)
            }
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
        }
        footer: DialogButtonBox {
            standardButtons: DialogButtonBox.Cancel
            Button {
                objectName: "confirmDeleteLibraryAssets"
                text: qsTr("删除")
                palette.buttonText: Kirigami.Theme.negativeTextColor
                DialogButtonBox.buttonRole: DialogButtonBox.DestructiveRole
                onClicked: deleteDialog.accept()
            }
        }
    }

    MotionDialog {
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
            selectionColor: "transparent"
            selectedTextColor: color
            id: nameField
            placeholderText: qsTr("文件夹名称")
            RoundedTextSelection {
                target: parent
            }
        }
    }

    MotionDialog {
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

    MotionDialog {
        id: messageDialog
        property string text: ""
        modal: true
        anchors.centerIn: Overlay.overlay
        standardButtons: Dialog.Close
        width: Math.min(480, Overlay.overlay ? Overlay.overlay.width - 48 : 480)
        contentItem: ScrollView {
            implicitHeight: Math.min(messageBody.implicitHeight + 8,
                                     Overlay.overlay ? Overlay.overlay.height / 2 : 320)
            contentWidth: availableWidth
            Label {
                id: messageBody
                width: parent.width
                text: messageDialog.text
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
            }
        }
    }
    ReferenceOverlay {
        id: referenceOverlay
        anchors.fill: parent
        z: 20
        annotationBackendRef: root.annotationBackendRef
        query: root.referenceQuery
        anchorRect: root.selectedAnchorRect()
        drawingAllowed: root.visible && root.selectedEntryIds.length > 0
        onTargetActivated: function(target) {
            root.referenceTargetActivated(target)
        }
    }

}
