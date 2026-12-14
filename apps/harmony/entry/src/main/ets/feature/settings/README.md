# 设置、同步与诊断入口

设置中的同步报告区分各业务组的处理数量与全局发布结果；推送失败或回执没确认时在报告摘要标记整轮未完成。

[SettingsViewModel](presentation/SettingsViewModel.ets) 从 Core 加载本地设置和同步配置，维护界面编辑状态。 首次本地设置读取失败时显示重试，不把占位默认值展示为实际设置。普通设置通过 `saveSettings → drainLocalSettingsSaves` 排队，独立的 `commitSyncProfile` 处理同步配置保存。 普通设置写入失败后保留待保存字段，下一次用户保存时使用这些字段的最新界面值，不自动反复写入。[LocalSettingsStore](presentation/LocalSettingsStore.ets) 将最近快照发布给监听者，订阅返回解绑函数。新设置先扩展 [Core 的 schema](../../../../../../../../core/writer_core/src/settings/README.md)，再接领域 DTO、ViewModel 与控件。

[HarmonyAutoSyncScheduler](presentation/HarmonyAutoSyncScheduler.ets) 监听生命周期与网络，Core 就绪后才读取配置。[SyncOperationController](presentation/SyncOperationController.ets) 协调同步请求；Core 返回 `recoverable_error/retry_backoff` 时按指数退避（2s 起、封顶 60s）暂停自动同步，退避窗口内的 `durable_commit` 唤醒与排队后续任务都只返回 deferred，不进入保存屏障——否则每轮保存屏障产生的 durable 提交会立刻再排一次同步，形成每秒十几次的同步风暴；[SyncConflictViewModel](presentation/SyncConflictViewModel.ets) 负责显示名称、预览及提交用户的解决决定。处理正在编辑章节的冲突前要经过活动写作会话。附近设备连接由 [DeviceSyncViewModel](presentation/DeviceSyncViewModel.ets) 委托平台层。[网络与权限](../../platform/API_MATRIX.md)

[SettingsContent](ui/SettingsContent.ets) 和 [宽屏视图](ui/wide) 消费同一 ViewModel。宽窄屏的设置搜索均打开全局搜索浮层，当前设置分类仅影响结果排序；点击设置结果仍定位到原设置页；[设置定位表](presentation/SettingsSectionContext.ets)同时限定本端可显示的设置命中。诊断分类在宽窄屏只提供导出。标准级日志随进程启动，旧开关不参与运行时配置；`HarmonyDiagnosticsExporter` 保留脱敏设备信息和附件归档，由用户选择保存位置。宽窄屏共用结果提示：成功或失败时提示，取消保存不提示。内置校对模型和词库随应用准备，普通设置不提供手动导入入口。

普通同步冲突决议的 HiLog 包含用户动作和 Core 错误码；导出的共用诊断日志另含 Git 冲突决议失败的具体步骤。设置界面仍使用本地化提示，不展示原始错误。

冲突决议返回后只重读一次 Core 列表，失败也刷新。面板和设置入口展示同一份余量，读取失败时保留上次确认的余量。待拉取和已落盘但视图未刷新，各有独立提示。

「正文字体文件」由 `EditorFontFileRow` 在宽、窄屏共用，API 23+ 可导入经过系统校验的 TTF 或恢复系统字体。它是设备私有的外观设置，不保存进作品或同步设置。

手机和宽屏的外观设置共用 [手绘资源设置](ui/HanddrawnThemeSettings.ets)。文件选择器把资源复制到临时沙箱，Core 验证成功才替换设备本地的有效主题；退出设置自动结束预览，正文及同步数据不参与。启用后，搜索按钮及全局新建按钮读取对应的手绘静态资源；缺失时保留原生图标。

打开通用设置不扫描附近设备；用户主动刷新附近设备或发起连接时，才请求系统权限。

打开通用设置不扫描附近设备；用户主动刷新附近设备或发起连接时，才请求系统权限。
