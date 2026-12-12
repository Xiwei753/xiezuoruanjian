# Qt 输入与段落排版

本目录将 Qt 的按键、输入法与查询事件转换成编辑操作，同时为绘制、命中测试和候选窗提供同一套段落几何。持有编辑内核、展示镜像、选区和帧生命周期的对象见 [SujianEditorItem](../sujian_editor_item/README.md)。

1. [input/qt_surface.rs](input/qt_surface.rs) 的事件过滤器在 Qt 对象线程处理 `QKeyEvent`、`QInputMethodEvent`、`QInputMethodQueryEvent`。[input/platform.rs](input/platform.rs) 选平台输入适配，Windows 镜像在这里接入自己的输入表面。[input/platform_ime.rs](input/platform_ime.rs) 实现 Rust FFI，[input/controller.rs](input/controller.rs) 通过 `EditorInputHost` 将操作送入 Item。预编辑文字、光标和下划线留在界面，提交串与替换区间一起进入编辑事务。空提交串也可能携带有效删除范围。 正文里的普通双引号键按插入位置所在段落决定左右；视觉折行不重置，回车开启新段落。输入法直接提交的一枚双引号走同一规则，候选词、成对提交和粘贴内容保持原样。[Qt 6.10 输入法事件](https://doc.qt.io/qt-6.10/qinputmethodevent.html)
   Home/End 定位当前视觉行两端，Ctrl+Home/End 定位当前章节两端；按住 Shift 保留原选区锚点。
2. 输入法查询返回光标矩形、选区、前后文。Qt 的逻辑位置是 UTF-16 code unit。查询缓冲区由调用方持有，以显式长度构造 `QString::fromUtf16(const char16_t *, qsizetype)`；相对周边文本窗口的位置由实际复制长度计算。Core 的编辑范围是 UTF-8 字节半开区间。使用 [layout](layout/mod.rs) 的 `byte_offset_to_qchar_offset`、`qchar_offset_to_byte_offset`，避免 emoji 前后的光标偏移。
3. [layout/engine.rs](layout/engine.rs) 对每段用 `QTextLayout` 完成换行、字体塑形和行几何；[layout/hit_test.rs](layout/hit_test.rs) 复用该段的 `QTextLine::xToCursor/cursorToX`。折行边界需携带光标 affinity。[layout/paragraph_layout_store.rs](layout/paragraph_layout_store.rs) 缓存段身份和槽位，前缀高度索引支持从滚动位置求可见段。[layout/chunked_vec.rs](layout/chunked_vec.rs) 的分块前缀和、slot 映射与持久向量分别拆在 [layout/chunked_vec/](layout/chunked_vec/)。编辑发生后按受影响的段重排，字体或宽度变化会使相应布局失效。[Qt 6.10 QTextLayout](https://doc.qt.io/qt-6.10/qtextlayout.html)

[EditorLayout](layout/mod.rs) 管理 GUI 侧的布局代次、Qt 缓存及快照所需的租约；渲染侧在场景图同步时读取已准备好的段落。[scene_graph.rs](scene_graph.rs) 维护六层场景图骨架与 C++ 图层辅助函数，光标、动画、文本装饰、选区/预编辑的逐帧更新分别在 [scene_graph/](scene_graph/) 的子模块。扩展命中或字符位置查询时沿用现有布局和坐标换算，新增编辑语义则从 [Core editor](../../../../core/writer_core/src/editor/README.md) 的命令与结果进入。

动画剪裁片段和光标通过 [initialized_image_node.hpp](scene_graph/initialized_image_node.hpp) 初始化纹理及矩形后再挂入场景树。Qt 软件渲染器在收到节点挂载通知时会同步读取纹理；纹理就绪前不发布节点。

软件渲染回归见 [qt_software_image_scene.cpp](../../tests/qt_software_image_scene.cpp)：用 Qt 6 Quick 编译此程序，并设置 `QT_QPA_PLATFORM=offscreen` 运行，验证已显示的画布反复挂载和卸载动画及光标贴图时仍能正确绘制。
