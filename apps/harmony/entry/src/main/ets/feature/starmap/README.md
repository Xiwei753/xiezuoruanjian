# 星图画布与节点编辑

对象、引用、正文与路由的跨端契约见 [Core 星图](../../../../../../../../core/writer_core/src/starmap/README.md)。[StarMapScreen](ui/StarMapScreen.ets) 从 bridge 读取活动图，按根图及入口路径记录父镜头。相同目标可以从多个入口分别进入、退出；文档坐标随节点操作保存，平移和缩放留在视图内。入口标题优先展示自定义标签，其次使用页面共享的目标星图标题，缺失时显示「子星图」。

| 源码 | 输入、输出与寿命 |
| --- | --- |
| [StarMapLayout](platform/StarMapLayout.ets)、[StarMapGeometry](platform/StarMapGeometry.ets) | `measureStarMapNodeCard` 使用当前 UI 的文字度量构造卡片矩形。标题最多两行、正文预览最多五行；卡片左上角是文档位置。布局结果供命中、边端点及嵌入投影使用。拖动时将触点反变换到对象所属画布。 |
| [StarMapViewport](platform/StarMapViewport.ets)、[StarMapVisualLod](platform/StarMapVisualLod.ets) | 捏合围绕双指中心下的世界坐标，工具栏围绕锚点乘法缩放。直径 200 的 Embed 以实际投影直径除以视口短边计算覆盖率，进入参考值 0.70，退出为 0.55；手动进入小入口时还需继续缩小。阈值参与导航与焦点判断。 |
| [StarMapScene](ui/StarMapScene.ets)、[StarMapEmbedScene](ui/StarMapEmbedScene.ets) | Canvas 使用 Rust 批量路由返回的折线、末端切线和标签位置。布局变化刷新端口与障碍物，平移缩放只变换缓存路径。拉线吸附时将候选关系添加到宿主批次，预览和保存使用同一个边 ID。圆内概览和活动画布共用此渲染流程；圆内预览的连线不画箭头，箭头也不参与预览命中，进入子图后恢复。全局平移只更新活动根画布，子图由父圆壳带动；子图起手拖动时读取当前根相机偏移，仍按累计比例绘制。 |
| [StarMapSyncBarrier](platform/StarMapSyncBarrier.ets) | 附近设备提交涉及活动星图时阻挡新写入、等待在途写入并关闭相关 Core 缓存；提交后通知页面重载。 |

双击或菜单进入 `openNodeEditDialog`。当前端用居中的 `ComponentContent` 对话框，输入交给 `TextInput/TextArea`。普通节点保存时仅发送变化字段，保留完整正文的换行和空白；引用节点仅编辑名称。保存失败时草稿和对话框保留，取消后释放。静置时画布不逐帧重绘，拖动物件时保留手势反馈。[UIContext API](https://developer.huawei.com/consumer/en/doc/harmonyos-references/arkts-apis-uicontext-uicontext/) · [SDK 矩阵](../../platform/API_MATRIX.md)

[星图创作记录](ui/StarMapProofReplayPanel.ets) 使用以当前图为根的 Core 混合时间线，显示每一步的设备类型和编辑来源，并自动绘制事件所在的历史画布。此操作不会切换实时画布。暂停保留当前可见帧，丢弃尚未返回的自动下一帧或末尾回卷；继续播放从可见位置开始。跨图连线落在当前画布可见的第一个入口，桥接保留路径枚举里的原始 ID 字段。

活动画布换层时，交互热区等布局完成后一次接收同路径的节点、入口和按 ID 索引的尺寸。热区不直接跟图数据分两次刷新，也不在组件挂载时再次量字；圆内概览、动画和双指接续仍走原来的绘制与导航。换场动画播放期间用整层触摸守卫吞掉单指点击，不把场景整体 `enabled` 置灰，避免每次换层级联刷新整棵场景；守卫用 `HitTestMode.Default`，祖先的双指识别器仍可继续接住已跨层的捏合。

素材库只展示显式登记项：画布空白、入口圆和普通节点的长按菜单可把当前星图或节点登记为当前作品/全局素材；Core 自动生成的归属不会进入素材库，也不会显示“取消同步”。节点登记后共享本体继续同步；右键“取消同步”只把当前实例改绑到独立本体，其它引用不动。删除素材只撤销库归属：Core 写归属 tombstone，节点/星图本体与画布引用保持共享，删除后可再次登记恢复原归属；宽屏常驻左栏和窄屏抽屉都走同一套 Core 接口。

宽屏左栏和窄屏抽屉只负责展示同一套页面快照，不自行读目录。页面刷新时通过 `StarMapLibrarySnapshots` 读取全局库与当前作品库各一次，独立星图不读作品库；画布的“取消同步”菜单也用这批显式登记结果。删除素材只刷新目录，不再重载画布。抽屉开合不会触发读取，较晚返回的旧刷新不会替换新结果。

目录读取回归（Node.js 22.13+）：`node --test apps/harmony/entry/src/main/ets/feature/starmap/__tests__/starmap_library_snapshots.test.mjs`。
