# 素笺开发代理指南

## 接到 Issue

1. 读当前 Issue 正文和决定改法的最新有效评论。按已确定的需求、交互和方案直接实施。
2. 读适用的上级 AGENTS.md；用仓库索引工具定位目标文件、直接调用点和必要依赖，再按需读源码，不依赖已删除的模块文档。
3. 新增功能、引入依赖、更换 API 或重构前，先找仓库已有实现。对照锁文件、构建配置和 SDK 声明查对应版本的官方 API、发行说明、弃用与迁移指南，再查最新稳定版、成熟开源项目的调用实例、上游 issue 和社区经验。区分当前可用与需要升级的能力，结合目标平台、兼容性、性能和维护成本选型。
4. 明确的施工任务沿 Issue 方案执行。若实际接口与方案有出入，用版本化官方资料核实，记录具体差异并按真实 API 调整。涉及协议或跨模块重大行为取舍时，把文件、调用链和待决问题写回 Issue。

## 工作范围与完成条件

- 多模块任务先列出文件边界、共享接口和完成条件。支持分工的工具可并行修改互不重叠的文件，由集成人审查调用关系和最终差异。单文件小改直接完成。
- 采用可审查的定向编辑，保留无关改动。按 Issue 逐项对照源码及 diff，可继续的工作做到完成；遇到权限、外部依赖或需维护者决定的问题时说明具体阻塞。
- **除非用户本轮明确要求，禁止运行编译、构建、打包、测试、格式或静态检查及门禁。** 包括 Cargo check/clippy、Gradle、Hvigor 和构建脚本。
- **除非用户本轮明确要求，打包或安装后禁止启动、截图、操作界面或导出日志。禁止擅自读取、截屏或复制用户的正文、书稿和作品。** 用户要求保存的构建、安装和运行日志写入已忽略的 `logs/`。

## 文档与规则

- 仓库不维护按模块手写 README、设计说明或流程文档；已移除的手写文档不要重新补回。当前实现以源码、测试、构建脚本和 CI 工作流为准。
- 代码改变技术选型、接口、状态、格式或调用关系时，同次提交更新源码注释与测试。Rust 字段和签名用 rustdoc 说明；版本取自 Cargo.lock、构建配置或 SDK 配置，资料链接指向适用版本。
- AGENTS.md 只保留稳定的工程规则、工具用法和架构红线，不要把易变的功能实现细节写进来。需要长期保留、又无法由代码/测试表达的产品规则，写入对应 Issue 或测试。
- 只有用户安装/使用文档、法律与第三方来源声明、对外契约文档保留并随相关变化更新；不要新增无自动生成/校验来源的说明文档。

## 模块入口

- `core/writer_core` 管业务状态与文件格式；`core/writer_platform_api` 定义平台契约；`platform/rust` 提供适配实现；`tools/bridge_codegen` 负责绑定生成。
- `apps/Linux_qt` 与 `apps/windows/qt` 共享 Qt 客户端；`apps/harmony` 为 HarmonyOS；`apps/android` 暂停维护；`apps/sujian_mcp` 为本地 MCP。

## 仓库索引工具（MCP）

定位代码优先用当前 DSH 已接入的 MCP 索引工具，别一上来就全仓 grep 或逐文件读；先用符号工具缩小范围，再读文件确认。

- **Rust / Python / TypeScript / Kotlin / C++ / QML**：用 `mcp__serena__*`。
  - 文件结构用 `mcp__serena__get_symbols_overview`；查定义用 `mcp__serena__find_symbol`；查引用、实现、声明分别用 `mcp__serena__find_referencing_symbols`、`mcp__serena__find_implementations`、`mcp__serena__find_declaration`；诊断用 `mcp__serena__get_diagnostics_for_file`。
  - 首次查询 Rust 可能等 rust-analyzer 索引几十秒，不要急着判定失效；查不到或涉及生成代码时再用 grep/read 回退。
- **ArkTS（`.ets`）**：Serena 不支持 `.ets`，改用 `mcp__squiggles__*`。
  - 全局搜符号用 `mcp__squiggles__workspace_symbols`；文件结构用 `mcp__squiggles__document_symbols`；跳转、引用、悬停、诊断分别用 `mcp__squiggles__goto_definition`、`mcp__squiggles__find_references`、`mcp__squiggles__hover`、`mcp__squiggles__diagnostics`。参数中的文件路径相对仓库根，`line`/`col` 从 1 起；大仓库首次查询可能较慢，可先 `open_file`。
- QML 由 Serena 启动的 `qmlls 6.11.2` 提供。qmlls 6.11.2 遇到属性绑定内的嵌套函数声明会在 `documentSymbol` 时 SIGABRT，[StarMapSceneContent.qml](apps/Linux_qt/qml/StarMapSceneContent.qml) 已用函数表达式规避，不要再写回绑定内嵌套 `function` 声明。qmlls 返回的符号粒度有限（常只有根对象 `Item`），拿不到组件内部符号时用 grep/read 补充。
- C++ 目前没有 `compile_commands.json` 时 clangd 精度有限，跨文件跳转或类型解析不完整时以源码/构建配置为准。Kotlin LSP 不支持同一工作区同时存在两个编辑会话：DSH 的 Serena 运行期间不要再另起一个指向同一仓库的 Serena 实例（包括探测脚本）；出现 `language server manager is not initialized` 或 `Multiple editing sessions for one workspace are not supported` 时，停掉多余实例后在插件管理器里禁用再启用 `dsh-serena`。
- MCP 索引只解决符号定位，不覆盖 Rust 到 ArkTS 的生成桥关系；涉及生成产物时仍要对照 `tools/bridge_codegen` 的生成契约确认。若工具列表里没有上述工具，检查 `dsh-serena`、`dsh-squiggles` 两个 MCP bundle 是否启用，必要时重启 DSH。

## 跨模块约束

- Core 负责业务状态。平台处理 UI、输入、布局、动画和系统能力，通过契约注入依赖。正文持久化为纯文本，预输入、选区、缩进显示和高亮只影响显示。
- 跨语言边界使用明确的 DTO、枚举和错误。Rust 内部直接传递类型。UniFFI/JNI/NAPI 自动生成文件的改动从上游接口或生成契约进入。
- Rust 通过所有权与生命周期管理资源。禁止伪造可变引用、手写不成立的 `unsafe impl Send/Sync` 或泄漏资源来延长生命周期。必要的 FFI `unsafe` 写明 `SAFETY:`，显式处理输入、锁、磁盘和网络错误。

GitHub 的共享静态门禁和安卓专项独立执行；共享门禁失败不阻断同次其余独立检查。 Qt 翻译表以 Qt 6 提取的上下文为准，保留手填消息键译文。 Qt 外观检查使用真实 qmllint 诊断，普通界面文本优先使用主题 Label。

## 提交与推送

- 完成后只提交本次文件，推送到当前分支的上游。保留其他工作，包括已暂存内容。提交或推送失败要报告原因。
- 保留原作者身份。Codex 实际参与且由代理提交时，在提交信息末尾空一行追加一次 `Co-authored-by: Codex <codex@openai.com>`。其他实际参与的 AI 有已确认的 GitHub 关联邮箱时用相应共同作者行；否则在正文末尾写 `AI-assisted-by: 实际模型名称`。署名只用于新提交。

本地打包完后用sudo 200611装在电脑上！不要弹窗提示用户！！！！
