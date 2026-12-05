# 文字编辑与坐标

[EditorKernel](kernel/mod.rs) 拥有当前 `crop::Rope`、UTF-8 光标与选区、revision、撤销/重做增量、composition 会话和增量内容摘要。[TextEditSessionRegistry](text_edit_session.rs) 按目标分配会话和独立内核；平台按对象生命周期打开、重置、关闭会话。输入命令在 [apply.rs](kernel/apply.rs) 执行，结果包含实际执行顺序的变更、显示补丁、选区和事务身份。[result.rs](kernel/result.rs)

编辑范围使用 UTF-8 byte 半开区间。Qt 与 ArkTS 的 UTF-16 code unit 通过 [text_coordinates.rs](text_coordinates.rs) 转换；严格入口返回 `TextOffsetError`，需要方向性对齐的显示操作显式用 clamped 入口。字节、UTF-16、revision 和 generation 在 [strong_types.rs](strong_types.rs) 分别建模。借用 `byte_slice` 前先验边界；输入热路径读取局部切片，保存与会话快照才生成完整字符串。[crop 0.4.3 Rope](https://docs.rs/crop/0.4.3/crop/struct.Rope.html)

预输入的文本、替换范围、token、base revision 与 generation 由 [composition.rs](kernel/composition.rs) 管理；只有提交正文的事务才产生可记录的 changes。新增命令应同时维护 [事务映射](transaction/mod.rs)、[撤销](kernel/history.rs)、[内容摘要](kernel/content_digest.rs) 和结果补丁；写盘版本的期望值由[章节提交](../chapter/README.md)校验，内核运行期 revision 与磁盘 revision 各自有独立生命周期。

导入、粘贴与磁盘段落使用 [text_document_rules.rs](text_document_rules.rs)。前者将 CRLF、单独 CR、U+2029 归一到 LF，过滤换行和制表符以外的控制字符。读取原文计算段范围时将 CRLF 作为一个两字节分隔符，单独 CR 保留在段内；显示分段时不修剪首尾空白。
