// =============================================================================
// StarMapNavigationTree.qml — 星图层级导航树
// =============================================================================
//
// 层级：Linux_qt UI 层
// 职责：星图工作区左侧的唯一层级导航。Issue #1048 起不再使用
//   TreeView + TreeViewDelegate：Rust 侧 `starmapTreeBackend`（普通 CXX-Qt
//   QObject）通过 visible_rows_json() 输出按展开状态深度优先展开的扁平行快照，
//   本文件用 ListView + 手绘 StarMapTreeRow 渲染静态行；模型实例由
//   main.qml → StarMapWorkspace 逐层传入，本组件不再实例化 QML 模型类型。
//
// 身份：树行不是“文件系统目录”，而是 rootStarmapId + 完整 route segments。
//   展开路径用 routeKey；节点和入口用 objectKey 区分并定位。
//   同一个子星图通过不同 Embed / Portal 到达时拥有不同 routeKey，必须分别选中。
//
// 根与选中（Issue #1057）：
//   - 目录根跟随 Canvas 当前 route 根；换根时 syncRoute 先收起旧展开键、
//     重建新根目录，再展开新根下的活动路径，避免先展开后被二次清空；
//   - 普通节点行只有 objectKey 精确匹配才高亮，绝不靠与所在画布共享的
//     routeKey 命中；路由定位也只认非普通节点行；
//   - Workspace 的根绑定与 routeChanged 谁先到达都不会重复清空活动路径。
//
// 交互：
//   - 单击根行：返回根画布；
//   - 单击节点、子星图或传送门：在对象所在的画布选中并居中；
//   - 展开箭头：只有 Embed / Portal 行可展开，第一次展开时才加载下一层；
//   - 右键行：登记为当前作品 / 全局素材、重命名、删除，交给 Workspace
//     复用 starmapBackend 的方法；普通画布内容不自动成为素材；
//   - 顶部 +：在当前画布新建节点或子星图，不再创建独立根星图。
//   - 目录行本身不可拖动；滚轮只滚动 ListView，不改变任何行的几何或排序。
// =============================================================================

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "StarMapNodeTemplates.js" as NodeTemplates
import org.kde.kirigami as Kirigami

Rectangle {
    id: root
    objectName: "starMapNavigationTree"

    required property var dt
    property var starmapBackendRef: null
    // 显式登记素材时才给出的目标作品库；空字符串表示当前图没有作品归属，
    // 右键菜单只保留全局素材库入口。
    property string libraryProjectScopeJson: ""

    // Workspace 根绑定：只负责触发首次加载与换根提示；目录实际根以 Canvas
    // 当前 route 根（currentRootStarmapId）为准，见 Issue #1057。
    property string workspaceRootStarmapId: ""

    // Canvas 当前路由；由 Workspace 在进入 / 退出子星图时同步。
    property string currentRootStarmapId: ""
    property string currentSegmentsJson: "[]"
    property string currentRouteKey: ""
    // 选中身份来自画布；对象所在分支收起时仍可高亮当前画布。
    property string selectedObjectKey: ""
    readonly property string currentObjectKey: selectedObjectKey !== ""
        && rowIndexForObjectKey(selectedObjectKey) >= 0 ? selectedObjectKey : ""
    property var contextRow: null
    // 已经成功建出根行的根 ID；用于区分“首次/换根”与同一根普通刷新。
    property string loadedRootStarmapId: ""
    // 模型按展开状态输出的扁平行快照。
    property var unfilteredRows: []
    readonly property var nodeKinds: NodeTemplates.options()
    readonly property var availableNodeKinds: NodeTemplates.availableOptions(unfilteredRows, nodeKinds)
    readonly property var filterOptions: [{ kind: "", label: qsTr("全部节点") }].concat(availableNodeKinds)
    property string selectedNodeKind: ""
    readonly property int nodeKindFilterIndex: Math.max(0,
        filterOptions.findIndex(option => option.kind === selectedNodeKind))
    readonly property var rows: NodeTemplates.filterRows(unfilteredRows, filterOptions[nodeKindFilterIndex].kind)

    // 行变化可能使原来的类型消失；回到“全部”，不要留下空目录或错选其它类型。
    onAvailableNodeKindsChanged: {
        if (selectedNodeKind !== "" && !availableNodeKinds.some(option => option.kind === selectedNodeKind))
            selectedNodeKind = ""
    }

    // 读取当前根失败时的真实错误；成功刷新会清空。
    property string loadError: ""

    Connections {
        target: treeBackendRef
        function onLoad_failed(message) {
            root.loadError = String(message || qsTr("星图读取失败"))
        }
    }

    signal beforeTreeSnapshot()
    signal routeActivated(string rootStarmapId, string segmentsJson, string routeKey)
    signal objectActivated(string rootStarmapId, string segmentsJson,
                           string kind, string objectId, string objectKey)
    signal createObjectRequested(string mode)
    signal renameRequested(var rowInfo)
    signal deleteRequested(var rowInfo)
    // 右键目录行显式登记素材；scopeJson 由工作区决定，避免目录自己猜归属。
    signal registerAssetRequested(var rowInfo, string scopeJson)

    color: Kirigami.Theme.alternateBackgroundColor

    // Issue #1072：模型由 Rust 侧注入并显式传入，不再在 QML 里实例化。
    required property var treeBackendRef
    property var starmapTreeModel: treeBackendRef

    function rowInfoOf(model) {
        if (!model)
            return null
        return {
            title: String(model.title || ""),
            starmapId: String(model.starmapId || ""),
            rootStarmapId: String(model.rootStarmapId || ""),
            routeSegments: String(model.routeSegments || "[]"),
            routeKey: String(model.routeKey || ""),
            objectKey: String(model.objectKey || ""),
            objectId: String(model.objectId || ""),
            assetId: String(model.assetId || ""),
            rowKind: String(model.rowKind || "root"),
            parentStarmapId: String(model.parentStarmapId || ""),
            instanceId: String(model.instanceId || ""),
            nodeId: String(model.nodeId || ""),
            revision: Number(model.revision || 0),
            depth: Number(model.depth || 0)
        }
    }

    function expandedRouteKeys() {
        var keys = []
        if (!starmapTreeModel)
            return keys
        try {
            var parsed = JSON.parse(String(starmapTreeModel.expanded_keys_json() || "[]"))
            if (Array.isArray(parsed))
                keys = parsed.map(function(key) { return String(key) })
        } catch (e) {
            keys = []
        }
        return keys
    }

    function reloadRows() {
        // 模型每次刷新会替换整份行快照，键盘焦点仍应留在同一个对象。
        const keyboardRow = treeList.activeFocus ? rows[treeList.currentIndex] : null
        if (!starmapTreeModel) {
            unfilteredRows = []
            return
        }
        try {
            var parsed = JSON.parse(String(starmapTreeModel.visible_rows_json() || "[]"))
            unfilteredRows = Array.isArray(parsed) ? parsed : []
        } catch (e) {
            unfilteredRows = []
        }
        if (keyboardRow) {
            const index = rowIndexForObjectKey(keyboardRow.objectKey)
            if (index >= 0)
                treeList.currentIndex = index
        }
    }

    // Issue #1057：普通节点行与所在画布共享 routeKey，不能作为路由定位目标。
    function rowIndexForKey(routeKey) {
        for (var i = 0; i < rows.length; ++i)
            if (String(rows[i].rowKind || "") !== "node"
                    && String(rows[i].routeKey || "") === String(routeKey))
                return i
        return -1
    }

    function rowIndexForObjectKey(objectKey) {
        for (var i = 0; i < rows.length; ++i)
            if (String(rows[i].objectKey || "") === String(objectKey))
                return i
        return -1
    }

    // 当前 route 的根及每一级祖先 routeKey。
    function routeKeysForPath(rootStarmapId, segmentsJson) {
        var keys = []
        if (!rootStarmapId)
            return keys
        keys.push(String(rootStarmapId) + "|")
        var segments = []
        try {
            segments = JSON.parse(String(segmentsJson || "[]"))
        } catch (e) {
            return keys
        }
        if (!Array.isArray(segments))
            return keys
        var parts = []
        for (var i = 0; i < segments.length; ++i) {
            var segment = segments[i]
            if (!segment)
                continue
            if (segment.type === "enterPortal")
                parts.push("enterPortal:" + String(segment.nodeId || ""))
            else
                parts.push("enterEmbed:" + String(segment.instanceId || ""))
            keys.push(String(rootStarmapId) + "|" + parts.join("/"))
        }
        return keys
    }

    function expandModelPath(rootStarmapId, segmentsJson) {
        var keys = routeKeysForPath(rootStarmapId, segmentsJson)
        if (keys.length === 0)
            return false
        var expanded = expandedRouteKeys()
        var changed = false
        // 目标是根行时展开根；否则展开目标的全部祖先，目标本身保持原状。
        var lastAncestor = keys.length === 1 ? 0 : keys.length - 2
        for (var i = 0; i <= lastAncestor; ++i) {
            if (expanded.indexOf(keys[i]) >= 0)
                continue
            if (starmapTreeModel.ensure_children_loaded(keys[i])) {
                starmapTreeModel.set_expanded(keys[i], true)
                changed = true
            }
        }
        return changed
    }

    // 按给定根重建目录：设置模型根 + 加载根行 + 恢复展开键。顺序固定：
    // Issue #1057 换根时先由 syncRoute 重建新根，再展开当前活动路径。
    function loadTree(rootStarmapId, expandedKeys, forceRootExpanded) {
        if (!starmapTreeModel)
            return
        var rootId = String(rootStarmapId || "")
        var keys = Array.isArray(expandedKeys) ? expandedKeys : []
        beforeTreeSnapshot()
        starmapTreeModel.set_root_starmap_id(rootId)
        var refreshed = starmapTreeModel.refresh()
        root.loadError = refreshed ? "" : root.loadError
        if (!refreshed)
            return
        root.loadedRootStarmapId = rootId

        var rootKey = rootId + "|"
        if (rootId !== "")
            starmapTreeModel.ensure_children_loaded(rootKey)
        if (rootId !== ""
                && (forceRootExpanded || keys.indexOf(rootKey) >= 0))
            starmapTreeModel.set_expanded(rootKey, true)

        for (var i = 0; i < keys.length; ++i) {
            var key = keys[i]
            if (key === rootKey)
                continue
            starmapTreeModel.ensure_children_loaded(key)
            starmapTreeModel.set_expanded(key, true)
        }
    }

    function reload(forceRootExpanded) {
        if (!starmapTreeModel)
            return
        if (forceRootExpanded === undefined)
            forceRootExpanded = root.workspaceRootStarmapId !== ""
                && (root.workspaceRootStarmapId !== root.loadedRootStarmapId
                    || root.currentRouteKey === "")
        // reload 前保存已加载分支的完整 routeKey；
        // 刷新后只恢复当前根下仍存在的路径。
        var expandedKeys = forceRootExpanded ? [] : expandedRouteKeys()
        var keepScroll = !forceRootExpanded
                && root.loadedRootStarmapId === root.workspaceRootStarmapId
                && root.currentRootStarmapId === root.workspaceRootStarmapId
        var scrollOffset = treeList.contentY - treeList.originY
        loadTree(root.workspaceRootStarmapId, expandedKeys, forceRootExpanded)
        if (root.currentRouteKey !== "")
            syncRoute(root.currentRootStarmapId, root.currentSegmentsJson,
                      root.currentRouteKey, false, !keepScroll)
        else
            reloadRows()
        if (keepScroll) {
            // 同一个根目录的被动刷新不把正在浏览的列表拉回选中项。
            treeList.forceLayout()
            var maxOffset = Math.max(0, treeList.contentHeight - treeList.height)
            treeList.contentY = treeList.originY + Math.max(0, Math.min(scrollOffset, maxOffset))
        }
    }

    function syncRoute(rootStarmapId, segmentsJson, routeKey, expandPath, scrollToRoute) {
        var nextRoot = String(rootStarmapId || "")
        root.currentRootStarmapId = nextRoot
        root.currentSegmentsJson = String(segmentsJson || "[]")
        root.currentRouteKey = String(routeKey || "")
        if (!starmapTreeModel)
            return
        // Issue #1057：换根必须先重建新根目录，再展开新根下的活动路径；
        // 这里不能调用 reload()，否则 reload → syncRoute 递归。
        var treeRebuilt = nextRoot !== "" && nextRoot !== root.loadedRootStarmapId
        if (treeRebuilt) {
            var oldKeys = expandedRouteKeys()
            for (var i = 0; i < oldKeys.length; ++i)
                starmapTreeModel.set_expanded(oldKeys[i], false)
            loadTree(nextRoot, [], true)
        }
        var pathExpanded = expandPath !== false && expandModelPath(nextRoot, root.currentSegmentsJson)
        // 路由高亮自己会变；仅切换选中项不重建一遍已展开的目录委托。
        // expandPath=false 是 reload() 的显式刷新路径。
        if (treeRebuilt || pathExpanded || expandPath === false)
            reloadRows()
        if (scrollToRoute !== false && root.currentRouteKey !== "" && nextRoot !== "") {
            var row = root.currentObjectKey !== "" ? rowIndexForObjectKey(root.currentObjectKey)
                                                   : rowIndexForKey(root.currentRouteKey)
            if (row >= 0)
                treeList.positionViewAtIndex(row, ListView.Center)
        }
    }

    function activateRow(model) {
        var info = rowInfoOf(model)
        if (!info)
            return
        if (info.rowKind !== "root") {
            if (info.objectKey === "" || info.objectId === "")
                return
            root.objectActivated(info.rootStarmapId, info.routeSegments,
                                 info.rowKind, info.objectId, info.objectKey)
            return
        }
        if (info.routeKey === "")
            return
        root.routeActivated(info.rootStarmapId, info.routeSegments, info.routeKey)
    }

    function openRowMenu(model) {
        root.contextRow = rowInfoOf(model)
        if (!root.contextRow)
            return
        rowMenu.popup()
    }

    function ensureExpanded(model) {
        var key = model ? String(model.routeKey || "") : ""
        if (key === "" || String(model.rowKind || "") === "node")
            return
        if (model.expanded === true) {
            // Issue #1016：收起父行要一并收起后代，避免下次展开时把旧子树
            // 整段弹回来。当前 rows 快照仍包含这些后代，先收集再逐行复位。
            collapseDescendants(key)
            starmapTreeModel.set_expanded(key, false)
        } else if (starmapTreeModel.ensure_children_loaded(key)) {
            starmapTreeModel.set_expanded(key, true)
        }
        reloadRows()
    }

    function expandKeyboardRow(expanded) {
        const row = rows[treeList.currentIndex]
        if (row && row.hasChildren === true && row.expanded !== expanded)
            ensureExpanded(row)
    }

    function collapseDescendants(routeKey) {
        if (routeKey === "")
            return
        var prefix = routeKey.slice(-1) === "|" ? routeKey : routeKey + "/"
        var descendants = []
        for (var i = 0; i < rows.length; ++i) {
            var key = String(rows[i].routeKey || "")
            if (key !== routeKey && key.indexOf(prefix) === 0
                    && rows[i].expanded === true)
                descendants.push(key)
        }
        for (var j = 0; j < descendants.length; ++j)
            starmapTreeModel.set_expanded(descendants[j], false)
    }

    onStarmapBackendRefChanged: reload()

    onWorkspaceRootStarmapIdChanged: {
        var nextRoot = String(root.workspaceRootStarmapId || "")
        // Issue #1057：Canvas 路由根已与绑定一致时，换根/路径展开已由
        // syncRoute 处理，这里不再清空活动路径；只在根行尚未建出时补加载。
        if (nextRoot === String(root.currentRootStarmapId || "")) {
            if (String(root.loadedRootStarmapId || "") !== nextRoot)
                root.reload(true)
            return
        }
        root.currentRootStarmapId = nextRoot
        root.currentSegmentsJson = "[]"
        root.currentRouteKey = ""
        root.reload(true)
    }

    Component.onCompleted: reload(true)

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.smallSpacing
            Layout.rightMargin: Kirigami.Units.smallSpacing
            Layout.topMargin: Kirigami.Units.smallSpacing
            spacing: Kirigami.Units.smallSpacing

            Label {
                Layout.fillWidth: true
                text: qsTr("星图")
                font.bold: true
                elide: Text.ElideRight
            }

            ToolButton {
                icon.name: "view-refresh"
                icon.source: "qrc:/icons/top-sync.svg"
                icon.color: Kirigami.Theme.textColor
                display: AbstractButton.IconOnly
                onClicked: root.reload()
                ToolTip.visible: hovered
                ToolTip.text: qsTr("刷新星图树")
            }

            ToolButton {
                icon.name: "list-add"
                icon.source: "qrc:/icons/starmap-add.svg"
                icon.color: Kirigami.Theme.textColor
                display: AbstractButton.IconOnly
                onClicked: createMenu.popup()
                ToolTip.visible: hovered
                ToolTip.text: qsTr("在当前星图中新建")
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 1
            color: Kirigami.Theme.disabledTextColor
            opacity: 0.35
        }

        Label {
            visible: root.loadError !== ""
            Layout.fillWidth: true
            Layout.margins: 8
            text: root.loadError
            wrapMode: Text.Wrap
            color: Kirigami.Theme.negativeTextColor
            font.pixelSize: 11
        }

        ComboBox {
            id: typeFilter
            objectName: "starMapNodeTypeFilter"
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.smallSpacing
            visible: root.availableNodeKinds.length > 0
            model: root.filterOptions
            textRole: "label"
            valueRole: "kind"
            currentIndex: root.nodeKindFilterIndex
            onActivated: index => { root.selectedNodeKind = valueAt(index) }
            Accessible.name: qsTr("按节点类型筛选")
        }

        ListView {
            id: treeList
            // Issue #1048 复审：Qt 6.9+ Flickable 默认接受左键拖动，会移动整个
            // 列表内容。目录行改为手绘后，左键只属于行的点击/展开；滚轮、
            // 触控板、滚动条与触屏滚动仍由原生处理。
            acceptedButtons: Qt.NoButton
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            model: root.rows
            spacing: 0
            activeFocusOnTab: true
            Accessible.name: qsTr("星图目录")
            Keys.onReturnPressed: root.activateRow(root.rows[currentIndex])
            Keys.onEnterPressed: root.activateRow(root.rows[currentIndex])
            Keys.onRightPressed: root.expandKeyboardRow(true)
            Keys.onLeftPressed: root.expandKeyboardRow(false)

            delegate: StarMapTreeRow {
                width: treeList.width
                keyboardCurrent: treeList.activeFocus && ListView.isCurrentItem
                typeLabel: {
                    const kind = modelData.nodeKind
                    if (!kind || kind === "Note")
                        return ""
                    const option = root.nodeKinds.find(option => option.kind === kind)
                    return option ? option.label : ""
                }
                selected: root.currentObjectKey !== ""
                    ? String(modelData.objectKey || "") === root.currentObjectKey
                    : (String(modelData.rowKind || "") !== "node"
                       && root.currentRouteKey !== ""
                       && String(modelData.routeKey || "") === root.currentRouteKey)
                onActivated: root.activateRow(rowData)
                onMenuRequested: root.openRowMenu(rowData)
                onExpansionToggled: root.ensureExpanded(rowData)
            }

            ScrollBar.vertical: ScrollBar {}
        }

        Label {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.smallSpacing
            visible: root.rows.length === 0
            text: qsTr("暂无星图")
            color: Kirigami.Theme.disabledTextColor
            horizontalAlignment: Text.AlignHCenter
        }
    }

    MotionMenu {
        id: createMenu

        MenuItem {
            text: qsTr("新建节点")
            onTriggered: root.createObjectRequested("node")
        }

        MenuItem {
            text: qsTr("新建子星图")
            onTriggered: root.createObjectRequested("starmap")
        }
    }

    MotionMenu {
        id: rowMenu

        MenuItem {
            text: qsTr("注册为当前作品素材")
            visible: root.libraryProjectScopeJson !== ""
            enabled: root.contextRow !== null && root.contextRow.assetId !== ""
            onTriggered: root.registerAssetRequested(root.contextRow,
                                                     root.libraryProjectScopeJson)
        }

        MenuItem {
            text: qsTr("注册为全局素材")
            enabled: root.contextRow !== null && root.contextRow.assetId !== ""
            onTriggered: root.registerAssetRequested(root.contextRow,
                                                     "{\"kind\":\"global\"}")
        }

        MenuSeparator {}

        MenuItem {
            text: qsTr("重命名")
            enabled: root.contextRow !== null
            onTriggered: {
                if (root.contextRow)
                    root.renameRequested(root.contextRow)
            }
        }

        MenuItem {
            text: qsTr("删除")
            enabled: root.contextRow !== null
            onTriggered: {
                if (root.contextRow)
                    root.deleteRequested(root.contextRow)
            }
        }
    }
}
