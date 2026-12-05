# 素笺架构与模块索引

## 依赖方向

平台启动时确定数据目录、设备身份和系统能力。Rust Core 接收这些输入，管理作品、编辑事务、同步、统计和星图。增加功能时先找到拥有状态的模块，再从调用方补 UI 或绑定。[Core 模块图](core/writer_core/README.md) · [平台能力契约](core/writer_platform_api/README.md)

| 调用方 | 到 Core 的实际入口 |
| --- | --- |
| [Linux Qt](apps/Linux_qt/README.md)、[Windows Qt](apps/windows/qt/README.md) | 共享 QML、QObject 后端与原生绘制，Rust 后端直接使用 Core，启动时装配[本平台的服务](platform/rust/README.md)。 |
| [HarmonyOS](apps/harmony/README.md) | ArkTS 的 corebridge 调用 Native 模块，C++ NAPI 对接平台 Rust 导出与 [Core C ABI](core/writer_core/src/ffi/README.md)。普通 handler、注册表与 ArkTS 导出声明来自[桥接生成器](tools/bridge_codegen/README.md)。 |
| [Android（暂停维护）](apps/android/README.md) | Kotlin interop 使用从平台动态库生成的 [UniFFI 绑定](core/writer_uniffi/README.md)。 |
| [本地 MCP](apps/sujian_mcp/README.md) | 工具通过 McpContext 指定数据根、作品根和授权范围，直接调用 Rust API。 |

Core 的 [WriterCoreApi](core/writer_core/src/api/README.md)定义 DTO 与错误。[平台适配](platform/rust/README.md)实现配置存储、安全存储和 HTTP 传输；Git 对象处理与同步决策由 Core 管理。依赖约束见各模块 Cargo.toml 和[工作区锁文件](Cargo.lock)。桥接生成器有独立锁文件。

## 编辑与显示

平台把输入转成[编辑事务](core/writer_core/src/editor/README.md)，Core 返回变更与视觉意图，平台据此更新排版和渲染。IME 预输入只在显示侧保留；提交后才进入纯文本。持久化路径见[章节](core/writer_core/src/chapter/README.md)与[存储](core/writer_core/src/storage/README.md)。

## 按问题定位

| 问题 | 维护位置 |
| --- | --- |
| 文件写到哪里，何时成为历史版本，远端差异如何落盘 | [磁盘布局与事务](core/writer_core/src/storage/README.md) · [历史](core/writer_core/src/history/README.md) · [同步](core/writer_core/src/sync/README.md) |
| 设置键和跨端读写，星图对象和引用 | [设置](core/writer_core/src/settings/README.md) · [星图](core/writer_core/src/starmap/README.md) · [注解](core/writer_core/src/annotations/README.md) |
| 创作事件、逐字证明与回放 | [写作统计与证明](core/writer_core/src/writing_stats/README.md) |
| 离线中文校对及模型来源 | [Core 调度](core/writer_core/src/correction/README.md) · [sujian-proof 引擎](crates/sujian-proof/README.md) · [模型资产](packaging/correction/README.md) |
| 日志脱敏、异步落盘与诊断包 | [writer_diagnostics](core/writer_diagnostics/README.md) |
| 生成、打包和依赖替换 | [工具索引](tools/README.md) · [发行打包](packaging/README.md) · [第三方资产与补丁](third_party/README.md) |

使用与下载见[项目首页](README.md)。贡献流程见[贡献指南](CONTRIBUTING.md)及[仓库开发规则](AGENTS.md)。
