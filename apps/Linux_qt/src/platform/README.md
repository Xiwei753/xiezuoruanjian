# Qt 桌面系统集成

[linux_qt/runtime_environment.rs](linux_qt/runtime_environment.rs) 的 `configure_qpa_and_input_method` 在 Qt 应用创建前选择 QPA 和输入法环境，返回 `RuntimeEnvConfig` 供启动诊断。Qt 实际投递的预编辑/提交/查询事件由[编辑器输入层](../editor/README.md)接收。Windows 镜像替换这个启动模块及底层输入实现。

- [LinuxQtClipboardFocusAdapter](linux_qt/clipboard_focus_adapter.rs) 实现 Core 的 `ClipboardAndFocusAdapter`。GUI 对象线程内使用 `QGuiApplication::clipboard`、`QQuickItem::forceActiveFocus` 与 `QInputMethod`。适配器借用 Item 指针，使用 `Rc<Cell<_>>` 管理；后台作业不能携带此指针。[Qt 6.10 剪贴板](https://doc.qt.io/qt-6.10/qclipboard.html)
- [screen_geometry.rs](linux_qt/screen_geometry.rs) 查询可用屏幕几何；[desktop_settings.rs](linux_qt/desktop_settings.rs) 持有 `DesktopSettings`（窗口、分栏宽度、折叠状态、界面动画开关等）。`window_width/height` 为 0 表示尚未记录，由 main.qml 首发按可用区 70% 取尺寸；窗口大小稳定后写回，下次启动直接恢复并夹到当前屏幕。`ui_animations_enabled` 只控制应用自己的 QML 过渡时长，不读取系统动画设置。首条折叠记录用页面默认值初始化其余栏；写作页右栏默认收起，其他页面不变。更改经 `update` 和 Core 的原子文件写入接口保存到平台专属 `linux_qt_desktop.json` 或 `windows_qt_desktop.json`。回放设备别名由 Core 随工作区同步，不进入证明包。跨端业务设置使用 [Core settings](../../../../core/writer_core/src/settings/README.md)。
- Qt/KDE 配色与 GPU 图层见 [native](../native/README.md)；由 Rust 提供的目录、凭据、传输服务见 [platform/rust](../../../../platform/rust/README.md)。Windows 实际覆盖表以 [prepare_shared_sources](../../../windows/qt/build.rs) 为准，`linux_qt` 模块名也会出现在 Windows 镜像中。
