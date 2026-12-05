# ArkTS 客户端

读一个功能时，可从页面事件跟到 Core 的返回值。以打开作品为例，`HomeScreen` 把作品 ID 交给导航，`WorkspaceScreen` 通过 `ProjectWorkspaceViewModel.loadData` 请求作品树；`NativeProjectBridge` 解码 Core 结果，ViewModel 将卷和章节投影为行，供窄屏和工作台共用。

| 层 | 源码与文档 | 负责的数据 |
| --- | --- | --- |
| 系统入口 | [entryability](entryability/README.md) | UIAbility、WindowStage、Want、前后台通知 |
| 根页与导航 | [pages](pages/README.md)、[app](app/README.md) | 当前栈、目标页参数、离页屏障、接续恢复 |
| 业务界面 | [feature](feature/README.md) | 用户意图、交互中的草稿、Core 快照和错误反馈 |
| 通用 UI | [ui](ui/README.md) | 窗口尺寸、主题、颜色模式及公共组件 |
| 业务接口 | [corebridge](corebridge/README.md) | 类型转换、调用结果及资源生命周期 |
| 系统服务 | [platform](platform/README.md) | 权限、设备能力、诊断、窗口与附近设备传输 |

ArkTS 的 `async` 标示 Promise 接口。判断磁盘或计算工作所在的线程，要看底层是否提交 Node-API async work 或交给 ArkTS Worker。SDK/产品边界见[客户端 README](../../../../README.md)，具体接口与版本见[平台能力矩阵](platform/API_MATRIX.md)。
