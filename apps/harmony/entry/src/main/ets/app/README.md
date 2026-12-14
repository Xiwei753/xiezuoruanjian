# 应用上下文与导航

[AppContext](AppContext.ets) 持有 `IWriterCoreBridge`、Ability 上下文以及生命周期、主题和能力服务。系统创建 Ability 时调用 `setAbilityContext`，各平台服务才能访问沙箱或主窗口。`buildNativeInitParams` 收集初始化值，首次打开作品列表的调用方再等待 Native 初始化结果。[作品首页](../feature/project/README.md)

[AppNavigation](navigation/AppNavigation.ets) 连接接续回调与页签壳。[PrimaryTabShell](navigation/PrimaryTabShell.ets) 管理页签各自的 `NavPathStack`，[NavigationTransactionCoordinator](navigation/NavigationTransactionCoordinator.ets) 登记栈、活动页签、待恢复的接续请求及离页 guard。返回、替换或跨页签导航入队；执行前校验栈与当前路由并等待 guard。例如从写作页离开要等会话保存成功，再执行 pop；被拒绝时保留当前页面。窗口重建后由新宿主登记自己的栈和监听。

新增目的页先扩展 [Routes](navigation/Routes.ets) 和实际页签的 destination builder。宽屏外壳位于 [wide](navigation/wide)，API 23 的 HDS 实现集中于 [impl/api23](navigation/impl/api23)，共享目的页参数与导航事务。写作页窄屏通过标题栏的可选动作插槽嵌入校对和更多操作，其余页面仍只显示自己的页头动作。写作页的 HDS 标题栏不把自己登记为组件安全区：正文容器始终贴到页面顶，滚动内容才能一直在顶栏的模糊采样区里，首行改由编辑器顶部内边距避让（见[编辑器](../feature/editor/README.md)）。[UIAbility 与 ArkUI 能力](../platform/API_MATRIX.md)
