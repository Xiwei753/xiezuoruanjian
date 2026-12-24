// Both Hub pages use the same left-aligned, virtualized portrait-card shelf.
import QtQuick
import QtQuick.Controls
import org.kde.kirigami as Kirigami

Item {
    id: root
    clip: true
    property alias model: grid.model
    property alias delegate: grid.delegate

    property var itemIds: []
    property var selectedIds: []
    property string anchorId: ""
    // 当前选中对象在 Core 返回的引用对端；封面只在命中时加描边。
    property var referenceNeighborRefs: []
    signal deleteRequested(var ids)

    function select(id, modifiers) {
        const index = itemIds.indexOf(id)
        if (index < 0)
            return
        if (modifiers & Qt.ShiftModifier) {
            const anchorIndex = itemIds.indexOf(anchorId)
            if (anchorIndex >= 0) {
                selectedIds = itemIds.slice(Math.min(anchorIndex, index), Math.max(anchorIndex, index) + 1)
                return
            }
        }
        if (modifiers & Qt.ControlModifier) {
            selectedIds = selectedIds.includes(id)
                ? selectedIds.filter(selected => selected !== id) : selectedIds.concat([id])
        } else {
            selectedIds = [id]
        }
        anchorId = id
    }

    // 每张卡的 delegate 都会查询引用高亮；把引用对端按 kind 预先建表，
    // 避免每张卡、每次刷新都线性扫一遍邻居列表。
    readonly property var _referenceLookup: {
        var lookup = {}
        var neighbors = root.referenceNeighborRefs || []
        for (var i = 0; i < neighbors.length; ++i) {
            var row = neighbors[i]
            var ref = row && row.reference ? row.reference : row
            if (!ref) continue
            var kind = String(ref.kind || "")
            var id = ""
            if (kind === "starMap") {
                id = String(ref.objectId || "")
            } else if (kind === "nodeInstance" || kind === "embedInstance"
                    || kind === "nodeAsset" || kind === "starMapNode"
                    || kind === "starMapEmbed") {
                kind = "starMap"
                id = String(ref.starmapId || "")
            } else {
                id = String(ref.objectId || "")
            }
            if (kind === "" || id === "") continue
            var map = lookup[kind]
            if (!map) {
                map = {}
                lookup[kind] = map
            }
            map[id] = true
        }
        return lookup
    }

    function isReferenceHighlighted(kind, id) {
        var map = root._referenceLookup[String(kind || "")]
        return !!map && map[String(id)] === true
    }

    function selectedAnchorRect() {
        if (selectedIds.length === 0) return null
        var index = itemIds.indexOf(selectedIds[selectedIds.length - 1])
        if (index < 0) return null
        var item = grid.itemAtIndex(index)
        if (!item) return null
        var point = item.mapToItem(root, 0, 0)
        return { x: point.x, y: point.y, width: item.width, height: item.height }
    }

    function deleteSelection() {
        const ids = itemIds.filter(id => selectedIds.includes(id))
        if (ids.length)
            deleteRequested(ids)
    }

    onItemIdsChanged: {
        const retained = selectedIds.filter(id => itemIds.includes(id))
        if (retained.length !== selectedIds.length)
            selectedIds = retained
        if (!itemIds.includes(anchorId))
            anchorId = ""
    }

    // 整体往右下留出额外呼吸位，避免首行/首列卡片贴边被裁。
    readonly property int contentShift: Kirigami.Units.largeSpacing
    readonly property int pagePadding: Math.min(Kirigami.Units.largeSpacing * 2,
                                                Math.floor(width / 10)) + contentShift
    readonly property int cardWidth: Math.max(0, Math.min(216, Math.floor(width) - 2 * pagePadding))
    readonly property int cardHeight: Math.max(248, Math.round(cardWidth * 4 / 3))
    readonly property int gap: Kirigami.Units.largeSpacing

    GridView {
        id: grid
        objectName: "hubCoverGrid"
        anchors.fill: parent
        anchors.leftMargin: root.pagePadding
        anchors.topMargin: root.pagePadding
        // A cell includes a trailing gap, but the shelf's last visible card does not.
        anchors.rightMargin: root.pagePadding - root.gap
        anchors.bottomMargin: root.pagePadding - root.gap
        cellWidth: root.cardWidth + root.gap
        cellHeight: root.cardHeight + root.gap
        // 裁剪放在整个书架边界；网格视口本身不裁切，避免悬停放大紧贴
        // 视口边缘的首行/首列卡片被一圈透明遮罩切掉。
        clip: false
        reuseItems: true
        boundsBehavior: Flickable.StopAtBounds
        // Keep mouse drags available to star-map cards; wheel and touch still scroll.
        acceptedButtons: Qt.NoButton

        ScrollBar.vertical: ScrollBar {}
    }
}
