// =============================================================================
// StarMapGraphController.qml — 星图图控制器
// =============================================================================
//
// 层级：Linux_qt UI 层（QML 逻辑控制器）
// 职责：加载/保存星图图数据+布局、节点/边增删改、选区管理
// 拆分：显示模型与几何在 StarMapGraphModel.js，编辑命令与链接操作在
//       StarMapGraphCommands.js，拖动边预览在 StarMapGraphEdgePreview.js；
//       本文件保留公开属性/方法/信号与事件编排。
// 约束：
//   - 纯状态管理，不包含 UI 渲染
//   - 通过 starmapBackendRef 调用 AppBackend (Rust QObject)
//   - 图数据通过 AppBackend 暴露的对象/数组 DTO 与 Core 层交互
//
// 数据流：starmapBackendRef (DTO) → controller (graphData) → Canvas (nodesModel/edgesModel)
// =============================================================================

import QtQuick
import QtQml.Models
import "StarMapGraphModel.js" as StarMapGraphModel
import "StarMapGraphCommands.js" as StarMapGraphCommands
import "StarMapGraphEdgePreview.js" as StarMapGraphEdgePreview

QtObject {
    id: controller

    property string starmapId: ""
    property string rootStarmapId: ""
    property var pathSegments: []
    property var starmapBackendRef: null
    // Issue #984：平台文本排版器（StarMapNodeMeasurer）。图数据加载时用它
    // 一次量完整张图，不带“未打开子图按 64 猜”的第二种几何。
    property var textMeasurer: null
    property string errorMessage: ""
    property var graphData: null
    property var frozenRenderState: null
    // 稳定行身份模型：更新节点只 set 对应 row，不整体替换数组。
    // Repeater 因此不会销毁重建正在交互的 delegate。
    property ListModel nodesModel: ListModel { id: nodesListModel }
    // 已排好版的对象行；只换图、编辑或落盘移动时更新。
    property var _nodeRenderRows: []
    readonly property var renderNodes: frozenRenderState ? frozenRenderState.nodes : nodesModel
    property var edgesModel: []
    property var edgeRenders: []
    // 祖先关系只参与绘制，不加入本图可编辑的边模型。
    property var projectedEdges: []
    property var _projectionAncestors: []
    property string _projectionRouteKey: ""
    // Issue #1029：传给原生连线图层的稳定 JSON 与只含标签的轻量模型。
    // 数组变化时才 stringify 一次，不再每帧/每次命中都序列化全部边。
    property string edgeRendersJson: "[]"
    // 拖动层不改正式几何：每次手势只查一次关联边，只发布这部分临时边。
    property string dragAnchorId: ""
    property string dragEdgesJson: "[]"
    property var dragEdgeLabels: []
    property var _dragIncidentEdges: []
    property var pendingSceneMove: null
    property int _nextMoveRequest: 0
    property var _appliedMoveEvent: null
    property real _dragOriginX: 0
    property real _dragOriginY: 0
    // Issue #1035：节点卡片与子图圆壳的完整 world 几何快照。只在图数据 /
    // 布局 / 拖动落盘确实变化时更新；相机缩放平移不再生成或序列化对象几何。
    property string objectGeometryJson: "[]"
    property string objectNodesJson: "[]"
    property string objectEmbedsJson: "[]"
    property var edgeLabels: []
    property real edgeLabelPointSize: 10
    property TextMetrics edgeLabelMetrics: TextMetrics {
        font.pointSize: controller.edgeLabelPointSize * 0.6
    }
    onEdgeLabelPointSizeChanged: {
        _sceneCacheDirty = true
        computeEdgeRenders(null)
    }
    property string _previewRouteKey: ""
    property var _previewRouteBatch: null
    // Issue #1029 评论：缓存按「场景实例 + 活动星图 + 导航路径」隔离；同一
    // Canvas 过渡期两份 Scene、或同图从不同 Embed 入口打开时都不能共享命中
    // / 连线缓存，销毁时也只能释放自己这一个 key。
    readonly property string sceneInstanceId:
        starmapBackendRef ? starmapBackendRef.create_scene_instance_id() : ""
    readonly property string sceneCacheKey:
        sceneInstanceId + "::" + starmapId + "::" + pathKey
    property bool _sceneCacheDirty: true
    // 统一的世界锚点：节点 / 边 / Embed 的局部坐标都相对它，父级只保留
    // 视口中心相对的 double 平移与 zoom，避免巨大世界坐标进入场景图。
    property real worldAnchorX: 0
    property real worldAnchorY: 0
    // 记录上一个 key，切图时只释放旧画布缓存，不整表清空。
    property string _lastSceneCacheKey: ""
    // 图内容身份：同一 starmapId 且数据未变时不重复测量布局 / 重建模型。
    // 交互 route 身份仍由 sceneCacheKey 单独承担。
    property string _graphContentKey: ""
    // 共享图数据缓存（Canvas 持有）：按 starmapId 保存 DTO + revision 身份，
    // 同一 route 往返 / 新建 Scene 时不再重复读 Core。写入成功后必须 force 刷新。
    property var graphDataCache: null
    property var ancestorProjectionCache: null
    property string loadedStarmapId: ""
    property string loadedGraphKey: ""
    // 分段耗时：区分 Core 读取/QML 模型与几何构建，避免把同步 QML
    // 耗时误当成 GPU 帧耗时。
    property real lastGraphLoadMs: 0
    property real lastModelBuildMs: 0
    // Issue #796 评论 5886483653: 子星图 Embed 显示模型，从 graphData.embeds 派生。
    property var embedsModel: []

    onSceneCacheKeyChanged: {
        if (_lastSceneCacheKey !== "" && starmapBackendRef)
            starmapBackendRef.release_scene_cache(_lastSceneCacheKey)
        _lastSceneCacheKey = sceneCacheKey
        _sceneCacheDirty = true
    }

    // 场景销毁时只释放自己的显示缓存，避免旧画布 / 过渡层残留几何。
    Component.onDestruction: {
        if (starmapBackendRef && sceneCacheKey !== "")
            starmapBackendRef.release_scene_cache(sceneCacheKey)
    }

    // Issue #1010：同机其他进程（如 MCP）修改星图后，通过 Core 事件流
    // 增量感知并重新读取图数据，避免继续用旧 graphData 覆盖外部修改。
    // 一个 Canvas 的活动 Scene 共用事件位置；退场快照不消费这条流。
    property bool observeWorkspaceChanges: true
    property QtObject workspaceEventCursor: QtObject { property double offset: -1 }
    property Timer workspaceChangeTimer: Timer {
        interval: 1500
        repeat: true
        running: controller.observeWorkspaceChanges && controller.loadedStarmapId !== ""
        onTriggered: controller.pollWorkspaceChanges()
    }

    // 首个快照前建立基线；基线之后到达的事件由活动 Scene 消费。

    // Issue #814 评论 5935285879: 共享选中控制器与本 Scene 的 pathKey。
    // selectNode/selectEdge/selectEmbed/clearSelection 改成调用共享 selectionController，
    // 选择身份带当前 pathKey。nodesModel/edgesModel/embedsModel 只保存图数据，
    // 不再把 isSelected 当模型状态反复浅拷贝。
    property var selectionController: null
    property string pathKey: "root"

    // Issue #805 评论 5908703621 问题 3 / #822 评论 5972215936：Embed chrome
    // 命中区域几何常量。与 StarMapEmbed.qml 的 _chromeHeight / _borderSlop 保持一致。
    // 圆内只有顶部标题带 + 圆周边框算 chrome，圆内其余区域返回 null（childContent）。
    readonly property int _chromeHeight: 24
    readonly property int _borderSlop: 6

    // Issue #822 评论 5972215936: Embed 外壳是正圆，world 尺寸恒定 = 直径 200，
    // 与星图视口约定的默认文档直径同值；见 src/starmap_view 的视口实现。
    // 不再有 240×220 的矩形卡片尺寸：档位只改渲染细节，不改外壳几何。
    readonly property int _embedDiameter: 200

    signal graphChanged()
    // Issue #1035：完整对象几何（world 坐标 / 宽高）发生变化。相机变化不发此信号。
    signal objectGeometryChanged()
    // 工作区事件流出现外部改动时发出原始事件列表；活动场景据此刷新子星图
    // 预览快照，但不会因为相机缩放 / 平移重算任何预览。
    signal workspaceActivity(var events, var structureEvents)
    // 只有真正落盘成功的节点/嵌入结构或标题变化才发出；位置、镜头、
    // 边和链接变化不触发导航树重载。
    signal structureChanged()
    signal selectionCleared()
    signal nodeSelected(var node)
    signal edgeSelected(var edge)
    signal embedSelected(var embed)

    function setError(msg) {
        errorMessage = msg || ""
    }

    function clearError() { errorMessage = ""; }

    // Issue #1036：星图成功写操作是真实人工前台活动的起点；纯加载/相机
    // 平移缩放不调用这里，也不会产生创作时长。
    function noteHumanActivity() {
        if (starmapId !== "" && starmapBackendRef
                && starmapBackendRef.note_starmap_operation)
            starmapBackendRef.note_starmap_operation(starmapId)
    }

    function initializeWorkspaceEventCursor() {
        if (!observeWorkspaceChanges || workspaceEventCursor.offset >= 0
                || !starmapBackendRef || !starmapBackendRef.workspace_changes_since_json)
            return
        // Core 只返回完整行后的偏移。必须在读快照之前取得，避免漏掉
        // 读图与开始轮询之间由另一进程提交的变更。
        var res = normalizeBackendResult(starmapBackendRef.workspace_changes_since_json(0), "")
        if (res && res.success)
            workspaceEventCursor.offset = (res.data || {}).nextOffset || 0
    }

    // A local deletion has already committed Core events. Drain the same batch now
    // so the periodic reader does not rebuild the graph and tree a second time.
    function pollWorkspaceChanges(localDeletion) {
        if (!starmapBackendRef || starmapId === "" || pendingSceneMove) return
        var res = normalizeBackendResult(starmapBackendRef.workspace_changes_since_json(Math.max(0, workspaceEventCursor.offset)), "")
        var page = res && res.success ? res.data || {} : {}
        if (res && res.success)
            workspaceEventCursor.offset = page.nextOffset || 0
        var events = page.events || []
        var structureEvents = []
        var needLoadGraph = localDeletion === true
        var projectionChanged = false
        for (var i = 0; i < events.length; i++) {
            var event = events[i]
            if (event.kind !== "starmap" && event.kind !== "starmapStructure")
                continue
            // Issue #1028：新建 / 绑定 / 嵌入 / 解绑 / 删除等结构变更由 Core
            // 发出 starmapStructure；左栏需要按真实 starmapId 重载，而不是把
            // 重绘当成写入成功。
            // 节点删除（含旧传送门）也可能只有对象事件，删除修订为 0。
            var deletedEntranceOrNode = event.kind === "starmap" && event.revision === 0
                    && (event.objectType === "starmap_node" || event.objectType === "starmap_embed")
            if (event.kind === "starmapStructure" || deletedEntranceOrNode)
                structureEvents.push(event)
            if ((event.kind === "starmapStructure" || event.objectType === "starmap_edge")
                    && _projectionAncestors.indexOf(event.starmapId) >= 0)
                projectionChanged = true
            if (event.starmapId === starmapId) {
                var applied = _appliedMoveEvent
                if (applied && event.kind === "starmap" && event.objectType === applied.type
                        && event.objectId === applied.id && event.revision === applied.revision) {
                    _appliedMoveEvent = null
                } else {
                    needLoadGraph = true
                }
            }
            else if (graphDataCache)
                delete graphDataCache[event.starmapId]
        }
        if (projectionChanged)
            refreshAncestorEdges(true)
        if (needLoadGraph)
            loadGraph(true)
        else if (projectionChanged && _sceneCacheDirty)
            computeEdgeRenders(null)
        if (structureEvents.length > 0 || localDeletion === true)
            structureChanged()
        if (events.length > 0)
            workspaceActivity(events, structureEvents)
    }

    function refreshAncestorEdges(force) {
        if (!force && _projectionRouteKey === sceneCacheKey)
            return
        if (pathSegments.length === 0) {
            projectedEdges = []
            _projectionAncestors = []
            _projectionRouteKey = sceneCacheKey
            return
        }
        var cache = ancestorProjectionCache
        var cached = cache && cache.get(pathKey)
        if (!force && cached && cached.starmapId === starmapId
                && cached.ancestors.every(function(id, index) {
                    var source = graphDataCache[id]
                    return source && source.stamp === cached.sourceStamps[index]
                })) {
            projectedEdges = cached.edges
            _projectionAncestors = cached.ancestors
            _projectionRouteKey = sceneCacheKey
            _sceneCacheDirty = true
            return
        }
        if (cached)
            cache.delete(pathKey)

        var res = JSON.parse(starmapBackendRef.project_ancestor_starmap_edges(
                                 rootStarmapId, JSON.stringify(pathSegments)))
        if (!res.success) {
            if (_projectionRouteKey !== sceneCacheKey) {
                projectedEdges = []
                _projectionAncestors = []
            }
            return
        }
        _projectionRouteKey = sceneCacheKey
        _projectionAncestors = res.data.ancestors
        projectedEdges = res.data.edges
        if (cache && graphDataCache) {
            // 本地写入替换图快照，工作区事件则使快照失效。任一祖先变化，
            // 都重新请求 Core 投影，而不是拿做过的旧连线继续画。
            // 只保留快照标记，不让投影缓存延长旧图 DTO 的生命周期。
            var stamps = res.data.ancestors.map(function(id) {
                var source = graphDataCache[id]
                return source ? source.stamp : null
            })
            if (stamps.every(function(stamp) { return !!stamp })) {
                if (cache.size >= 16)
                    cache.delete(cache.keys().next().value)
                cache.set(pathKey, { starmapId: starmapId, ancestors: res.data.ancestors,
                    sourceStamps: stamps, edges: res.data.edges })
            }
        }
        _sceneCacheDirty = true
    }

    function revisionOfNode(nodeId) {
        return StarMapGraphCommands.revisionOfNode(controller, nodeId)
    }

    function revisionOfEdge(edgeId) {
        return StarMapGraphCommands.revisionOfEdge(controller, edgeId)
    }

    function revisionOfEmbed(instanceId) {
        return StarMapGraphCommands.revisionOfEmbed(controller, instanceId)
    }

    function labelEditSnapshot(kind, id) {
        if (!graphData)
            return null
        var embed = kind === "embed" ? getEmbed(id) : null
        var portal = embed && embed.legacyPortalNodeId
        var items = kind === "edge" ? graphData.edges : portal ? graphData.nodes : graphData.embeds
        var item = (items || []).find(function(value) {
            return kind === "edge" ? value.id === id
                    : portal ? value.id === portal : value.instanceId === id
        })
        if (!item)
            return null
        return {
            label: (portal ? item.title : item.label) || "",
            expectedRevision: item.updatedAt,
            expectedDefinitionRevision: portal ? item.definitionRevision : undefined
        }
    }

    function revisionOfLink(linkId) {
        return StarMapGraphCommands.revisionOfLink(controller, linkId)
    }

    function withExpectedRevision(patch, revision) {
        return StarMapGraphCommands.withExpectedRevision(controller, patch, revision)
    }

    // 用 Core 返回的完整对象替换 graphData 中的规范对象。
    // 只改显示模型会留下旧的 updatedAt，下一次 expectedRevision 会误报冲突。
    function _replaceGraphObject(collection, idKey, objectId, updated) {
        return StarMapGraphCommands.replaceGraphObject(controller, collection, idKey, objectId, updated)
    }

    // 本地落到 Core 的图内容 / 位置变化也要让共享预览缓存失效；镜头、
    // 选择和拖拽临时帧不调用这里。
    function invalidatePreviewCache() {
        if (!starmapBackendRef || !starmapId
                || !starmapBackendRef.invalidate_starmap_preview)
            return
        starmapBackendRef.invalidate_starmap_preview(starmapId, 0, "")
    }

    function _reloadOnConflict(res) {
        if (res && res.errorCode === "CONFLICT") {
            loadGraph(true)
            return true
        }
        return false
    }

    // 诊断保留内部错误码；用户看到可以照着处理的提示。
    function backendErrorText(res, fallback) {
        var code = res && res.errorCode
        if (code)
            starmapBackendRef.record_interaction("object_mutation_failed", pathKey,
                starmapId, "", "", JSON.stringify({ errorCode: code }))
        if (code === "CONFLICT")
            return qsTr("这个星图对象已更新，请重新确认后再试")
        if (code === "IO_ERROR")
            return qsTr("写入失败，请检查空间和权限")
        return fallback
    }

    function normalizeBackendResult(raw, fallbackMessage) {
        // Issue #1072：后端统一返回 QString JSON envelope，在调用边界解析一次。
        var value = raw
        if (typeof raw === "string") {
            try {
                value = JSON.parse(raw)
            } catch (e) {
                value = null
            }
        }
        if (value && value.success !== undefined) return value;
        setError(fallbackMessage);
        return { success: false };
    }

    function ensureBackend() {
        if (!starmapBackendRef) {
            setError(qsTr("星图后端未初始化"));
            return false;
        }
        return true;
    }

    // invalidatePreview=true 只用于确实已经持久化成功、需要让父级预览重算
    // 的写操作。普通打开 / 切换 / 事件触发的 loadGraph 是只读入口，不能
    // 让共享预览缓存失效。
    function snapshotForTransition() {
        return {
            graphData: graphData, graphKey: loadedGraphKey,
            nodes: _nodeRenderRows, embeds: embedsModel,
            geometry: objectGeometryJson, nodesJson: objectNodesJson, embedsJson: objectEmbedsJson,
            anchorX: worldAnchorX, anchorY: worldAnchorY,
            edgeRenders: edgeRenders, edgeRendersJson: edgeRendersJson, edgeLabels: edgeLabels
        };
    }

    function loadGraph(invalidatePreview) {
        // 首次工作区事件可能先于活动 Scene 的完成回调。等排版器接好，
        // 避免以默认高度建模后，同一图修订被缓存而跳过真实排版。
        if (starmapId === "" || !textMeasurer) return;
        // 过渡层只展示已发布的几何，不重新读 Core、投影祖先或写入命中缓存。
        if (frozenRenderState) {
            if (loadedStarmapId === starmapId) return;
            graphData = frozenRenderState.graphData;
            embedsModel = frozenRenderState.embeds;
            worldAnchorX = frozenRenderState.anchorX;
            worldAnchorY = frozenRenderState.anchorY;
            objectGeometryJson = frozenRenderState.geometry;
            objectNodesJson = frozenRenderState.nodesJson;
            objectEmbedsJson = frozenRenderState.embedsJson;
            edgeRenders = frozenRenderState.edgeRenders;
            edgeRendersJson = frozenRenderState.edgeRendersJson;
            edgeLabels = frozenRenderState.edgeLabels;
            loadedGraphKey = frozenRenderState.graphKey;
            loadedStarmapId = starmapId;
            return;
        }
        if (!ensureBackend()) return;
        initializeWorkspaceEventCursor();
        refreshAncestorEdges(false)

        // 同图缓存命中：只重建当前 Scene 的模型，不再读 Core，也不做整图
        // JSON 序列化。写入成功 / 工作区事件 / 冲突重载必须传 true 强制刷新。
        var cached = graphDataCache ? graphDataCache[starmapId] : null
        if (invalidatePreview !== true && cached && cached.graph) {
            if (loadedStarmapId === starmapId && graphData === cached.graph) {
                // 通往同一张图的另一条路径仍要为新键发布命中和连线几何。
                if (_sceneCacheDirty)
                    computeEdgeRenders(null);
                return;
            }
            graphData = cached.graph;
            _graphContentKey = cached.contentKey;
            _sceneCacheDirty = true;
            var cachedBuildStarted = Date.now();
            buildModels(false);
            computeEdgeRenders(null);
            lastGraphLoadMs = 0;
            lastModelBuildMs = Date.now() - cachedBuildStarted;
            // 活动画布以 loadedStarmapId 判定就绪；必须先建完可命中的模型。
            loadedGraphKey = cached.contentKey;
            loadedStarmapId = starmapId;
            graphChanged();
            return;
        }

        var loadStarted = Date.now();
        var res = normalizeBackendResult(starmapBackendRef.get_starmap_graph(starmapId), qsTr("加载星图数据失败"));
        lastGraphLoadMs = Date.now() - loadStarted;
        if (res.success) {
            clearError();
            var graph = res.data.graph;
            // Localized presentation stays outside the authoritative node DTO.
            graph.missingNodeDefinitionIds = res.data.missingNodeDefinitionIds || [];
            // Core 的 package_revision 是跨 Scene 稳定的内容身份；不再每次
            // JSON.stringify 整张图。
            var revision = graph && graph.packageRevision !== undefined
                    ? String(graph.packageRevision) : "0";
            var contentKey = String(starmapId) + "::" + revision;
            // 共享节点的标题与正文可能更新而图包修订不变。
            if (invalidatePreview !== true && graphData
                    && contentKey === _graphContentKey && !_sceneCacheDirty) {
                lastModelBuildMs = 0;
                loadedStarmapId = starmapId;
                loadedGraphKey = contentKey;
                return;
            }
            if (graphDataCache)
                graphDataCache[starmapId] = { graph: graph, contentKey: contentKey, stamp: {} }
            _graphContentKey = contentKey;
            graphData = graph;
            _sceneCacheDirty = true;
            if (invalidatePreview === true)
                invalidatePreviewCache();
            // 结构通知与几何缓存提交分离：先更新模型、同步一次缓存并算一次边，
            // 最后才通知视图；视图不再触发第二遍全图计算。
            var buildStarted = Date.now();
            buildModels(false);
            computeEdgeRenders(null);
            lastModelBuildMs = Date.now() - buildStarted;
            loadedGraphKey = contentKey;
            loadedStarmapId = starmapId;
            console.debug("[starmap-perf] starmap=" + starmapId
                          + " revision=" + revision
                          + " graphLoadMs=" + lastGraphLoadMs
                          + " modelBuildMs=" + lastModelBuildMs);
            graphChanged();
        } else {
            setError(qsTr("加载星图数据失败"));
        }
    }

    function updateWorldAnchor() {
        var anchor = StarMapGraphModel.worldAnchor(nodesModel, embedsModel)
        if (!anchor)
            return
        if (Math.abs(anchor.x - worldAnchorX) > 0.01)
            worldAnchorX = anchor.x
        if (Math.abs(anchor.y - worldAnchorY) > 0.01)
            worldAnchorY = anchor.y
    }

    // Issue #1035：对象几何是完整 world 事实，和相机变换彻底分离。
    // 这里只在模型真正变化时发布一次；原生图层相机变化只切换矩阵。
    function publishObjectGeometry() {
        var snapshot = StarMapGraphModel.objectGeometry(nodesModel, embedsModel, objectGeometryJson)
        if (!snapshot)
            return
        objectGeometryJson = snapshot.geometryJson
        objectNodesJson = snapshot.nodesJson
        objectEmbedsJson = snapshot.embedsJson
        objectGeometryChanged()
    }

    function buildModels(notify) {
        var model = StarMapGraphModel.buildModelData(graphData, starmapId, textMeasurer,
                _embedDiameter, qsTr("节点内容缺失"), qsTr("未命名"))
        var desiredNodes = model.nodes
        _nodeRenderRows = desiredNodes;
        if (loadedStarmapId !== starmapId) {
            // 不同画布不需要维持旧委托；一次添加整批行，避免逐行同步。
            nodesModel.clear();
            if (desiredNodes.length > 0)
                nodesModel.append(desiredNodes);
        } else {
            syncNodeRows(desiredNodes);
        }
        edgesModel = model.edges;
        embedsModel = model.embeds;

        updateWorldAnchor();
        publishObjectGeometry();
        if (!frozenRenderState)
            clearMissingSelection();
        if (notify !== false)
            graphChanged();
    }

    function getNode(id) {
        for (var i = 0; i < nodesModel.count; i++) {
            var node = nodesModel.get(i);
            if (node.id === id) return node;
        }
        return null;
    }

    function _nodeRowIndex(id) {
        for (var i = 0; i < nodesModel.count; i++) {
            if (nodesModel.get(i).id === id) return i;
        }
        return -1;
    }

    function _sameNodeRow(rowNode, desired) {
        return StarMapGraphModel.sameNodeRow(rowNode, desired)
    }

    // 稳定行身份同步：已有节点只更新 row 的字段，只有新增/删除才增删行。
    // 这样 Repeater 的 delegate 在编辑保存、拖动落盘、文本重测时不会被重建。
    function syncNodeRows(desiredNodes) {
        StarMapGraphModel.syncNodeRows(nodesModel, desiredNodes)
    }

    function findNodeAt(wx, wy) {
        if (!ensureBackend()) return null;
        var res = normalizeBackendResult(starmapBackendRef.hit_test_scene_node(sceneCacheKey, wx, wy), "");
        if (res.success && res.data) {
            return getNode(res.data);
        }
        return null;
    }

    // Issue #793 评论 5884923277: copyObject 保留供其它需要浅拷贝的路径使用。
    function copyObject(src) {
        var dst = {}
        for (var key in src)
            dst[key] = src[key]
        return dst
    }

    // Issue #814 评论 5935285879: applySelection 数组重建已删除。
    // nodesModel/edgesModel/embedsModel 只保存图数据，不再把 isSelected 当模型
    // 状态反复浅拷贝。选中状态统一由共享 selectionController 维护，
    // Node/Embed/Edge 的 isSelected 从 selectionController.matches 派生。
    // 保留空 applySelection 仅为兼容可能的外部调用，不再重建数组。
    function applySelection(nodeId, edgeId, embedId) {
        if (selectionController) {
            if (nodeId !== "")
                selectionController.select(pathKey, "node", nodeId)
            else if (edgeId !== "")
                selectionController.select(pathKey, "edge", edgeId)
            else if (embedId !== "")
                selectionController.select(pathKey, "embed", embedId)
            else
                selectionController.clear()
        }
    }

    function clearSelection() {
        if (selectionController)
            selectionController.clear()
        selectionCleared()
    }

    // 本层模型已经应用最新的图。目录或其他端删除对象后，不保留它的选中身份。
    function clearMissingSelection() {
        var selected = selectionController ? selectionController.identity : null
        if (!selected || selected.scenePathKey !== pathKey)
            return
        var selectedId = selected.itemId
        var kind = selected.kind
        if ((kind === "node" && !getNode(selectedId))
                || (kind === "embed" && !getEmbed(selectedId))
                || (kind === "edge" && !edgesModel.some(function(edge) {
                    return edge.id === selectedId
                })))
            clearSelection()
    }

    function selectNode(nodeId) {
        if (selectionController)
            selectionController.select(pathKey, "node", nodeId)
        var node = getNode(nodeId)
        if (node) nodeSelected(node)
        return node
    }

    function selectEdge(edgeId) {
        if (selectionController)
            selectionController.select(pathKey, "edge", edgeId)
        var edge = null
        for (var i = 0; i < edgesModel.length; i++) {
            if (edgesModel[i].id === edgeId) { edge = edgesModel[i]; break }
        }
        if (edge) edgeSelected(edge)
        return edge
    }

    // Issue #796 评论 5886483653: Embed 选中。
    function selectEmbed(instanceId) {
        if (selectionController)
            selectionController.select(pathKey, "embed", instanceId)
        var embed = getEmbed(instanceId)
        if (embed) embedSelected(embed)
        return embed
    }

    function getEmbed(instanceId) {
        for (var i = 0; i < embedsModel.length; i++) {
            if (embedsModel[i].instanceId === instanceId) return embedsModel[i]
        }
        return null
    }

    // Issue #805 评论 5908703621 问题 4：Controller 不再自己生成完整路径，
    // 只返回当前 Embed 的一个 segment。Canvas 的 embedPath() 用 pathSegments.concat
    // 拼完整路径，这样第 N 层连线端点不会退化成第一层。
    function embedPathSegment(instanceId) {
        var embed = getEmbed(instanceId)
        if (embed && embed.legacyPortalNodeId) {
            return {
                type: "enterPortal",
                instanceId: null,
                nodeId: embed.legacyPortalNodeId
            }
        }
        return {
            type: "enterEmbed",
            instanceId: instanceId,
            nodeId: null
        }
    }

    // Issue #822 评论 5977278030：路径段 → UI instanceId 的映射不再由 QML 持有。
    // 深路径投影（含旧 portal 归一身份）只存在于 Rust edge_render 的
    // resolve_edge_endpoint_anchor；QML 拉线预览把路径整条交给平台 edge renderer，
    // 不再需要、也不应该再抄一份身份映射。

    // Issue #822 评论 5972215936：Embed 是正圆，命中先做圆内判定：
    // 圆外哪怕还在外接矩形里，也必须继续判为空白 / 下面的对象。
    // 圆内再分：顶部标题带、圆周边框 → chrome；其余圆内区域 → childContent。
    // 纯本地几何判断，不需要后端。
    function _embedCircle(em) {
        return {
            cx: em.x + em.width / 2,
            cy: em.y + em.height / 2,
            radius: Math.min(em.width, em.height) / 2
        }
    }

    function _insideEmbedCircle(em, wx, wy) {
        var c = _embedCircle(em)
        var dx = wx - c.cx
        var dy = wy - c.cy
        return dx * dx + dy * dy <= c.radius * c.radius
    }

    // 圆周边框：由内半径到圆边之间的一圈（不是外接矩形的四条边）。
    function _insideEmbedBorderRing(em, wx, wy) {
        var c = _embedCircle(em)
        var dx = wx - c.cx
        var dy = wy - c.cy
        var inner = c.radius - _borderSlop
        return dx * dx + dy * dy >= inner * inner
    }

    // findEmbedChromeAt 只判断 chrome 命中区域（顶部标题带 + 圆周边框），
    // 圆内其余区域返回 null。父 Canvas 不再把整个 Embed 矩形判成命中。
    function findEmbedChromeAt(wx, wy) {
        for (var i = 0; i < embedsModel.length; i++) {
            var em = embedsModel[i]
            if (!_insideEmbedCircle(em, wx, wy)) continue
            // 顶部标题带（圆内、从圆顶往下 _chromeHeight 高）
            if (wy <= em.y + _chromeHeight) return em
            // 圆周边框
            if (_insideEmbedBorderRing(em, wx, wy)) return em
        }
        return null
    }

    // Issue #814 评论 5945557717 问题 1: findEmbedContentAt 判断"圆内、
    // 但不在 chrome 的区域"——即子星图 contentViewport 的命中区域。
    // 父 Scene 的 pointer_press 据此把合法的子场景内部点击记成 childContent，
    // 不再冒充 empty（empty 应只表示坐标/命中错误）。带 instanceId。
    // 纯本地几何判断，不需要后端。
    function findEmbedContentAt(wx, wy) {
        for (var i = 0; i < embedsModel.length; i++) {
            var em = embedsModel[i]
            if (!_insideEmbedCircle(em, wx, wy)) continue
            // 排除 chrome 区域（顶部标题带 + 圆周边框），命中 chrome 不算 content
            if (wy <= em.y + _chromeHeight) continue
            if (_insideEmbedBorderRing(em, wx, wy)) continue
            return em
        }
        return null
    }

    // Issue #793 评论 5884923277: createNode 接收 title，不再写死"新节点"。
    function createNode(title, wx, wy, kind, body) {
        return StarMapGraphCommands.createNode(controller, title, wx, wy, kind, body)
    }

    // Issue #796 评论 5887280405: 用 fromPath/toPath 建边（path 版）。
    function createEdgeWithPaths(fromPath, toPath, reservedId) {
        return StarMapGraphCommands.createEdgeWithPaths(controller, fromPath, toPath, reservedId)
    }

    // Issue #984：patch 原样交给后端（content 也是 patch 的一部分）。
    // 返回 { success, message }：成功后才退出编辑，失败保留草稿。
    function updateNode(nodeId, patch) {
        return StarMapGraphCommands.updateNode(controller, nodeId, patch)
    }

    function deleteNode(nodeId) {
        StarMapGraphCommands.deleteNode(controller, nodeId)
    }

    function updateEdge(edgeId, patch) {
        StarMapGraphCommands.updateEdge(controller, edgeId, patch)
    }

    function deleteEdge(edgeId) {
        StarMapGraphCommands.deleteEdge(controller, edgeId)
    }

    // Issue #796 评论 5886483653: Embed 增删改（供右键菜单复用）。
    function updateEmbed(instanceId, patch) {
        StarMapGraphCommands.updateEmbed(controller, instanceId, patch)
    }

    function deleteEmbed(instanceId) {
        StarMapGraphCommands.deleteEmbed(controller, instanceId)
    }

    // Issue #798: Controller 是图操作唯一入口；子星图走 Core 原子创建接口。
    function createSubStarmapAt(title, wx, wy) {
        StarMapGraphCommands.createSubStarmapAt(controller, title, wx, wy)
    }

    // 保留抬手位置的临时预览，直到后台收到真实写盘回执和正式排线路径。
    function queueSceneMove(kind, id, x, y, trajectory) {
        return StarMapGraphCommands.queueSceneMove(controller, kind, id, x, y, trajectory)
    }

    function applySavedSceneMove(move, updated) {
        return StarMapGraphCommands.applySavedSceneMove(controller, move, updated)
    }

    property Connections sceneMoveReplies: Connections {
        target: controller.starmapBackendRef
        ignoreUnknownSignals: true
        function onStarmap_scene_move_finished(key, requestId, resultJson, edgesJson) {
            var move = controller.pendingSceneMove
            if (!move || move.sceneKey !== key || move.requestId !== requestId)
                return
            controller.pendingSceneMove = null
            controller.clearDragEdgePreview()
            if (key !== controller.sceneCacheKey)
                return
            var failure = move.kind === "embed" ? qsTr("更新子星图入口失败") : qsTr("更新节点位置失败")
            var result = controller.normalizeBackendResult(resultJson, failure)
            if (!result.success) {
                controller._reloadOnConflict(result)
                controller.setError(controller.backendErrorText(result, failure))
                return
            }
            controller.clearError()
            controller.noteHumanActivity()
            if (!edgesJson || !controller.applySavedSceneMove(move, result.data)) {
                // 后台期间场景缓存有其他更新，旧路由不能覆盖；重新读取 Core。
                controller.loadGraph(true)
                return
            }
            controller._appliedMoveEvent = { type: move.objectType, id: move.objectId,
                                             revision: result.data.updatedAt }
            controller._sceneCacheDirty = false
            controller._previewRouteKey = ""
            controller._previewRouteBatch = null
            controller.publishEdgeRenders(JSON.parse(edgesJson), edgesJson)
            controller.graphChanged()
        }
    }

    // 边端点解析用的本层 node layout（含旧 portal 归一条目）。
    // computeEdgeRenders 与候选边预览共用同一份几何，避免两处拼装漂移。
    function nodeLayoutEntries(moveOverride) {
        return StarMapGraphModel.nodeLayoutEntries(nodesModel, embedsModel, graphData, moveOverride)
    }

    function embedLayoutEntries(moveOverride) {
        return StarMapGraphModel.embedLayoutEntries(embedsModel, moveOverride)
    }

    function syncSceneCache() {
        if (!ensureBackend() || !graphData) return false;
        // 正常选择 / pointerMode 变化不重传整图；只有图、布局或位置真的
        // 变化（_replaceGraphObject / loadGraph）才同步一次显示缓存。
        if (!_sceneCacheDirty)
            return true;
        var displayGraph = Object.assign({}, graphData);
        var usedIds = Object.create(null);
        graphData.edges.forEach(function(edge) { usedIds[edge.id] = true; });
        var displayProjections = projectedEdges.map(function(edge) {
            var ordinal = 0;
            var id = "projection:" + ordinal + ":" + edge.id;
            // 只读投影有独立显示 ID，不能占用本图可编辑关系的 ID。
            while (usedIds[id])
                id = "projection:" + (++ordinal) + ":" + edge.id;
            usedIds[id] = true;
            return Object.assign({}, edge, { id: id });
        });
        displayGraph.edges = graphData.edges.concat(displayProjections);
        var labelMetrics = {};
        // 标签在 0.4 倍以上才显示，且字号至少为 0.6 倍。按该临界点折算
        // 实测文字和内边距，避免每次缩放重算路由。
        for (var i = 0; i < displayGraph.edges.length; ++i) {
            var edge = displayGraph.edges[i];
            if (edge.label) {
                edgeLabelMetrics.text = edge.label;
                labelMetrics[edge.id] = [(Math.max(edgeLabelMetrics.advanceWidth,
                                                  edgeLabelMetrics.boundingRect.width) + 10) / 0.4,
                                         (edgeLabelMetrics.height + 4) / 0.4];
            }
        }
        displayGraph.display = {
            labelMetrics: labelMetrics,
            readOnlyEdgeIds: displayProjections.map(function(edge) { return edge.id; })
        };
        _previewRouteKey = "";
        _previewRouteBatch = null;
        var res = normalizeBackendResult(starmapBackendRef.sync_starmap_scene(
            sceneCacheKey,
            JSON.stringify(displayGraph),
            JSON.stringify(nodeLayoutEntries(null)),
            JSON.stringify(embedLayoutEntries(null))), "");
        if (res.success === true)
            _sceneCacheDirty = false;
        return res.success === true;
    }

    function clearDragEdgePreview() {
        StarMapGraphEdgePreview.clearDragEdgePreview(controller)
    }

    function updateDragEdgePreview(move) {
        StarMapGraphEdgePreview.updateDragEdgePreview(controller, move)
    }

    function computeEdgeRenders(moveOverride) {
        if (!ensureBackend() || !graphData) return;
        if (moveOverride && (moveOverride.kind === "node" || moveOverride.kind === "embed")
                && moveOverride.id !== undefined) {
            updateDragEdgePreview(moveOverride)
            return
        }
        clearDragEdgePreview();
        updateWorldAnchor();
        if (!syncSceneCache())
            return;
        var res = normalizeBackendResult(starmapBackendRef.compute_scene_edge_renders(
            sceneCacheKey, "", "", 0, 0, false), "");
        if (res.success && res.data)
            publishEdgeRenders(res.data, JSON.stringify(res.data))
    }

    function publishEdgeRenders(renders, json) {
        if (json === edgeRendersJson)
            return
        edgeRenders = renders
        edgeRendersJson = json
        edgeLabels = renders.filter(function(edge) { return !!edge.label })
    }

    // Issue #822 评论 5977278030：候选边预览（拉线用）。
    // 把 prospective LCA 规划出的 from/to 路径交给平台 edge renderer，
    // 在现有边表上临时追加候选边后只取它自己的 render：
    // Node 矩形 / Embed 圆周、旧 portal 归一、深路径投影、已有反向边时的
    // 双向偏移全部与正式的松手结果同源，QML 不需要再抄第二份几何。
    // 返回 null 表示端点当前无法在宿主图定位（退回自由预览）。
    function computeProspectiveEdgeRender(fromPath, toPath, reservedId) {
        if (!graphData) return null;
        if (!ensureBackend()) return null;
        if (!syncSceneCache()) return null;
        var fromJson = JSON.stringify(fromPath);
        var toJson = JSON.stringify(toPath);
        var key = reservedId + "\n" + fromJson + "\n" + toJson;
        if (key === _previewRouteKey) return _previewRouteBatch;
        var res = normalizeBackendResult(starmapBackendRef.compute_scene_prospective_edge_render(
            sceneCacheKey,
            fromJson,
            toJson,
            reservedId), "");
        _previewRouteKey = key;
        _previewRouteBatch = res.success && res.data ? res.data : null;
        return _previewRouteBatch;
    }

    // 屏幕空间命中：与原生连线图层共用 f64 投影、固定像素箭头与容差。
    // 世界几何仍只来自 EdgeRender，不在 QML 里复制另一套箭头。
    function hitTestEdgeScreen(sx, sy, zoom, panX, panY, thresholdPx) {
        if (!ensureBackend()) return null;
        if (!edgeRenders || edgeRenders.length === 0) computeEdgeRenders(null);
        var res = normalizeBackendResult(starmapBackendRef.hit_test_scene_edge_screen(
            sceneCacheKey, sx, sy, zoom, panX, panY, thresholdPx), "");
        if (res.success && res.data) {
            for (var i = 0; i < edgesModel.length; i++) {
                if (edgesModel[i].id === res.data) return edgesModel[i];
            }
        }
        return null;
    }

    // ---------------------------------------------------------------------------
    // Issue #834：内部链接（StarMapLink）菜单（add/update/delete/list）。
    // 命令实现位于 StarMapGraphCommands.js，本层只保留稳定公开入口。
    // ---------------------------------------------------------------------------
    function addLink(sourcePath, targetPath, label) {
        return StarMapGraphCommands.addLink(controller, sourcePath, targetPath, label)
    }

    function updateLink(linkId, patch) {
        return StarMapGraphCommands.updateLink(controller, linkId, patch)
    }

    function deleteLink(linkId) {
        return StarMapGraphCommands.deleteLink(controller, linkId)
    }

    function listLinks() {
        return StarMapGraphCommands.listLinks(controller)
    }

    // Issue #834：与 createEdgeWithPaths 命名对称的 Link 版本，供
    // SceneContent.commitLinkWithPaths 调用。label 暂留空，后续可在菜单补编辑。
    function createLinkWithPaths(fromPath, toPath) {
        return StarMapGraphCommands.createLinkWithPaths(controller, fromPath, toPath)
    }
}
