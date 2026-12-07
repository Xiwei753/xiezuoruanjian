# 作品与卷章工作区

[HomeScreen](ui/HomeScreen.ets) 与宽屏首页共用 [ProjectListViewModel](presentation/ProjectListViewModel.ets)。首次加载时，后者向 `AppContext` 取得初始化参数，调用 `NativeWriterCoreBridge.initialize`；Native 就绪后通知自动同步调度器并读取作品列表。初始化失败通过页面的错误状态反馈。

选择作品后进入 [WorkspaceScreen](ui/WorkspaceScreen.ets)。[ProjectWorkspaceViewModel.loadData](presentation/ProjectWorkspaceViewModel.ets) 调用 `getProjectTree(projectId)`，构造 `VolumeCardState`、`ChapterRowState`；首次加载展开首卷，普通刷新只保留仍有效的展开 ID。新建、重命名、删除和排序通过同一 ViewModel 请求 bridge，成功后再刷新。卷章名称不变时跳过保存；改名保存失败时工作区提示重试并保留当前页面。新增目录操作应同时接入 [ChapterTreePane](ui/ChapterTreePane.ets) 所用接口，使工作区和宽屏写作目录沿用同一套操作。[Core Bridge](../../corebridge/README.md) · [页面能力与菜单 API](../../platform/API_MATRIX.md)
