// =============================================================================
// StarMapActiveScene.qml — 当前活动星图的实时矢量场景（独立无限画布）
// =============================================================================
//
// 层级：Linux_qt UI 层（QML UI 组件）
// 职责：渲染「一张活动星图」的全部内容（节点 / 连线 / 子星图入口 / 文字），
//   提供该画布的唯一命中测试与 Router 需要的归属层 API。
//
// Issue #929：独立画布协议。整棵星图不再共用一台全局相机，也不再递归渲染
// 子画布内容：任意时刻只有 currentStarmapId 这一张活动画布。
//   - 本组件没有自己的相机状态：zoomLevel / panX / panY 由 StarMapCanvas
//     的当前镜头注入，本组件只做投影。Core 不存相机，平台层只做投影与渲染。
//   - 单一投影入口：world 几何 → 当前活动相机 → 视口几何（worldToScreenX/Y）。
//     渲染时以视口中心为相对原点（视口中心的世界坐标现算），避免巨大世界坐标
//     乘极大 zoom 后的浮点抖动；镜头尺度只有数值安全边界，边界不触发层级切换。
//   - 节点 / 子星图入口保持 authored world 坐标，整层由唯一 worldContent 的
//     pan/zoom 变换投影；连线由原生场景图批量三角形绘制，背景网格也是原生
//     场景图项。文字由实时 Text/TextInput/TextEdit 绘制。没有 layer FBO、
//     没有缩略图纹理、没有把 1x 位图放大 N 倍，也没有逐节点无限动画。
//   - 线宽 / 文字字号是确定的屏幕口径：线宽 = world 线宽 × 镜头比例（夹在
//     1~6 屏幕像素）；字号 = 用户字号 token × 镜头比例（夹在 0.6~8 倍），
//     都在屏幕像素上现算，不依赖任何预栅格化纹理。
//   - 子星图入口在父图里只画 shell + fit-to-bounds 微缩概览
//     （StarMapEmbed → StarMapSceneContent），不递归创建可交互子场景。
//
// 坐标约定：
//   - authored world 坐标是业务几何的事实来源；相机只体现在 worldContent
//     的父级变换与原生边层 / 网格的投影里，不改 authored position。
//   - 输入路由 StarMapInputRouter 的 hit.owner 就是本组件：它按世界坐标查命中，
//     移动 / 连线 / 建边也全部落在本画布自己的 GraphController 上。
//
// 约束：
//   - 不出现 WheelHandler / PinchHandler / 背景 pan handler：相机与手势属于 Canvas
//   - 不写 Core 的相机 / 视口 / 缩放信息；业务状态仍由 Core 保存
// =============================================================================

import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami.platform as Kirigami
import Sujian 1.0
import "StarMapNodeMetrics.js" as StarMapNodeMetrics
import "StarMapActiveScenePreview.js" as StarMapActiveScenePreview
import "StarMapActiveSceneGeometry.js" as StarMapActiveSceneGeometry
import "StarMapActiveScenePaths.js" as StarMapActiveScenePaths
import "StarMapActiveSceneReferences.js" as StarMapActiveSceneReferences
import "StarMapActiveSceneInteraction.js" as StarMapActiveSceneInteraction

Item {
    id: scene

    required property var dt
    // Issue #1062 后续：节点展开/收起动画时长统一走 MotionTokens。
    MotionTokens { id: motion }
    readonly property int _nodeTitlePixelSize: Math.max(1, Math.round(StarMapNodeMetrics.TITLE_FONT_SIZE * _safeZoom))
    readonly property int _nodeBodyPixelSize: Math.max(1, Math.round(StarMapNodeMetrics.BODY_FONT_SIZE * _safeZoom))
    required property color canvasBackgroundColor
    property real interactiveWidth: width
    // 当前活动画布 ID：由 Canvas 用 Core 导航路由解析后传入，QML 不自己猜目标 ID。
    required property string starmapId
    // 导航路由身份（日志 / 选中身份用；同一目标图的不同 Embed 入口靠完整 route 区分）。
    required property string rootStarmapId
    required property var pathSegments
    required property string scenePathKey
    required property var starmapBackendRef
    required property var selectionController
    readonly property var activeSelection: {
        var selected = scene.selectionController ? scene.selectionController.identity : null
        return selected && selected.scenePathKey === scene.scenePathKey ? selected : null
    }
    readonly property string _selectedEdgeId: activeSelection && activeSelection.kind === "edge"
            ? activeSelection.itemId : ""
    // 与原生路由的可见端点身份一致，不按跨层目标图 ID 归并不同入口。
    readonly property string _highlightedAnchorId: activeSelection
            && (activeSelection.kind === "node" || activeSelection.kind === "embed")
            ? activeSelection.kind + ":" + activeSelection.itemId : ""
    // 当前选中对象的双向引用对端；匹配到的节点/子图在视口中描边。
    property var referenceNeighbors: []
    required property var interactionController
    // 菜单宿主（根 Canvas）：内联编辑汇总键、长按菜单都回调它。
    property var menuHost: null
    // Issue #987：内联编辑器的视觉父级（Canvas 顶层宿主，位于输入路由之上）。
    // Scene 只声明唯一编辑器并持有草稿；宿主只提供层级与坐标。过渡旧层不注入，
    // 保持为场景内部子项且不参与编辑。
    property var editOverlayHost: null

    // ── 活动镜头（由 StarMapCanvas 注入）──
    // 屏幕坐标 = pan + world × zoom；pan 是世界原点的屏幕位置。
    property real zoomLevel: 1.0
    property real panX: 0
    property real panY: 0

    // ── Issue #1032：子星图预览共享快照 ──
    // key = targetStarmapId，value = 后台构建的不可变快照（含 graphRevision）。
    // 同一目标图的多个 Embed 入口共享同一份；相机变化不改变这里。
    property var previewSnapshots: frozenRenderState ? frozenRenderState.previews : ({})
    property var previewDirty: ({})
    // 每次按目标标脏递增 generation；请求发出时记录当时 generation，
    // 完成时 generation 不一致说明计算期间又变了，必须丢弃重算。
    property var previewGenerations: ({})
    property var previewRequestGenerations: ({})
    // key = targetStarmapId，value = 当前在途请求 id；用于丢弃过期结果。
    property var previewRequests: ({})
    property bool previewSignalsReady: false

    // 跨 Scene 共享的图 DTO / revision 缓存（Canvas 持有）。
    property var graphDataCache: null
    property QtObject workspaceEventCursor: QtObject { property double offset: -1 }
    property var ancestorProjectionCache: null
    property var frozenRenderState: null
    property int previewRequestSerial: 0

    // 有些旧关系存放在父图，但两个点都是同一个入口内的节点。
    // 按入口实例附加给预览；同一目标图的其他入口仍只用自己的共享快照。
    readonly property var previewInternalEdges: {
        return StarMapActiveScenePreview.internalEdges(scene, graphController, starmapId)
    }

    // ── Issue #949：过渡的显示层开关（不参与命中 / 业务状态）──
    // 进场的圆内仍使用固定概览圆点；出场才从完整卡片收成同样大小的点。
    property real detailReveal: 1.0
    property bool overviewDotsOnly: false
    property bool collapsingToOverview: false
    // interactive=false 时本层只是过渡期间的旧画面：不参与 inline-edit 汇总
    //   （命中 / 菜单 / 编辑都不走它）。
    property bool interactive: true
    property bool viewportTransitionActive: false
    // 母图侧要"继续画到整圈离开可见视口"的入口圆壳（进场 / 出场那一层标它）。
    property string transitionEmbedId: ""
    // 过渡圆环（同一个圆壳的放大描边 + 圆内表面）：圆心 / 半径按同一时间线现算，
    //   只画在"圆内"的那一层（进场 = 活动子画布，出场 = 旧子画面层）。
    property bool ringVisible: false
    property real ringCenterX: 0
    property real ringCenterY: 0
    property real ringRadius: 0
    property real ringStrokeWidth: 2
    // 圆内表面在同一穿越进度上从入口壳颜色过渡到画布底色。
    property real ringBackgroundProgress: 0.0
    readonly property color transitionRingColor: {
        var from = dt.surfaceContainerLow
        var to = canvasBackgroundColor
        var p = Math.max(0, Math.min(1, ringBackgroundProgress))
        return Qt.rgba(from.r + (to.r - from.r) * p,
                       from.g + (to.g - from.g) * p,
                       from.b + (to.b - from.b) * p,
                       from.a + (to.a - from.a) * p)
    }

    // ── 单一投影入口 ──
    // 数学上 worldToScreenX(w) === panX + w * zoom，渲染时改写成
    // "视口中心 + (w - 视口中心世界坐标) × zoom"：中心偏移在 double 里现算，
    // 场景图只见到视口量级的相对坐标。
    readonly property real _safeZoom: zoomLevel > 0 && isFinite(zoomLevel) ? zoomLevel : 1.0
    // 相机始终用 double 保存连续的世界变换。场景图只接收 float，所以任何
    // 进入 QSG 的矩形都先按真实 zoom 在 double 里投影，再与视口相交；只把
    // 相交后的有限屏幕局部矩形交给 delegate。没有第二套“极端模式”。
    function _finiteProduct(a, b) {
        var value = a * b
        if (isFinite(value)) return value
        return (a < 0) !== (b < 0) ? -Number.MAX_VALUE : Number.MAX_VALUE
    }
    function _finiteSum(a, b) {
        var value = a + b
        if (isFinite(value)) return value
        return value === Infinity ? Number.MAX_VALUE : -Number.MAX_VALUE
    }
    function _finiteDifference(a, b) {
        var value = a - b
        if (isFinite(value)) return value
        return value === Infinity ? Number.MAX_VALUE : -Number.MAX_VALUE
    }
    function _finiteQuotient(a, b) {
        if (!isFinite(b) || b === 0) return 0
        var value = a / b
        if (isFinite(value)) return value
        return value === Infinity ? Number.MAX_VALUE : -Number.MAX_VALUE
    }
    readonly property real _originWorldX: _finiteQuotient(_finiteDifference(width / 2, panX), _safeZoom)
    readonly property real _originWorldY: _finiteQuotient(_finiteDifference(height / 2, panY), _safeZoom)
    // 统一世界锚点：所有局部几何相对它，父级变换只保留视口中心相对平移。
    readonly property real _worldAnchorX: graphController.worldAnchorX
    readonly property real _worldAnchorY: graphController.worldAnchorY

    function worldToScreenX(wx) {
        return _finiteSum(width / 2, _finiteProduct(_finiteDifference(wx, _originWorldX), _safeZoom))
    }
    function worldToScreenY(wy) {
        return _finiteSum(height / 2, _finiteProduct(_finiteDifference(wy, _originWorldY), _safeZoom))
    }
    function screenToWorldX(sx) {
        return _finiteSum(_originWorldX, _finiteQuotient(_finiteDifference(sx, width / 2), _safeZoom))
    }
    function screenToWorldY(sy) {
        return _finiteSum(_originWorldY, _finiteQuotient(_finiteDifference(sy, height / 2), _safeZoom))
    }

    // Qt scene（窗口）坐标增量 → 屏幕增量 → world 增量。
    function qtSceneDeltaToWorld(dx, dy) {
        var origin = scene.mapFromItem(null, 0, 0)
        var point = scene.mapFromItem(null, dx, dy)
        return { x: (point.x - origin.x) / _safeZoom, y: (point.y - origin.y) / _safeZoom }
    }

    // 视口裁剪：只判断屏幕矩形是否与 Scene 相交，不改变任何 authored 几何。
    function screenRectVisible(x, y, w, h, margin) {
        var m = margin !== undefined ? margin : 0
        return isFinite(x) && isFinite(y) && isFinite(w) && isFinite(h)
                && x + w >= -m && x <= width + m
                && y + h >= -m && y <= height + m
    }

    // 世界矩形 → 当前 Scene 的真实屏幕矩形（double 投影，不做渲染倍率夹取）。
    // 只返回有限值；调用方再和视口相交后才会把它交给场景图。
    function projectWorldRect(worldX, worldY, worldWidth, worldHeight) {
        var w = _finiteProduct(worldWidth, _safeZoom)
        var h = _finiteProduct(worldHeight, _safeZoom)
        var centerX = worldToScreenX(_finiteSum(worldX, worldWidth / 2))
        var centerY = worldToScreenY(_finiteSum(worldY, worldHeight / 2))
        if (!isFinite(w) || !isFinite(h) || w < 0 || h < 0
                || !isFinite(centerX) || !isFinite(centerY)) return null
        return {
            x: _finiteDifference(centerX, w / 2),
            y: _finiteDifference(centerY, h / 2),
            width: w,
            height: h
        }
    }

    // ── 屏幕口径常量 ──
    // 线宽是物理屏幕像素，不随 zoom 变粗；命中仍保留约 10 屏幕像素的容差。
    // 原生边层、Canvas 预览线和这里必须共用同一份口径。
    readonly property real _edgeNormalScreenWidth: 1.0
    readonly property real _edgeSelectedScreenWidth: 2.4
    readonly property real _edgeNormalAlpha: 0.55
    readonly property real _edgeSelectedAlpha: 0.95
    readonly property real _edgeHitScreenPx: 10
    // 文字口径：节点文字使用固定 world 字号 + CurveRendering，由节点 delegate
    // 按真实 zoom 缩放。放大时按文字自身的投影剔除完全离开视口的文字；
    // 缩小时按实际像素高度决定是否显示。_textScale 只给独立屏幕层的边标签。
    readonly property real _textScale: Math.max(0.6, Math.min(8.0, _safeZoom))
    readonly property real _nodeTextMinScreenPx: 5

    // 展开进度（夹取，显示层安全）。
    readonly property real _reveal: Math.max(0, Math.min(1, detailReveal))

    readonly property color _accent: dt.accent
    // 自动引用高亮与手动选中的强调色区分开，避免两种语义在画布上混为一体。
    readonly property color _referenceHighlightColor: dt.tertiary
    readonly property color _border: dt.border
    readonly property color _error: dt.error
    readonly property color _surfaceContainer: dt.surfaceContainer
    readonly property color _textPrimary: dt.textPrimary
    readonly property color _textMuted: dt.textMuted

    // ── 本层图控制器：边渲染 / 命中 / 增删改仍然只有这一份真相 ──
    StarMapGraphController {
        id: graphController
        starmapId: scene.starmapId
        rootStarmapId: scene.rootStarmapId
        pathSegments: scene.pathSegments
        starmapBackendRef: scene.starmapBackendRef
        edgeLabelPointSize: scene.dt.fontSmPt
        pathKey: scene.scenePathKey
        graphDataCache: scene.graphDataCache
        workspaceEventCursor: scene.workspaceEventCursor
        ancestorProjectionCache: scene.ancestorProjectionCache
        frozenRenderState: scene.frozenRenderState ? scene.frozenRenderState.graph : null
        observeWorkspaceChanges: scene.interactive
        selectionController: scene.selectionController
        onGraphChanged: {
            // Issue #1029：图变更只刷新编辑会话；边几何由 loadGraph / 提交路径
            // 单次计算，视图通知不再触发第二遍全图 sync + compute。
            scene.ensureEditingNodeExists()
            // Issue #1032：只补充缺失 / 新增入口的预览；已有快照不随缩放重建。
            scene.syncPreviewTargets(false)
        }
        onWorkspaceActivity: function(events, structureEvents) {
            scene.invalidatePreviewTargets(events)
            if (structureEvents.length > 0)
                scene.routeStructureActivity(structureEvents)
        }
        onStructureChanged: scene.structureChanged()
        onSelectionCleared: scene.selectionCleared()
        onNodeSelected: function(node) { scene.nodeSelected(node) }
        onEdgeSelected: function(edge) { scene.edgeSelected(edge) }
    }

    // 隐藏排版器：不依赖节点是否显示在屏幕上。
    StarMapNodeMeasurer {
        id: nodeMeasurer
    }

    // 切换活动画布时显式落 id/pathKey 再加载：不能只依赖绑定求值顺序，
    // 否则 change handler 可能在绑定更新前先跑，读到上一张画布的图。
    function reloadActiveGraph(force) {
        // 延迟刷新执行前，这一层画布的图控制器可能已随退出被卸载。
        if (!graphController || typeof graphController.loadGraph !== "function")
            return
        graphController.starmapId = scene.starmapId
        graphController.pathKey = scene.scenePathKey
        graphController.loadGraph(force)
    }

    onStarmapIdChanged: {
        // 正常切图由 Canvas 先 flushPendingNodeEdit()；能走到这里说明旧画面
        // 已被替换，不能再把旧草稿写进新图。显式结束会话，不留悬挂输入层。
        finishActiveNodeEdit()
        // 新图数据/模型/排版放到下一轮事件循环，切换画布的过渡帧不阻塞。
        pendingGraphReload.start()
    }
    onScenePathKeyChanged: {
        graphController.pathKey = scene.scenePathKey
        // 同一个子图也可以从另一个入口进入，图 ID 不变但命中缓存已换键。
        pendingGraphReload.start()
    }
    // 同一轮的图 ID 和路径变化只刷新一次；Loader 卸载时取消本 Scene 的待刷新。
    Timer {
        id: pendingGraphReload
        interval: 0
        onTriggered: scene.reloadActiveGraph()
    }

    property double _sceneCreatedAtMs: Date.now()
    Component.onCompleted: {
        // 保证测量器先就位，首帧加载就按真实排版建图级快照。
        graphController.textMeasurer = nodeMeasurer
        reloadActiveGraph()
        // 异步 Loader 可能在子对象完成前让出事件循环。等预览信号接线
        // 完成后再首次发请求，避免快回包丢失、入口永久停在“预览尚未就绪”。
        initialPreviewSync.start()
        console.debug("[starmap-perf] scene=" + starmapId
                      + " createMs=" + (Date.now() - _sceneCreatedAtMs)
                      + " graphLoadMs=" + graphController.lastGraphLoadMs
                      + " modelBuildMs=" + graphController.lastModelBuildMs)
    }

    // The outgoing Loader can discard this scene before the next event turn.
    Timer {
        id: initialPreviewSync
        interval: 0
        onTriggered: {
            scene.previewSignalsReady = true
            scene.syncPreviewTargets(false)
        }
    }

    readonly property bool ready: starmapId !== ""
        && graphController.graphData !== null
        && graphController.loadedStarmapId === starmapId
    readonly property var materialGraph: ready ? ({
        nodes: graphController.graphData.nodes,
        embeds: graphController.embedsModel
    }) : null
    readonly property string errorMessage: graphController.errorMessage
    function clearError() { graphController.clearError() }

    function snapshotForTransition() {
        return ready ? { graph: graphController.snapshotForTransition(), previews: previewSnapshots } : null
    }

    signal selectionCleared()
    signal nodeSelected(var node)
    signal edgeSelected(var edge)
    // 节点/嵌入已成功落盘的结构或标题变化，供 Workspace 刷新导航树。
    signal structureChanged()
    signal routeStructureActivity(var events)

    // ── Issue #984：场景级唯一内联编辑会话 ──
    // 草稿只在这里保存一份；delegate 只负责显示和发出“编辑此节点”的意图。
    // 打开另一个节点前先提交当前节点，失败则继续留在原节点，避免多节点同时
    // 编辑、切画布只 flush 最后一个而丢掉其它草稿。
    property string editingNodeId: ""
    property string editingTitleDraft: ""
    property string editingBodyDraft: ""
    property string editingError: ""
    property bool editingSaving: false
    // 最近一次确认落盘的编辑基准。外部刷新不能清掉已有输入；
    // 节点被删除后，有内容变化的草稿可以留在编辑器内复制。
    property var editingNodeSnapshot: null
    // 打开编辑时的稳定 world 锚点。编辑器矩形永远由这份 world 矩形现投影，
    // 不读取 delegate 的瞬时屏幕位置；展开 / 收起共用同一事实。
    property var editingAnchorWorldRect: null
    // 打开该会话的左/右键手势序号，用于把 begin/ready/commit 串成同一条日志链。
    property int editingGestureId: 0
    property string editingGestureButton: ""
    property bool nodePreviewOnly: false
    readonly property bool hasActiveNodeEdit: editingNodeId !== "" && !nodePreviewOnly
    readonly property bool editingNodeMissing: editingNodeId !== "" && ready
        && !graphController.graphData.nodes.some(node => node.id === editingNodeId)
    readonly property string inlineEditingKey:
        editingNodeId !== "" ? scenePathKey + "/node_" + editingNodeId : ""

    onInlineEditingKeyChanged: {
        if (menuHost)
            menuHost.setInlineEditingKey(inlineEditingKey)
    }

    function finishActiveNodeEdit(preservePresentation) {
        nodeAutosave.stop()
        if (!preservePresentation && editOverlay)
            editOverlay.abortTransition()
        editingNodeId = ""
        nodePreviewOnly = false
        editingTitleDraft = ""
        editingBodyDraft = ""
        editingError = ""
        editingSaving = false
        editingNodeSnapshot = null
        editingAnchorWorldRect = null
        editingGestureId = 0
        editingGestureButton = ""
    }

    // 没有尚未保存的输入才能随外部删除关掉；有草稿就保留原编辑器供复制。
    function ensureEditingNodeExists() {
        if (editingNodeMissing && !editOverlay.hasDraftChanges)
            finishActiveNodeEdit()
    }

    // Issue #814 评论 5935346839: 单层交互边界日志入口，不进连续移动热路径。
    function logInteraction(event, itemKind, itemId, fields) {
        if (!starmapBackendRef)
            return
        var fj = fields ? JSON.stringify(fields) : ""
        starmapBackendRef.record_interaction(event, scenePathKey, starmapId, itemKind, itemId, fj)
    }

    // ── 路径构造（StarMapTargetPathDto JS 对象，camelCase）──
    // 从根星图出发的绝对路径：rootStarmapId + 本画布完整 segments + 目标。
    function nodePath(nodeId) {
        return StarMapActiveScenePaths.nodePath(scene, nodeId)
    }
    function embedPath(instanceId) {
        return {
            starmapId: rootStarmapId,
            segments: (pathSegments || []).concat([graphController.embedPathSegment(instanceId)]),
            target: { type: "starmap" }
        }
    }

    // ── 路径比较（Core DTO 的 null 字段不影响语义相等）──
    function _sameSegment(a, b) {
        return StarMapActiveScenePaths.sameSegment(a, b)
    }
    function _sameSegments(a, b) {
        return StarMapActiveScenePaths.sameSegments(a, b)
    }

    // Link 没有独立位置：把 source path 解析成真正可画、可选的
    // 宿主对象（node 或 embed）。返回 null 表示该来源不是本画布可定位对象。
    function sourcePathOwner(sourcePath) {
        return StarMapActiveScenePaths.sourcePathOwner(sourcePath)
    }
    function linkOwner(linkId) {
        return StarMapActiveScenePaths.linkOwner(graphController, linkId)
    }

    // ── 本画布可操作对象 ──
    function hitNode(nodeId) { return graphController.getNode(nodeId) }
    function hitEmbed(instanceId) { return graphController.getEmbed(instanceId) }
    function hitEdge(edgeId) {
        return StarMapActiveScenePaths.hitEdge(graphController, edgeId)
    }
    // 连线没有独立 item；用 Core 渲染后的两端世界坐标取中点。
    function edgeCenterScene(edgeId) {
        return StarMapActiveScenePaths.edgeCenterScene(graphController, edgeId)
    }
    function itemOf(kind, id) {
        return StarMapActiveScenePaths.itemOf(graphController, kind, id)
    }
    // 命中对象在本画布 world 坐标里的中心 / 矩形（scene 坐标 == world 坐标）。
    function itemCenterScene(kind, id) {
        return StarMapActiveScenePaths.itemCenterScene(graphController, kind, id)
    }
    readonly property real embedSpawnRadius: graphController._embedDiameter / 2

    function itemSceneRect(kind, id) {
        return StarMapActiveScenePaths.itemSceneRect(graphController, kind, id)
    }
    function backlinkAnchorRect(kind, id) {
        if (kind === "node" && editingNodeId === id && nodePreviewOnly)
            return editOverlay._presentedRect
        var bounds = itemSceneRect(kind, id)
        return bounds ? projectWorldRect(bounds.x, bounds.y, bounds.width, bounds.height) : null
    }
    function selectNode(nodeId) { graphController.selectNode(nodeId) }
    function selectEdge(edgeId) { graphController.selectEdge(edgeId) }
    function selectEmbed(instanceId) { graphController.selectEmbed(instanceId) }
    function clearLayerSelection() { graphController.clearSelection() }
    function deleteNode(nodeId) {
        // 删除是明确丢弃该节点；先结束它的编辑会话，避免编辑器悬挂。
        if (editingNodeId === nodeId)
            finishActiveNodeEdit()
        graphController.deleteNode(nodeId)
    }
    function labelEditSnapshot(kind, id) { return graphController.labelEditSnapshot(kind, id) }
    function updateEdgeLabel(edgeId, patch) { graphController.updateEdge(edgeId, patch) }
    function deleteEdge(edgeId) { graphController.deleteEdge(edgeId) }
    function updateEmbedLabel(instanceId, patch) { graphController.updateEmbed(instanceId, patch) }
    function deleteEmbed(instanceId) { graphController.deleteEmbed(instanceId) }
    // Issue #984：普通节点名称 + 正文统一保存入口。
    // title === null 表示只改正文；body === null 表示只改名称或引用类型
    // （引用类型不写 content，绝不把 chapterRef/entityRef 改写成 inline）。
    // 返回 graphController 的 { success, message }，编辑层据此决定是否退出编辑。
    function commitNodeEdit(node, title, body) {
        var patch = { expectedDefinitionRevision: node.definitionRevision }
        if (title !== null && title !== undefined)
            patch.title = title
        if (body !== null && body !== undefined) {
            var summary = node.content && node.content.summary !== undefined
                    ? node.content.summary : null
            patch.content = {
                type: "inline",
                summary: summary,
                // body 不 trim：空行、段落空白必须原样保存。
                body: body
            }
        }
        return graphController.updateNode(node.id, patch)
    }

    // 切换画布前由 Canvas 调用：有未提交编辑时先尝试保存。
    // 返回 false 表示保存失败，调用方应中止切换，不能静默丢草稿。
    function flushPendingNodeEdit() {
        return commitActiveNodeEdit()
    }

    // true 只表示"没有会话"或"会话真的保存/结束"；编辑器不可见时不能假成功。
    function commitActiveNodeEdit() {
        if (editingNodeId === "")
            return true
        if (nodePreviewOnly) {
            finishActiveNodeEdit()
            return true
        }
        if (!editOverlay.visible || editOverlay.width <= 0 || editOverlay.height <= 0) {
            logInteraction("node_edit_commit_blocked", "node", editingNodeId, {
                "reason": "overlay_not_ready",
                "gesture": editingGestureId,
                "button": editingGestureButton
            })
            return false
        }
        return editOverlay.commitEdit(true) === true
    }

    // Issue #996：只让有效编辑会话认领当前动画帧矩形；关闭快照纯作视觉过渡。
    // 参数是 Scene 局部坐标（Canvas 先把指针点映射进来）。
    function editorContainsScenePoint(sceneX, sceneY) {
        if (!hasActiveNodeEdit)
            return false
        return overlayContainsScenePoint(sceneX, sceneY)
    }

    function overlayContainsScenePoint(sceneX, sceneY) {
        if (!editOverlay.visible || editOverlay.width <= 0 || editOverlay.height <= 0)
            return false
        var p = editOverlay.mapFromItem(scene, sceneX, sceneY)
        return p.x >= 0 && p.y >= 0
                && p.x <= editOverlay.width && p.y <= editOverlay.height
    }

    // 编辑会话只有在实际投影矩形有效时才能接管输入；初始化中途失败时
    // Router 用这个入口把半成品会话无条件取消，不能让它永久拦截画布手势。
    function nodeEditUsable() {
        return editingNodeId !== ""
                && editOverlay.visible
                && editOverlay.width > 0
                && editOverlay.height > 0
    }

    function cancelActiveNodeEdit() {
        if (editingNodeId === "" || editOverlay.hasDraftChanges)
            return false
        editOverlay.closeEdit()
        return true
    }

    // Single click reuses the editor presentation without taking keyboard focus.
    function showNodePreview(nodeId) {
        return openNodePresentation(nodeId, true, 0, "", null)
    }

    function beginInlineEdit(nodeId, gestureId, button, hitPoint) {
        return openNodePresentation(nodeId, false, gestureId, button, hitPoint)
    }

    function openNodePresentation(nodeId, preview, gestureId, button, hitPoint) {
        if (interactionController && interactionController.pointerMode === "pinch")
            return false
        if (editingNodeId === nodeId) {
            if (!preview && nodePreviewOnly) {
                nodePreviewOnly = false
                editingGestureId = gestureId || 0
                editingGestureButton = button || ""
                editOverlay.requestActivation(hitPoint, false)
            } else if (!preview) {
                editOverlay.focusCurrent()
            }
            return true
        }
        if (!commitActiveNodeEdit())
            return false
        if (editOverlay._closing)
            editOverlay.abortTransition()
        var node = graphController.getNode(nodeId)
        if (!node || node.missingDefinition)
            return false
        nodePreviewOnly = preview
        editingGestureId = gestureId !== undefined ? gestureId : 0
        editingGestureButton = button !== undefined ? button : ""
        editingTitleDraft = node.title || ""
        editingBodyDraft = StarMapNodeMetrics.bodyOf(node)
        // ListModel.get() 的行会随外部刷新变化，草稿的比较基础要独立保存。
        editingNodeSnapshot = {
            title: editingTitleDraft,
            content: {
                type: StarMapNodeMetrics.contentTypeOf(node),
                body: editingBodyDraft
            }
        }
        editingNodeId = nodeId
        editingError = ""
        editingSaving = false
        editingAnchorWorldRect = {
            "x": node.x,
            "y": node.y,
            "width": node.width !== undefined
                    ? node.width : StarMapNodeMetrics.defaultNodeWidth(),
            "height": node.height !== undefined
                    ? node.height : StarMapNodeMetrics.defaultNodeHeight()
        }
        editOverlay.prepareExpand()
        if (preview) {
            editOverlay.syncInputsFromDraft()
            editOverlay.transitionProgress = 1
            editOverlay._transitionRunning = false
        } else {
            scene.logInteraction("node_edit_begin", "node", nodeId, {
                "gesture": editingGestureId,
                "button": editingGestureButton
            })
            editOverlay.requestActivation(hitPoint, true)
        }
        return true
    }

    // ── 子图入口的进入连续性信息（Canvas 穿越子画布时用）──
    // Issue #1032：预览快照由 Rust 固定后台队列共享构建；请求 / 标脏 /
    // 过期丢弃与入口信息组装在 StarMapActiveScenePreview.js，状态仍留在本层。
    function previewTargetIds() {
        return StarMapActiveScenePreview.previewTargetIds(graphController)
    }

    function isPreviewTarget(starmapId) {
        return StarMapActiveScenePreview.isPreviewTarget(scene, starmapId, graphController)
    }

    function syncPreviewTargets(force) {
        StarMapActiveScenePreview.syncPreviewTargets(scene, graphController, force)
    }

    function invalidatePreviewTargets(events) {
        StarMapActiveScenePreview.invalidatePreviewTargets(scene, events)
    }

    function discardStalePreviewRequest(starmapId) {
        StarMapActiveScenePreview.discardStalePreviewRequest(scene, graphController, starmapId)
    }

    function receiveStarmapPreviewGraphReady(requestId, starmapId, graphRevision, graphJson) {
        StarMapActiveScenePreview.receiveStarmapPreviewGraphReady(
            scene, graphController, nodeMeasurer,
            requestId, starmapId, graphRevision, graphJson)
    }

    function receiveStarmapPreviewReady(requestId, starmapId, graphRevision, snapshotJson) {
        StarMapActiveScenePreview.receiveStarmapPreviewReady(
            scene, graphController, requestId, starmapId, graphRevision, snapshotJson)
    }

    function receiveStarmapPreviewFailed(requestId, starmapId, message) {
        StarMapActiveScenePreview.receiveStarmapPreviewFailed(
            scene, requestId, starmapId, message)
    }

    function receiveStarmapPreviewInvalidated(starmapId, revision) {
        StarMapActiveScenePreview.receiveStarmapPreviewInvalidated(
            scene, graphController, starmapId, revision)
    }

    function embedEntryInfo(instanceId) {
        return StarMapActiveScenePreview.embedEntryInfo(scene, graphController, instanceId)
    }

    function embedAtWorld(wx, wy) {
        return StarMapActiveSceneGeometry.embedAtWorld(
            graphController.embedsModel, wx, wy)
    }

    // ── 命中测试（active canvas world 坐标）──
    function findEmbedChromeAt(wx, wy) {
        return StarMapActiveSceneGeometry.findEmbedChromeAt(
            graphController.embedsModel, wx, wy, _safeZoom)
    }
    function findEmbedContentAt(wx, wy) {
        return StarMapActiveSceneGeometry.findEmbedContentAt(
            graphController.embedsModel, wx, wy, _safeZoom)
    }

    // 命中顺序：节点 → 子星图 chrome → 子星图内容 → 连线 → 空白。
    // 子星图内容区也是入口命中的一部分：整个圆就是"进入子星图"的入口。
    function hitTargetAtWorld(wx, wy) {
        if (starmapId === "")
            return null
        var previewHit = nodePreviewOnly
                && overlayContainsScenePoint(worldToScreenX(wx), worldToScreenY(wy))
        var node = previewHit ? graphController.getNode(editingNodeId) : graphController.findNodeAt(wx, wy)
        if (node) {
            return { owner: scene, scenePathKey: scenePathKey, starmapId: starmapId,
                     kind: "node", id: node.id, targetPath: nodePath(node.id),
                     localX: wx, localY: wy }
        }
        var chrome = findEmbedChromeAt(wx, wy)
        if (chrome) {
            return { owner: scene, scenePathKey: scenePathKey, starmapId: starmapId,
                     kind: "embed", id: chrome.instanceId,
                     targetPath: embedPath(chrome.instanceId),
                     localX: wx, localY: wy }
        }
        var inside = findEmbedContentAt(wx, wy)
        if (inside) {
            return { owner: scene, scenePathKey: scenePathKey, starmapId: starmapId,
                     kind: "embed", id: inside.instanceId,
                     targetPath: embedPath(inside.instanceId),
                     localX: wx, localY: wy }
        }
        var sx = worldToScreenX(wx)
        var sy = worldToScreenY(wy)
        var edge = null
        for (var j = edgeLabelRepeater.count - 1; j >= 0; --j) {
            var label = edgeLabelRepeater.itemAt(j)
            if (!label || !label.visible || sx < label.x || sx > label.x + label.width
                    || sy < label.y || sy > label.y + label.height)
                continue
            var hit = hitEdge(label.render.edgeId)
            if (hit && (label.directlySelected || !edge))
                edge = hit
            if (hit && label.directlySelected)
                break
        }
        if (!edge)
            edge = graphController.hitTestEdgeScreen(sx, sy, zoomLevel, panX, panY, _edgeHitScreenPx)
        if (edge) {
            return { owner: scene, scenePathKey: scenePathKey, starmapId: starmapId,
                     kind: "edge", id: edge.id, targetPath: null,
                     localX: wx, localY: wy }
        }
        return { owner: scene, scenePathKey: scenePathKey, starmapId: starmapId,
                 kind: "empty", id: "", targetPath: null,
                 localX: wx, localY: wy }
    }

    // ── 跨层关系规划（Core 唯一真相）──
    function planCrossLayerConnection(fromPath, toPath) {
        if (!starmapBackendRef || !fromPath || !toPath)
            return null
        var res = JSON.parse(starmapBackendRef.plan_cross_layer_connection(
                    JSON.stringify(fromPath), JSON.stringify(toPath)))
        if (!res || res.success !== true || !res.data)
            return null
        return res.data
    }
    // 独立画布模型下，能在 UI 里连线的两端都必须在当前活动画布内，
    // 因此宿主必须就是本画布（同一目标图的不同入口 route 不同，不算同一宿主）。
    function _planHostIsCurrent(plan) {
        if (!plan)
            return false
        if (plan.hostStarmapId !== starmapId)
            return false
        return _sameSegments(plan.hostSegments || [], pathSegments || [])
    }

    function commitEdgeWithPaths(fromPath, toPath) {
        return graphController.createEdgeWithPaths(fromPath, toPath, reserveConnectEdgeId())
    }

    function reserveConnectEdgeId() {
        var ic = interactionController
        if (ic.connectReservedEdgeId === "")
            ic.connectReservedEdgeId = starmapBackendRef.reserve_starmap_edge_id()
        return ic.connectReservedEdgeId
    }
    function commitLinkWithPaths(fromPath, toPath) {
        return graphController.createLinkWithPaths(fromPath, toPath)
    }

    // 候选边预览：宿主就是本画布，直接把 Core 规划出的两端交给本层 edge renderer。
    function prospectiveEdgeRenderForPlan(plan) {
        if (!plan || !graphController)
            return null
        return graphController.computeProspectiveEdgeRender(plan.from, plan.to, reserveConnectEdgeId())
    }

    // 拖动抓取会把侧栏中的指针坐标继续送给画布；这些位置不能命中被裁掉的节点。
    function connectTargetAtWorld(wx, wy) {
        var sx = worldToScreenX(wx)
        var sy = worldToScreenY(wy)
        return sx >= 0 && sx < interactiveWidth && sy >= 0 && sy < height
                ? hitTargetAtWorld(wx, wy) : null
    }

    // connect 预览线与正式边共用同一套几何真相（Core edge render）。
    property var _previewEdgeBatch: null
    readonly property var _livePreviewEdges: interactive && interactionController
            && interactionController.pointerMode === "connect"
            && interactionController.connectFromScenePathKey === scenePathKey ? _previewEdgeBatch : null
    function refreshConnectPreview() {
        StarMapActiveSceneInteraction.refreshConnectPreview(scene, graphController)
    }

    // 源形状朝目标点的边界交点（world 坐标）。与 Rust edge_render 的
    // line_rect_entry / line_circle_entry 同一套语义。
    function boundaryPointWorld(x, y, width, height, isEmbed, tx, ty) {
        return StarMapActiveSceneGeometry.boundaryPointWorld(
            x, y, width, height, isEmbed, tx, ty)
    }

    // ── Router API：唯一输入主人按 hit.owner 直接调用这里 ──
    function applyMoveDelta(dxQtScene, dyQtScene) {
        if (graphController.pendingSceneMove)
            return false
        var ic = interactionController
        if (!ic || ic.pointerMode !== "move" || ic.moveScenePathKey !== scenePathKey)
            return false
        var delta = qtSceneDeltaToWorld(dxQtScene, dyQtScene)
        ic.updateMove(ic.moveX + delta.x, ic.moveY + delta.y)
        // 等两个坐标都写完，再用同一份拖动位置更新连线。
        refreshEdges()
        return true
    }

    function finishMove() {
        var ic = interactionController
        var kind = ic.moveKind
        var id = ic.moveId
        var nx = ic.moveX
        var ny = ic.moveY
        if ((kind === "node" || kind === "embed") && id !== "") {
            var queued = graphController.queueSceneMove(kind, id, nx, ny, ic.moveTrajectory)
            logInteraction("move_end", kind, id, { "toX": nx, "toY": ny, "queued": queued })
        }
        ic.endMove()
    }

    function finishConnect() {
        var ic = interactionController
        var fromKind = ic.connectFromKind
        var fromId = ic.connectFromId
        var fromPath = ic.connectFromPath
        var hit = connectTargetAtWorld(ic.connectMouseX, ic.connectMouseY)
        var toPath = null
        var success = false
        var cancelled = true
        if (hit && (hit.kind === "node" || hit.kind === "embed")) {
            var sameTarget = hit.id === fromId && hit.kind === fromKind
            if (!sameTarget) {
                toPath = hit.targetPath
                var plan = planCrossLayerConnection(fromPath, toPath)
                if (_planHostIsCurrent(plan)) {
                    success = commitEdgeWithPaths(plan.from, plan.to)
                    cancelled = !success
                }
            }
        }
        logInteraction("connect_end", fromKind, fromId, {
            "fromPath": JSON.stringify(fromPath),
            "toPath": toPath ? JSON.stringify(toPath) : "",
            "hostPathKey": scenePathKey,
            "hostStarmapId": starmapId,
            "success": success,
            "cancel": cancelled
        })
        ic.endConnect()
        if (menuHost)
            menuHost.hideTouchPreview()
    }

    // linkArmed 下一次 tap 命中 node/embed → 建内部链接或重新指定。
    // 独立画布下两端都在当前画布，宿主就是本画布；"重新指定"只需更新本画布
    // 的 Link target（不存在跨层宿主迁移路径）。
    function finishLink(toHit) {
        var ic = interactionController
        var fromKind = ic.linkFromKind
        var fromId = ic.linkFromId
        var fromPath = ic.linkFromPath
        var toPath = null
        var success = false
        var cancelled = true
        var action = "create"
        if (toHit && (toHit.kind === "node" || toHit.kind === "embed")) {
            var sameTarget = toHit.id === fromId && toHit.kind === fromKind
            if (!sameTarget) {
                toPath = toHit.targetPath
                var plan = planCrossLayerConnection(fromPath, toPath)
                if (_planHostIsCurrent(plan)) {
                    if (ic.linkExistingId !== "") {
                        action = "update"
                        success = updateLink(ic.linkExistingId, {
                            target: plan.to,
                            clearLabel: false
                        })
                        cancelled = !success
                    } else {
                        success = commitLinkWithPaths(plan.from, plan.to)
                        cancelled = !success
                    }
                }
            }
        }
        logInteraction("link_end", fromKind, fromId, {
            "fromPath": JSON.stringify(fromPath),
            "toPath": toPath ? JSON.stringify(toPath) : "",
            "hostPathKey": scenePathKey,
            "hostStarmapId": starmapId,
            "action": action,
            "success": success,
            "cancel": cancelled
        })
        ic.cancelArmed()
        if (menuHost)
            menuHost.hideTouchPreview()
    }

    // 触屏长按后没移动就松手：关视觉层，弹出真正可点击的菜单。
    function finishContextPending() {
        var ic = interactionController
        var kind = ic.connectFromKind
        var id = ic.connectFromId
        ic.endContextPending()
        var center = itemCenterScene(kind, id)
        if (!center)
            return
        if (menuHost)
            menuHost.showLongPressMenu(kind, id, center.x, center.y, scene)
    }

    // ── 内部链接菜单（StarMapLink）──
    function listLinks() {
        return graphController.listLinks()
    }
    function deleteLink(linkId) {
        return graphController.deleteLink(linkId)
    }
    function updateLink(linkId, patch) {
        return graphController.updateLink(linkId, patch)
    }
    // 宿主感知的 Link 列表：本画布的 Link source 是 host-relative（segments 相对
    // starmapId），转成从根出发的绝对路径再与调用方的 sourcePath 比较。
    function listLinksForSource(sourcePath) {
        return StarMapActiveScenePaths.listLinksForSource(scene, graphController, sourcePath)
    }

    // ── 空白右键新建（无限画布：不做安全区 clamp）──
    function findFreeSpawnPoint(wx, wy) {
        return StarMapActiveSceneGeometry.findFreeSpawnPoint(
            graphController.nodesModel, wx, wy)
    }

    function overlapsExistingNode(x, y, w, h, padding) {
        return StarMapActiveSceneGeometry.overlapsExistingNode(
            graphController.nodesModel, x, y, w, h, padding)
    }

    function createNodeWithName(name, sceneX, sceneY, kind, body) {
        var spawn = findFreeSpawnPoint(sceneX, sceneY)
        return graphController.createNode(name, spawn.x, spawn.y, kind, body)
    }
    function createSubStarmapWithName(name, sceneX, sceneY) {
        var spawn = findFreeSpawnPoint(sceneX, sceneY)
        graphController.createSubStarmapAt(name, spawn.x, spawn.y)
    }

    // ── 边重绘：本画布 edgeRenders 只画本画布连线；瞬时 move 用共享状态机 override ──
    function currentMoveOverride() {
        return StarMapActiveSceneInteraction.currentMoveOverride(scene, graphController)
    }

    function refreshEdges() {
        StarMapActiveSceneInteraction.refreshEdges(scene, graphController)
    }

    function refreshAllEdges() {
        StarMapActiveSceneInteraction.refreshAllEdges(graphController)
    }

    Connections {
        target: scene.interactionController
        function onPointerModeChanged() {
            if (scene.interactionController.pointerMode !== "connect")
                scene._previewEdgeBatch = null
            if (scene.interactionController.pointerMode !== "move"
                    && !graphController.pendingSceneMove)
                graphController.clearDragEdgePreview()
        }
    }

    // Issue #1032：后台预览快照完成 / 失败都回到 GUI 线程；快照只按目标图
    // + graphRevision 替换，相机缩放不会触发这里。
    Connections {
        target: scene.starmapBackendRef
        function onStarmap_preview_graph_ready(requestId, starmapId, graphRevision, graphJson) {
            scene.receiveStarmapPreviewGraphReady(
                requestId, starmapId, graphRevision, graphJson)
        }
        function onStarmap_preview_ready(requestId, starmapId, graphRevision, snapshotJson) {
            scene.receiveStarmapPreviewReady(requestId, starmapId, graphRevision, snapshotJson)
        }
        function onStarmap_preview_failed(requestId, starmapId, message) {
            scene.receiveStarmapPreviewFailed(requestId, starmapId, message)
        }
        function onStarmap_preview_invalidated(starmapId, revision) {
            scene.receiveStarmapPreviewInvalidated(starmapId, revision)
        }
    }

    readonly property var renderedMove: currentMoveOverride()
    function isMovingNode(id) {
        return !!renderedMove && renderedMove.kind === "node" && renderedMove.id === id
    }
    function isMovingEmbed(id) {
        return !!renderedMove && renderedMove.kind === "embed" && renderedMove.id === id
    }

    // =========================================================================
    // 视觉层：全部按当前投影实时绘制（无 layer / 无预栅格化纹理）
    // =========================================================================

    // 对象快照只随布局或图内容更新。相机帧读取数组，不重新解析或触碰 ListModel。
    readonly property var _paintNodeRects: JSON.parse(graphController.objectNodesJson)
    readonly property var _paintEmbedRects: JSON.parse(graphController.objectEmbedsJson)
    // 引用对端所在的星图集合；当前画布之外的子星图入口也要随引用点亮。
    function collectAssetReferenceStarmaps(targets, assetId) {
        StarMapActiveSceneReferences.collectAssetReferenceStarmaps(
            targets, assetId, starmapBackendRef)
    }

    function starmapSubtreeContainsAny(rootId, targets, memo, visiting) {
        if (!rootId) return false
        if (Object.prototype.hasOwnProperty.call(memo, rootId))
            return memo[rootId]
        if (visiting[rootId]) return false
        var found = !!targets[rootId]
        if (!found && starmapBackendRef && starmapBackendRef.starmap_child_ids_json) {
            visiting[rootId] = true
            try {
                var envelope = JSON.parse(String(
                    starmapBackendRef.starmap_child_ids_json(rootId) || "{}"))
                var childIds = envelope && envelope.success === true && Array.isArray(envelope.data)
                        ? envelope.data : []
                for (var i = 0; i < childIds.length && !found; ++i) {
                    var childId = String(childIds[i])
                    if (!childId || visiting[childId]) continue
                    if (starmapSubtreeContainsAny(childId, targets, memo, visiting))
                        found = true
                }
            } catch (e) {
            }
            visiting[rootId] = false
        }
        memo[rootId] = found
        return found
    }

    readonly property var _referenceTargetStarmapIds: {
        var targets = ({})
        var refs = referenceNeighbors || []
        for (var i = 0; i < refs.length; ++i) {
            var row = refs[i]
            var ref = row && row.reference ? row.reference : row
            if (!ref || !ref.objectId) continue
            if (ref.kind === "nodeAsset") {
                scene.collectAssetReferenceStarmaps(targets, String(ref.objectId))
            } else if (ref.kind === "nodeInstance" || ref.kind === "starMapNode"
                    || ref.kind === "embedInstance" || ref.kind === "starMapEmbed") {
                var ownerId = String(ref.starmapId || "")
                if (ownerId) targets[ownerId] = true
            } else if (ref.kind === "starMap") {
                targets[String(ref.objectId)] = true
            }
        }
        // 当前画布内的对象由 nodeInstance/embedInstance 直接命中；
        // 子树检查只负责“当前画布里包含目标节点的子星图入口”。
        delete targets[String(starmapId)]
        return targets
    }

    readonly property var _referenceEmbedTargets: {
        return StarMapActiveSceneReferences.referenceEmbedTargets(scene, graphController)
    }

    readonly property var _referenceHighlightRects: {
        var refs = referenceNeighbors || []
        var assetIds = ({})
        var nodeInstanceIds = ({})
        var embedInstanceIds = ({})
        for (var i = 0; i < refs.length; ++i) {
            var row = refs[i]
            var ref = row && row.reference ? row.reference : row
            if (!ref || !ref.objectId) continue
            if (ref.kind === "nodeAsset") {
                assetIds[String(ref.objectId)] = true
            } else if ((ref.kind === "nodeInstance" || ref.kind === "starMapNode")
                    && String(ref.starmapId || "") === String(starmapId)) {
                nodeInstanceIds[String(ref.objectId)] = true
            } else if ((ref.kind === "embedInstance" || ref.kind === "starMapEmbed")
                    && String(ref.starmapId || "") === String(starmapId)) {
                embedInstanceIds[String(ref.objectId)] = true
            }
        }
        var nodeRects = {}
        var paintedNodes = _paintNodeRects || []
        for (var n = 0; n < paintedNodes.length; ++n) {
            var paintedNode = paintedNodes[n]
            if (paintedNode && paintedNode.id)
                nodeRects[String(paintedNode.id)] = paintedNode
        }
        var embedRects = {}
        var paintedEmbeds = _paintEmbedRects || []
        for (var e = 0; e < paintedEmbeds.length; ++e) {
            var paintedEmbed = paintedEmbeds[e]
            if (paintedEmbed && paintedEmbed.instanceId)
                embedRects[String(paintedEmbed.instanceId)] = paintedEmbed
        }
        var result = []
        var graph = graphController && graphController.graphData
                ? graphController.graphData : null
        var nodes = graph ? (graph.nodes || []) : []
        for (var a = 0; a < nodes.length; ++a) {
            var node = nodes[a]
            if (!node) continue
            var nodeId = String(node.id || "")
            var assetId = String(node.assetId || "")
            var matched = (assetId !== "" && assetIds[assetId])
                    || nodeInstanceIds[nodeId]
            var nodeRect = nodeRects[nodeId]
            if (!matched || !nodeRect) continue
            result.push({ kind: "node", id: nodeId, x: nodeRect.x, y: nodeRect.y,
                width: nodeRect.width, height: nodeRect.height })
        }
        var embeds = graphController ? (graphController.embedsModel || []) : []
        var embedHighlights = _referenceEmbedTargets || ({})
        for (var b = 0; b < embeds.length; ++b) {
            var embed = embeds[b]
            if (!embed) continue
            var embedId = String(embed.instanceId || "")
            var embedRect = embedRects[embedId]
            if ((!embedInstanceIds[embedId] && !embedHighlights[embedId]) || !embedRect)
                continue
            result.push({ kind: "embed", id: embedId, x: embedRect.x, y: embedRect.y,
                width: embedRect.width, height: embedRect.height })
        }
        return result
    }

    // 自动引用高亮只下发未被手动选中的对象：选中态已有自己的原生描边，
    // 选中的节点/子图不再叠自动高光。列表时同时捕获 activeSelection，
    // 让选中变化立即重算这两份 JSON。
    readonly property string _referenceHighlightNodesJson: {
        var rows = scene._referenceHighlightRects || []
        var selected = scene.activeSelection
        var selectedKind = selected ? String(selected.kind || "") : ""
        var selectedId = selected ? String(selected.itemId || "") : ""
        var nodes = []
        for (var i = 0; i < rows.length; ++i) {
            var row = rows[i]
            if (!row || row.kind !== "node") continue
            var id = String(row.id || "")
            if (id === "" || (selectedKind === "node" && selectedId === id)) continue
            nodes.push({ id: id, x: row.x, y: row.y,
                width: row.width, height: row.height })
        }
        return JSON.stringify(nodes)
    }

    readonly property string _referenceHighlightEmbedsJson: {
        var rows = scene._referenceHighlightRects || []
        var selected = scene.activeSelection
        var selectedKind = selected ? String(selected.kind || "") : ""
        var selectedId = selected ? String(selected.itemId || "") : ""
        var embeds = []
        for (var i = 0; i < rows.length; ++i) {
            var row = rows[i]
            if (!row || row.kind !== "embed") continue
            var id = String(row.id || "")
            if (id === "" || (selectedKind === "embed" && selectedId === id)) continue
            embeds.push({ instanceId: id, x: row.x, y: row.y,
                width: row.width, height: row.height })
        }
        return JSON.stringify(embeds)
    }

    function cardInteriorFillsViewport() {
        return StarMapActiveSceneGeometry.cardInteriorFillsViewport(
            scene, _paintNodeRects, _paintEmbedRects,
            objectLayer.cornerRadius, editOverlay._closingSnapshot)
    }
    readonly property bool viewportCoveredByCard: cardInteriorFillsViewport()

    // ── 连线：原生场景图批量三角形（Issue #1029）──
    // 普通边共用一个 QSGGeometryNode，高亮边共用另一个；不再为每条边
    // 创建全屏 Item + ShapePath。相机变化只触发这一层的顶点更新。
    StarMapActiveSceneEdgeLayers {
        id: edgeLayers
        host: scene
        graphController: graphController
    }

    Repeater {
        id: edgeLabelRepeater
        model: scene._livePreviewEdges
                ? scene._livePreviewEdges.existing.filter(function(edge) { return !!edge.label })
                : graphController.edgeLabels
        delegate: StarMapActiveSceneEdgeLabel {
            host: scene
            graphController: graphController
        }
    }

    Repeater {
        model: graphController.dragEdgeLabels
        delegate: StarMapActiveSceneEdgeLabel {
            host: scene
            graphController: graphController
            dragPreview: true
        }
    }

    // ── 节点：原生批量卡片 + 稳定世界坐标文字层（Issue #1035）──
    // 卡片 / 圆角 / 边框由原生图层一次提交完整 world 几何，相机变化只改
    // 一个变换矩阵。这里只保留文字：整层共用同一个相机变换，字体始终按
    // authored world 字号排版，不再逐节点改字号、卡片宽高或裁剪矩形。
    property int _visibleTextInstances: 0
    function adjustVisibleText(delta) {
        _visibleTextInstances = Math.max(0, _visibleTextInstances + delta)
    }
    function noteZoomFrame(durationMs) {
        objectLayer.note_zoom_frame(durationMs)
    }

    // 无法看到边框时用视口大小的纯色矩形；边缘一进入视口就交回原生矢量图层。
    Rectangle {
        anchors.fill: parent
        z: 1
        visible: scene.viewportCoveredByCard
        color: Qt.rgba(scene._surfaceContainer.r, scene._surfaceContainer.g,
                       scene._surfaceContainer.b, 1)
    }

    StarMapObjectLayer {
        id: objectLayer
        anchors.fill: parent
        visible: !scene.viewportCoveredByCard
        z: 1
        nodesJson: graphController.objectNodesJson
        embedsJson: graphController.objectEmbedsJson
        selectedKind: !scene.overviewDotsOnly && scene.activeSelection
                ? scene.activeSelection.kind : ""
        selectedId: scene.activeSelection ? scene.activeSelection.itemId : ""
        editingKind: scene.editingNodeId !== "" || editOverlay._closingSnapshot
                ? "node" : ""
        editingId: scene.editingNodeId !== ""
                ? scene.editingNodeId
                : (editOverlay._closingSnapshot
                   ? editOverlay._closingSnapshot.nodeId : "")
        editingProgress: editOverlay.transitionProgress
        // 原生 dragKind 没有变更通知，不能用它触发 dragId 的 QML 绑定。
        readonly property var moveOverride: scene.currentMoveOverride()
        dragKind: moveOverride ? moveOverride.kind : ""
        dragId: moveOverride ? moveOverride.id : ""
        dragX: moveOverride ? moveOverride.x : 0
        dragY: moveOverride ? moveOverride.y : 0
        zoomLevel: scene.zoomLevel
        panX: scene.panX
        panY: scene.panY
        anchorX: scene._worldAnchorX
        anchorY: scene._worldAnchorY
        reveal: scene.overviewDotsOnly ? 0 : scene.collapsingToOverview ? scene._reveal : 1
        revealDotRadiusPx: StarMapNodeMetrics.OVERVIEW_DOT_RADIUS
        // KDE 标准圆角：与按钮和其他矩形元素共享，平台插件可覆盖；
        // 不再读 DesignTokens.radiusSm（8），避免节点与原生 KDE 控件不一致。
        cornerRadius: Kirigami.Units.cornerRadius
        visibleTextCount: scene._visibleTextInstances
        nodeFillHex: String(scene.overviewDotsOnly ? scene.dt.textSecondary : scene._surfaceContainer)
        nodeBorderHex: String(scene.overviewDotsOnly ? scene.dt.textSecondary : scene._border)
        selectedBorderHex: String(scene._accent)
        embedFillHex: String(scene.overviewDotsOnly ? scene._border : scene.dt.surfaceContainerLow)
        embedBorderHex: String(scene.overviewDotsOnly ? scene._border : scene.dt.inverseSurface)
        nodeBorderPx: 1
        nodeSelectedBorderPx: 2
        embedBorderPx: scene.overviewDotsOnly ? 1 : 2
        embedSelectedBorderPx: scene.overviewDotsOnly ? 1 : 3
    }

    // 自动引用高亮复用同一个原生对象层与 SDF 形状/描边语义：
    // 圆角与子图入口圆壳和选中态走同一份顶点几何，只换语义色。
    // outlineOnly 让该层只画边框、不遮住卡片内容；被选中的对象已在上方 JSON 中剔除。
    StarMapObjectLayer {
        id: referenceHighlightLayer
        anchors.fill: parent
        visible: !scene.viewportCoveredByCard && !scene.overviewDotsOnly
        z: 1
        outlineOnly: true
        nodesJson: scene._referenceHighlightNodesJson
        embedsJson: scene._referenceHighlightEmbedsJson
        zoomLevel: scene.zoomLevel
        panX: scene.panX
        panY: scene.panY
        anchorX: scene._worldAnchorX
        anchorY: scene._worldAnchorY
        reveal: 1
        revealDotRadiusPx: StarMapNodeMetrics.OVERVIEW_DOT_RADIUS
        cornerRadius: Kirigami.Units.cornerRadius
        nodeFillHex: "#000000"
        embedFillHex: "#000000"
        nodeBorderHex: String(scene._referenceHighlightColor)
        embedBorderHex: String(scene._referenceHighlightColor)
        selectedBorderHex: String(scene._referenceHighlightColor)
        nodeBorderPx: 2
        embedBorderPx: 3
    }

    Item {
        id: nodeTextLayer
        // 世界 → 屏幕只在这里变换一次：平移相对稳定 anchor，缩放是整层
        // 统一矩阵。delegate 内部坐标始终是完整 authored world 尺寸。
        x: scene.panX + scene._worldAnchorX * scene._safeZoom
        y: scene.panY + scene._worldAnchorY * scene._safeZoom
        z: 2
        opacity: scene.collapsingToOverview ? scene._reveal : 1
        transform: Scale {
            origin.x: 0
            origin.y: 0
            xScale: scene._safeZoom
            yScale: scene._safeZoom
        }

        Repeater {
            id: nodeRepeater
            model: graphController.renderNodes
            // 模型行重建也可能触发 itemRemoved；只有节点确实从图里消失时才结束
            // 会话，不能让一次模型刷新清掉仍有效的草稿与编辑器。
            onItemRemoved: function(index, item) {
                scene.ensureEditingNodeExists()
            }

            delegate: Item {
                id: nodeItem
                required property var modelData

                readonly property var nodeData: modelData
                readonly property string nodeId: nodeData.id

                readonly property var closingSnapshot:
                    editOverlay._closingSnapshot
                    && editOverlay._closingSnapshot.nodeId === nodeId
                    ? editOverlay._closingSnapshot : null
                readonly property bool isMoving: scene.isMovingNode(nodeId)
                readonly property bool isEditing:
                    scene.editingNodeId === nodeId || closingSnapshot !== null
                readonly property real worldX: closingSnapshot
                        ? closingSnapshot.worldX
                        : isMoving
                            ? scene.renderedMove.x : nodeData.x
                readonly property real worldY: closingSnapshot
                        ? closingSnapshot.worldY
                        : isMoving
                            ? scene.renderedMove.y : nodeData.y
                readonly property real cardWidth: closingSnapshot
                        ? closingSnapshot.worldWidth
                        : nodeData.width !== undefined && nodeData.width > 0
                            ? nodeData.width : StarMapNodeMetrics.CARD_WIDTH
                readonly property real cardHeight: closingSnapshot
                        ? closingSnapshot.worldHeight
                        : nodeData.height !== undefined && nodeData.height > 0
                            ? nodeData.height : StarMapNodeMetrics.defaultNodeHeight()
                readonly property string bodyText: closingSnapshot
                        ? closingSnapshot.body : StarMapNodeMetrics.bodyOf(nodeData)
                readonly property string titleText: closingSnapshot
                        ? (closingSnapshot.title.length > 0
                           ? closingSnapshot.title : qsTr("未命名"))
                        : nodeData.title && nodeData.title.length > 0
                            ? nodeData.title : qsTr("未命名")

                // 只做完整视口可见性判断，不把交集写回对象尺寸。
                readonly property real screenX: scene.worldToScreenX(worldX)
                readonly property real screenY: scene.worldToScreenY(worldY)

                x: worldX - scene._worldAnchorX
                y: worldY - scene._worldAnchorY
                width: cardWidth
                height: cardHeight
                visible: nodeText.textVisible
                opacity: isEditing
                        ? Math.max(0, 1 - editOverlay.transitionProgress) : 1

                // 文字排版与视口裁剪由独立组件承担；节点 delegate 只负责卡片锚点 /
                // 移动覆盖 / 编辑关闭快照，坐标仍使用完整 authored world 尺寸。
                StarMapActiveSceneNodeText {
                    id: nodeText
                    host: scene
                    objectLayer: objectLayer
                    screenX: nodeItem.screenX
                    screenY: nodeItem.screenY
                    cardWidth: nodeItem.cardWidth
                    cardHeight: nodeItem.cardHeight
                    titleText: nodeItem.titleText
                    bodyText: nodeItem.bodyText
                }
            }
        }
    }

    // ── 子星图入口：矢量正圆 + 圆内微缩概览（不递归可交互子场景）──
    Repeater {
        id: embedRepeater
        model: graphController.embedsModel

        delegate: StarMapEmbed {
            id: embedItem
            required property var modelData

            readonly property var embedData: modelData
            readonly property bool isMoving: scene.isMovingEmbed(embedData.instanceId)
            readonly property real worldX: isMoving
                    ? scene.renderedMove.x : embedData.x
            readonly property real worldY: isMoving
                    ? scene.renderedMove.y : embedData.y

            dt: scene.dt
            parentScene: scene
            instanceId: embedData.instanceId
            targetStarmapId: embedData.targetStarmapId
            label: embedData.label
            isSelected: scene.selectionController
                    ? scene.selectionController.matches(scene.scenePathKey, "embed", embedData.instanceId)
                    : false
            isPressed: scene.interactionController
                    ? scene.interactionController.isPressedTarget(scene.scenePathKey, "embed", embedData.instanceId)
                    : false
            starmapBackendRef: scene.starmapBackendRef
            previewSnapshot: scene.previewSnapshots[embedData.targetStarmapId] || null
            previewInternalEdges: scene.previewInternalEdges[embedData.instanceId] || []

            readonly property real screenWidth:
                _finiteProduct(embedData.width, scene._safeZoom)
            readonly property real screenHeight:
                _finiteProduct(embedData.height, scene._safeZoom)
            readonly property real screenCenterX:
                scene.worldToScreenX(_finiteSum(worldX, embedData.width / 2))
            readonly property real screenCenterY:
                scene.worldToScreenY(_finiteSum(worldY, embedData.height / 2))
            readonly property real screenLeft:
                _finiteDifference(screenCenterX, screenWidth / 2)
            readonly property real screenTop:
                _finiteDifference(screenCenterY, screenHeight / 2)
            readonly property bool inViewport: scene.screenRectVisible(
                screenLeft, screenTop, screenWidth, screenHeight, 64)

            // Issue #1035：根对象就是真实投影圆；部分可见时只由场景视口
            // 裁像素，不再把“视口 ∩ 圆”写回 x/y/width/height。
            x: screenLeft
            y: screenTop
            width: screenWidth
            height: screenHeight
            visible: inViewport && !scene.overviewDotsOnly
            opacity: scene.collapsingToOverview ? scene._reveal : 1
            z: 2
            // Issue #949：只有走过渡的那个入口按同一个展开进度继续画圆壳。
            revealProgress: embedData.instanceId === scene.transitionEmbedId
                    ? scene.detailReveal : -1
        }
    }

    // ── Issue #949：过渡圆环（同一圆壳的放大描边 + 圆内表面）──
    // 只影响显示：圆心 / 半径由同一个 progress 现算 —— 进场是入口圆壳向
    // 视口中心放大到整圈出视口，出场从覆盖视口收向目标父帧的 Embed
    // 圆壳投影；圆内这段画面就是本层真实矢量内容（不是把圆点预览截图放大）。
    // 画在本层内容之下：圆外留给另一层（进场 = 旧父图，出场 = 新父图）。
    Rectangle {
        id: transitionRing
        visible: scene.ringVisible
        x: scene.ringCenterX - scene.ringRadius
        y: scene.ringCenterY - scene.ringRadius
        width: Math.max(0, scene.ringRadius) * 2
        height: Math.max(0, scene.ringRadius) * 2
        radius: width / 2
        color: scene.transitionRingColor
        border.color: scene.dt.inverseSurface
        border.width: scene.ringStrokeWidth
        antialiasing: true
        z: -1
    }

    // ── 场景级唯一节点编辑器（不挂在 Repeater delegate 内）──
    // 模型行更新 / 文本重测 / 保存成功都不会重建输入层。编辑卡以原节点
    // world 矩形为锚点；预览和编辑共用同一位置及字号，均不移动镜头。
    Rectangle {
        id: editOverlay
        objectName: "starMapNodeOverlay"

        // 草稿编辑范围以打开时为准，外部刷新不切走正文输入框。
        readonly property var editingNode: scene.editingNodeSnapshot
        readonly property real _padding: StarMapNodeMetrics.PADDING * scene._safeZoom
        // 节点投影矩形只由“打开会话时的 world 锚点 + 当前相机”计算，不读取
        // delegate 的瞬时 mapToItem 结果。展开 / 收起 / 镜头平移共用同一事实。
        function nodeRectNow() {
            var world = scene.editingAnchorWorldRect
            var closing = scene.editingNodeId !== "" ? null : _closingSnapshot
            if (!world && closing) {
                world = {
                    "x": closing.worldX,
                    "y": closing.worldY,
                    "width": closing.worldWidth,
                    "height": closing.worldHeight
                }
            }
            if (!world)
                return { x: 0, y: 0, width: 0, height: 0 }
            // 与节点 delegate 同一投影：先按真实 _safeZoom 得到 authored
            // 卡片矩形。编辑卡从真实左上角展开；
            // 镜头平移后同一 world 锚点会重新投影，不能用视口交集伪造锚点。
            var full = scene.projectWorldRect(world.x, world.y,
                                              world.width, world.height)
            if (!full)
                return { x: 0, y: 0, width: 0, height: 0 }
            return full
        }
        readonly property var _nodeRect: nodeRectNow()

        // 内容能铺开就铺开；超出画布的正文在卡片内滚动，不为露出卡片移动镜头。
        function expandedRectFor(r) {
            var w = r.width
            var bodyHeight = StarMapNodeMetrics.canEditBody(editingNode)
                    ? Math.max(bodyLineMetrics.height, bodyEdit.contentHeight)
                    : bodyLineMetrics.height
            var desired = _bodyTop + bodyHeight + _errorHeight + _padding
            var availableH = Math.max(0, scene.height - r.y)
            var h = Math.min(desired, Math.max(r.height, availableH))
            return { x: r.x, y: r.y, width: w, height: h }
        }
        readonly property var _expandedRect: expandedRectFor(_nodeRect)
        property real transitionProgress: 0
        property bool _transitionRunning: false
        property bool _closing: false
        property int _transitionGeneration: 0
        property int _expandGeneration: 0
        property int _collapseGeneration: 0
        property var _closingSnapshot: null
        property bool _syncingInputs: false
        property bool _activationPending: false
        property var _activationPoint: null
        property bool _animateActivation: true
        readonly property bool _inputReady: scene.hasActiveNodeEdit && !_closing
        readonly property bool _inputVisible: visible
                && scene.hasActiveNodeEdit && !_closing && !_transitionRunning
                && transitionProgress >= 1
        readonly property var _presentedRect: {
            var p = Math.max(0, Math.min(1, transitionProgress))
            return interpolateRect(_nodeRect, _expandedRect, p)
        }
        // 视觉父级在 Canvas 顶层时显式转换当前动画帧的 Scene 坐标。
        readonly property var _presentedHostPos: {
            var a = _presentedRect
            if (!parent || parent === scene)
                return Qt.point(a.x, a.y)
            var p = scene.mapToItem(parent, a.x, a.y)
            return Qt.point(p.x, p.y)
        }

        function interpolateRect(from, to, progress) {
            var p = Math.max(0, Math.min(1, progress))
            return {
                x: from.x + (to.x - from.x) * p,
                y: from.y + (to.y - from.y) * p,
                width: from.width + (to.width - from.width) * p,
                height: from.height + (to.height - from.height) * p
            }
        }

        function presentationSnapshot(node) {
            return {
                nodeId: node.id,
                worldX: node.x,
                worldY: node.y,
                worldWidth: node.width !== undefined
                        ? node.width : StarMapNodeMetrics.defaultNodeWidth(),
                worldHeight: node.height !== undefined
                        ? node.height : StarMapNodeMetrics.defaultNodeHeight(),
                title: node.title || "",
                body: StarMapNodeMetrics.bodyOf(node)
            }
        }

        function prepareExpand() {
            _transitionGeneration += 1
            expandAnimation.stop()
            collapseAnimation.stop()
            activationTimeout.stop()
            _activationPending = false
            transitionProgress = 0
            _transitionRunning = true
            _closing = false
            _closingSnapshot = null
        }

        function startExpand() {
            if (scene.editingNodeId === "" || _closing)
                return false
            if (!_transitionRunning)
                prepareExpand()
            transitionProgress = 0
            _expandGeneration = _transitionGeneration
            expandAnimation.start()
            return true
        }

        function finishCollapse() {
            transitionProgress = 0
            _transitionRunning = false
            _closing = false
            _closingSnapshot = null
        }

        function abortTransition() {
            _transitionGeneration += 1
            expandAnimation.stop()
            collapseAnimation.stop()
            finishCollapse()
        }

        function closeEdit() {
            if (scene.editingNodeId === "")
                return
            var nodeId = scene.editingNodeId
            var currentNode = graphController.getNode(nodeId)
            if (!currentNode) {
                scene.finishActiveNodeEdit()
                return
            }
            expandAnimation.stop()
            activationTimeout.stop()
            _activationPending = false
            _transitionGeneration += 1
            _collapseGeneration = _transitionGeneration
            _closingSnapshot = presentationSnapshot(currentNode)
            _closing = true
            _transitionRunning = true
            titleInput.focus = false
            bodyEdit.focus = false
            scene.finishActiveNodeEdit(true)
            if (transitionProgress <= 0) {
                finishCollapse()
                return
            }
            collapseAnimation.duration = motion.enabled
                    ? Math.max(1, Math.round(motion.paneMs * transitionProgress))
                    : 0
            collapseAnimation.start()
        }

        NumberAnimation {
            id: expandAnimation
            target: editOverlay
            property: "transitionProgress"
            to: 1
            duration: motion.paneMs
            easing.type: Easing.OutCubic
            onFinished: {
                if (scene.editingNodeId === "" || editOverlay._closing
                        || editOverlay._expandGeneration
                            !== editOverlay._transitionGeneration)
                    return
                editOverlay.transitionProgress = 1
                editOverlay._transitionRunning = false
            }
        }
        NumberAnimation {
            id: collapseAnimation
            target: editOverlay
            property: "transitionProgress"
            to: 0
            duration: motion.paneMs
            easing.type: Easing.InCubic
            onFinished: {
                if (editOverlay._closing
                        && editOverlay._collapseGeneration
                            === editOverlay._transitionGeneration)
                    editOverlay.finishCollapse()
            }
        }

        // _presentedRect 是 Scene 局部坐标；视觉父级在 Canvas 顶层时显式换算。
        // 会话或关闭快照保持可见；文本控件从会话开始接收输入，辅助控件在展开后显示。

        // Issue #987：编辑器视觉父级在 Router 之上；对象所有权仍属于本 Scene，
        // 切图/销毁时随 Scene 一并回收，不保留透明点击层或第二份编辑器。
        parent: scene.editOverlayHost ? scene.editOverlayHost : scene
        // 节点快照保证有效会话与收起展示都有稳定几何；节点真正删除时结束会话。
        visible: scene.hasActiveNodeEdit || scene.nodePreviewOnly || _closing
        x: _presentedHostPos.x
        y: _presentedHostPos.y
        width: _nodeRect.width
        height: _presentedRect.height
        opacity: transitionProgress
        enabled: _inputReady || scene.nodePreviewOnly
        radius: 10
        color: scene._surfaceContainer
        border.color: scene._accent
        border.width: 2
        clip: true
        z: 30
        property bool _bodyInputReported: false
        property bool _titleInputReported: false

        function activationFailed(reason) {
            scene.logInteraction("node_edit_activation_failed", "node", scene.editingNodeId, {
                "reason": reason,
                "visible": visible,
                "width": width,
                "height": height,
                "gesture": scene.editingGestureId,
                "button": scene.editingGestureButton
            })
            return false
        }

        // 节目的一次性初始化：先把草稿灌进两个输入控件，并用标志阻止
        // onTextChanged 把初始值当成用户输入回写。
        function syncInputsFromDraft() {
            _syncingInputs = true
            titleInput.text = scene.editingTitleDraft
            bodyEdit.text = scene.editingBodyDraft
            _syncingInputs = false
            _titleInputReported = false
            _bodyInputReported = false
            bodyFlick.contentY = 0
        }

        // 会话建立后请求激活。若 width/height 尚未完成布局，则等 onWidthChanged /
        // onHeightChanged 再试；超时仍无有效尺寸就取消整个会话，绝不留下半成品
        // 编辑层永久拦截画布手势。
        function requestActivation(hitPoint, animate) {
            if (!scene.hasActiveNodeEdit || _closing)
                return false
            _activationPending = true
            _activationPoint = hitPoint
            _animateActivation = animate
            if (animate)
                syncInputsFromDraft()
            activationTimeout.restart()
            return tryActivate()
        }

        function tryActivate() {
            if (!_activationPending)
                return false
            if (!scene.hasActiveNodeEdit || _closing) {
                _activationPending = false
                activationTimeout.stop()
                return false
            }
            if (!visible || width <= 0 || height <= 0)
                return false
            _activationPending = false
            activationTimeout.stop()
            var bodyEditable = StarMapNodeMetrics.canEditBody(editingNode)
            var p = _activationPoint
            if (bodyEditable && (!p || p.y >= _expandedRect.y + _bodyTop)) {
                var bodyPos = p ? bodyEdit.mapFromItem(scene, p.x, p.y) : null
                bodyEdit.cursorPosition = bodyPos
                        ? bodyEdit.positionAt(bodyPos.x, bodyPos.y) : bodyEdit.length
                bodyEdit.forceActiveFocus()
            } else {
                var titlePos = p ? titleInput.mapFromItem(scene, p.x, p.y) : null
                titleInput.forceActiveFocus()
                if (titlePos)
                    titleInput.cursorPosition = titleInput.positionAt(titlePos.x)
                else
                    titleInput.selectAll()
            }
            var titleFocus = titleInput.activeFocus
            var bodyFocus = bodyEdit.activeFocus
            if (!bodyFocus && !titleFocus) {
                activationFailed("focus_not_granted")
                scene.cancelActiveNodeEdit()
                return false
            }
            scene.logInteraction("node_edit_ready", "node", scene.editingNodeId, {
                "visible": visible,
                "titleFocus": titleFocus,
                "bodyFocus": bodyFocus,
                "focusTarget": bodyFocus ? "body" : "title",
                "overlayRect": {
                    "x": x, "y": y, "width": width, "height": height
                },
                "gesture": scene.editingGestureId,
                "button": scene.editingGestureButton
            })
            if (_animateActivation)
                startExpand()
            return true
        }

        onWidthChanged: tryActivate()
        onHeightChanged: tryActivate()

        Timer {
            id: activationTimeout
            interval: 500
            repeat: false
            onTriggered: {
                if (!editOverlay._activationPending)
                    return
                editOverlay._activationPending = false
                editOverlay.activationFailed("activation_timeout")
                scene.cancelActiveNodeEdit()
            }
        }

        function focusCurrent() {
            if (!_inputReady)
                return
            if (StarMapNodeMetrics.canEditBody(editingNode))
                bodyEdit.forceActiveFocus()
            else
                titleInput.forceActiveFocus()
        }

        function scheduleAutosave() {
            if (_inputReady && hasDraftChanges)
                nodeAutosave.restart()
        }

        Timer {
            id: nodeAutosave
            interval: 400
            onTriggered: editOverlay.commitEdit(false)
        }

        function commitEdit(closeAfterSave) {
            nodeAutosave.stop()
            if (scene.editingNodeId === "")
                return true
            if (_closing)
                return false
            // 有会话但编辑器不可见/无尺寸：不能当作保存成功，草稿必须保留。
            if (!visible || width <= 0 || height <= 0) {
                scene.logInteraction("node_edit_commit_blocked", "node", scene.editingNodeId, {
                    "reason": "overlay_not_ready",
                    "visible": visible,
                    "gesture": scene.editingGestureId,
                    "button": scene.editingGestureButton
                })
                return false
            }
            if (scene.editingSaving)
                return false
            // IME 预编辑期间不提交，把 Enter 留给候选确认。
            if (titleInput.inputMethodComposing || bodyEdit.inputMethodComposing)
                return false
            var nextTitle = titleInput.text.trim()
            if (nextTitle.length === 0) {
                scene.editingError = qsTr("名称不能为空")
                scene.logInteraction("node_edit_commit", "node", scene.editingNodeId, {
                    "success": false, "reason": "empty_title",
                    "gesture": scene.editingGestureId,
                    "button": scene.editingGestureButton
                })
                if (closeAfterSave)
                    titleInput.forceActiveFocus()
                return false
            }
            var node = graphController.getNode(scene.editingNodeId)
            if (!node) {
                scene.ensureEditingNodeExists()
                return !scene.hasActiveNodeEdit
            }
            var initial = scene.editingNodeSnapshot
            var currentTitle = (node.title || "").trim()
            var currentBody = StarMapNodeMetrics.bodyOf(node)
            var currentBodyEditable = StarMapNodeMetrics.canEditBody(node)
            var nextBody = bodyEdit.text
            var initialTitle = initial.title.trim()
            var initialBody = StarMapNodeMetrics.bodyOf(initial)
            var titleChanged = nextTitle !== initialTitle && nextTitle !== currentTitle
            var bodyChanged = StarMapNodeMetrics.canEditBody(initial)
                    && nextBody !== initialBody
                    && (!currentBodyEditable || nextBody !== currentBody)
            // 不同字段可各自保存；同一字段已被改过则保留草稿和已落盘内容。
            if ((titleChanged && currentTitle !== initialTitle)
                    || (bodyChanged && (!currentBodyEditable || currentBody !== initialBody))) {
                scene.editingError = qsTr("节点已在别处修改，草稿已保留")
                scene.logInteraction("node_edit_commit", "node", scene.editingNodeId, {
                    "success": false, "reason": "field_conflict",
                    "gesture": scene.editingGestureId,
                    "button": scene.editingGestureButton
                })
                return false
            }
            // 字段分别保存：什么都没改就直接关闭，不发无意义的 title/content。
            if (!titleChanged && !bodyChanged) {
                scene.logInteraction("node_edit_commit", "node", scene.editingNodeId, {
                    "success": true, "reason": "unchanged",
                    "gesture": scene.editingGestureId,
                    "button": scene.editingGestureButton
                })
                scene.editingError = ""
                if (closeAfterSave)
                    closeEdit()
                return true
            }
            scene.editingSaving = true
            scene.editingError = ""
            var result = scene.commitNodeEdit(node,
                                              titleChanged ? nextTitle : null,
                                              bodyChanged ? nextBody : null)
            scene.editingSaving = false
            if (!result || result.success !== true) {
                scene.editingError = result && result.message
                        ? result.message : qsTr("保存失败，请重试")
                scene.logInteraction("node_edit_commit", "node", scene.editingNodeId, {
                    "success": false, "reason": "save_failed",
                    "titleChanged": titleChanged, "bodyChanged": bodyChanged,
                    "gesture": scene.editingGestureId,
                    "button": scene.editingGestureButton
                })
                return false
            }
            scene.logInteraction("node_edit_commit", "node", scene.editingNodeId, {
                "success": true, "reason": "saved",
                "titleChanged": titleChanged, "bodyChanged": bodyChanged,
                "gesture": scene.editingGestureId,
                "button": scene.editingGestureButton
            })
            // Rebase only successfully written fields. An external change to some
            // other field must not be picked up as a new local edit.
            scene.editingNodeSnapshot = {
                title: titleChanged ? nextTitle : initial.title,
                content: {
                    type: StarMapNodeMetrics.contentTypeOf(initial),
                    body: bodyChanged ? nextBody : initialBody
                }
            }
            if (closeAfterSave)
                closeEdit()
            return true
        }

        readonly property bool hasDraftChanges: editingNode !== null
            && (scene.editingTitleDraft.trim() !== editingNode.title.trim()
                || scene.editingBodyDraft !== StarMapNodeMetrics.bodyOf(editingNode)
                || titleInput.inputMethodComposing || bodyEdit.inputMethodComposing)
        readonly property string editStatusText: scene.editingNodeMissing
            ? qsTr("节点已删除，草稿可复制") : scene.editingError
        readonly property real _errorHeight: editStatusText.length > 0
            ? Math.max(18, editErrorText.implicitHeight) : 0
        readonly property real _titleHeight: Math.max(titlePreview.implicitHeight, titleInput.implicitHeight)
        readonly property real _bodyTop: _padding + _titleHeight + StarMapNodeMetrics.TITLE_BODY_GAP * scene._safeZoom
        readonly property real _bodyHeight: Math.max(0,
            height - _bodyTop - _errorHeight - _padding)

        FontMetrics {
            id: bodyLineMetrics
            font: bodyEdit.font
        }

        // Native graph text: preserve the metrics and rendering of the canvas typography.
        Text {
            id: titlePreview
            x: editOverlay._padding
            y: editOverlay._padding
            width: Math.max(0, parent.width - 2 * x)
            visible: scene.nodePreviewOnly
            text: scene.editingTitleDraft
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            font.pixelSize: scene._nodeTitlePixelSize
            font.weight: Font.DemiBold
            color: scene._textPrimary
        }

        TextInput {
            id: titleInput
            objectName: "starMapNodeTitleInput"
            x: editOverlay._padding
            y: editOverlay._padding
            visible: editOverlay._inputReady
            width: Math.max(0, parent.width - 2 * x)
            height: editOverlay._titleHeight
            color: scene._textPrimary
            font.pixelSize: scene._nodeTitlePixelSize
            font.weight: Font.DemiBold
            activeFocusOnPress: true
            selectByMouse: true
            clip: true
            padding: 0
            // 选区底色交给 RoundedTextSelection 自绘，文字保持正文色。
            selectionColor: "transparent"
            selectedTextColor: scene._textPrimary

            onActiveFocusChanged: {
                if (editOverlay._inputReady) {
                    scene.logInteraction("node_edit_focus_changed", "node",
                                         scene.editingNodeId, {
                        "focusTarget": "title",
                        "activeFocus": activeFocus,
                        "length": text.length,
                        "imeComposing": inputMethodComposing
                    })
                }
            }
            onTextChanged: {
                if (editOverlay._inputReady && !editOverlay._syncingInputs) {
                    scene.editingTitleDraft = text
                    editOverlay.scheduleAutosave()
                }
            }
            onInputMethodComposingChanged: {
                if (!inputMethodComposing)
                    editOverlay.scheduleAutosave()
            }
            onTextEdited: {
                if (editOverlay._inputReady && !editOverlay._titleInputReported) {
                    editOverlay._titleInputReported = true
                    scene.logInteraction("node_edit_title_changed", "node",
                                         scene.editingNodeId, {
                        "length": text.length,
                        "focusTarget": activeFocus ? "title" : "other",
                        "imeComposing": inputMethodComposing
                    })
                }
            }
            Keys.onReturnPressed: function(event) {
                if (titleInput.inputMethodComposing)
                    return
                if (event.modifiers & Qt.ControlModifier)
                    scene.commitActiveNodeEdit()
                else if (StarMapNodeMetrics.canEditBody(editOverlay.editingNode))
                    bodyEdit.forceActiveFocus()
                else
                    scene.commitActiveNodeEdit()
                event.accepted = true
            }
            Keys.onEnterPressed: function(event) {
                if (titleInput.inputMethodComposing)
                    return
                if (event.modifiers & Qt.ControlModifier)
                    scene.commitActiveNodeEdit()
                else if (StarMapNodeMetrics.canEditBody(editOverlay.editingNode))
                    bodyEdit.forceActiveFocus()
                else
                    scene.commitActiveNodeEdit()
                event.accepted = true
            }
            Keys.onEscapePressed: function(event) {
                scene.commitActiveNodeEdit()
                event.accepted = true
            }

            RoundedTextSelection {
                target: titleInput
            }
        }

        // Native graph text: preserve the metrics and rendering of the canvas typography.
        Text {
            anchors.left: parent.left
            anchors.leftMargin: 10
            anchors.right: parent.right
            anchors.rightMargin: 10
            y: editOverlay._bodyTop
            visible: editOverlay._inputVisible && editOverlay.editingNode !== null
                     && !StarMapNodeMetrics.canEditBody(editOverlay.editingNode)
            text: qsTr("引用内容仅支持修改名称")
            color: scene._textMuted
            font.pixelSize: 12
            wrapMode: Text.Wrap
            enabled: false
        }

        Flickable {
            id: bodyFlick
            x: editOverlay._padding
            y: editOverlay._bodyTop
            width: Math.max(0, parent.width - 2 * x)
            height: editOverlay._bodyHeight
            visible: (editOverlay._inputReady || scene.nodePreviewOnly) && editOverlay.editingNode !== null
                     && StarMapNodeMetrics.canEditBody(editOverlay.editingNode)
            clip: true
            contentWidth: width
            contentHeight: bodyEdit.contentHeight + 2
            boundsBehavior: Flickable.StopAtBounds
            flickableDirection: Flickable.VerticalFlick
            // 让 TextEdit 独占文本点击、选区与拖动；正文滚动由滚轮和光标可见性驱动。
            interactive: false

            // Native graph text: preserve the metrics and rendering of the canvas typography.
            Text {
                x: 3
                y: 2
                visible: editOverlay._inputReady && bodyEdit.text.length === 0
                text: qsTr("输入节点内容")
                color: scene._textMuted
                font.pixelSize: scene._nodeBodyPixelSize
                enabled: false
            }

            WheelHandler {
                target: null
                acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
                blocking: false
                onWheel: function(event) {
                    // 触控板按实际像素滚动；鼠标滚轮保留角度增量的步长。
                    const deltaY = event.pixelDelta.y || event.angleDelta.y
                    if (!deltaY) {
                        event.accepted = false
                        return
                    }
                    const maxY = Math.max(0, bodyFlick.contentHeight - bodyFlick.height)
                    bodyFlick.contentY = Math.max(0, Math.min(maxY, bodyFlick.contentY - deltaY))
                    // 包括到达上下边界，正文上垂直滚动也不交给画布缩放。
                    event.accepted = true
                }
            }

            TextEdit {
                id: bodyEdit
                objectName: "starMapNodeBodyInput"
                enabled: editOverlay._inputReady
                readOnly: scene.nodePreviewOnly
                width: bodyFlick.width
                height: Math.max(bodyFlick.height, contentHeight)
                color: scene._textPrimary
                font.pixelSize: scene._nodeBodyPixelSize
                wrapMode: TextEdit.Wrap
                textFormat: TextEdit.PlainText
                activeFocusOnPress: true
                selectByMouse: true
                padding: 0
                // 选区底色交给 RoundedTextSelection 自绘，文字保持正文色。
                selectionColor: "transparent"
                selectedTextColor: scene._textPrimary

                onActiveFocusChanged: {
                    if (editOverlay._inputReady) {
                        scene.logInteraction("node_edit_focus_changed", "node",
                                             scene.editingNodeId, {
                            "focusTarget": "body",
                            "activeFocus": activeFocus,
                            "length": text.length,
                            "imeComposing": inputMethodComposing
                        })
                    }
                }
                onTextChanged: {
                    if (editOverlay._inputReady && !editOverlay._syncingInputs) {
                        scene.editingBodyDraft = text
                        editOverlay.scheduleAutosave()
                    }
                }
                onInputMethodComposingChanged: {
                    if (!inputMethodComposing)
                        editOverlay.scheduleAutosave()
                }
                onTextEdited: {
                    if (editOverlay._inputReady && !editOverlay._bodyInputReported) {
                        editOverlay._bodyInputReported = true
                        scene.logInteraction("node_edit_body_changed", "node",
                                             scene.editingNodeId, {
                            "length": text.length,
                            "focusTarget": activeFocus ? "body" : "other",
                            "imeComposing": inputMethodComposing
                        })
                    }
                }
                onCursorRectangleChanged: {
                    if (!editOverlay._inputReady)
                        return
                    var maxY = Math.max(0, bodyFlick.contentHeight - bodyFlick.height)
                    var top = bodyFlick.contentY
                    var bottom = top + bodyFlick.height
                    var cursorTop = cursorRectangle.y
                    var cursorBottom = cursorTop + cursorRectangle.height
                    if (cursorTop < top)
                        bodyFlick.contentY = Math.max(0, Math.min(maxY, cursorTop))
                    else if (cursorBottom > bottom)
                        bodyFlick.contentY = Math.max(0, Math.min(maxY,
                            cursorBottom - bodyFlick.height))
                }
                Keys.onPressed: function(event) {
                    if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
                            && (event.modifiers & Qt.ControlModifier)) {
                        scene.commitActiveNodeEdit()
                        event.accepted = true
                    } else if (event.key === Qt.Key_Escape) {
                        scene.commitActiveNodeEdit()
                        event.accepted = true
                    }
                }

                RoundedTextSelection {
                    target: bodyEdit
                }
            }
        }

        // Native graph text: preserve the metrics and rendering of the canvas typography.
        Text {
            id: editErrorText
            anchors.left: parent.left
            anchors.leftMargin: 10
            anchors.right: parent.right
            anchors.rightMargin: 10
            anchors.bottom: parent.bottom
            anchors.bottomMargin: editOverlay._padding
            height: editOverlay._errorHeight
            visible: editOverlay._inputVisible && editOverlay.editStatusText.length > 0
            text: editOverlay.editStatusText
            color: scene._error
            font.pixelSize: 11
            wrapMode: Text.Wrap
            verticalAlignment: Text.AlignVCenter
        }


    }

    // ── 加载 / 错误提示 ──
    // Native graph text: preserve the metrics and rendering of the canvas typography.
    Text {
        anchors.centerIn: parent
        visible: scene.starmapId !== "" && !scene.ready && scene.errorMessage === ""
        text: qsTr("加载中…")
        color: scene._textMuted
        font.pointSize: dt.fontSmPt
        z: 20
    }
}
