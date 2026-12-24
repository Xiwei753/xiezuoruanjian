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
        void title
        void scopeJson
        void targetJson
        if (!root.starmapBackendRef)
            return
        canvas.insertLibraryAssetAtScreen(kind, assetId)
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
        if (!root.starmapBackendRef || !assetId || !scopeJson)
            return
        var targetJson = JSON.stringify({ kind: kind, assetId: assetId })
        var shown = root.backendEnvelope(
            root.starmapBackendRef.show_starmap_library_asset_json(targetJson))
        if (!shown || shown.success !== true || !shown.data) {
            root.showLibraryError(qsTr("注册素材失败"),
                                  qsTr("无法将该对象注册为素材。"))
            return
        }
        var entry = shown.data
        if (!root.sameLibraryScope(scopeJson, entry.scope || {})) {
            var moved = root.backendEnvelope(
                root.starmapBackendRef.move_starmap_library_entry_json(
                    String(entry.entryId || ""), scopeJson, ""))
            if (!moved || moved.success !== true) {
                root.showLibraryError(qsTr("注册素材失败"),
                                      qsTr("无法把素材归入目标素材库。"))
                return
            }
        }
        root.reloadLibraryPanels()
        root.requestToolPane("library")
    }

    function registerTreeAsset(rowInfo, scopeJson) {
        if (!rowInfo || !rowInfo.assetId)
            return
        const kind = rowInfo.rowKind === "root" || rowInfo.rowKind === "embed"
            ? "starMap" : "node"
        root.registerLibraryAsset(kind, rowInfo.assetId, scopeJson)
    }

    // 单个画布实例改绑到独立本体；素材本身、其它引用和库归属都不动。
    function detachNodeInstance(starmapId, instanceId) {
        if (!root.starmapBackendRef || !starmapId || !instanceId)
            return
        var envelope = root.backendEnvelope(
            root.starmapBackendRef.detach_starmap_node_instance_json(
                starmapId, instanceId))
        if (!envelope || envelope.success !== true) {
            root.showLibraryError(qsTr("取消同步失败"),
                                  qsTr("无法让该节点独立，请刷新后重试。"))
            return
        }
        canvas.refreshAfterAssetBinding()
        root.refreshRegisteredAssets()
    }

    function showLibraryError(title, text) {
        libraryError.title = title
        libraryError.text = text
        libraryError.open()
    }

    function copyLibraryAsset(targetJson, scopeJson, title) {
        if (!root.starmapBackendRef || !scopeJson)
            return
        root.starmapBackendRef.copy_starmap_library_asset_json(
                    targetJson, scopeJson, title)
        root.reloadLibraryPanels()
    }

    function libraryReferences(targetJson) {
        if (!root.starmapBackendRef)
            return []
        try {
            var value = JSON.parse(String(
                        root.starmapBackendRef.list_starmap_asset_references_json(
                            targetJson) || "{}"))
            if (value && value.success === true && Array.isArray(value.data))
                return value.data
        } catch (e) {
        }
        return []
    }

    function openLibraryAsset(kind, assetId, title, scopeJson, targetJson) {
        void scopeJson
        if (kind === "starmap") {
            canvas.navigateToTreeRoute(assetId, "[]", "")
            return
        }
        var refs = root.libraryReferences(targetJson)
        for (var i = 0; i < refs.length; ++i) {
            if (String(refs[i].starmapId || "") === canvas.currentStarmapId) {
                root.jumpLibraryReference(refs[i])
                return
            }
        }
        globalLibraryPanel.showReferences(targetJson, title)
    }

    function jumpLibraryReference(reference) {
        if (!reference || !reference.starmapId || !reference.instanceId)
            return false
        var id = reference.instanceId
        var target
        switch (reference.referenceType) {
        case "node": case "portal": target = { nodeId: id }; break
        case "embed": target = { embedId: id }; break
        case "edge": target = { edgeId: id }; break
        case "link": target = { linkId: id }; break
        default: return false
        }
        return canvas.revealLibraryReference(reference.starmapId, target)
    }

    function reloadLibraryPanels() {
        if (globalLibraryPanel)
            globalLibraryPanel.reload()
        if (projectLibraryPanel)
            projectLibraryPanel.reload()
        root.refreshRegisteredAssets()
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
        if (!navigationTree)
            return
        var treeRoot = String(rootStarmapId || canvas.currentRoute.rootStarmapId
                              || root.starmapId || "")
        navigationTree.syncRoute(treeRoot, segmentsJson, routeKey)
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
        if (!rowInfo || !root.starmapBackendRef || rowInfo.rowKind === "root")
            return rowInfo
        // 拖动和正文保存不会重载整个目录。只在确认操作前读取这一行所属的图，
        // 用显示确认框时的版本做校验，弹框之后发生的更改仍会报冲突。
        var result = backendEnvelope(
            root.starmapBackendRef.get_starmap_graph_json(rowInfo.parentStarmapId))
        var graph = result && result.success && result.data ? result.data.graph : null
        var isEmbed = rowInfo.rowKind === "embed"
        var objects = graph ? (isEmbed ? graph.embeds : graph.nodes) : []
        var current = objects.find(function(item) {
            return isEmbed ? item.instanceId === rowInfo.instanceId : item.id === rowInfo.nodeId
        })
        if (!current) {
            canvas.routeError = qsTr("找不到这个星图对象，请刷新目录后重试")
            navigationTree.reload()
            return null
        }
        var missingDefinition = !isEmbed && (result.data.missingNodeDefinitionIds || []).includes(current.id)
        var title = isEmbed ? current.label : missingDefinition ? qsTr("节点内容缺失") : current.title
        return Object.assign({}, rowInfo, {
            title: title || rowInfo.title,
            revision: current.updatedAt,
            definitionRevision: current.definitionRevision
        })
    }

    function finishTreeMutation(raw, fallback) {
        var result = backendEnvelope(raw)
        if (result && result.success) {
            canvas.routeError = ""
            return true
        }
        if (result && result.errorCode === "CONFLICT") {
            canvas.routeError = qsTr("这个星图对象已更新，请重新确认后再试")
            navigationTree.reload()
        } else {
            canvas.routeError = fallback
        }
        return false
    }

    function renameTreeRow(rowInfo, title) {
        if (!rowInfo || !root.starmapBackendRef)
            return
        var trimmed = String(title || "").trim()
        if (!trimmed)
            return
        var raw = ""
        if (rowInfo.rowKind === "root") {
            raw = root.starmapBackendRef.rename_starmap_json(rowInfo.starmapId, trimmed)
        } else if (rowInfo.rowKind === "embed") {
            raw = root.starmapBackendRef.update_starmap_embed_json(
                        rowInfo.parentStarmapId, rowInfo.instanceId,
                        JSON.stringify({ label: trimmed, expectedRevision: rowInfo.revision }))
        } else if (rowInfo.rowKind === "portal" || rowInfo.rowKind === "node") {
            raw = root.starmapBackendRef.update_starmap_node_json(
                        rowInfo.parentStarmapId, rowInfo.nodeId,
                        JSON.stringify({ title: trimmed,
                                         expectedRevision: rowInfo.revision,
                                         expectedDefinitionRevision: rowInfo.definitionRevision }))
        }
        if (!finishTreeMutation(raw, qsTr("重命名星图对象失败")))
            return
        navigationTree.reload()
        starMapTools.refreshReferenceTitles()
    }

    function activeEntranceIndex(rowInfo, route) {
        var isEmbed = rowInfo.rowKind === "embed"
        if (!isEmbed && rowInfo.rowKind !== "portal")
            return -1
        function matches(segment) {
            return isEmbed
                ? segment.type === "enterEmbed" && segment.instanceId === rowInfo.instanceId
                : segment.type === "enterPortal" && segment.nodeId === rowInfo.nodeId
        }
        if (!route.segments.some(matches))
            return -1
        // 同一入口可能出现在目录的多个路径上；删的是所属画布里的实例。
        var location = backendEnvelope(root.starmapBackendRef.resolve_starmap_navigation(
                        route.rootStarmapId, JSON.stringify(route.segments)))
        if (!location || !location.success)
            return -1
        var owners = location.data.traversedStarmapIds
        return route.segments.findIndex(function(segment, index) {
            return owners[index] === rowInfo.parentStarmapId && matches(segment)
        })
    }

    function deleteTreeRow(rowInfo) {
        if (!rowInfo || !root.starmapBackendRef)
            return
        var activeRoute = canvas.currentRoute
        var entranceIndex = root.activeEntranceIndex(rowInfo, activeRoute)
        var deletingActiveRoot = rowInfo.rowKind === "root"
                && activeRoute.rootStarmapId === rowInfo.rootStarmapId
        var activeRouteRemoved = deletingActiveRoot || entranceIndex >= 0
        // 祖先入口删除后原路由就无法解析。先处理活动层的草稿，再删除入口。
        if (activeRouteRemoved && !canvas.flushPendingNodeEdit())
            return
        var raw = ""
        if (rowInfo.rowKind === "root") {
            raw = root.starmapBackendRef.delete_starmap_json(rowInfo.starmapId)
        } else if (rowInfo.rowKind === "embed") {
            raw = root.starmapBackendRef.delete_starmap_embed_json(
                        rowInfo.parentStarmapId, rowInfo.instanceId,
                        Number(rowInfo.revision || 0))
        } else if (rowInfo.rowKind === "portal" || rowInfo.rowKind === "node") {
            raw = root.starmapBackendRef.delete_starmap_node_json(
                        rowInfo.parentStarmapId, rowInfo.nodeId,
                        Number(rowInfo.revision || 0))
        }
        if (!finishTreeMutation(raw, qsTr("删除星图对象失败")))
            return

        // 目录删除已经落盘。如果对象就在活动画布，立刻同步画布与其命中状态。
        var scene = canvas.activeScene()
        if (!activeRouteRemoved && scene && scene.starmapId === rowInfo.parentStarmapId)
            scene.reloadActiveGraph(true)

        // 普通节点不是可导航画布：删除它只需要刷新树，不能按 routeKey
        // 把当前画布错误地导航到父级。
        if (rowInfo.rowKind === "node") {
            navigationTree.reload()
            return
        }
        if (activeRouteRemoved) {
            if (rowInfo.rowKind === "root") {
                root.backClicked()
                return
            }
            canvas.navigateToTreeRoute(activeRoute.rootStarmapId,
                                       JSON.stringify(activeRoute.segments.slice(0, entranceIndex)), "")
        }
        navigationTree.reload()
    }

    function beginRenameTreeRow(rowInfo) {
        root.pendingTreeRow = treeRowForConfirmation(rowInfo)
        if (!root.pendingTreeRow)
            return
        treeRenameField.text = String(root.pendingTreeRow.title || "")
        treeRenameDialog.open()
    }

    function beginDeleteTreeRow(rowInfo) {
        root.pendingTreeRow = treeRowForConfirmation(rowInfo)
        if (root.pendingTreeRow)
            treeDeleteDialog.open()
    }

    // Issue #814 评论 5935285879: 当前活动画布共享的唯一选中状态控制器。
    // 由 Workspace 创建，传给 Canvas；切换活动画布时选中身份带新的 routeKey。
    StarMapSelectionController {
        id: sharedSelectionController
    }

    Rectangle {
        anchors.fill: parent
        color: Kirigami.Theme.backgroundColor

        // ── 左栏：星图目录 ──
        Rectangle {
            id: leftPaneContainer
            // 展开/收起用 revealWidth 过渡宽度；内容随容器裁剪显示，收起到底后再隐藏，
            // 避免内容当帧消失、只剩空栏滑出。
            readonly property real targetRevealWidth:
                !root.embedded && !root.leftPaneCollapsed ? root.directoryDockWidth : 0
            property real revealWidth: targetRevealWidth
            visible: targetRevealWidth > 0 || revealWidth > 0.5
            anchors.left: parent.left
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            width: revealWidth
            Behavior on revealWidth {
                NumberAnimation {
                    duration: motion.paneMs
                    easing.type: Easing.OutCubic
                }
            }
            onWidthChanged: root.reportRenderedPane("left", leftPaneContainer)
            onVisibleChanged: root.reportRenderedPane("left", leftPaneContainer)
            color: "transparent"
            clip: true

            ColumnLayout {
                anchors.fill: parent
                spacing: 0

                StarMapNavigationTree {
                    id: navigationTree
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    dt: root.dt
                    starmapBackendRef: root.starmapBackendRef
                    treeBackendRef: root.treeBackendRef
                    workspaceRootStarmapId: canvas.currentRoute.rootStarmapId || root.starmapId
                    libraryProjectScopeJson: root.libraryProjectId !== ""
                        ? root.projectLibraryScopeJson : ""
                    selectedObjectKey: canvas.treeSelectionObjectKey
                    onBeforeTreeSnapshot: root.primeWorkspaceEvents()
                    onRowsChanged: {
                        // 目录的根行已包含 Core 最新标题；只更新壳层显示，不重新打开画布。
                        var entry = navigationTree.rows[0]
                        if (entry && entry.starmapId === root.starmapId
                                && entry.title && entry.title !== root.starmapTitle)
                            root.rootStarmapTitleUpdated(entry.starmapId, entry.title)
                    }
                    onRouteActivated: function(rootStarmapId, segmentsJson, routeKey) {
                        root.activateTreeRoute(rootStarmapId, segmentsJson, routeKey)
                    }
                    onObjectActivated: function(rootStarmapId, segmentsJson,
                                                kind, objectId, objectKey) {
                        canvas.revealTreeObject(rootStarmapId, segmentsJson,
                                                kind, objectId, objectKey)
                    }
                    onCreateObjectRequested: function(mode) {
                        root.createObject(mode)
                    }
                    onRegisterAssetRequested: function(rowInfo, scopeJson) {
                        root.registerTreeAsset(rowInfo, scopeJson)
                    }
                    onRenameRequested: function(rowInfo) {
                        root.beginRenameTreeRow(rowInfo)
                    }
                    onDeleteRequested: function(rowInfo) {
                        root.beginDeleteTreeRow(rowInfo)
                    }
                }
            }
        }

        Item {
            id: directoryDivider
            anchors.left: leftPaneContainer.right
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            // 分隔条随左侧目录宽度比例收放，避免收起完成时跳掉整条宽度。
            width: leftPaneContainer.visible
                ? Math.round(root.splitHandleWidth * Math.max(0, Math.min(1,
                    leftPaneContainer.revealWidth / Math.max(1, root.directoryDockWidth))))
                : 0
            visible: width > 0

            Rectangle {
                anchors.centerIn: parent
                width: 1
                height: parent.height
                color: Kirigami.Theme.disabledTextColor
                opacity: 0.3
            }
        }

        SplitView {
            id: paneSplitView
            anchors.left: directoryDivider.right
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
                        Qt.callLater(navigationTree.reload)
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
                            annotationLinkPicker.open()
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

                    StarMapToolDrawer {
                        id: starMapTools
                        visible: rightPaneContainer.toolContentVisible
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        dt: root.dt
                        selectedTool: root.selectedTool
                        isOpen: visible
                        aiAvailable: root.aiAvailable
                        aiEnabled: root.aiEnabled
                        agentCliBackendRef: root.agentCliBackendRef
                        agentRuntimeBackendRef: root.agentRuntimeBackendRef
                        // 绑定作品的星图与写作页共用同一作品会话；未绑定时
                        // 以星图身份作为上下文 key，历史仍由 Core 保存。
                        workspaceProjectId: root.annotationProjectId !== ""
                            ? root.annotationProjectId : root.workspaceProjectId
                        workspaceProjectTitle: root.workspaceProjectTitle !== ""
                            ? root.workspaceProjectTitle : root.starmapTitle
                        aiContextLabel: root.starmapTitle
                        starmapRootId: root.aiStarmapRootId
                        starmapActiveId: root.aiStarmapActiveId
                        starmapPathJson: root.aiStarmapPathJson
                        starmapRouteKey: root.aiStarmapRouteKey
                        // 只有当前工作区可见且 AI 工具真正打开时才声明 scope。
                        scopeActive: root.toolContentOpen && root.selectedTool === "ai"
                        scopeOwner: root.aiScopeOwner
                        annotationBackendRef: root.annotationBackendRef
                        searchBackendRef: root.searchBackendRef
                        projectId: root.annotationProjectId
                        targetRef: root.annotationTargetRef
                        targetLabel: root.annotationTargetRef
                            ? (root.annotationTargetKindLabel(root.annotationTargetRef.kind)
                               || root.starmapTitle)
                            : qsTr("星图对象")
                        materialPanels: [
                            StarMapLibraryPanel {
                                id: globalLibraryPanel
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                Layout.preferredHeight: 1
                                starmapBackendRef: root.starmapBackendRef
                                annotationBackendRef: root.annotationBackendRef
                                libraryModel: root.globalLibraryModelRef
                                header: qsTr("全局素材库")
                                emptyText: qsTr("全局库暂无素材")
                                workspaceGeneration: root.workspaceGeneration
                                scopeJson: root.globalLibraryScopeJson
                                otherScopeJson: root.projectLibraryScopeJson
                                onAssetActivated: function(kind, assetId, title, scopeJson, targetJson) {
                                    root.insertLibraryAsset(kind, assetId, title, scopeJson, targetJson)
                                }
                                onOpenAsset: function(kind, assetId, title, scopeJson, targetJson) {
                                    root.openLibraryAsset(kind, assetId, title, scopeJson, targetJson)
                                }
                                onReferenceJumpRequested: function(reference) {
                                    if (root.jumpLibraryReference(reference)) globalLibraryPanel.closeReferences()
                                }
                                onReferenceTargetActivated: function(target) {
                                    if (canvas.flushPendingNodeEdit())
                                        root.annotationTargetRequested(target)
                                }
                                onCopyRequested: function(targetJson, scopeJson, title) {
                                    root.copyLibraryAsset(targetJson, scopeJson, title)
                                }
                                onLibraryChanged: root.reloadLibraryPanels()
                            },

                            Rectangle {
                                Layout.fillWidth: true
                                Layout.preferredHeight: 1
                                color: Kirigami.Theme.disabledTextColor
                                opacity: 0.25
                            },

                            StarMapLibraryPanel {
                                id: projectLibraryPanel
                                visible: root.libraryProjectId !== ""
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                Layout.preferredHeight: 1
                                starmapBackendRef: root.starmapBackendRef
                                annotationBackendRef: root.annotationBackendRef
                                libraryModel: root.projectLibraryModelRef
                                header: qsTr("当前作品素材库")
                                emptyText: qsTr("作品库暂无素材")
                                workspaceGeneration: root.workspaceGeneration
                                scopeJson: root.projectLibraryScopeJson
                                otherScopeJson: root.globalLibraryScopeJson
                                onAssetActivated: function(kind, assetId, title, scopeJson, targetJson) {
                                    root.insertLibraryAsset(kind, assetId, title, scopeJson, targetJson)
                                }
                                onOpenAsset: function(kind, assetId, title, scopeJson, targetJson) {
                                    root.openLibraryAsset(kind, assetId, title, scopeJson, targetJson)
                                }
                                onReferenceJumpRequested: function(reference) {
                                    if (root.jumpLibraryReference(reference)) projectLibraryPanel.closeReferences()
                                }
                                onReferenceTargetActivated: function(target) {
                                    if (canvas.flushPendingNodeEdit())
                                        root.annotationTargetRequested(target)
                                }
                                onCopyRequested: function(targetJson, scopeJson, title) {
                                    root.copyLibraryAsset(targetJson, scopeJson, title)
                                }
                                onLibraryChanged: root.reloadLibraryPanels()
                            },

                            ColumnLayout {
                                visible: root.libraryProjectId === ""
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                Layout.preferredHeight: 1
                                Label {
                                    Layout.leftMargin: 10
                                    Layout.topMargin: 6
                                    text: qsTr("当前星图素材")
                                    font.bold: true
                                }
                                Label {
                                    Layout.leftMargin: 10
                                    visible: root.activeMaterialRows.length === 0
                                    text: qsTr("当前星图暂无素材引用")
                                }
                                ListView {
                                    id: activeMaterialList
                                    Layout.fillWidth: true
                                    Layout.fillHeight: true
                                    clip: true
                                    model: root.activeMaterialRows
                                    delegate: ItemDelegate {
                                        required property var modelData
                                        width: activeMaterialList.width
                                        text: modelData.title || qsTr("未命名")
                                        onClicked: canvas.revealActiveSceneTarget(modelData.target)
                                    }
                                }
                            }
                        ]
                        onCloseRequested: root.closeRightPane()
                        onTargetActivated: function(target) { root.annotationTargetRequested(target) }
                        onLinkPickerRequested: function(sourceRef, link) {
                            root.pendingLinkSource = sourceRef
                            root.pendingLinkId = link ? String(link.linkId || "") : ""
                            root.pendingLinkTarget = link ? link.target : null
                            annotationLinkPicker.open()
                        }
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
        x: !leftPaneContainer.visible
           ? Kirigami.Units.smallSpacing
           : Math.max(0, Math.min(root.width - width - Kirigami.Units.smallSpacing,
                                  leftPaneContainer.x
                                  + leftPaneContainer.width - width / 2))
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

    MotionPopup {
        id: annotationLinkPicker
        modal: true
        anchors.centerIn: Overlay.overlay
        width: Math.min(620, Overlay.overlay ? Overlay.overlay.width - 48 : 620)
        height: Math.min(560, Overlay.overlay ? Overlay.overlay.height - 48 : 560)
        padding: 0
        contentItem: AnnotationLinkPicker {
            dt: root.dt
            searchBackendRef: root.searchBackendRef
            projectId: root.annotationProjectId
            sourceRef: root.pendingLinkSource
            initialTargets: root.pendingLinkTarget ? [root.pendingLinkTarget] : []
            onCancelled: annotationLinkPicker.close()
            onTargetsSelected: function(targets) {
                if (!root.annotationBackendRef || !root.pendingLinkSource) return
                for (var i = 0; i < targets.length; ++i) {
                    if (i === 0 && root.pendingLinkId) {
                        root.annotationBackendRef.update_link_json(
                            String(root.pendingLinkSource.projectId), root.pendingLinkId,
                            JSON.stringify(root.pendingLinkSource), JSON.stringify(targets[i]))
                    } else {
                        root.annotationBackendRef.create_link_json(
                            JSON.stringify(root.pendingLinkSource), JSON.stringify(targets[i]))
                    }
                }
                root.pendingLinkId = ""
                root.pendingLinkTarget = null
                annotationLinkPicker.close()
                Qt.callLater(starMapTools.refresh)
            }
        }
    }

    MotionDialog {
        id: libraryError
        property string text: qsTr("无法将该对象注册为素材。")
        title: qsTr("素材操作失败")
        modal: true
        anchors.centerIn: Overlay.overlay
        implicitWidth: 20 * Kirigami.Units.gridUnit
        standardButtons: Dialog.Ok
        contentItem: Label {
            text: libraryError.text
            wrapMode: Text.Wrap
        }
    }

    MotionDialog {
        id: treeRenameDialog
        title: qsTr("重命名")
        modal: true
        anchors.centerIn: Overlay.overlay
        standardButtons: Dialog.Ok | Dialog.Cancel
        contentItem: TextField {
            selectionColor: "transparent"
            selectedTextColor: color
            id: treeRenameField
            placeholderText: qsTr("名称")
            onAccepted: treeRenameDialog.accept()
            RoundedTextSelection {
                target: parent
            }
        }
        onOpened: {
            treeRenameField.forceActiveFocus()
            treeRenameField.selectAll()
        }
        onAccepted: {
            root.renameTreeRow(root.pendingTreeRow, treeRenameField.text)
            root.pendingTreeRow = null
        }
    }

    MotionDialog {
        id: treeDeleteDialog
        title: qsTr("删除")
        modal: true
        anchors.centerIn: Overlay.overlay
        width: Math.min(420, Math.max(200, root.width - 32))
        standardButtons: Dialog.Ok | Dialog.Cancel
        contentItem: Label {
            text: root.pendingTreeRow
                ? qsTr("确定删除“%1”？").arg(String(root.pendingTreeRow.title || ""))
                : ""
            wrapMode: Text.Wrap
        }
        onAccepted: {
            root.deleteTreeRow(root.pendingTreeRow)
            root.pendingTreeRow = null
        }
    }
}
