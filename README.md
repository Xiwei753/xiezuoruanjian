# 素笺写作

[![License: GPL-3.0](https://img.shields.io/badge/License-GPL%203.0-blue.svg)](LICENSE)

素笺写作是一款面向长篇创作的开源工具，正文以纯文本保存。

## 平台维护状态

目前只维护 HarmonyOS 和 Qt 客户端。Android 等其他平台待同步。

- HarmonyOS：见 [HarmonyOS 构建说明](apps/harmony/README.md)。
- Linux Qt：已发布的安装包见 [GitHub Releases](https://github.com/Xiwei753/xiezuoruanjian/releases)，从源码构建见 [Linux Qt 构建说明](apps/Linux_qt/README.md)。
- Windows Qt：x64 安装程序（`sujian-windows-qt-x64-setup.exe`）由 [Windows Qt 工作流](https://github.com/Xiwei753/xiezuoruanjian/actions/workflows/windows_qt_build.yml) 生成，从源码构建见 [Windows Qt 构建说明](apps/windows/qt/README.md)。

## 寻找原生客户端贡献者 / Native client contributors wanted

欢迎 Windows 和 Apple 设备用户自愿参与原生客户端开发。接受使用 AI 辅助或编写代码，也欢迎通过实机使用、问题反馈和界面改进参与贡献。

- **Windows**：开发基于 WinUI 3 的原生客户端。
- **Apple**：开发基于 SwiftUI 的 macOS、iOS 和 iPadOS 原生客户端。

以现有 [HarmonyOS 客户端](apps/harmony/README.md)为功能与界面参考，可使用 DevEco Studio 模拟器对照，并遵循目标平台的原生交互习惯。复用现有 Rust Core 及其绑定接口，统一数据格式、同步协议与业务逻辑。

外部原生客户端 PR 的范围限于对应平台的 UI、平台适配、专属绑定和构建配置。公共 Rust 内核、共享业务逻辑、数据格式、同步协议及共享绑定接口由项目维护者负责；如遇到内核 Bug、缺少接口或需要修改公共契约，请提交 Issue，由维护者处理，待公共接口就绪后再继续平台接入。

原生客户端统一在素笺主仓库内协作维护，通过 Fork 和 Pull Request 提交贡献。参与完全自愿，无偿，无需承诺长期维护，欢迎从一个可运行的初版开始。有兴趣请在 [Issues](https://github.com/Xiwei753/xiezuoruanjian/issues) 中联系，开发前可阅读[架构索引](ARCHITECTURE.md)和[贡献指南](CONTRIBUTING.md)。

Volunteers are welcome to develop native Windows (WinUI 3) and Apple (SwiftUI for macOS, iOS and iPadOS) clients. AI-assisted development is welcome. Use the HarmonyOS client as a functional and visual reference, reuse the shared Rust core, and contribute through pull requests to this repository. External native-client PRs should be limited to platform-specific UI, adapters, bindings and build configuration. For changes to the shared Rust core, common business logic, data formats, sync protocol or shared binding interfaces, open an issue for the project maintainer to handle instead. This is unpaid, voluntary open-source collaboration; a long-term maintenance commitment is not required. Interested? Open an [issue](https://github.com/Xiwei753/xiezuoruanjian/issues).

## Linux 安装包中的 MCP

RPM、DEB、Arch 安装包与 AppImage 都内置 stdio MCP Server，可注册到 OpenCode、Codex 等客户端。
请把示例路径换成素笺当前使用的数据根和作品目录；如果单独设置过作品目录，两者要分别填写。

```bash
DATA_ROOT="$HOME/实际数据目录"
PROJECTS_ROOT="$DATA_ROOT/projects"

# 原生包
sujian-mcp --app-data-root "$DATA_ROOT" --projects-root "$PROJECTS_ROOT"

# AppImage：使用文件的实际绝对路径
/path/to/素笺写作-x86_64.AppImage --sujian-mcp \
  --app-data-root "$DATA_ROOT" --projects-root "$PROJECTS_ROOT"
```

这个入口只启动 MCP Server，无需同时打开素笺。 [MCP 工具、素材库权限与贡献统计说明](apps/sujian_mcp/README.md)。

## 文档

安装和使用请从[用户文档](docs/README.md)开始。开发者可从[架构与模块索引](ARCHITECTURE.md)定位源码和技术文档。参与开发见[贡献指南](CONTRIBUTING.md)，报告安全问题见[安全说明](SECURITY.md)。

## 许可

[GPL-3.0](LICENSE)。
