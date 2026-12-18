# Qt 星图视口与场景几何

[Core 星图](../../../../core/writer_core/src/starmap/README.md) 定义节点、Embed、连线、路径段和持久化语义。Qt 使用图的文档坐标计算显示几何。节点左上角来自 Core 的 `position`；字体、卡片宽高、镜头及动画由当前客户端持有。Linux 与 Windows 共用以下链路。

## 从图数据到场景图

1. [StarMapGraphController.qml](../../qml/StarMapGraphController.qml) 接收图数据。[StarMapNodeMeasurer.qml](../../qml/StarMapNodeMeasurer.qml) 用 `Text.forceLayout` 实测标题和正文，[StarMapNodeMetrics.js](../../qml/StarMapNodeMetrics.js) 生成每图的布局快照。活动图绘制、拾取、边端点、拖动和子图概览使用同一度量口径，正文保留换行和空白。名称最多预览两行，正文最多五行，保存完整字符串。
2. [SceneCache](scene_cache.rs) 接收图、节点和入口边界，以及实测标签尺寸。Qt 将完整关系路径投影为当前画布的可见实例，由 [共享路由器](../../../../core/writer_core/src/starmap/edge_routing.rs) 对完整绘制批次分配端口、路径和标签位置。拖动预览由 QML 按可见端点拆分静态边和关联边，只更新后者，不覆盖 SceneCache 的正式几何。松手后，后台使用固定工作区上下文写入 Core，并用独立的路由快照计算端口、障碍和标签。只有同一场景代际接受结果；取消直接恢复。平移缩放沿用缓存。正式绘制与最近路径命中使用同一批折线，固定像素箭头沿最后一段切线，只读祖先投影不参与本图编辑命中。边渲染几何与批次在 [edge_render.rs](edge_render.rs)，世界/屏幕坐标命中在 [edge_render/hit_test.rs](edge_render/hit_test.rs)。拉线时复用 Core 宿主规划并保留正式边 ID，预览批次同时更新已有边通道。[PreviewService](preview_cache.rs) 后台生成子图概览；入口专属投影边加入概览批次，仍按同一路由计算。
3. [StarMapActiveScene.qml](../../qml/StarMapActiveScene.qml) 用 `Text.CurveRendering` 显示缩放中的矢量文字，将卡片、圆壳、边及背景交给[原生 QSG 图层](../native/README.md)合批。选中、焦点和文字可读性由显示层处理。活动图、Embed 圆内的概览及穿越期间的绘制各有生命周期。概览及穿越圆内的普通节点和更深层入口按目标图真实布局显示为半径 3 个逻辑像素的点，缩放只改变位置和间距；活动子画布接管后再显示完整卡片。祖先路径限制递归展开。[Qt Text](https://doc.qt.io/qt-6.10/qml-qtquick-text.html)

## 镜头、穿越和编辑

从祖先投影的只读连线保留在绘制缓存里，但不进入本图的连线命中候选；投影的显示 ID 与原始边 ID 分离。

- [StarMapCanvas.qml](../../qml/StarMapCanvas.qml) 用根图与完整入口路径生成 `routeKey`。每个活动画布有独立镜头；经不同 Embed 打开同一图仍保留各自父镜头。变换发生在屏幕与文档之间，窗口尺寸用于选择视角。用户实际创建或移动对象才改变文档布局。
- 工具栏按 1.2 倍步进；连续缩放保持手势锚点，镜头计算防止非正、非有限值。世界直径 200 的 Embed 按实际投影穿越。进入标尺为 `max(width × 0.70, height × 0.90)`；缩小时相对于该标尺的比例需降至 0.82 或以下，并低于当初进入的比例。双击和连续缩放共用 `enterEmbedViaCore`，返回及反向缩放共用 `exitCanvasViaCore`。两种退出都只回到直接父图：返回按钮恢复进入前的父镜头，滚轮退出按鼠标锚点连续换算到父图；有入场几何时从可见子图收回原入口，临近落地才将卡片收为固定大小的概览点。[StarMapViewportMotion.qml](../../qml/StarMapViewportMotion.qml) 持有过渡期间两个镜头、裁剪和时间线。
- [StarMapInputRouter.qml](../../qml/StarMapInputRouter.qml) 将点击、拖动、长按和捏合交给交互控制器。双击节点或菜单打开同一个编辑浮层，标题单行、正文多行，Ctrl+Enter 保存，Esc 取消；中文输入法预编辑期间保留候选确认，浮层在视口内避让。保存将实际修改字段交给 Core，名称、正文及引用各走自己的字段。切节点或离开画布前共用 `commitPendingNodeEditBeforeNavigation`，失败保留当前草稿与路由。

Qt 标签沿自己的折线选中心和附近的空位，文字下方用实色背景维持可读性。找不到无碰撞位置时先省略标签，直接选中连线再显示完整标签。相机沿用文档坐标锚点，不重排路径。标签、折线和箭头共用选区；入边和出边按当前画布的可见节点/入口身份高亮，不按目标图 ID 归并。

新建节点时可选人物、势力、地点、事件、物品、设定、剧情、伏笔模板。创建前可编辑正文提纲，保存时一次写入节点类型和正文；左侧目录可按该类型筛节点，保留父图、子星图和原有排序。模板不会改动已有节点。普通自定义标签仍在「标签与引用」管理。
