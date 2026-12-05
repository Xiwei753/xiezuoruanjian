# 平台文字交互契约

[text_input.rs](text_input.rs) 定义 `TextInputAdapter`、原始输入边界和 `NormalizedTextInputEvent`。平台转换本机输入法/键盘事件，再按 [Core 文本坐标](../editor/text_coordinates.rs) 生成编辑事务；候选区的预编辑与已提交正文是不同状态。

[cursor_anchor.rs](cursor_anchor.rs) 的 `CursorAnchorRequest` 携带光标、选区、上下文和可选的归一化矩形，平台适配器将其映射至系统候选框。[clipboard_focus.rs](clipboard_focus.rs) 定义剪贴板结果、焦点、软键盘与上下文菜单请求。Core 只接收 DTO，窗口句柄、像素定位、回调线程与系统焦点由调用方管理。

[capabilities.rs](capabilities.rs) 重新导出 [writer_platform_api](../../../writer_platform_api/README.md) 的 `PlatformCapabilities` 及扩展 trait；新增系统能力先扩展该契约和目标适配器，新增归一化输入则扩展本目录的类型及 [API DTO](../api/types/platform_interaction.rs)。
