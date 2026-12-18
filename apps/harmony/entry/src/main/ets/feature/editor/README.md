# 正文编辑、保存与校对

正文目录里删除卷和章节共用结果处理：失败沿用现有操作失败提示，留在当前页；删除成功才刷新目录或切离已删章节。

同步回填在同步屏障内先通过 `readChapterVersion` 比对当前章的对象代次、修订号和正文摘要；版本一致不向 ArkTS 传正文。有变化才打开整章，并以整章回执上的版本继续原来的重绑和冲突处理。

[WritingScreen](ui/WritingScreen.ets) 组装当前章节的工作流、写作组件和侧栏。[SujianEditor](ui/SujianEditor.ets) 用 `RichEditorStyledStringController` 驱动 ArkUI 原生 RichEditor，输入法、选区、换行、字形命中和滚动沿用系统实现。首行缩进用 [StyledParagraphIndent](input/StyledParagraphIndent.ets) 构造的 `ParagraphStyle.textIndent` 表示，纯文本与字节坐标保持一致。

自动同步的保存屏障（`WritingWorkflowCoordinator.beginSyncBarrier`）只用不打断输入的 `whenIdle` 屏障，不调用 `RichEditorController.stopEditing()`：`stopEditing` 会把正在输入的编辑器顶到 blur，输入法随之收起（实机日志 `StopEditing → onBlurInternal by 4 → IME shown, hide kb → clientSessionId: -1`），自动同步频率一高就表现为「有概率键盘弹不出来」。退出章节与清空正文仍走 `finishEditingAndWhenIdle`。

紧凑 HDS 写作页里，顶栏不登记组件安全区（`HdsWritingDestinationApi23` 的 `enableComponentSafeArea: false`），正文帧贴到状态栏下方、顶栏之下，滚上来的正文才落进顶栏的模糊采样区；页首由 `SujianEditor.editorTopInsetVp()` 的顶部内边距（`HDS_WRITING_TOP_INSET_VP = 88vp`）把首行挡回顶栏下沿。88 而不是 56+8：装载时编辑器会把光标范围滚进视口，自己的顶部内边距会被吃掉约 84px，实机首行因此落在 y≈296（顶栏下沿 281）。`maskExtraHeight` 固定 0，模糊区就是顶栏本身，不再按滚动状态换蒙版——页首顶栏后面没有正文，自然不模糊，滚动后才有。

1. 控件就绪后从会话加载正文。程序性 `setStyledString` 用于装载、换章和样式重建；编辑监听使用控制器的 `onContentChanged`。替换的 UTF-16 范围经 [TextOffsetMapper](input/TextOffsetMapper.ets) 对齐到 Core 的 UTF-8 字节范围。
2. [NativeRichEditorBridge](input/NativeRichEditorBridge.ets) 配对 will/did 事件、维护待确认输入。IME preview 在控件本地结算。提交时 [EditorSessionCoordinator](session/EditorSessionCoordinator.ets) 串行调用 [会话 bridge](interop/NativeEditorSessionBridge.ets)，按会话与 revision 接收结果。切章后旧会话回调不能覆盖新页面。
3. [WritingWorkflowCoordinator](session/WritingWorkflowCoordinator.ets) 区分普通保存与退出/同步。前者等待已提交操作完成，后者须完成原生编辑结算。镜像分歧可验证时重基；有歧义时保留原生草稿与冲突材料。版本化保存失败会阻止相应的离页操作。磁盘章节契约见 [Core 章节模块](../../../../../../../../core/writer_core/src/chapter/README.md)。
4. [CorrectionCoordinator](correction/CorrectionCoordinator.ets) 接受带 revision、章节 ID 与字节范围的校对结果，用户采纳前再次核对版本。内置资源准备和推理分开，NAPI worker 读取 rawfile 或处理模型；检查资源状态后再发起校对。校对面板的「管理忽略」分开列出当前作品与所有作品的持久忽略项，恢复后相应原文和规则可再次提醒。忽略一次、本章忽略和关闭本作品的整条规则互不混用。标注、校对建议由各自面板展示。窄屏的校对和更多操作使用已有标题栏中的两个按钮，正文上方不另占一行；宽屏操作仍在工作台顶栏。

正文保存、同步前结算或关页失败时，`editor.save.failed` 将阶段和稳定错误码写入可导出的诊断日志，不记录正文、输入法预编辑或异常原文。失败时仍保留编辑状态，不将未落盘的修改当作已保存。

非空正文的回放批次若无法构建或被 Core 明确拒绝，鸿蒙用同一冻结正文和原版本重试，不把有缺口的回放写成有效记录。只有正文取得落盘回执才允许退出并移出失败批次；零字节意外覆盖、版本冲突和真正的写入失败不降级为成功。

版本化保存与清空把保存队列冻结的作品、卷、章节位置直接传给 Native Bridge，不按章节 ID 再遍历目录；Core 仍用同一章节位置与期望版本提交。

写作接续的光标和视口在匹配到源正文后只恢复一次；源正文尚未到达时继续等待，不在后续重开会话时重复套用已成功恢复的旧位置。 视口滚动定位覆盖完整字符，区间端点不会落在代理对中间。鸿蒙的视口锚点取可视区左上角字形命中的 Core UTF-8 字节；ArkUI `LayoutManager` 不提供滚动偏移和内容总高度，逐行 `getLineMetrics` 会在长章阻塞主线程（3000 行实测可触发 `APP_INPUT_BLOCK`），因此视口采样只上报真实字节锚点，`scrollTop`/`contentHeight` 保持 0（未知），接续恢复也只使用字节锚点。滚动触摸期间不采样视口；抬手后等原生惯性滚动大致结束再按约 1s 的延迟补采一次，避免在滚动帧的主线程里做字形命中和文本换算。

[手写证明回放](ui/ProofReplayPanel.ets) 只按章节时间线位置请求帧，不等待统计时长队列；自动向前时允许 Core 短时复用已检查的磁盘视图，读取失败时暂停并保留最后成功的画面。来源设备用 Core 随帧提供的同步别名或设备类型；带时区的发生时间取自当前事件。

扩展光标或链接命中时沿用控制器的 `LayoutManager`、帧回调和 `EditorViewportState.topVisibleByteOffset`。API 18 起可读取 caret rect，低版本保留原生光标。按键输入、主题变化和选区移动无需重建整个属性字符串。[ArkUI 能力矩阵](../../platform/API_MATRIX.md)

### 本地正文字体（#1080）

设置的「正文字体文件」在 API 23+ 提供 TTF 导入。文件经系统选择器授权后进入应用私有目录，通过 ArkGraphics2D 校验并注册；旧字体只在新字体注册成功后才被替换。字体选择与字体文件留在当前设备。窄屏和宽屏使用同一设置行；写作页将字体用于属性字符串和原生键入样式，缺字使用系统字体。

带 `SJHW` 表的 TTF 在 API 26+ 播放已上屏字形的笔迹。Core 通过异步 Native Bridge 读取当前字体的笔顺帧，编辑器只对可独立裁切的原生字形暂时应用 [PathShape](https://developer.huawei.com/consumer/en/doc/harmonyos-references/js-apis-arkui-shape/)；190 ms 后移除裁切，显示系统原有字形。通过 [排版查询](https://developer.huawei.com/consumer/en/doc/doccenter-references/api/ts-text-common) 取得同一字形的 UTF-16 范围、绘制框与排版基线。输入法预编辑、粘贴、无笔迹和混合字形继续静态显示；上屏文本较长时只对前 8 个字形播放笔迹，其余字符保持静态。失焦、切章、触摸与新输入会结束旧播放。不调用 `setStyledString` 绘制笔迹，不改动正文、回放记录或输入法结算。

实机验收：导入素笺手作动态样本，在临时章内分别用直输、输入法提交及粘贴录制「0」「1」。检查只有上屏输入逐笔出现，邻字、行距、光标与滚动不变；再验证换章、选区替换、撤销、缺字、换行和中英混排。切回系统字体或换普通 TTF 后应全程静态。宿主机联调使用同一个 TTF 的 Rust 桥接输出，但不能代替真机验收。

创作回放复用本机动态字体的笔迹裁切。连续播放中，少量手动插入字形正放，删除字形在原排版里倒放后才切到新正文；单步编辑超过 8 个字形时只给前 8 个字形生成墨迹范围，其余字符随正文一次性显示，整步仍会回放，不再整步退回静态。跳步、粘贴、断点和缺字仍采用已校验的静态回放帧。回放使用独立的只读 TextController，不借用写作页编辑会话。

写作状态栏的今日进度沿用 Qt 的 Core 作品汇总入口，按当前作品而非全局字数查询。

### 宽屏工具栏和写作目标

工作台顶部箭头与 Qt 一样，只收起或恢复写作顶栏。顶栏收起后，箭头随工作区贴上边，给正文让出顶栏高度。两侧分隔线上的箭头垂直居中，独立命中；收起后箭头随分隔线贴边，仍可直接点击恢复。工具区分隔线只展开或收起内容面板；右下角隐藏整个右侧工具区，恢复时保留原先选中的工具和面板展开状态。点击底栏的进度数字，在弹窗中编辑当前作品的每日目标。目标与 Qt 共用 Core 的作品级本机配置，未设置时为 2000 字。正文提交失败会记录错误码，不记录正文。
