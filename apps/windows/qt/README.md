# Windows Qt 客户端

与 [Linux Qt](../../Linux_qt/README.md) 共用 QML、编辑器、星图和平台无关后端。这里仅负责 Windows 启动、窗口、输入法、渲染适配及部署。构建脚本将共享源码镜像到忽略目录后叠加 Windows 平台实现；通用功能应修改共享源码。

## 构建与部署

需要 Windows x64、MSVC、Rust `x86_64-pc-windows-msvc`、Python 3 和 KDE Craft 的 Qt 6.10+ MSVC x64 环境。Qt 与 KDE 运行时须使用同一 ABI 来源，部署需要 Kirigami、Kirigami Addons、QQC2 Desktop Style、KIconThemes 和 Breeze。Qt 与 KDE 组件清单以 [CI 工作流](../../../.github/workflows/windows_qt_build.yml) 与 [部署脚本](scripts/deploy.ps1) 为准。

从仓库根目录运行：

```powershell
pwsh -File apps/windows/qt/scripts/build.ps1 -Configuration release -QtRoot <CraftRoot>
pwsh -File apps/windows/qt/scripts/package.ps1
```

`<CraftRoot>` 指向带有 `bin/qmake.exe`、QML 模块和 KDE 运行时的安装目录。脚本准备内置校对资源，构建后在本目录生成中间目录 `dist/release/`。发布打包需要 [Inno Setup 6.3 或更新的 6.x](https://jrsoftware.org/ishelp/topic_compilercmdline.htm)，产物为 `dist/sujian-windows-qt-x64-setup.exe`。CI 先安装到临时目录并启动 QML，再上传安装程序。安装仅作用于当前 Windows 用户，创建开始菜单入口，可在系统设置中卸载；安装器只管理程序文件，不删除用户数据。模型与运行时资产见 [校对模型资产](../../../packaging/correction/README.md)。

## 共享源码装配

[build.rs](build.rs) 的 `prepare_shared_sources` 将 Linux Qt 的 Rust 源码复制到忽略目录 `src/shared`（格式检查使用共享源文件，不检查生成副本），按显式映射叠加 [windows_overrides](src/windows_overrides/)。 沙箱测试文件留在 `windows_overrides/agent_runtime/windows_sandbox/` 子目录，由 rust-cpp 按模块目录解析；启动器入口的 `#[path]` 模块加 `#[rustfmt::skip]`，避免 rustfmt 把子模块误判到父目录。两端都用[同一份 CXX-Qt 清单](../../Linux_qt/cxxqt_bridge_files.txt)驱动代码生成与 moc。[Cargo.toml](Cargo.toml) 把共享代码中的 `writer_platform_linux` crate 名映射到真实 [writer-platform-windows](../../../platform/rust/windows/README.md)。锁定的 Rust Qt 绑定见 [共享客户端说明](../../Linux_qt/README.md)。

`generate_qrc_resources` 打包共享顶层 QML/JS、图标、着色器和本机 lrelease 生成的翻译。[windows_main.rs](src/windows_main.rs) 注册 Quick Item，持有 BackendRuntime 并向引擎加载同一根窗口。业务修改应进入[共享 QObject](../../Linux_qt/src/backend/README.md)、[编辑器](../../Linux_qt/src/sujian_editor_item/README.md)、[星图](../../Linux_qt/src/starmap_view/README.md)或 [QML](../../Linux_qt/qml/README.md)。

## Windows 接口与 ABI

- Craft 的 Qt Core、Gui、Widgets、Qml、Quick、QuickControls2，KDE DLL、插件及 MSVC 导入库应匹配同一 x64 工具链。脚本使用 `/std:c++17`、`/Zc:__cplusplus`、`/permissive-` 并链接 KF6BreezeIcons、imm32。[windows_appearance.cpp](src/windows_overrides/windows_appearance.cpp) 注册 Breeze 图标资源，借助 Qt 调色板与 QStyleHints 处理窗口配色。
- [Windows 输入表面](src/windows_overrides/editor/windows_input_surface.rs) 通过当前线程的键盘布局和 `ImmIsIME` 探测输入环境；Qt 的 Windows QPA 将输入法提交和查询交给共享编辑器。组合期间的重复按键按适配器规则处理，排版与选区继续共用 Qt 实现。[Microsoft ImmIsIME](https://learn.microsoft.com/en-us/windows/win32/api/imm/nf-imm-immisime)
- [windows_render_backend.rs](src/windows_overrides/native/windows_render_backend.rs) 读取 QQuickWindow 实际图形 API 与 QRC 着色器资源的诊断数据。星图与正文仍由共享 QSG 节点绘制。Windows 专属 Agent 宿主和 MCP bridge 的起点在 [src/bin](src/bin/)，会话及工作目录的覆盖集中在 [agent_runtime](src/windows_overrides/agent_runtime/)。 Windows MCP 中继用拥有所有权的 Win32 句柄管理后台线程；named pipe 的 ACL 在建管道时应用，临时安全描述符不跨线程。

软件渲染的逐笔图层和 Linux 共用；Rust 实现随共享目录镜像，C++ 图像节点头文件直接从共享源目录包含。

## 临时诊断：Windows 正文删除键

诊断分支在 Windows runner 安装后用合成章节检查 Win32 Delete、Backspace 通过 Qt 输入过滤器修改正文，再单独校验 Core 版本化保存及重开。诊断构建只供复现，不上传用户安装包。
