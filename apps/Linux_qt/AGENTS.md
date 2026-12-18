# 共享 Qt 客户端

Linux 与 Windows Qt 共用本目录的 QML、Rust 业务桥和 Quick Item；业务规则在 Rust Core。修改共享接口时同时对照 Windows 装配与覆盖规则。

- 查 Qt API 以两端构建脚本要求的最低 Qt 6.10 为准，Rust 绑定以根 Cargo.lock 为准。新增 CXX-Qt 桥登记在 `apps/Linux_qt/cxxqt_bridge_files.txt`；QML 资源进入 Linux QRC 与 Windows 资源装配，着色器源和入包 `.qsb` 位于 `apps/Linux_qt/src/native/shaders/`。
- 涉及 IME、QTextLayout 或场景图时，区分 GUI 线程、渲染同步阶段和 Core 的 UTF-8 坐标；不要把 GUI 对象或借用 GUI Item 的指针带到后台线程。
- Windows 构建脚本把共享源码镜像到忽略目录并叠加 `apps/windows/qt/src/windows_overrides/`；通用功能改共享源码，平台差异才写 Windows 覆盖。
- Qt 只做输入、显示、布局和系统能力，不复制 Core 的业务状态或持久化规则。
