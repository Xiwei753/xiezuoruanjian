// =============================================================================
// StarMapWorkspace.qml — 星图工作区
// =============================================================================
//
// 层级：Linux_qt UI 层（QML 页面）
// 职责：星图编辑工作区，只承载唯一一块星图画布
//
// Issue #805 评论 5907045450 第 1 部分：删掉"下钻换整页 graph"的模型。
//
// Issue #929：独立画布协议。
//   Workspace 只创建一块 StarMapCanvas（它管理"当前活动画布"的身份、镜头和
//   返回入口）。子星图不是递归塞进父图的坐标空间，也不是工作台维护的另一层
//   页面：进入 / 退出都由 Canvas 走 Core 导航路由完成，Workspace 只按
//   `canvas.focusIsRoot` 决定返回动作是"退出星图工作区"还是"返回父星图"。
//   工作台不持有任何子 Scene / 子 Content 引用，也不把焦点栈当画布身份。
//
// Issue #822：节点标题编辑已经移进节点自身的内联编辑，删掉 inspector 链路。
//
// Issue #977：删除本页自绘的 56px 顶栏和四边 border；返回 / 标题 / 公共入口
//   统一由 main.qml 的 DesktopTopBar 负责。Workspace 保留导航语义，暴露
//   focusIsRoot 与 navigateBack() 给壳层调用。
//
// Issue #1014：本页使用全应用统一的三栏骨架。
//   - 左栏：StarMapNavigationTree，宽度固定跟随 layoutState 全局值（默认 240），
//     不提供本页 SplitView 拖动入口；
//   - 中栏：唯一 StarMapCanvas；拖放接收层 DropArea 与画布同属一个窗格，
//     SplitView 只看到左/中/右三个直接子项（Issue #1049）；
//   - 右栏：StarMapToolDrawer + 56vp StarMapToolRail 作为一个完整容器，
//     总宽度 = layoutState.paneWidth("starmap.workspace", "right")；
//     折叠 / 展开整个容器，不再按窗口宽度临时算 260~340 的抽屉宽度。
//     窄窗只停靠工具轨，工具内容临时覆盖画布，不改保存的栏宽。
//   嵌入模式（RightDrawer 内）保持无侧栏，避免第二套导航。
//
// 约束：
//   - 纯 UI 层，业务逻辑通过 StarMapCanvas 和各画布的 StarMapGraphController 委托
//   - 保留原有属性和信号，供 main.qml / 其他入口引用
// =============================================================================

import QtQuick
import Sujian 1.0
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Item {
    id: root
    width: parent ? parent.width : 800
    height: parent ? parent.height : 600

    property string starmapId: ""
    property string starmapTitle: qsTr("星图")
    required property var dt
    // Issue #1062 后续：界面动画时长统一走 MotionTokens 并按设置开关归零。
    MotionTokens { id: motion }
    property var starmapBackendRef: null
    property var workspaceGeneration: 0
    QtObject {
        id: eventCursor
        property double offset: -1
    }
    // Issue #1072：全局库 / 作品库各一个模型实例，状态互不覆盖。
    required property var globalLibraryModelRef
    required property var projectLibraryModelRef
    required property var treeBackendRef
    // Issue #790 评论 5875963057: 公共入口收口后的应用状态。
    property var appState: ({})
    property var annotationBackendRef: null
    property var searchBackendRef: null
    property bool aiAvailable: false
    property bool aiEnabled: false
    // Issue #1016：写作与星图共用同一个 Agent CLI / 会话后端。
    property var agentCliBackendRef: null
    property var agentRuntimeBackendRef: null
    property string workspaceProjectId: ""
    property string workspaceProjectTitle: ""
    property bool embedded: false
    property string selectedTool: "tags"
    property bool toolDrawerOpen: true
    property bool compactToolDrawerOpen: false
    property var pendingLinkSource: null
    property string pendingLinkId: ""
    property var pendingLinkTarget: null
    // 右栏内嵌星图时，写作区当前引用关系作为外部高亮来源传入；只用于静态描边。
    property var externalReferenceNeighbors: []

    // Issue #1014：由 main.qml 注入的统一页面骨架状态。
    property var layoutState: null
    property string pageKey: "starmap.workspace"
    property bool fallbackLeftPaneCollapsed: false
    property bool fallbackRightPaneCollapsed: false

    readonly property bool leftPaneCollapsed: {
        if (root.embedded)
            return true
        return root.layoutState
            ? root.layoutState.isCollapsed(root.pageKey, "left")
            : root.fallbackLeftPaneCollapsed
    }
    readonly property bool rightPaneCollapsed: {
        if (root.embedded)
            return true
        return root.layoutState
            ? root.layoutState.isCollapsed(root.pageKey, "right")
            : root.fallbackRightPaneCollapsed
    }

    readonly property int toolRailWidth: root.layoutState ? root.layoutState.toolRailWidth : 56
    readonly property int splitHandleWidth:
        root.layoutState ? root.layoutState.splitHandleWidth : 6
    readonly property int leftPaneWidth: root.layoutState ? root.layoutState.defaultLeftWidth : 240
    // Issue #1016：右栏总最小宽度 = 内容最小宽度 + 工具轨；数值读 DesktopLayoutState。
    readonly property int rightPaneContentMinWidth:
        root.layoutState ? root.layoutState.minRightContentWidth : 200
    readonly property int rightPaneMinWidth: rightPaneContentMinWidth + toolRailWidth
    readonly property int rightPaneMaxWidth:
        root.layoutState ? root.layoutState.maxRightContentWidth : 520
    readonly property int canvasMinWidth: root.layoutState ? root.layoutState.contentMinWidth : 240
    // 三个停靠区放不下时只给工具轨留位；工具内容在画布上临时展开。
    readonly property bool compactTools: !root.embedded && root.width < root.canvasMinWidth
        + (root.leftPaneCollapsed ? 0 : root.leftPaneWidth + root.splitHandleWidth)
        + root.rightPaneMinWidth + root.splitHandleWidth
    readonly property real directoryDockWidth: root.compactTools
        ? Math.min(root.leftPaneWidth, Math.floor(root.width * 0.4)) : root.leftPaneWidth
    readonly property bool toolContentOpen: root.compactTools
        ? root.compactToolDrawerOpen : root.toolDrawerOpen

    // 素材库归属独立于星图根/嵌入关系；当前作品库 scope 由根图真实归属决定。
    readonly property string globalLibraryScopeJson: "{\"kind\":\"global\"}"

    // Issue #1057：作品库范围跟随"当前工作区根图"的真实归属，而不是活动
    // 子图自己的 projectId；根图是独立星图时留空，不把上次选中的作品或
    // AI 会话的 "starmap:" 前缀 ID 当作作品归属。
    function projectIdForRootStarmap(id) {
        var targetId = String(id || "")
        if (targetId === "")
            return ""
        if (starmapBackendRef && starmapBackendRef.get_starmap_json) {
            try {
                var envelope = JSON.parse(String(
                            starmapBackendRef.get_starmap_json(targetId) || "{}"))
                var meta = envelope && envelope.success === true ? envelope.data : null
                if (meta)
                    return String(meta.projectId || "")
            } catch (e) {
            }
        }
        // Core 查询不可用时只接受明确的写作作品上下文。
        var context = String(root.workspaceProjectId || "")
        if (context !== "" && context.indexOf("starmap:") !== 0)
            return context
        return ""
    }

    readonly property string libraryProjectId: projectIdForRootStarmap(
        String(canvas.currentRoute.rootStarmapId || root.starmapId || ""))

    readonly property string projectLibraryScopeJson: root.libraryProjectId !== ""
        ? JSON.stringify({ "kind": "project", "projectId": root.libraryProjectId })
        : ""

    // 显式登记过的素材集合。普通画布节点也有共享本体，但只有这些条目才是
    // 用户所说的“素材”；“当前星图素材”和「取消同步」都只认这里。
    property var registeredNodeAssetIds: ({})
    property var registeredStarMapAssetIds: ({})

    // 独立图没有作品库；下半区展示真正放进当前画布的素材引用。
    readonly property var activeMaterialRows: {
        if (root.selectedTool !== "library" || root.libraryProjectId !== "")
            return []
        var graph = canvas.activeMaterialGraph
        if (!graph)
            return []
        var rows = []
        for (var node of (graph.nodes || [])) {
            if (node.assetId && root.registeredNodeAssetIds[node.assetId] === true
                    && !(node.portal && node.portal.destinationStarmapId))
                rows.push({ title: node.title, target: { nodeId: node.id } })
        }
        for (var embed of (graph.embeds || [])) {
            if (embed.targetStarmapId
                    && root.registeredStarMapAssetIds[embed.targetStarmapId] === true)
                rows.push({ title: embed.label, target: { embedId: embed.instanceId } })
        }
        return rows
    }

    // Issue #977：顶栏需要知道当前是根画布还是子画布，以决定返回文案与动作。
    readonly property bool focusIsRoot: canvas.focusIsRoot

    signal backClicked()
    signal rootStarmapNavigated(string starmapId)
    signal rootStarmapTitleUpdated(string starmapId, string title)
    signal requestSync()
    signal requestSearch()
    signal openSettings()
    signal sceneGeometryReady(string starmapId, string routeKey)
    // 当前画布查看位置（路由 + 镜头 + 视口）变化，供写作区按作品持久化。
    signal viewStateChanged()
    signal annotationTargetRequested(var target)
    signal annotationToolRequested(string toolKey)

    property var pendingTreeRow: null

    // Issue #1057：目录根 = Canvas 当前 route 根，换根由树自己重建，
    // Workspace 不再单独绑定初始 root.starmapId。

    function ensureCanvasRoom(minimumWidth) {
        // 窄窗浮层挡住操作所需空间时，只临时收起浮层。
        if (root.compactTools && canvas.interactiveWidth < minimumWidth)
            root.compactToolDrawerOpen = false
    }

    function insertLibraryAsset(kind, assetId, title, scopeJson, targetJson) {
        libraryController.insertLibraryAsset(kind, assetId, title, scopeJson, targetJson)
    }

    function sameLibraryScope(scopeJson, scope) {
        if (!scopeJson || !scope)
            return false
        try {
            var left = JSON.parse(scopeJson)
            if (left.kind !== scope.kind)
                return false
            if (left.kind === "project")
                return String(left.projectId || "") === String(scope.projectId || "")
            return true
        } catch (e) {
            return false
        }
    }

    // 只收集当前可见库域内的显式登记项：独立图读全局库，作品图再合并
    // 当前作品库。Core 内部的自动归属不是可复用素材，桥接层已经过滤。
    function collectRegisteredScope(scopeJson, nodes, maps) {
        var envelope = root.backendEnvelope(
            root.starmapBackendRef.list_starmap_library_json(scopeJson))
        var entries = envelope && envelope.success === true && envelope.data
            && Array.isArray(envelope.data.entries) ? envelope.data.entries : []
        for (var i = 0; i < entries.length; ++i) {
            var target = entries[i] && entries[i].entry ? entries[i].entry.target : null
            if (!target || !target.assetId)
                continue
            if (target.kind === "node")
                nodes[target.assetId] = true
            else if (target.kind === "starMap")
                maps[target.assetId] = true
        }
    }

    function refreshRegisteredAssets() {
        if (!root.starmapBackendRef
                || !root.starmapBackendRef.list_starmap_library_json) {
            root.registeredNodeAssetIds = ({})
            root.registeredStarMapAssetIds = ({})
            return
        }
        var nodes = ({})
        var maps = ({})
        root.collectRegisteredScope('{"kind":"global"}', nodes, maps)
        if (root.projectLibraryScopeJson !== "")
            root.collectRegisteredScope(root.projectLibraryScopeJson, nodes, maps)
        root.registeredNodeAssetIds = nodes
        root.registeredStarMapAssetIds = maps
    }

    // 右键显式登记素材；scopeJson 由当前根图的真实作品归属决定。
    function registerLibraryAsset(kind, assetId, scopeJson) {
        libraryController.registerLibraryAsset(kind, assetId, scopeJson)
    }

    function registerTreeAsset(rowInfo, scopeJson) {
        libraryController.registerTreeAsset(rowInfo, scopeJson)
    }

    // 单个画布实例改绑到独立本体；素材本身、其它引用和库归属都不动。
    function detachNodeInstance(starmapId, instanceId) {
        libraryController.detachNodeInstance(starmapId, instanceId)
    }

    function showLibraryError(title, text) {
        libraryController.showLibraryError(title, text)
    }

    function copyLibraryAsset(targetJson, scopeJson, title) {
        libraryController.copyLibraryAsset(targetJson, scopeJson, title)
    }

    function libraryReferences(targetJson) {
        return libraryController.libraryReferences(targetJson)
    }

    function openLibraryAsset(kind, assetId, title, scopeJson, targetJson) {
        libraryController.openLibraryAsset(kind, assetId, title, scopeJson, targetJson)
    }

    function jumpLibraryReference(reference) {
        return libraryController.jumpLibraryReference(reference)
    }

    function reloadLibraryPanels() {
        libraryController.reloadLibraryPanels()
    }

    Component.onCompleted: root.refreshRegisteredAssets()
    onStarmapBackendRefChanged: root.refreshRegisteredAssets()
    onProjectLibraryScopeJsonChanged: root.refreshRegisteredAssets()

    function reportRenderedPane(side, pane) {        if (!root.layoutState || !pane)
            return
        root.layoutState.setRenderedPaneWidth(root.pageKey, side,
            pane.visible ? pane.width : 0)
    }

    function setPaneCollapsed(side, collapsed) {
        if (root.layoutState) {
            root.layoutState.setCollapsed(root.pageKey, side, collapsed)
        } else if (side === "left") {
            root.fallbackLeftPaneCollapsed = collapsed
        } else {
            root.fallbackRightPaneCollapsed = collapsed
        }
    }

    function toggleLeftPane() {
        root.setPaneCollapsed("left", !root.leftPaneCollapsed)
    }

    function toggleRightPane() {
        if (root.rightPaneCollapsed) {
            root.toolDrawerOpen = true
            root.setPaneCollapsed("right", false)
        } else {
            root.toolDrawerOpen = false
            root.compactToolDrawerOpen = false
            root.setPaneCollapsed("right", true)
        }
    }

    function closeRightPane() {
        if (root.compactTools) {
            root.compactToolDrawerOpen = false
            return
        }
        root.toolDrawerOpen = false
        root.setPaneCollapsed("right", true)
    }

    function requestToolPane(toolKey) {
        root.selectedTool = toolKey || "tags"
        root.toolDrawerOpen = true
        if (root.compactTools)
            root.compactToolDrawerOpen = true
        if (root.rightPaneCollapsed)
            root.setPaneCollapsed("right", false)
    }

    // ── 星图树回调 ──
    function backendEnvelope(raw) {
        try {
            return JSON.parse(String(raw || "{}"))
        } catch (e) {
            return null
        }
    }

    function primeWorkspaceEvents() {
        if (eventCursor.offset >= 0 || !starmapBackendRef
                || !starmapBackendRef.workspace_changes_since_json)
            return
        // 目录也可能早于画布读取快照。两个入口共用边界，以免漏掉
        // 正好在目录加载与画布加载之间到达的结构事件。
        var raw = starmapBackendRef.workspace_changes_since_json(0)
        var result = raw && raw.success !== undefined ? raw : backendEnvelope(raw)
        if (result && result.success)
            eventCursor.offset = (result.data || {}).nextOffset || 0
    }

    function projectIdForStarmap(id) {
        if (starmapBackendRef && id && starmapBackendRef.get_starmap_json) {
            try {
                var envelope = JSON.parse(String(starmapBackendRef.get_starmap_json(id) || "{}"))
                var meta = envelope && envelope.success === true ? envelope.data : null
                // Core 返回存在但 projectId 为空表示独立星图，不能把上一部
                // 作品误贴到这张图上。
                if (meta) return String(meta.projectId || "")
            } catch (e) {}
        }
        var selected = root.appState && root.appState.selected ? root.appState.selected : ({})
        return String(selected.projectId || "")
    }

    readonly property string annotationProjectId: projectIdForStarmap(canvas.currentStarmapId || root.starmapId)
    // Issue #1060：标注里的节点是共享素材（assetId），画布实例 ID 只用于定位。
    function annotationTargetKindLabel(kind) {
        if (kind === "nodeAsset" || kind === "starMapNode")
            return qsTr("星图节点")
        if (kind === "nodeInstance")
            return qsTr("星图节点实例")
        if (kind === "starMapEmbed" || kind === "embedInstance")
            return qsTr("子星图")
        return ""
    }
    // Issue #1028：AI 面板的 MCP 作用域使用真实画布身份。进入子图后
    // currentStarmapId 是子图 ID，根图和路径段单独提供，不用展示标题替代。
    readonly property string activeStarmapId: canvas.currentStarmapId
    readonly property string aiStarmapRootId: String(
        canvas.currentRoute.rootStarmapId || root.starmapId || "")
    readonly property string aiStarmapActiveId: String(
        root.activeStarmapId || root.starmapId || "")
    readonly property string aiStarmapPathJson: JSON.stringify(
        canvas.currentRoute.segments || [])
    readonly property string aiStarmapRouteKey: String(canvas.routeKey || "")
    // 顶层星图页与写作区内嵌星图共用 Runtime，但 scope 归属必须分开，
    // 后台实例不能取消另一实例正在执行的轮次。
    readonly property string aiScopeOwner: root.embedded
        ? "starmap-embedded-ai" : "starmap-page-ai"
    readonly property var annotationTargetRef: {
        var projectId = root.annotationProjectId
        var sceneId = String(canvas.currentStarmapId || root.starmapId || "")
        if (!projectId || !sceneId) return null
        var selected = sharedSelectionController.identity
        if (selected.scenePathKey === canvas.routeKey && selected.itemId) {
            // 节点身份统一由 Canvas 解析：实例 ID → 共享素材 assetId。
            var annotationKind = selected.kind === "node" ? "starMapNode"
                               : selected.kind === "embed" ? "starMapEmbed" : ""
            if (annotationKind) {
                var target = canvas.annotationRef(annotationKind, selected.itemId)
                if (target) return target
            }
        }
        return { kind: "starMap", projectId: projectId, objectId: sceneId }
    }

    function backlinkMapRef(id, projectId) {
        return { kind: "starMap", projectId: projectId || null, objectId: id }
    }

    readonly property var backlinkSelection: {
        var scene = canvas.activeScene()
        if (!root.visible || !scene || !scene.ready || scene.scenePathKey !== canvas.routeKey)
            return null
        var selected = sharedSelectionController.identity
        var activeId = String(canvas.currentStarmapId)
        if (selected.scenePathKey !== canvas.routeKey || !selected.itemId)
            return { refs: [backlinkMapRef(activeId, root.annotationProjectId)] }
        if (selected.kind === "node")
            return { kind: "node", id: selected.itemId, refs: [
                { kind: "nodeInstance", starmapId: activeId, objectId: selected.itemId }
            ] }
        if (selected.kind === "embed") {
            var embed = scene.hitEmbed(selected.itemId)
            if (!embed) return null
            var refs = []
            if (!embed.legacyPortalNodeId)
                refs.push({ kind: "embedInstance", starmapId: activeId, objectId: selected.itemId })
            if (embed.targetStarmapId)
                refs.push(backlinkMapRef(embed.targetStarmapId, projectIdForStarmap(embed.targetStarmapId)))
            return { kind: "embed", id: selected.itemId, refs: refs }
        }
        return null
    }

    // 当前选中对象及其共享素材身份一起查询，避免只显示实例入向链接而漏掉
    // 指向 nodeAsset 共享素材的出向/入向关系。
    readonly property var referenceSelection: {
        var selected = root.backlinkSelection
        if (!selected) return null
        var refs = (selected.refs || []).slice(0)
        var seen = ({})
        for (var i = 0; i < refs.length; ++i)
            seen[JSON.stringify(refs[i])] = true
        var addRef = function(ref) {
            if (!ref || !ref.kind || !ref.objectId) return
            var key = JSON.stringify(ref)
            if (seen[key]) return
            seen[key] = true
            refs.push(ref)
        }
        if (selected.kind === "node")
            addRef(canvas.annotationRef("starMapNode", selected.id))
        else if (selected.kind === "embed")
            addRef(canvas.annotationRef("starMapEmbed", selected.id))
        return { kind: selected.kind, id: selected.id, refs: refs }
    }
    readonly property string referenceQuery: {
        var selected = root.referenceSelection
        return selected ? JSON.stringify(selected.refs) : ""
    }
    readonly property var referenceNeighborRefs: {
        var refs = referenceOverlay.rows.map(function(row) { return row.reference })
        var external = root.externalReferenceNeighbors || []
        for (var i = 0; i < external.length; ++i) {
            var row = external[i]
            var ref = row && row.reference ? row.reference : row
            if (ref) refs.push(ref)
        }
        return refs
    }

    // Issue #984：对壳层暴露星图节点编辑的离开前保存入口。
    // 搜索跳章节/根图等会让 Loader 失活的导航必须先确认这里返回 true。
    function flushPendingNodeEdit() {
        return canvas.flushPendingNodeEdit()
    }

    // Issue #977：壳层统一返回入口。根画布退出星图工作区；子画布走 Core
    // 导航路由返回父画布，并恢复进入父画布时保存的镜头。
    // Issue #984：根画布退出前先提交节点编辑；失败保留工作区和草稿。
    function navigateBack() {
        if (canvas.focusIsRoot) {
            if (!canvas.flushPendingNodeEdit())
                return false
            root.backClicked()
            return true
        }
        return canvas.focusParentScene()
    }

    // 根图已经可见时保留当前镜头；从子图跳回时恢复根图的镜头。
    function revealRootStarmap(id) {
        if (canvas.focusIsRoot && canvas.currentStarmapId === id)
            return true
        return canvas.navigateToTreeRoute(id, "[]", "")
    }

    // Issue #982：全局搜索点击星图结果时定位到具体节点 / 边 / 嵌入。
    function revealSearchTarget(target) {
        return canvas.revealSearchTarget(target)
    }

    function revealActiveSceneTarget(target) {
        return canvas.revealActiveSceneTarget(target)
    }

    // 保存/恢复本作品内嵌星图的上次查看位置：根星图 + 进入的子星图路径 + 镜头。
    // 路径失效时只退回根星图，不把旧子图镜头套到别的画布上。
    function currentStarmapViewState() {
        if (!canvas || String(root.starmapId || "") === ""
                || String(canvas.routeError || "") !== ""
                || String(canvas.currentStarmapId || "") === "")
            return null
        var snapshot = canvas.viewStateSnapshot()
        if (!snapshot || !snapshot.rootStarmapId)
            return null
        return {
            starmapId: String(root.starmapId || ""),
            routeSegmentsJson: String(snapshot.routeSegmentsJson || "[]"),
            zoom: snapshot.zoom,
            panX: snapshot.panX,
            panY: snapshot.panY,
            viewWidth: snapshot.viewWidth,
            viewHeight: snapshot.viewHeight
        }
    }

    function restoreStarmapView(view) {
        if (!view || String(view.starmapId || "") === ""
                || String(view.starmapId || "") !== String(root.starmapId || ""))
            return false
        var targetRoot = String(view.starmapId)
        var segmentsJson = String(view.routeSegmentsJson || "[]")
        if (segmentsJson === "")
            segmentsJson = "[]"
        if (!canvas.navigateToTreeRoute(targetRoot, segmentsJson, "")) {
            if (segmentsJson === "[]")
                return false
            if (!canvas.navigateToTreeRoute(targetRoot, "[]", ""))
                return false
            return true
        }
        return canvas.restoreCameraState(view)
    }

    function revealLibraryReference(ownerStarmapId, target) {
        return canvas.revealLibraryReference(ownerStarmapId, target)
    }

    function syncTreeRoute(rootStarmapId, segmentsJson, routeKey) {
        if (!navigationPane)
            return
        var treeRoot = String(rootStarmapId || canvas.currentRoute.rootStarmapId
                              || root.starmapId || "")
        navigationPane.syncRoute(treeRoot, segmentsJson, routeKey)
    }

    function activateTreeRoute(rootStarmapId, segmentsJson, routeKey) {
        if (canvas.navigateToTreeRoute(rootStarmapId, segmentsJson, routeKey)) {
            canvas.cancelPendingTreeReveal()
            sharedSelectionController.clear()
        }
    }

    function createObject(mode) {
        if (mode !== "node" && mode !== "starmap")
            return
        canvas.openCreateDialog(mode)
    }

    function treeRowForConfirmation(rowInfo) {
        return treeController.treeRowForConfirmation(rowInfo)
    }

    function finishTreeMutation(raw, fallback) {
        return treeController.finishTreeMutation(raw, fallback)
    }

    function renameTreeRow(rowInfo, title) {
        treeController.renameTreeRow(rowInfo, title)
    }

    function activeEntranceIndex(rowInfo, route) {
        return treeController.activeEntranceIndex(rowInfo, route)
    }

    function deleteTreeRow(rowInfo) {
        treeController.deleteTreeRow(rowInfo)
    }

    function beginRenameTreeRow(rowInfo) {
        treeController.beginRenameTreeRow(rowInfo)
    }

    function beginDeleteTreeRow(rowInfo) {
        treeController.beginDeleteTreeRow(rowInfo)
    }

    // Issue #814 评论 5935285879: 当前活动画布共享的唯一选中状态控制器。
    // 由 Workspace 创建，传给 Canvas；切换活动画布时选中身份带新的 routeKey。
    StarMapSelectionController {
        id: sharedSelectionController
    }

    StarMapWorkspaceLibraryController {
        id: libraryController
        host: root
        canvas: canvas
        dialogs: workspaceDialogs
        toolDrawer: starMapTools
    }

    StarMapWorkspaceTreeController {
        id: treeController
        host: root
        canvas: canvas
        navigationPane: navigationPane
        dialogs: workspaceDialogs
        toolDrawer: starMapTools
    }

    Rectangle {
        anchors.fill: parent
        color: Kirigami.Theme.backgroundColor

        // ── 左栏：星图目录 ──
        StarMapWorkspaceNavigationPane {
            id: navigationPane
            anchors.fill: parent
            host: root
            canvas: canvas
        }

        SplitView {
            id: paneSplitView
            anchors.left: navigationPane.dividerRight
            anchors.top: parent.top
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            orientation: Qt.Horizontal

            property real resizeStartRightWidth: 0

            handle: Rectangle {
                id: handleDelegate
                // 紧凑工具模式下右栏固定为工具轨宽度，SplitView 无法拖动；
                // 分隔条不再接收命中，也不显示选中/悬停高亮。
                readonly property bool resizable: !root.compactTools
                implicitWidth: root.splitHandleWidth
                enabled: handleDelegate.resizable
                containmentMask: Item {
                    x: (handleDelegate.width - width) / 2
                    width: handleDelegate.resizable ? 14 : 0
                    height: paneSplitView.height
                }
                color: handleDelegate.resizable
                       ? (SplitHandle.pressed
                          ? Kirigami.Theme.highlightColor
                          : (SplitHandle.hovered
                             ? Kirigami.Theme.focusColor
                             : "transparent"))
                       : "transparent"
                Rectangle {
                    anchors.centerIn: parent
                    width: 1
                    height: parent.height
                    color: Kirigami.Theme.disabledTextColor
                    opacity: 0.3
                }
            }

            onResizingChanged: {
                if (paneSplitView.resizing) {
                    // 开始拖拽：停掉展开/收起过渡，宽度交给 SplitView 原生拖拽。
                    rightPaneSlot.jumpRevealWidth(rightPaneSlot.width)
                    paneSplitView.resizeStartRightWidth = rightPaneSlot.width
                    return
                }
                var actualWidth = rightPaneSlot.width
                var rightChanged = Math.abs(actualWidth
                                            - paneSplitView.resizeStartRightWidth) > 0.5
                // 松手：先禁用 Behavior 把 revealWidth 对齐真实宽度，再保存拖拽宽度，
                // 避免保存后目标宽度变化触发回弹动画。
                rightPaneSlot.syncRevealWidthGuard = true
                rightPaneSlot.revealWidth = actualWidth
                if (rightChanged && !root.compactTools) {
                    if (root.layoutState && rightPaneSlot.visible)
                        root.layoutState.setDraggedRightWidth(root.pageKey, actualWidth)
                    else if (!root.layoutState)
                        rightPaneSlot.fallbackDraggedWidth = actualWidth
                }
                rightPaneSlot.syncRevealWidthGuard = false
                // 目标宽度若有变化（保存、折叠、紧凑切换或只点了分隔条），继续过渡到目标。
                rightPaneSlot.animateToTarget()
            }

            // ── 中栏：唯一一块星图画布；DropArea 作为覆盖层留在同一窗格内 ──
            Item {
                id: canvasPane
                SplitView.fillWidth: true
                SplitView.minimumWidth: root.compactTools ? 0 : root.canvasMinWidth

                StarMapCanvas {
                    id: canvas
                    anchors.fill: parent
                    dt: root.dt
                    onSceneGeometryReady: function(starmapId, routeKey) {
                        root.sceneGeometryReady(starmapId, routeKey)
                    }
                    onViewStateChanged: root.viewStateChanged()
                    onRouteChanged: function(rootStarmapId, segmentsJson, routeKey) {
                        root.syncTreeRoute(rootStarmapId, segmentsJson, routeKey)
                        if (!root.embedded && rootStarmapId && rootStarmapId !== root.starmapId
                                && canvas.currentStarmapId === rootStarmapId && !canvas.routeError)
                            root.rootStarmapNavigated(rootStarmapId)
                    }
                    onTreeStructureChanged: {
                        Qt.callLater(navigationPane.reloadTree)
                        Qt.callLater(starMapTools.refreshReferenceTitles)
                    }
                    onNavigationRootUnavailable: root.backClicked()
                    canvasBackgroundColor: Kirigami.Theme.backgroundColor
                    interactiveWidth: root.compactTools && root.toolContentOpen && !root.rightPaneCollapsed
                        ? Math.max(0, Math.min(width, rightPaneContainer.x - canvasPane.x)) : width
                    onRevealViewportRequested: function(minimumWidth) {
                        root.ensureCanvasRoom(minimumWidth)
                    }
                    starmapId: root.starmapId
                    starmapBackendRef: root.starmapBackendRef
                    workspaceEventCursor: eventCursor
                    annotationProjectId: root.annotationProjectId
                    referenceNeighbors: root.referenceNeighborRefs
                    libraryProjectScopeJson: root.libraryProjectId !== ""
                        ? root.projectLibraryScopeJson : ""
                    registeredNodeAssetIds: root.registeredNodeAssetIds
                    onAssetRegistrationRequested: function(kind, assetId, scopeJson) {
                        root.registerLibraryAsset(kind, assetId, scopeJson)
                    }
                    onNodeDetachRequested: function(starmapId, instanceId) {
                        root.detachNodeInstance(starmapId, instanceId)
                    }
                    selectionController: sharedSelectionController
                    onAnnotationActionRequested: function(action, targetRef, title) {
                        root.pendingLinkSource = targetRef
                        root.selectedTool = "tags"
                        if (action === "link") {
                            root.pendingLinkId = ""
                            root.pendingLinkTarget = null
                            workspaceDialogs.openAnnotationLink()
                        } else if (root.embedded) {
                            root.annotationToolRequested("tags")
                        } else {
                            root.requestToolPane("tags")
                        }
                    }

                    onVisibleChanged: {
                        if (!visible)
                            canvas.resetInteraction()
                    }
                }

                ReferenceOverlay {
                    id: referenceOverlay
                    width: canvas.interactiveWidth
                    height: canvas.height
                    z: 5
                    annotationBackendRef: root.annotationBackendRef
                    query: root.referenceQuery
                    overviewMode: !!root.referenceSelection && !root.referenceSelection.kind
                    anchorRect: {
                        var selected = root.referenceSelection
                        var scene = canvas.activeScene()
                        return selected && selected.kind && scene
                            ? scene.backlinkAnchorRect(selected.kind, selected.id) : null
                    }
                    drawingAllowed: root.visible && !canvas.hasActiveNodeEdit()
                    onTargetActivated: function(target) {
                        if (canvas.flushPendingNodeEdit())
                            root.annotationTargetRequested(target)
                    }
                }

                DropArea {
                    anchors.left: parent.left
                    anchors.top: parent.top
                    anchors.bottom: parent.bottom
                    width: canvas.interactiveWidth
                    keys: ["application/x-sujian-starmap-asset"]
                    onDropped: function(drop) {
                        var payload = drop.source ? drop.source.starmapAssetPayload : null
                        if (payload && payload.assetId
                                && canvas.insertLibraryAssetAtScreen(String(payload.kind || "node"),
                                                              String(payload.assetId),
                                                              drop.x, drop.y)) {
                            drop.accept(Qt.CopyAction)
                        }
                    }
                }
            }

            // 宽窗为整个右栏留位，窄窗只保留工具轨。
            Item {
                id: rightPaneSlot
                readonly property bool paneShown: !root.embedded && !root.rightPaneCollapsed
                readonly property real targetRevealWidth: !paneShown ? 0
                    : (root.compactTools ? root.toolRailWidth : wideTargetWidth)
                readonly property real targetMinWidth: !paneShown ? 0
                    : (root.compactTools ? root.toolRailWidth : root.rightPaneMinWidth)
                readonly property real targetMaxWidth: !paneShown ? 0
                    : (root.compactTools ? root.toolRailWidth : root.rightPaneMaxWidth)
                // 无 layoutState 时的临时拖拽宽度（仅本次会话，不落盘）。
                property real fallbackDraggedWidth: -1
                readonly property real wideTargetWidth: {
                    var raw = root.layoutState
                        ? root.layoutState.paneWidth(root.pageKey, "right")
                        : (fallbackDraggedWidth > 0 ? fallbackDraggedWidth
                                                    : root.rightPaneMinWidth)
                    return Math.max(root.rightPaneMinWidth,
                                    Math.min(root.rightPaneMaxWidth, raw))
                }
                property real revealWidth: targetRevealWidth
                property bool syncRevealWidthGuard: false
                visible: paneShown || revealWidth > 0.5
                // 动画期间用 min/max 包住 revealWidth，避免约束把宽度瞬间钳到目标值；
                // 静止时 min/max 仍等于原始约束，原生拖拽范围不变。
                SplitView.minimumWidth: Math.min(revealWidth, targetMinWidth)
                SplitView.preferredWidth: revealWidth
                SplitView.maximumWidth: Math.max(revealWidth, targetMaxWidth)

                function jumpRevealWidth(value) {
                    // 禁用 Behavior 后赋值：立即到位并停掉正在跑的过渡。
                    syncRevealWidthGuard = true
                    revealWidth = value
                    syncRevealWidthGuard = false
                }

                function animateToTarget() {
                    if (Math.abs(revealWidth - targetRevealWidth) > 0.5)
                        revealWidth = targetRevealWidth
                }

                Component.onCompleted: {
                    // 打破初始绑定，后续宽度统一由拖拽同步与目标变化驱动。
                    syncRevealWidthGuard = true
                    revealWidth = targetRevealWidth
                    syncRevealWidthGuard = false
                }

                onTargetRevealWidthChanged: {
                    // 拖动中宽度归 SplitView 原生拖拽管；松手后由 onResizingChanged 同步。
                    if (!paneSplitView.resizing && revealWidth !== targetRevealWidth)
                        revealWidth = targetRevealWidth
                }

                Behavior on revealWidth {
                    enabled: !paneSplitView.resizing && !rightPaneSlot.syncRevealWidthGuard
                    NumberAnimation {
                        duration: motion.paneMs
                        easing.type: Easing.OutCubic
                    }
                }
                onWidthChanged: root.reportRenderedPane("right", rightPaneSlot)
                onVisibleChanged: root.reportRenderedPane("right", rightPaneSlot)
            }
        }

        // 工具只实例化一次：宽窗对齐停靠位，窄窗的工具内容盖在停靠位左侧。
        Item {
            anchors.fill: parent

            Rectangle {
                id: rightPaneContainer
                // 窄窗下工具内容以覆盖层展开，用独立 revealWidth 过渡宽度；
                // 宽窗下直接跟随已经过渡的 rightPaneSlot 宽度。
                readonly property real targetRevealWidth: root.compactTools
                    ? (root.toolContentOpen
                        ? Math.min(root.width, root.rightPaneMinWidth)
                        : root.toolRailWidth)
                    : rightPaneSlot.width
                // 收起时保留内容可见，直到容器收到工具轨宽度（窄窗）或 0（宽窗）。
                readonly property real contentHideWidth: root.compactTools
                    ? root.toolRailWidth : 0
                readonly property bool toolContentVisible: root.toolContentOpen
                    || width > contentHideWidth + 0.5
                property real revealWidth: targetRevealWidth
                visible: rightPaneSlot.visible
                anchors.right: parent.right
                height: parent.height
                width: revealWidth
                Behavior on revealWidth {
                    enabled: root.compactTools
                    NumberAnimation {
                        duration: motion.paneMs
                        easing.type: Easing.OutCubic
                    }
                }
                color: "transparent"
                clip: true

                MouseArea {
                    anchors.fill: parent
                    enabled: root.compactTools && root.toolContentOpen
                    onWheel: function(event) { event.accepted = true }
                }

                RowLayout {
                    anchors.fill: parent
                    spacing: 0

                    StarMapWorkspaceToolDrawer {
                        id: starMapTools
                        visible: rightPaneContainer.toolContentVisible
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        dt: root.dt
                        host: root
                        dialogs: workspaceDialogs
                    }

                    StarMapToolRail {
                        id: starMapRail
                        Layout.preferredWidth: root.toolRailWidth
                        Layout.minimumWidth: root.toolRailWidth
                        Layout.maximumWidth: root.toolRailWidth
                        Layout.fillHeight: true
                        railWidth: root.toolRailWidth
                        dt: root.dt
                        selectedTool: root.selectedTool
                        drawerOpen: root.toolContentOpen
                        aiAvailable: root.aiAvailable
                        aiEnabled: root.aiEnabled
                        agentAvailable: root.agentCliBackendRef
                            && String(root.agentCliBackendRef.selected_agent_id || "") !== ""
                        // 再点当前已展开的工具键收起侧栏，与底部折叠按钮一致。
                        onToolRequested: function(key) {
                            var targetTool = key || "tags"
                            if (root.toolContentOpen && root.selectedTool === targetTool) {
                                root.closeRightPane()
                                return
                            }
                            root.requestToolPane(targetTool)
                        }
                        onDrawerToggled: {
                            if (root.compactTools)
                                root.compactToolDrawerOpen = !root.compactToolDrawerOpen
                            else
                                root.toggleRightPane()
                        }
                    }
                }
            }
        }
    }

    // ── 左右栏贴边折叠把手（嵌入模式不出现） ──
    Rectangle {
        id: leftPaneHandle
        visible: !root.embedded
        z: 50
        width: Kirigami.Units.gridUnit
        height: Kirigami.Units.gridUnit * 3.5
        radius: width / 2
        color: leftPaneHandleHover.containsMouse || leftPaneHandleHover.pressed
                   ? Kirigami.Theme.alternateBackgroundColor
                   : Kirigami.Theme.backgroundColor
        border.color: leftPaneHandleHover.containsMouse ? Kirigami.Theme.focusColor
                                                        : Kirigami.Theme.disabledTextColor
        border.width: 1
        // 收起动画期间左栏仍可见，把手先跟随栏右缘，等栏真正收到 0 再贴回左边缘。
        x: !navigationPane.paneVisible
           ? Kirigami.Units.smallSpacing
           : Math.max(0, Math.min(root.width - width - Kirigami.Units.smallSpacing,
                                  navigationPane.paneX
                                  + navigationPane.paneWidth - width / 2))
        y: Math.round((root.height - height) / 2)

        Behavior on color { ColorAnimation { duration: motion.hoverMs } }
        Behavior on border.color { ColorAnimation { duration: motion.hoverMs } }

        Kirigami.Icon {
            anchors.centerIn: parent
            source: root.leftPaneCollapsed ? "qrc:/icons/starmap-chevron-right.svg"
                                           : "qrc:/icons/starmap-chevron-left.svg"
            isMask: true
            color: Kirigami.Theme.textColor
            implicitWidth: Kirigami.Units.iconSizes.smallMedium
            implicitHeight: Kirigami.Units.iconSizes.smallMedium
        }

        MouseArea {
            id: leftPaneHandleHover
            anchors.fill: parent
            anchors.margins: -Kirigami.Units.smallSpacing
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: root.toggleLeftPane()
        }
    }

    Rectangle {
        id: rightPaneHandle
        visible: !root.embedded
        z: 50
        width: Kirigami.Units.gridUnit
        height: Kirigami.Units.gridUnit * 3.5
        radius: width / 2
        color: rightPaneHandleHover.containsMouse || rightPaneHandleHover.pressed
                   ? Kirigami.Theme.alternateBackgroundColor
                   : Kirigami.Theme.backgroundColor
        border.color: rightPaneHandleHover.containsMouse ? Kirigami.Theme.focusColor
                                                         : Kirigami.Theme.disabledTextColor
        border.width: 1
        // 收起动画期间右栏仍可见，把手先跟随栏左缘，等栏真正收到 0 再贴回右边缘。
        x: !rightPaneSlot.visible
           ? root.width - width - Kirigami.Units.smallSpacing
           : Math.max(0, Math.min(root.width - width - Kirigami.Units.smallSpacing,
                                  paneSplitView.x + rightPaneSlot.x - width / 2))
        y: Math.round((root.height - height) / 2)

        Behavior on color { ColorAnimation { duration: motion.hoverMs } }
        Behavior on border.color { ColorAnimation { duration: motion.hoverMs } }

        Kirigami.Icon {
            anchors.centerIn: parent
            source: root.rightPaneCollapsed ? "qrc:/icons/starmap-chevron-left.svg"
                                           : "qrc:/icons/starmap-chevron-right.svg"
            isMask: true
            color: Kirigami.Theme.textColor
            implicitWidth: Kirigami.Units.iconSizes.smallMedium
            implicitHeight: Kirigami.Units.iconSizes.smallMedium
        }

        MouseArea {
            id: rightPaneHandleHover
            anchors.fill: parent
            anchors.margins: -Kirigami.Units.smallSpacing
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: root.toggleRightPane()
        }
    }

    StarMapWorkspaceDialogs {
        id: workspaceDialogs
        anchors.fill: parent
        host: root
        toolDrawer: starMapTools
    }
}
