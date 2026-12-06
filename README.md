# 素笺写作

[![License: GPL-3.0](https://img.shields.io/badge/License-GPL%203.0-blue.svg)](LICENSE)

素笺写作是一款面向长篇创作的开源工具，正文以纯文本保存。

## 平台维护状态

目前只维护 HarmonyOS 和 Qt 客户端。Android 等其他平台待同步。

- HarmonyOS：见 [HarmonyOS 构建说明](apps/harmony/README.md)。
- Linux Qt：已发布的安装包见 [GitHub Releases](https://github.com/Xiwei753/xiezuoruanjian/releases)，从源码构建见 [Linux Qt 构建说明](apps/Linux_qt/README.md)。
- Windows Qt：便携包由 [Windows Qt 工作流](https://github.com/Xiwei753/xiezuoruanjian/actions/workflows/windows_qt_build.yml) 生成，从源码构建见 [Windows Qt 构建说明](apps/windows/qt/README.md)。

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
