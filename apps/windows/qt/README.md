# Windows Qt 客户端

与 [Linux Qt](../../Linux_qt/README.md) 共用 QML、编辑器、星图和平台无关后端。这里仅负责 Windows 启动、窗口、输入法、渲染适配及部署。构建脚本将共享源码镜像到忽略目录后叠加 Windows 平台实现；通用功能应修改共享源码。

## 构建与部署

需要 Windows x64、MSVC、Rust `x86_64-pc-windows-msvc`、Python 3 和 KDE Craft 的 Qt 6.10+ MSVC x64 环境。Qt 与 KDE 运行时须使用同一 ABI 来源，部署需要 Kirigami、Kirigami Addons、QQC2 Desktop Style、KIconThemes 和 Breeze。Qt 与 KDE 组件清单以 [CI 工作流](../../../.github/workflows/windows_qt_build.yml) 与 [部署脚本](scripts/deploy.ps1) 为准。

从仓库根目录运行：

```powershell
pwsh -File apps/windows/qt/scripts/build.ps1 -Configuration release -QtRoot <CraftRoot>
```

`<CraftRoot>` 指向带有 `bin/qmake.exe`、QML 模块和 KDE 运行时的安装目录。脚本准备内置校对资源，构建后部署到 `apps/windows/qt/dist/release/`。模型与运行时资产见 [校对模型资产](../../../docs/correction_model_assets.md)。
