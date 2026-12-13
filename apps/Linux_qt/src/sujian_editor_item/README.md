# SujianEditorItem 的事务与绘制

[SujianEditorItem](mod.rs) 是注册到 QML 的 `QQuickItem`，由 [EditorViewport.qml](../../qml/EditorViewport.qml) 装配。键盘、IME、指针进入 [输入与排版层](../editor/README.md)；[input_host.rs](input_host.rs) 让这些归一化操作作用于同一个 Item。

- [edit_flow.rs](edit_flow.rs) 的 `apply_edit_with_visuals` 统一处理编辑和视觉结果。[pipeline.rs](pipeline.rs) 将命令交给 `EditorKernel::apply`，`CommittedTextMirror::apply_edit_result` 校验 base revision 并按结果更新 Qt 的纯文本镜像和 UTF-8 选区。编辑事实携带新旧 revision、变更 DTO 和选区，经 `editor_change_applied` 送给后端。光标移动与预编辑重绘本身不会产生正文变更事实。
- Ctrl+Home/End 取已提交正文的 UTF-8 边界，走 Core 选区命令和现有光标跟随；不依赖视觉行、预输入或字数，也不写正文和撤销记录。
- [layout_ops.rs](layout_ops.rs)、[layout_snapshot.rs](layout_snapshot.rs) 给命中、光标矩形和渲染准备布局。[cursor_controller.rs](cursor_controller.rs)、[ime_visual.rs](ime_visual.rs) 使用显示几何。编辑动画有独立视觉结果；动画跳过时 Core 已确认的文本仍然有效。
- [qquickitem_impl.rs](qquickitem_impl.rs) 在 `component_complete` 安装输入及窗口连接，在 `update_paint_node` 消费当前渲染计划。[scene_graph_renderer.rs](scene_graph_renderer.rs) 组织正文、光标、选区、预编辑及动画图层；各层节点更新在 [editor/scene_graph/](../editor/scene_graph/)。[qt_text_node.rs](qt_text_node.rs) 通过 `QQuickWindow::createTextNode`、`QSGTextNode::addTextLayout` 绘制已排版段落，复用段转换节点、内容 revision、槽位和 epoch；滚动可只改变变换。主题更新时以段落节点上已提交的字色判断是否重建字形节点，继续复用原排版，不改正文、视口或选区。C++ 场景图节点与增量更新在 [qt_text_node/cpp_layer.rs](qt_text_node/cpp_layer.rs)，父文件保留 Rust 入口。动画接管区域有单独的裁剪与视觉资源。[Qt 6.10 QQuickWindow](https://doc.qt.io/qt-6.10/qquickwindow.html)
- QSG 节点只在场景图同步/渲染回调操作。窗口关联的帧连接随窗口切换解绑；[FrameSubmissionMailbox](frame_submission.rs) 把提交帧的标识交回对象线程，场景图失效时清除相关索引。扩展视觉时区分已提交的 Core revision、段布局代次和已提交给窗口的帧。[Qt 6.10 QQuickItem](https://doc.qt.io/qt-6.10/qquickitem.html)

### 动态手写字体

「设置 → 外观 → 导入正文字体」在本机注册同一份 TTF；「动态手写」和每字播放时间只改变显示。正文编辑事务照常立即提交。只有实际键入和输入法上屏按 Core 的最终 UTF‑8 插入范围启动独立动画；章加载、预编辑、粘贴和程序更新走静态路径。删除和后续编辑会移除或映射活动范围。章节回放的 `begin_proof_ink` 接受整段编辑原文，`start_replay` 只给前 `MAX_ACTIVE`（32）个字形建任务，长编辑的其余字符留在重新排版的正文里静态显示；入口不再按 8 字上限整步拒绝。

播放位置取已排版的 QTextLine / QGlyphRun 基线，SJHW 墨迹用独立场景图几何层绘制。只有能确定来自所选字体、能单独裁除且不影响相邻墨迹的字形才接管静态层。退出活动范围时由同一帧恢复原字形。Qt 的纯软件场景图后端直接显示静态字形。

证明回放用独立只读实例和外部进度驱动笔迹层：正向参数揭示字形，反向参数擦除，既不修改正文会话也不提交统计。手写输入仍使用原有编辑时钟。

逐笔层与静态正文分开提交。Qt RHI 保留原来的三角形节点；软件后端把同一笔迹轮廓绘到字形大小的透明图像，使用窗口创建的图像节点。只有软件图像节点准备成功，才把对应字形的裁剪框交给静态正文；静态层拒绝更新时保留上一帧，并释放未提交的逐笔层。软件后端不再丢弃逐笔任务；关闭动画、滚动和 IME 仍走原来的处理。
