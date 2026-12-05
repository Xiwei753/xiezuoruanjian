# 功能界面

| 模块 | 页面动作及消费的结果 |
| --- | --- |
| [作品](project/README.md) | 首页创建、管理作品，工作区加载卷章树并导航到写作页 |
| [编辑器](editor/README.md) | 原生 RichEditor 的输入进入 Core 会话，UI 消费事务、保存和冲突结果 |
| [星图](starmap/README.md) | 从图与路径建立可交互画布，节点变化通过 Core bridge 提交 |
| [搜索](search/README.md) | 输入关键词和来源范围，消费分页结果并跳到目标 |
| [设置](settings/README.md) | 保存设置、配置同步、处理冲突、导出诊断 |
| [统计](stats/README.md) | 请求统计快照与热力图，由紧凑/宽屏组件展示 |

各页面订阅时保留释放回调，按页面生命周期清理。共享页面行为放 [app/navigation](../app/README.md)，窗口与主题用[通用 UI](../ui/README.md)。同一领域的窄屏和宽屏共用 DTO 与操作结果，持久化入口见 [Core Bridge](../corebridge/README.md)。
