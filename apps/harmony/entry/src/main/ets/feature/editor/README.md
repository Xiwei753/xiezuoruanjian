# 正文编辑、保存与校对

[WritingScreen](ui/WritingScreen.ets) 组装当前章节的工作流、写作组件和侧栏。[SujianEditor](ui/SujianEditor.ets) 用 `RichEditorStyledStringController` 驱动 ArkUI 原生 RichEditor，输入法、选区、换行、字形命中和滚动沿用系统实现。首行缩进用 [StyledParagraphIndent](input/StyledParagraphIndent.ets) 构造的 `ParagraphStyle.textIndent` 表示，纯文本与字节坐标保持一致。

1. 控件就绪后从会话加载正文。程序性 `setStyledString` 用于装载、换章和样式重建；编辑监听使用控制器的 `onContentChanged`。替换的 UTF-16 范围经 [TextOffsetMapper](input/TextOffsetMapper.ets) 对齐到 Core 的 UTF-8 字节范围。
2. [NativeRichEditorBridge](input/NativeRichEditorBridge.ets) 配对 will/did 事件、维护待确认输入。IME preview 在控件本地结算。提交时 [EditorSessionCoordinator](session/EditorSessionCoordinator.ets) 串行调用 [会话 bridge](interop/NativeEditorSessionBridge.ets)，按会话与 revision 接收结果。切章后旧会话回调不能覆盖新页面。
3. [WritingWorkflowCoordinator](session/WritingWorkflowCoordinator.ets) 区分普通保存与退出/同步。前者等待已提交操作完成，后者须完成原生编辑结算。镜像分歧可验证时重基；有歧义时保留原生草稿与冲突材料。版本化保存失败会阻止相应的离页操作。磁盘章节契约见 [Core 章节模块](../../../../../../../../core/writer_core/src/chapter/README.md)。
4. [CorrectionCoordinator](correction/CorrectionCoordinator.ets) 接受带 revision、章节 ID 与字节范围的校对结果，用户采纳前再次核对版本。内置资源准备和推理分开，NAPI worker 读取 rawfile 或处理模型；检查资源状态后再发起校对。校对面板的「管理忽略」分开列出当前作品与所有作品的持久忽略项，恢复后相应原文和规则可再次提醒。忽略一次、本章忽略和关闭本作品的整条规则互不混用。标注、校对建议由各自面板展示。窄屏的校对和更多操作使用已有标题栏中的两个按钮，正文上方不另占一行；宽屏操作仍在工作台顶栏。

写作接续的光标和视口在匹配到源正文后只恢复一次；源正文尚未到达时继续等待，不在后续重开会话时重复套用已成功恢复的旧位置。 视口滚动定位覆盖完整字符，区间端点不会落在代理对中间。

[手写证明回放](ui/ProofReplayPanel.ets) 读取帧失败时暂停并保留最后成功的画面；在末尾播放时从第一条事件之前开始。来源行显示当前事件的来源设备、操作类别和带时区的发生时间。设备名称使用 Core 随帧提供的同步别名或系统名称；没有名称时显示设备类型。

扩展光标或链接命中时沿用控制器的 `LayoutManager`、帧回调和 `EditorViewportState.topVisibleByteOffset`。API 18 起可读取 caret rect，低版本保留原生光标。按键输入、主题变化和选区移动无需重建整个属性字符串。[ArkUI 能力矩阵](../../platform/API_MATRIX.md)
