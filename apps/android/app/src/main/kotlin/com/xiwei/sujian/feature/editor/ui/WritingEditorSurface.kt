package com.xiwei.sujian.feature.editor.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.contextmenu.builder.TextContextMenuBuilderScope
import androidx.compose.foundation.text.contextmenu.builder.item
import androidx.compose.foundation.text.contextmenu.modifier.appendTextContextMenuComponents
import androidx.compose.foundation.text.input.OutputTransformation
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextDecoration
import com.xiwei.sujian.R
import com.xiwei.sujian.feature.editor.input.EditorTextFieldStateBridge
import com.xiwei.sujian.feature.editor.layout.EditorViewportState
import com.xiwei.sujian.feature.editor.projection.TextRange
import com.xiwei.sujian.feature.editor.session.WindowBindingState
import com.xiwei.sujian.feature.editor.visual.ComposeEditorVisualState
import com.xiwei.sujian.feature.editor.visual.EditorTextFieldDrawLayer
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import androidx.compose.ui.text.TextRange as ComposeTextRange

/** 正文编辑器内容参数 — 提取以降低 [WritingEditorContent] 参数列表长度。 */
data class WritingEditorContentParams(
    val bridge: EditorTextFieldStateBridge,
    val visualState: ComposeEditorVisualState,
    val viewportState: EditorViewportState,
    val textStyle: TextStyle,
    val textColor: Color,
    val cursorColor: Color,
    val inputEnabled: Boolean,
    val onSurfaceReady: () -> Boolean,
    val searchHighlights: List<TextRange>,
    val searchHighlightColor: Color,
    val correctionHighlights: List<TextRange>,
    val correctionHighlightColor: Color,
    val tagHighlights: List<ComposeTextRange>,
    val linkHighlights: List<ComposeTextRange>,
    val onAnnotationSelectionAction: ((AnnotationSelectionAction, ComposeTextRange, String) -> Unit)?,
    val onLinkedTextClick: ((Int) -> Unit)?,
    val modifier: Modifier,
)

enum class AnnotationSelectionAction {
    TagsAndLinks,
    RegisterName,
}

/**
 * #641 评论1 第3节：活动/非活动 target 渲染模式。
 */
enum class EditorSurfaceMode {
    /** 当前窗口绑定该 target 且状态为 Attaching/Attached/Committing/Cancelling → 真实编辑器。 */
    EditorHost,

    /** 非活动章节 → 只读预览（ReadonlyChapterPreview）。 */
    Preview,
}

/**
 * #641 评论1 第3节：正文 Surface 渲染决策 — 纯函数。
 *
 * 活动 target 画真实编辑器（EditorSurfaceMode.EditorHost），
 * 非活动 target 显示只读预览（EditorSurfaceMode.Preview）。
 */
fun editorSurfaceMode(
    bindingState: WindowBindingState,
    windowId: String,
    targetId: String,
    isActivePane: Boolean,
): EditorSurfaceMode {
    val editorMatch =
        when (bindingState) {
            is WindowBindingState.Attaching ->
                bindingState.windowId == windowId && bindingState.targetId == targetId
            is WindowBindingState.Attached ->
                bindingState.windowId == windowId && bindingState.targetId == targetId
            is WindowBindingState.Committing -> bindingState.targetId == targetId
            is WindowBindingState.Cancelling -> bindingState.targetId == targetId
            WindowBindingState.Idle,
            is WindowBindingState.Detaching,
            is WindowBindingState.Detached,
            -> false
        }
    return when {
        editorMatch -> EditorSurfaceMode.EditorHost
        isActivePane -> EditorSurfaceMode.EditorHost
        else -> EditorSurfaceMode.Preview
    }
}

/**
 * #641 评论1 第3节：正文 Surface — 唯一一个 state-based [BasicTextField]。
 *
 * Android Foundation [BasicTextField] 负责实时输入、composition、selection、
 * 光标语义、软换行、命中测试和滚动；Rust Core 继续负责文档事务与持久化；
 * 素笺自己的文字/光标动画只消费系统最终 [TextLayoutResult] 做显示，
 * 不再拥有或修改编辑器几何。
 *
 * Issue #737：保留平台自动换行 — BasicTextField 直接消费 [TextLayoutResult]，
 * 不引入软换行占位字符（U+200B）或正文投影（projection）。
 * 动画层（[EditorTextFieldDrawLayer] + [CoordinatedEditMotion]）只叠加本次编辑涉及的
 * glyph 和 caret，不复制整段正文布局。
 *
 * #698 评论 5698296237 / 5697612595 / 5699401353：编辑器绘制链根改 —
 * 不再通过 [OutputTransformation] 把动画 range 设 `Color.Transparent` 改变 BasicTextField 输出表示。
 * BasicTextField 始终画完整真实正文，[EditorTextFieldDrawLayer] 真正包住 BasicTextField
 * （content lambda），用 `drawWithContent` + `rememberGraphicsLayer` 记录 BasicTextField
 * 的完整绘制，再对 `hiddenRanges` 做 `ClipOp.Difference` 裁切后重画原正文
 * （只在绘制阶段排除动画接管区域），然后画动画字和视觉光标。
 * 这样 BasicTextField 的 onTextLayout 只因真实正文/几何变化触发，
 * 不再因 hiddenRanges 变化触发二次 layout，断开
 * "动画 hiddenRanges -> OutputTransformation 改正文显示 -> BasicTextField 再 layout -> VisualState 再消费 layout"
 * 回路。不再用背景色盖正文 — 那会盖掉 selection/search highlight 且背景非纯 surface 时画错底色。
 *
 * #708 评论 5723410606 第一节：删除整屏旧帧缓存（stableFrameLayer + ComposeLocalFrameBarrier）—
 * EditorTextFieldDrawLayer 不再记录上一稳定帧、不再有 local barrier 重放分支。
 * 每一帧都先画当前 BasicTextField，只对真正由动画接管的 range 做 Difference clip，
 * 再画局部动画层。OutputTransformation 只增加搜索/校对标记，不修改正文或坐标。
 *
 * #641 评论 问题4b：[inputEnabled] 是 [EditorViewModel.inputFrozen] 之外的第二层门控 —
 * BasicTextField 的 readOnly = !inputEnabled，章节切换冻结期间禁止 IME 写入 TextFieldState。
 *
 * #644 评论 5462826712 第2节：viewportState 管滚动/视口，onSurfaceReady 完成 attach。
 */
@Composable
@Suppress("LongParameterList")
fun WritingEditorSurface(
    bridge: EditorTextFieldStateBridge,
    visualState: ComposeEditorVisualState,
    viewportState: EditorViewportState,
    textStyle: TextStyle,
    textColor: Color,
    cursorColor: Color,
    inputEnabled: Boolean,
    onSurfaceReady: () -> Boolean,
    searchHighlights: List<TextRange> = emptyList(),
    searchHighlightColor: Color =
        androidx.compose.material3.MaterialTheme.colorScheme.secondaryContainer,
    correctionHighlights: List<TextRange> = emptyList(),
    correctionHighlightColor: Color = androidx.compose.material3.MaterialTheme.colorScheme.error,
    tagHighlights: List<ComposeTextRange> = emptyList(),
    linkHighlights: List<ComposeTextRange> = emptyList(),
    onAnnotationSelectionAction: ((AnnotationSelectionAction, ComposeTextRange, String) -> Unit)? = null,
    onLinkedTextClick: ((Int) -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    WritingEditorContent(
        params =
            WritingEditorContentParams(
                bridge = bridge,
                visualState = visualState,
                viewportState = viewportState,
                textStyle = textStyle,
                textColor = textColor,
                cursorColor = cursorColor,
                inputEnabled = inputEnabled,
                onSurfaceReady = onSurfaceReady,
                searchHighlights = searchHighlights,
                searchHighlightColor = searchHighlightColor,
                correctionHighlights = correctionHighlights,
                correctionHighlightColor = correctionHighlightColor,
                tagHighlights = tagHighlights,
                linkHighlights = linkHighlights,
                onAnnotationSelectionAction = onAnnotationSelectionAction,
                onLinkedTextClick = onLinkedTextClick,
                modifier = modifier,
            ),
    )
}

/**
 * 编辑器内容在同一轮组合内共享的运行时对象 —
 * 聚合 outputTransformation、权威布局快照与最新链接回调，避免长参数列表。
 */
private data class WritingEditorRuntime(
    val authoritativeTextLayout: MutableState<TextLayoutResult?>,
    val outputTransformation: OutputTransformation,
    val latestOnLinkedTextClick: State<((Int) -> Unit)?>,
    val annotationTagsLinksLabel: String,
    val annotationRegisterNameLabel: String,
    val scope: CoroutineScope,
)

/**
 * 正文编辑器内容 — 只负责把 draw 层与 [BasicTextField] 组合起来。
 *
 * #644 评论 5462826712 第2节：viewportState 管滚动/视口，onSurfaceReady 完成 attach。
 * 手势/右键菜单/OutputTransformation 分别拆到 [WritingEditorBasicTextField] 与
 * [rememberWritingEditorRuntime]，控制单函数长度与认知复杂度。
 */
@Composable
private fun WritingEditorContent(params: WritingEditorContentParams) {
    val runtime = rememberWritingEditorRuntime(params)
    // #698 评论 5698296237 / 5697612595 / 5699401353：统一 draw 层 —
    // EditorTextFieldDrawLayer 真正包住 BasicTextField（content lambda），
    // 用 drawWithContent 对 hiddenRanges 做 ClipOp.Difference 裁切后画动画字和 caret。
    EditorTextFieldDrawLayer(
        visualState = params.visualState,
        scrollY = params.viewportState.scrollState.value,
        textColor = params.textColor,
        cursorColor = params.cursorColor,
        tagRanges = params.tagHighlights,
        linkRanges = params.linkHighlights,
        tagFillColor = androidx.compose.material3.MaterialTheme.colorScheme.tertiaryContainer,
        linkColor = androidx.compose.material3.MaterialTheme.colorScheme.primary,
        modifier = params.modifier.fillMaxSize(),
    ) {
        WritingEditorBasicTextField(params = params, runtime = runtime)
    }
}

/**
 * 编辑器运行时对象构造 —
 * 提取以降低 [WritingEditorContent] 的认知复杂度与长度。
 */
@Composable
private fun rememberWritingEditorRuntime(params: WritingEditorContentParams): WritingEditorRuntime {
    val bridge = params.bridge
    val latestOnLinkedTextClick = rememberUpdatedState(params.onLinkedTextClick)
    val scope = rememberCoroutineScope()
    val authoritativeTextLayout = remember(bridge) { mutableStateOf<TextLayoutResult?>(null) }

    // #644 评论 #684：OutputTransformation 整个编辑器生命周期只创建一次，
    // 动态值通过 rememberUpdatedState 读取，不再因 ranges 切换而重启输入会话。
    // Issue #728 评论 5754045689：删除西文软断行 U+200B 插入 —
    // 不再用 EditorSoftBreakProjection / EditorSoftBreakLayoutBinding 做 raw↔display 映射，
    // BasicTextField 直接消费 TextLayoutResult，正文始终是纯文本。
    // OutputTransformation 只应用搜索背景与校对下划线，不改变正文坐标。
    val latestSearchHighlights = rememberUpdatedState(params.searchHighlights)
    val latestSearchHighlightColor = rememberUpdatedState(params.searchHighlightColor)
    val latestCorrectionHighlights = rememberUpdatedState(params.correctionHighlights)
    val latestCorrectionHighlightColor = rememberUpdatedState(params.correctionHighlightColor)

    val outputTransformation =
        remember(bridge) {
            OutputTransformation {
                applyOutputTransformation(
                    searchHighlights = latestSearchHighlights.value,
                    searchHighlightColor = latestSearchHighlightColor.value,
                    correctionHighlights = latestCorrectionHighlights.value,
                    correctionHighlightColor = latestCorrectionHighlightColor.value,
                )
            }
        }

    return WritingEditorRuntime(
        authoritativeTextLayout = authoritativeTextLayout,
        outputTransformation = outputTransformation,
        latestOnLinkedTextClick = latestOnLinkedTextClick,
        annotationTagsLinksLabel = stringResource(R.string.annotation_context_tags_links),
        annotationRegisterNameLabel = stringResource(R.string.annotation_context_register_name),
        scope = scope,
    )
}

/**
 * 唯一一个 state-based [BasicTextField] — 输入、selection、软换行、命中测试由
 * Android Foundation 负责，动画只消费最终 [TextLayoutResult]。
 *
 * Issue #728 评论 5754045689：系统 caret 透明（cursorBrush = Color.Transparent），
 * caret 由 [EditorTextFieldDrawLayer] 用统一 motion 的 caretRect 画。
 */
@Composable
@OptIn(ExperimentalFoundationApi::class)
private fun WritingEditorBasicTextField(
    params: WritingEditorContentParams,
    runtime: WritingEditorRuntime,
) {
    val bridge = params.bridge
    val latestOnLinkedTextClick = runtime.latestOnLinkedTextClick
    val onAnnotationSelectionAction = params.onAnnotationSelectionAction
    BasicTextField(
        state = bridge.state,
        modifier =
            Modifier
                .fillMaxSize()
                .testTag(com.xiwei.sujian.core.designsystem.testing.SujianSemanticIds.EditorContent)
                .pointerInput(bridge, params.linkHighlights) {
                    if (latestOnLinkedTextClick.value == null || params.linkHighlights.isEmpty()) {
                        return@pointerInput
                    }
                    awaitLinkedTextTap(
                        layout = { runtime.authoritativeTextLayout.value },
                        scrollY = { params.viewportState.scrollState.value },
                        onTap = { offset -> latestOnLinkedTextClick.value?.invoke(offset) },
                    )
                }
                .appendTextContextMenuComponents {
                    if (!bridge.state.selection.collapsed && onAnnotationSelectionAction != null) {
                        annotationContextMenuItems(
                            bridge = bridge,
                            onAnnotationSelectionAction = onAnnotationSelectionAction,
                            tagsLinksLabel = runtime.annotationTagsLinksLabel,
                            registerNameLabel = runtime.annotationRegisterNameLabel,
                        )
                    }
                },
        readOnly = !params.inputEnabled,
        lineLimits = TextFieldLineLimits.MultiLine(),
        scrollState = params.viewportState.scrollState,
        textStyle = params.textStyle.copy(color = params.textColor),
        outputTransformation = runtime.outputTransformation,
        cursorBrush = SolidColor(Color.Transparent),
        onTextLayout = { getResult ->
            getResult()?.let { result ->
                runtime.authoritativeTextLayout.value = result
                onTextLayoutResult(
                    result = result,
                    viewportState = params.viewportState,
                    visualState = params.visualState,
                    bridge = bridge,
                    scope = runtime.scope,
                    onSurfaceReady = params.onSurfaceReady,
                )
            }
        },
    )
}

/**
 * 批注右键菜单项 — 非折叠选区提供「标签与链接」「注册名称」两条动作。
 * 点击时重新读取选区与正文，与提取前一致。
 */
private fun TextContextMenuBuilderScope.annotationContextMenuItems(
    bridge: EditorTextFieldStateBridge,
    onAnnotationSelectionAction: (AnnotationSelectionAction, ComposeTextRange, String) -> Unit,
    tagsLinksLabel: String,
    registerNameLabel: String,
) {
    separator()
    item(key = AnnotationTagsLinksMenuKey, label = tagsLinksLabel) {
        val selection = bridge.state.annotationSelectionSnapshot()
        onAnnotationSelectionAction(AnnotationSelectionAction.TagsAndLinks, selection.range, selection.text)
        close()
    }
    item(key = AnnotationRegisterNameMenuKey, label = registerNameLabel) {
        val selection = bridge.state.annotationSelectionSnapshot()
        onAnnotationSelectionAction(AnnotationSelectionAction.RegisterName, selection.range, selection.text)
        close()
    }
}

/** 非折叠选区快照 — 上下文菜单动作共用。 */
private data class EditorSelectionSnapshot(
    val range: ComposeTextRange,
    val text: String,
)

/** 当前选区（UTF-16 范围 + 选区文本）— 提取以降低上下文菜单动作的重复。 */
private fun TextFieldState.annotationSelectionSnapshot(): EditorSelectionSnapshot {
    val selection = this.selection
    val range =
        ComposeTextRange(
            minOf(selection.start, selection.end),
            maxOf(selection.start, selection.end),
        )
    return EditorSelectionSnapshot(
        range = range,
        text = text.substring(range.start, range.end),
    )
}

/**
 * 链接文字点按 — 只接受未拖拽、未长按的单击，命中位置换算为正文 UTF-16 offset。
 * 提取以降低 [WritingEditorBasicTextField] 的认知复杂度。
 */
private suspend fun PointerInputScope.awaitLinkedTextTap(
    layout: () -> TextLayoutResult?,
    scrollY: () -> Int,
    onTap: (Int) -> Unit,
) {
    awaitEachGesture {
        val down =
            awaitFirstDown(
                requireUnconsumed = false,
                pass = PointerEventPass.Initial,
            )
        val released = awaitPointerRelease(down) ?: return@awaitEachGesture
        val travel = (released.position - down.position).getDistance()
        val heldTooLong =
            released.uptimeMillis - down.uptimeMillis >= viewConfiguration.longPressTimeoutMillis
        if (travel > viewConfiguration.touchSlop || heldTooLong) {
            return@awaitEachGesture
        }
        val textLayout = layout() ?: return@awaitEachGesture
        val contentPosition =
            Offset(
                x = released.position.x,
                y = released.position.y + scrollY(),
            )
        onTap(textLayout.getOffsetForPosition(contentPosition))
    }
}

/** 等待指针抬起；指针消失（change 不再出现）时返回 null。 */
private suspend fun AwaitPointerEventScope.awaitPointerRelease(down: PointerInputChange): PointerInputChange? {
    var up: PointerInputChange? = null
    while (up == null) {
        val event = awaitPointerEvent(PointerEventPass.Final)
        val change = event.changes.firstOrNull { it.id == down.id } ?: break
        if (!change.pressed) up = change
    }
    return up
}

private data object AnnotationTagsLinksMenuKey

private data object AnnotationRegisterNameMenuKey

/**
 * 处理 TextLayoutResult — 提取以降低认知复杂度。
 *
 * Issue #728 评论 5754045689：删除 display/raw 匹配分支 —
 * 不再用 EditorSoftBreakLayoutBinding 做 displayText↔rawText 版本匹配，
 * 直接消费 TextLayoutResult：text 就是 raw 正文（不再插 U+200B），
 * selection 直接来自 bridge.state.selection。
 */
@Suppress("LongParameterList")
private fun onTextLayoutResult(
    result: TextLayoutResult,
    viewportState: EditorViewportState,
    visualState: ComposeEditorVisualState,
    bridge: EditorTextFieldStateBridge,
    scope: CoroutineScope,
    onSurfaceReady: () -> Boolean,
) {
    val restoreY = viewportState.onLayout(result)
    if (restoreY != null) {
        scope.launch { viewportState.scrollState.scrollTo(restoreY) }
    }
    visualState.onAuthoritativeLayout(
        result = result,
        selection = bridge.state.selection,
        scrollY = viewportState.scrollState.value,
        // #694 评论第 2 步：composition 活跃时只推进布局基线，不播放 preedit 的吞吐；
        // composition 结束后的最终输入再配对 LocalInputVisualEdit 生成视觉 patch。
        compositionActive = bridge.state.composition != null,
    )
    onSurfaceReady()
}

/**
 * #624 评论16 问题3：confirmEditorAttached 的决策 — 只有 [WindowBindingState.Attached]
 * 且 windowId + targetId 都匹配才返回 true。
 *
 * - Attached 且匹配 → true（真正编辑器已绑定，解除输入冻结）；
 * - Attaching → false（等待推进到 Attached，不解除冻结）；
 * - Idle/Detached → false（beginEdit 发起绑定，不解除冻结）；
 * - Attached 但 windowId/targetId 不匹配 → false（残留自其他窗口的绑定）。
 */
fun shouldConfirmEditorAttached(
    bindingState: WindowBindingState,
    windowId: String,
    targetId: String,
): Boolean =
    bindingState is WindowBindingState.Attached &&
        bindingState.windowId == windowId &&
        bindingState.targetId == targetId

/**
 * Issue #728 评论 5754045689：OutputTransformation 内容 —
 * 只应用搜索/校对显示标记，不再插入 U+200B 西文软断行占位符。
 *
 * 删除 EditorSoftBreakProjection / EditorSoftBreakLayoutBinding 后，
 * 正文始终是纯文本，BasicTextField 直接消费 TextLayoutResult，
 * 搜索与校对 range 直接是正文坐标，不需要 raw→display 映射。
 *
 * 不改变 TextFieldState 存储的正文（纯显示层）。
 */
private fun androidx.compose.foundation.text.input.TextFieldBuffer.applyOutputTransformation(
    searchHighlights: List<TextRange>,
    searchHighlightColor: Color,
    correctionHighlights: List<TextRange>,
    correctionHighlightColor: Color,
) {
    // 搜索与校对 range 直接是正文坐标（不再经过 projection 转换）。
    searchHighlights.forEach { range ->
        val start = range.start
        val end = range.end
        if (start < end && end <= length) {
            addStyle(
                SpanStyle(background = searchHighlightColor),
                start,
                end,
            )
        }
    }
    correctionHighlights.forEach { range ->
        val start = range.start
        val end = range.end
        if (start < end && end <= length) {
            addStyle(
                SpanStyle(
                    color = correctionHighlightColor,
                    textDecoration = TextDecoration.Underline,
                ),
                start,
                end,
            )
        }
    }
}
