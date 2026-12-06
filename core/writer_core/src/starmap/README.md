# 星图对象、存储与跨画布路由

一张图拥有稳定的 starmap_id、元数据与独立二维文档坐标。画布可以只有 Embed，也可以经多个入口到达同一目标图。全局图索引记录成员与根图；素材库的归属、引用实例的位置和图之间的导航分别建模。[核心类型](types/mod.rs) · [图与元数据](mod.rs)

## 对象的身份与持久所有者

| 对象 | 持久事实和操作 |
| --- | --- |
| 节点本体 | `starmaps/library/nodes/<bucket>/<asset_id>.json` 保存标题、内容、样式、锚点、Portal 等共享属性。所有画布引用读同一份本体。 |
| 画布节点实例 | `starmaps/<图>/nodes/<bucket>/<instance_id>.json` 保存 `target_node_id` 和左上角 position。同图多次引用分别定位、连线；移动只写实例，移除引用保留本体。读时组合实例与定义构造显示 DTO。 |
| 素材库归属 | `library/entries/<id>.json`、`library/folders/<id>.json` 决定全局/作品归属与父文件夹。旧 `library/index.json` 可迁入独立记录，现为聚合缓存；`library/references.json` 可由扫描实例重建，用于引用定位。 |
| Edge / Embed | 分别存于图包的 `edges/<bucket>/`、`embeds/<bucket>/`。Edge 保存语义端点，Embed 保存入口实例身份、目标与本图位置。删除 Embed 只移除该入口及依赖它的关系，目标图数据和既有根身份保留；删掉最后一个入口也不会把子图提升到首页。 |
| Link | `ObjectLink` 由[注释仓库](../annotations/README.md)持久化，`StarMapLink` 是画布路由投影。旧包内 links 仅供迁移，成功接管后移入回收目录，无法解析的记录保留。URL 文本无内部对象身份。[链接迁移](migration/links.rs) |
| 图包与缓存 | `starmaps/<图>.meta.json` 保存图元数据；图包内 `graph.json` 保存本地成员表、revision 或派生索引。它与库反向索引均从业务对象区分处理。 |

桶名取 ID 首字节的高四位，使用 `00`–`0f`。对象文件及路径由 [package_storage.rs](package_storage.rs) 生成，素材库路径与迁移见 [library.rs](library.rs)。[StarMapStore](store/mod.rs) 支持分段/按需读取，由 [保存队列](store/save/queue.rs) 合并待写对象、flush 返回实际变更路径。扩展 CRUD 同时检查持久所有者、派生索引、同步白名单及[删除 journal](../storage/journal/starmap_object_delete.rs)。

复制与引用有不同结果。复制节点分配新 asset_id；[复制星图](../facade/starmap_ops/library.rs) 遍历可达的内部 Embed，先建立图、实例、节点本体与入口 ID 的映射，再重写边、链接及内部路径，失败走清理。已有入口指向的原图不因复制或库移动而迁址。删除素材先查询全部引用；删除图时，其他图的 Embed、Link、Portal 或跨层 Edge 都可能阻止操作。

Qt 素材列表的节点引用预查为空时不加载其他星图的元数据；删除入口仍在工作区写锁内按实例事实核对零引用。批量删除节点本体在同一写锁和贡献事务内核验引用，最多扫描一次实例、只刷新一次素材目录缓存；在用项不改动，持久提交前写入失败时该批节点回滚。现行布局只备份命中的归属条目、本体和派生索引；旧布局首次迁移仍备份归属目录。归属 tombstone 与本体删除都进入工作区变更集。

## 导航、连接与删除保护

[StarMapNavigationRoute](navigation.rs) 为根图 ID 加有限的路径段 `EnterEmbed(instance_id)` / `EnterPortal(node_id)`。resolve 逐段核对对象并求当前图；enter 追加当次入口，exit 弹一段，jump_to_ancestor 截取前缀。A→A、A→B→A 都是合法路由；相同目标的两个入口有不同身份，回退各自的直接父图。

[plan_cross_canvas_edge](connections.rs) 接收两个带 route 的端点，在已解析路径中找最长公共**实例路径**作为宿主。根图 A 分别经 e1→B、e2→C，B 的节点 b 到 C 的 c 只在 A 存一条边，端点分别携带 [e1]/b 和 [e2]/c。同图边不需要多余段，不同根返回 `NoCommonHost`。`list_starmap_connections` 接受可选目标，利用路径依赖索引定位持有边的图，并用完整实例路径后缀过滤祖先边；[本地关系索引](store/relation_index.rs) 不把深层目标计成本图节点。

[validate_graph](graph/validation.rs) 检查 ID 唯一、坐标有限、入口目标存在、本地与深层端点可解析。删除本地节点需清理相关本地关系；删除图、入口、节点或改变 Portal 指向还需核对跨图依赖，拒绝会留下悬空引用的操作。外部引用报告与投影查询均由 [facade](../facade/starmap_ops/graph.rs) 提供。 冷缓存删除 Embed 时仍读取所有关系来源，但只解析可能穿越待删入口或级联入口的路径前缀；无法读取关系来源或相关前缀仍阻止删除。部分结果不会取代完整反向索引。整图删除扫描按路径起点和实际穿越的画布判定引用，无需读取无关的终点节点或锚点；不能解析的穿越段仍阻止删除。同一次扫描复用反向实例绑定，逐图读取声明的对象，不重复生成界面专用的悬空和孤儿诊断。扫描错误仅在日志记录目标、宿主和引用位置的技术 ID。

## 视口与节点编辑的跨端契约

Core 保存有限的 f64 文档坐标与语义路由。平台按根图与完整路径记住镜头，缩放/平移只改变投影；捏合保持手势锚点，远近比例变化不重排节点，初始视角取当前视口。渲染端对极端尺度作数值归一，导航阈值、镜头和动画均为显示状态。

Embed 是指向真实目标画布的圆形入口（默认文档直径 200）。父图只画有限嵌套的目标布局，遇到重复祖先停止展开；进入后改由目标画布完整接管交互。进入/退出依据投影直径与视口尺寸并带迟滞；焦点、导航阈值不改对象几何。缩小退出与显式返回共用路由，镜头由平台按操作恢复或连续换算。平台阈值、矢量绘制和具体手势分别见 [Qt](../../../../apps/Linux_qt/src/starmap_view/README.md) 和 [HarmonyOS](../../../../apps/harmony/entry/src/main/ets/feature/starmap/README.md)。

普通节点的 title 与 content.body 单独保存，summary 可选。空内容首次写正文可成为 inline；只改标题时保留原有 chapterRef/entityRef 及引用字段。正文保留全部空白、换行，平台预览的省略不回写内容。图内实例从左上角定位，平台按实际字体度量维护同一布局快照供绘制、命中、连线、碰撞与子图概览使用。极小尺寸可隐藏文字，保留文档几何。

每张画布同时编辑一个节点。标题单行、正文可多行滚动，预编辑不提交，保存仅更新变化字段。节点编辑器在 Qt 中锚定投影，HarmonyOS 使用居中的 ComponentContent。编辑器位置属于平台，两端都需使保存、取消和完整正文可访问。切换节点或离开画布时先处理当前提交，失败保留草稿及当前路由。

画布导航和渲染祖先连线只访问当前完整入口路径。完整加载的内存 Store 优先于磁盘，未加载的图按需读路径元数据与入口。渲染投影匹配两端的完整入口后缀，只读实际祖先边，不初始化关联反查使用的工作区反向索引。

共享边路由保留统一路径几何。调用方可选择沿实际折线吸附标签的策略，返回锚点和是否容纳标签供显示层决定显隐；该策略不改变端口、路径、对象身份或磁盘格式。
