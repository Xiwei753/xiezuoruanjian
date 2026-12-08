# 正文编辑、保存与校对

[WritingScreen](ui/WritingScreen.ets) 组装当前章节的工作流、写作组件和侧栏。[SujianEditor](ui/SujianEditor.ets) 用 `RichEditorStyledStringController` 驱动 ArkUI 原生 RichEditor，输入法、选区、换行、字形命中和滚动沿用系统实现。首行缩进用 [StyledParagraphIndent](input/StyledParagraphIndent.ets) 构造的 `ParagraphStyle.textIndent` 表示，纯文本与字节坐标保持一致。

1. 控件就绪后从会话加载正文。程序性 `setStyledString` 用于装载、换章和样式重建；编辑监听使用控制器的 `onContentChanged`。替换的 UTF-16 范围经 [TextOffsetMapper](input/TextOffsetMapper.ets) 对齐到 Core 的 UTF-8 字节范围。
2. [NativeRichEditorBridge](input/NativeRichEditorBridge.ets) 配对 will/did 事件、维护待确认输入。IME preview 在控件本地结算。提交时 [EditorSessionCoordinator](session/EditorSessionCoordinator.ets) 串行调用 [会话 bridge](interop/NativeEditorSessionBridge.ets)，按会话与 revision 接收结果。切章后旧会话回调不能覆盖新页面。
3. [WritingWorkflowCoordinator](session/WritingWorkflowCoordinator.ets) 区分普通保存与退出/同步。前者等待已提交操作完成，后者须完成原生编辑结算。镜像分歧可验证时重基；有歧义时保留原生草稿与冲突材料。版本化保存失败会阻止相应的离页操作。磁盘章节契约见 [Core 章节模块](../../../../../../../../core/writer_core/src/chapter/README.md)。
4. [CorrectionCoordinator](correction/CorrectionCoordinator.ets) 接受带 revision、章节 ID 与字节范围的校对结果，用户采纳前再次核对版本。内置资源准备和推理分开，NAPI worker 读取 rawfile 或处理模型；检查资源状态后再发起校对。校对面板的「管理忽略」分开列出当前作品与所有作品的持久忽略项，恢复后相应原文和规则可再次提醒。忽略一次、本章忽略和关闭本作品的整条规则互不混用。标注、校对建议由各自面板展示。窄屏的校对和更多操作使用已有标题栏中的两个按钮，正文上方不另占一行；宽屏操作仍在工作台顶栏。

写作接续的光标和视口在匹配到源正文后只恢复一次；源正文尚未到达时继续等待，不在后续重开会话时重复套用已成功恢复的旧位置。 视口滚动定位覆盖完整字符，区间端点不会落在代理对中间。

[手写证明回放](ui/ProofReplayPanel.ets) 只按章节时间线位置请求帧，读取失败时暂停并保留最后成功的画面。来源设备用 Core 随帧提供的同步别名或设备类型；带时区的发生时间取自当前事件。

扩展光标或链接命中时沿用控制器的 `LayoutManager`、帧回调和 `EditorViewportState.topVisibleByteOffset`。API 18 起可读取 caret rect，低版本保留原生光标。按键输入、主题变化和选区移动无需重建整个属性字符串。[ArkUI 能力矩阵](../../platform/API_MATRIX.md)

### 本地正文字体（#1080）

设置的「正文字体文件」在 API 23+ 提供 TTF 导入。文件经系统选择器授权后进入应用私有目录，通过 ArkGraphics2D 校验并注册；旧字体只在新字体注册成功后才被替换。字体选择与字体文件留在当前设备。窄屏和宽屏使用同一设置行；写作页将字体用于属性字符串和原生键入样式，缺字使用系统字体。

带 `SJHW` 表的 TTF 可按常规字体显示，当前鸿蒙端不播放笔迹。ArkUI 的 `LayoutManager.getRectsForRange` 和 `getLineMetrics` 能读几何，但 [RichEditorStyledStringController](https://developer.huawei.com/consumer/en/doc/harmonyos-references/ts-basic-components-richeditor/) 没有公开的局部颜色/绘制更新接口；`onContentChanged` 报告编辑范围，不能提交只影响绘制的更新。普通 `RichEditorController.updateSpanStyle` 属于另一种模式。`setStyledString` 会替换并全量重排正文，超出视口时滚到末尾；即使只调用一次也不能保证正在输入时的选区、滚动和 IME 状态；上游实现会结束预输入、重置选区，并把整段替换送进撤销记录。上游 [实现](https://github.com/openharmony/arkui_ace_engine/blob/master/frameworks/core/components_ng/pattern/rich_editor/rich_editor_styled_string_controller.cpp) 的 `getStyledString` 返回副本，will-change 的替换值也只是副本，不能借 `replaceStyle` 改变已绘制字形。逐笔播放须先有经过真机验证的局部抑制/恢复能力，不能叠画到已经存在的静态正文上。

实机复测：导入素笺手作输出的动态样本，在新建临时章输入样本支持的「0」「1」并加入缺字、换行和长段落；核对静态字形、系统回退、切换/重启后字体，以及无文本或选区被更改。重新选择损坏文件时应保留之前字体。
