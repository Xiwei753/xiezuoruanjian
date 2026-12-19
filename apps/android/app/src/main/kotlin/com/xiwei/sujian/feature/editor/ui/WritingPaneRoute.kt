package com.xiwei.sujian.feature.editor.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.xiwei.sujian.R
import com.xiwei.sujian.app.di.LocalSujianAppDependencies
import com.xiwei.sujian.feature.editor.input.EditorTextFieldStateBridge
import com.xiwei.sujian.feature.editor.input.TextOffsetUtils
import com.xiwei.sujian.feature.editor.layout.EditorViewportState
import com.xiwei.sujian.feature.editor.layout.rememberEditorViewportState
import com.xiwei.sujian.feature.editor.presentation.AnnotationCoordinator
import com.xiwei.sujian.feature.editor.presentation.AnnotationObjectKind
import com.xiwei.sujian.feature.editor.presentation.AnnotationObjectRef
import com.xiwei.sujian.feature.editor.presentation.AnnotationResolvedLinkTarget
import com.xiwei.sujian.feature.editor.presentation.EditorUiState
import com.xiwei.sujian.feature.editor.presentation.EditorViewModel
import com.xiwei.sujian.feature.editor.presentation.confirmEditorAttached
import com.xiwei.sujian.feature.editor.presentation.isCurrentChapter
import com.xiwei.sujian.feature.editor.presentation.onEditorApplied
import com.xiwei.sujian.feature.editor.projection.TextRange
import com.xiwei.sujian.feature.editor.session.EditorCorrectionState
import com.xiwei.sujian.feature.editor.session.EditorCorrectionSuggestion
import com.xiwei.sujian.feature.editor.session.EditorSessionState
import com.xiwei.sujian.feature.editor.session.TextEditorProfile
import com.xiwei.sujian.feature.editor.visual.ComposeEditorVisualState
import com.xiwei.sujian.feature.editor.window.EditableTextTarget
import com.xiwei.sujian.feature.editor.window.EditorWindowHost
import uniffi.writer_core.AnnotationLinkResolutionStateDto
import androidx.compose.ui.text.TextRange as ComposeTextRange

/**
 * 正文编辑窗格 — 「正文」一级内容（#624 评论17 第2部分 Route 层）。
 *
 * Route 层负责收集状态/事务，把纯展示值传给 [WritingPaneLayout]；
 * 通过 editorContent slot 注入 WritingEditorSurface。
 *
 * 会话生命周期：
 * - DisposableEffect 注册/注销 target
 * - LaunchedEffect(chapterId) 处理章节切换收口（closeTarget 旧章节）
 * - LaunchedEffect(targetId, uiState.loading, sessionState.bindingState) 附着编辑器
 * - LaunchedEffect(targetId) 收集版本化文档事实（Repository 加载 / 同步合并）
 *
 * #595 一：输入窗口防护 — 只有 ViewModel 当前已提交章节（isCurrentChapter）
 * 才显示编辑器；切换事务提交后、导航落地前，旧 pane 不显示 View、
 * 不安装输入回调，旧章节最后一次输入不可能写进新章节。
 *
 * #641：正文 UI 由 state-based [BasicTextField] 接管 —
 * 编辑器只在 WorkspaceLocation.Editor 真正存在，离开 Composition 自动收起 IME。
 *
 * Issue #737：保留平台自动换行 — 不引入软换行占位字符（U+200B）或 projection。
 * [rememberEditorTextStyle] 只负责产品需要的 line break / CJK 规则。
 */
@Composable
@Suppress("LongParameterList")
fun WritingPane(
    projectId: String,
    volumeId: String,
    chapterId: String,
    chapterTitle: String,
    modifier: Modifier = Modifier,
    /**
     * #595 一：章节切换事务失败回调（保存失败/加载失败）。
     * 参数是回滚目标（旧章节）；旧章节不存在时传 null（应清除章节选择/回到章节树）。
     * 由工作区宿主把工作区导航回滚到 activeChapterKey，不能只把 loading 改回 false。
     */
    onChapterSwitchFailed: (
        (oldProjectId: String, oldVolumeId: String?, oldChapterId: String?, oldChapterTitle: String) -> Unit
    )? = null,
    onAnnotationTargetOpen: (AnnotationObjectRef, String) -> Boolean = { _, _ -> false },
) {
    val context = LocalContext.current
    val deps = LocalSujianAppDependencies.current
    val coordinator =
        LocalEditorWindowHost.current
            ?: throw IllegalStateException(
                "WritingPane requires an EditorWindowHost in the CompositionLocal. " +
                    "Ensure the host Activity or Fragment provides one via CompositionLocalProvider.",
            )
    val viewModel = rememberWritingPaneViewModel(context, deps, coordinator)
    WritingPaneCorrectionHintCollector(viewModel, context)
    WritingPaneSessionLifecycle(viewModel)

    val targetId =
        remember(projectId, volumeId, chapterId) {
            "chapter-body:$projectId:$volumeId:$chapterId"
        }

    val uiState by viewModel.uiState.collectAsStateWithLifecycle()

    WritingPaneMotionPolicySync(coordinator, uiState.settings)
    WritingPaneTypographySync(coordinator, uiState.settings)
    WritingPaneSettingsReload(viewModel, targetId)

    val chapter = ChapterRef(projectId, volumeId, chapterId, chapterTitle)
    rememberChapterSwitchSync(
        viewModel,
        chapter,
        targetId,
        onChapterSwitchFailed,
    )

    val sessionState by coordinator.sessionStateFlow.collectAsStateWithLifecycle()
    val correctionState by viewModel.correctionState.collectAsStateWithLifecycle()
    val currentUiState by rememberUpdatedState(uiState)
    val currentViewModel by rememberUpdatedState(viewModel)

    val target =
        rememberWritingPaneTarget(
            currentViewModel = currentViewModel,
            coordinator = coordinator,
            targetId = targetId,
        )

    WritingPaneExternalContentFlow(
        viewModel,
        coordinator,
        targetId,
        currentUiState,
    )

    WritingPaneEditorAttachSync(
        currentViewModel = currentViewModel,
        coordinator = coordinator,
        targetId = targetId,
        inputs = EditorAttachInputs(uiState, sessionState, chapter),
    )

    WritingPaneBody(
        content =
            WritingPaneEditorContentParams(
                coordinator = coordinator,
                viewModel = currentViewModel,
                chapter = chapter,
                targetId = targetId,
                isActivePane = currentViewModel.isCurrentChapter(projectId, volumeId, chapterId),
                sessionState = sessionState,
                correctionState = correctionState,
                uiState = uiState,
                onAnnotationTargetOpen = onAnnotationTargetOpen,
            ),
        paneModifier = modifier,
    )
}

/** 正文 pane 会话接线结果 — 聚合章节身份/状态/回调，供 [WritingPaneBody] 与编辑面使用。 */
internal data class WritingPaneEditorContentParams(
    val coordinator: EditorWindowHost,
    val viewModel: EditorViewModel,
    val chapter: ChapterRef,
    val targetId: String,
    val isActivePane: Boolean,
    val sessionState: EditorSessionState,
    val correctionState: EditorCorrectionState,
    val uiState: EditorUiState,
    val onAnnotationTargetOpen: (AnnotationObjectRef, String) -> Boolean,
)

/**
 * 正文 pane 主体 — inset/状态 overlay 布局 + 正文内容 + 写作回放入口。
 *
 * 从 [WritingPane] 拆出以控制单函数长度；调用顺序与原实现一致：
 * [WritingPaneLayout] 每次组合都注入 editorContent，写作回放按钮由正文工具栏同排承载
 * （见 [WritingPaneEditorToolbar]）——不再叠在右上角，避免遮挡「标签与链接」。
 */
@Composable
private fun WritingPaneBody(
    content: WritingPaneEditorContentParams,
    paneModifier: Modifier,
) {
    var proofReplayOpen by remember(content.chapter.chapterId) { mutableStateOf(false) }
    Box(modifier = paneModifier) {
        WritingPaneLayout(
            modifier = Modifier.fillMaxSize(),
            uiState = content.uiState,
            showEditor =
                shouldShowEditorForWritingPane(
                    loading = content.uiState.loading,
                    settingsReady = content.uiState.settingsReady,
                    isCurrentChapter = content.isActivePane,
                ),
        ) { editorModifier ->
            WritingPaneEditorContent(
                params = content,
                modifier = editorModifier,
                onOpenReplay = { proofReplayOpen = true },
            )
        }
    }
    if (proofReplayOpen) {
        ProofReplayDialog(
            chapterId = content.chapter.chapterId,
            repository = content.viewModel.statsRepository,
            onDismiss = { proofReplayOpen = false },
        )
    }
}

/**
 * Issue #981：正文页/Activity 真实前后台状态驱动写作计时。
 * 页面离开 Composition 时关闭本次会话；回到前台只解除暂停，不补算离开期间。
 */
@Composable
private fun WritingPaneSessionLifecycle(viewModel: EditorViewModel) {
    val lifecycleOwner = LocalLifecycleOwner.current
    DisposableEffect(lifecycleOwner, viewModel) {
        val observer =
            LifecycleEventObserver { _, event ->
                when (event) {
                    Lifecycle.Event.ON_RESUME -> viewModel.onWritingForeground()
                    Lifecycle.Event.ON_PAUSE, Lifecycle.Event.ON_STOP -> viewModel.onWritingBackground()
                    else -> Unit
                }
            }
        lifecycleOwner.lifecycle.addObserver(observer)
        // addObserver 不会补发当前状态；页面在 RESUMED 状态下进入时先显式放行计时。
        if (lifecycleOwner.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) {
            viewModel.onWritingForeground()
        }
        onDispose {
            lifecycleOwner.lifecycle.removeObserver(observer)
            viewModel.closeWritingSession()
        }
    }
}

/**
 * #641：正文内容渲染 — 活动 target → [WritingEditorSurface]（[BasicTextField]）；
 * 非活动 → 只读预览。
 *
 * #644 评论 5462826712 第2/4/5/6节：viewportState 管滚动/视口，visualState 按 target 隔离，
 * DisposableEffect 保存真实 anchor，onSurfaceReady 完成 attach。
 *
 * 拆分为 [WritingPaneEditorHost]（副作用接线 + 正文列）与 [WritingPaneEditorPreview]（只读预览）；
 * 批注会话/覆盖层集中在 [WritingPaneAnnotationUi]，校对面板集中在 [CorrectionPanelUi]。
 */
@Composable
private fun WritingPaneEditorContent(
    params: WritingPaneEditorContentParams,
    modifier: Modifier,
    onOpenReplay: () -> Unit,
) {
    val surfaceMode =
        editorSurfaceMode(
            bindingState = params.sessionState.bindingState,
            windowId = params.coordinator.windowId,
            targetId = params.targetId,
            isActivePane = params.isActivePane,
        )
    when (surfaceMode) {
        EditorSurfaceMode.EditorHost ->
            WritingPaneEditorHost(
                params = params,
                modifier = modifier,
                onOpenReplay = onOpenReplay,
            )
        EditorSurfaceMode.Preview ->
            WritingPaneEditorPreview(
                params = params,
                onOpenReplay = onOpenReplay,
            )
    }
}

/** 非活动 target → 只读章节预览；写作回放入口与工具栏同排保留。 */
@Composable
private fun WritingPaneEditorPreview(
    params: WritingPaneEditorContentParams,
    onOpenReplay: () -> Unit,
) {
    val previewState = params.coordinator.getChapterPreviewState(params.targetId)
    Column(modifier = Modifier.fillMaxSize()) {
        WritingPaneReplayAction(onOpenReplay = onOpenReplay)
        if (previewState != null && previewState.text.isNotEmpty()) {
            ReadonlyChapterPreview(
                previewState = previewState,
                modifier = Modifier.weight(1f),
            )
        }
    }
}

/**
 * 活动 target → 真实编辑器宿主。
 *
 * 副作用顺序与拆分前一致：批注会话加载 → 校对请求/定时器 → viewport → 搜索定位 →
 * 视觉状态 → motion/viewport/input/committed/权威快照/编辑事实，最后组合正文列与批注覆盖层。
 */
@Composable
private fun WritingPaneEditorHost(
    params: WritingPaneEditorContentParams,
    modifier: Modifier,
    onOpenReplay: () -> Unit,
) {
    val bridge = params.viewModel.bridgeForTarget(params.targetId, params.uiState.content)
    val annotation =
        WritingPaneAnnotationUi.rememberSession(
            params = params,
            currentText = { bridge.state.text.toString() },
        )

    SetupCorrectionRequests(
        viewModel = params.viewModel,
        targetId = params.targetId,
        bridge = bridge,
        sessionId = params.sessionState.sessionId,
        loading = params.uiState.loading,
        isActivePane = params.isActivePane,
    )

    val viewportState = rememberWritingPaneViewportState(params)
    WritingPaneSearchReveal(
        coordinator = params.coordinator,
        targetId = params.targetId,
        projectId = params.chapter.projectId,
        volumeId = params.chapter.volumeId,
        chapterId = params.chapter.chapterId,
        bridge = bridge,
        viewportState = viewportState,
        loading = params.uiState.loading,
    )

    val visualState =
        remember(params.targetId) {
            ComposeEditorVisualState(
                targetId = params.targetId,
            )
        }

    WritingPaneEditorSideEffects(
        params = params,
        bridge = bridge,
        annotationCoordinator = annotation.coordinator,
        visualState = visualState,
        viewportState = viewportState,
    )

    val bindings =
        WritingPaneEditorBindings(
            params = params,
            modifier = modifier,
            bridge = bridge,
            annotation = annotation,
            viewportState = viewportState,
            visualState = visualState,
        )
    WritingPaneEditorColumn(bindings, onOpenReplay)
    WritingPaneAnnotationUi.AnnotationOverlays(bindings)
}

/** 正文编辑列的稳定绑定 — 聚合组合期 remembered 依赖。 */
internal class WritingPaneEditorBindings(
    val params: WritingPaneEditorContentParams,
    val modifier: Modifier,
    val bridge: EditorTextFieldStateBridge,
    val annotation: WritingPaneAnnotationSession,
    val viewportState: EditorViewportState,
    val visualState: ComposeEditorVisualState,
)

/** 正文列 — 顶部动作、校对面板与编辑 Surface。 */
@Composable
private fun WritingPaneEditorColumn(
    bindings: WritingPaneEditorBindings,
    onOpenReplay: () -> Unit,
) {
    // 装饰版本变化必须在本组合内读取，触发搜索/链接高亮重新取 coordinator 快照。
    @Suppress("UNUSED_EXPRESSION")
    (bindings.params.coordinator.targetDecorationsVersionFlow.collectAsStateWithLifecycle().value)
    val params = bindings.params
    val inputEnabled by params.viewModel.inputEnabled.collectAsStateWithLifecycle()
    val annotationState = bindings.annotation.state.value
    val suggestions =
        CorrectionPanelUi.currentSuggestions(
            correctionState = params.correctionState,
            targetId = params.targetId,
            projectId = params.chapter.projectId,
            chapterId = params.chapter.chapterId,
            sessionId = params.sessionState.sessionId,
            textRevision = params.sessionState.revision,
        )
    var selectedCorrection by remember(params.targetId, params.sessionState.sessionId) {
        mutableStateOf<EditorCorrectionSuggestion?>(null)
    }
    val selected = selectedCorrection?.takeIf { it in suggestions } ?: suggestions.firstOrNull()
    val searchHighlights =
        collectSearchHighlightsUtf16(
            coordinator = params.coordinator,
            targetId = params.targetId,
            bridge = bindings.bridge,
        )
    val correctionHighlights =
        correctionHighlightsUtf16(
            text = bindings.bridge.state.text.toString(),
            suggestions = suggestions,
        )
    Column(modifier = bindings.modifier) {
        WritingPaneEditorToolbar(
            onOpenSheet = bindings.annotation.onOpenSheet,
            onOpenReplay = onOpenReplay,
        )
        WritingPaneCorrectionResourceArea(params = params)
        if (suggestions.isNotEmpty() && selected != null) {
            WritingPaneCorrectionPanel(
                params = params,
                suggestions = suggestions,
                selected = selected,
                onSelect = { selectedCorrection = it },
            )
        }
        WritingEditorSurface(
            bridge = bindings.bridge,
            visualState = bindings.visualState,
            viewportState = bindings.viewportState,
            textStyle = rememberEditorTextStyle(params.uiState.settings),
            textColor = MaterialTheme.colorScheme.onSurface,
            cursorColor = MaterialTheme.colorScheme.primary,
            inputEnabled = inputEnabled,
            onSurfaceReady = {
                val lease = params.coordinator.attachSurface(params.targetId) ?: return@WritingEditorSurface false
                params.viewModel.confirmEditorAttached(params.targetId, lease)
                true
            },
            searchHighlights = searchHighlights,
            correctionHighlights = correctionHighlights,
            tagHighlights = annotationState.tagRanges.map { ComposeTextRange(it.start, it.end) },
            linkHighlights = annotationState.linkRanges.map { ComposeTextRange(it.start, it.end) },
            onLinkedTextClick = bindings.annotation.onLinkedTextClick,
            onAnnotationSelectionAction = { _, range, _ -> bindings.annotation.onSelectionAction(range) },
            modifier = Modifier.weight(1f),
        )
    }
}

/**
 * UTF-8 校对建议 → UTF-16 显示范围；折叠或越界的建议丢弃。
 *
 * 校对面板 UI 已拆到 WritingPaneCorrection.kt；换算仍留在路由层，
 * 因为它依赖 input 层的字节↔字符偏移工具。
 */
private fun correctionHighlightsUtf16(
    text: String,
    suggestions: List<EditorCorrectionSuggestion>,
): List<TextRange> =
    suggestions.mapNotNull { suggestion ->
        val range =
            TextOffsetUtils.utf16TextRangeForUtf8(
                text,
                suggestion.startByte,
                suggestion.endByte,
            )
        if (range.collapsed || range.end > text.length) {
            null
        } else {
            TextRange(range.start, range.end)
        }
    }

/**
 * 编辑器副作用链 — 注册顺序与拆分前一致：
 * motion policy → viewport snapshot → input snapshot → committed text → 权威快照 → 编辑事实。
 */
@Composable
private fun WritingPaneEditorSideEffects(
    params: WritingPaneEditorContentParams,
    bridge: EditorTextFieldStateBridge,
    annotationCoordinator: AnnotationCoordinator,
    visualState: ComposeEditorVisualState,
    viewportState: EditorViewportState,
) {
    // #691 评论 5679815971 问题1 / Issue #732 评论 5763493968 第1节：
    // 统一设置同步入口 — 设置 → EditorSessionCoordinator.motionPolicyFlow 唯一写入口
    // 由 WritingPaneMotionPolicySync 完成；这里只把 coordinator 的 policy 流绑定到
    // visualState（collect 一次 → updateMotionPolicy），不再并行调 applyMotionPolicyAtFrame。
    // policy 切换、patch 消费、motion 创建全部走 EditorTextFieldDrawLayer 的同一只 frame clock。
    BindMotionPolicyToVisualState(params.coordinator, visualState)

    SetupViewportSnapshot(params.targetId, viewportState, params.coordinator)

    SetupInputSnapshotCollector(bridge, visualState)

    SetupCommittedTextCollector(
        targetId = params.targetId,
        coordinator = params.coordinator,
        viewModel = params.viewModel,
        bridge = bridge,
    )

    CollectAuthoritativeEditorSnapshots(
        coordinator = params.coordinator,
        viewModel = params.viewModel,
        targetId = params.targetId,
        bridge = bridge,
    )

    CollectEditFactEvents(
        EditFactEventInputs(
            viewModel = params.viewModel,
            targetId = params.targetId,
            visualState = visualState,
            annotationCoordinator = annotationCoordinator,
            projectId = params.chapter.projectId,
            chapterId = params.chapter.chapterId,
        ),
    )
}

/** #644 评论 5462826712 第2/4/5/6节：viewportState 管滚动/视口，初始 anchor 取持久化投影。 */
@Composable
private fun rememberWritingPaneViewportState(params: WritingPaneEditorContentParams): EditorViewportState {
    val projection = params.coordinator.sessionCoordinator.getProjectionSnapshot(params.targetId)
    return rememberEditorViewportState(
        targetId = params.targetId,
        initialAnchor = projection?.viewportAnchor,
    )
}

internal data class AnnotationLinkMessages(
    val canvasUnsupported: String,
    val unavailable: String,
    val exists: String,
    val projectNotDownloaded: String,
    val missing: String,
)

internal fun openResolvedAnnotationTarget(
    target: AnnotationResolvedLinkTarget,
    coordinator: AnnotationCoordinator,
    onAnnotationTargetOpen: (AnnotationObjectRef, String) -> Boolean,
    messages: AnnotationLinkMessages,
    onError: (String) -> Unit,
) {
    when (target.state) {
        AnnotationLinkResolutionStateDto.EXISTS -> {
            val ref = target.target.ref
            if (ref == null) {
                // Issue #1060：链接目标也可能是画布导航路径；Android 暂不消费嵌套路径。
                onError(
                    if (target.target.canvasRoute != null) {
                        messages.canvasUnsupported
                    } else {
                        messages.unavailable
                    },
                )
            } else if (ref.kind == AnnotationObjectKind.NamedEntry) {
                coordinator.openObject(ref, target.target.label)
            } else if (!onAnnotationTargetOpen(ref, target.target.label)) {
                coordinator.openObject(ref, target.target.label)
            }
        }
        else -> onError(target.state.displayMessage(messages))
    }
}

internal fun AnnotationLinkResolutionStateDto.isOpenable(): Boolean = this == AnnotationLinkResolutionStateDto.EXISTS

private fun AnnotationLinkResolutionStateDto.displayMessage(messages: AnnotationLinkMessages): String =
    when (this) {
        AnnotationLinkResolutionStateDto.EXISTS -> messages.exists
        AnnotationLinkResolutionStateDto.PROJECT_NOT_DOWNLOADED -> messages.projectNotDownloaded
        else -> messages.missing
    }

internal fun AnnotationLinkResolutionStateDto.displayMessageRes(): Int =
    when (this) {
        AnnotationLinkResolutionStateDto.EXISTS -> R.string.link_target_available
        AnnotationLinkResolutionStateDto.PROJECT_NOT_DOWNLOADED -> R.string.link_target_not_downloaded
        else -> R.string.link_target_missing
    }

/**
 * Issue #1064：开章/同步回流只恢复 Core 的缓存快照（不触发扫描）；前台活动
 * 章节在开章后启动 60s 周期增量检查，退后台/切章/页面销毁停止定时器，回前台
 * 重新计时并刷新缓存。
 */
@Composable
private fun SetupCorrectionRequests(
    viewModel: EditorViewModel,
    targetId: String,
    bridge: com.xiwei.sujian.feature.editor.input.EditorTextFieldStateBridge,
    sessionId: ULong?,
    loading: Boolean,
    isActivePane: Boolean,
) {
    LaunchedEffect(viewModel, targetId, bridge, sessionId) {
        viewModel.restoreCorrectionSnapshot(targetId)
    }
    val lifecycleOwner = LocalLifecycleOwner.current
    DisposableEffect(viewModel, targetId, sessionId, loading, isActivePane, lifecycleOwner) {
        val lifecycle = lifecycleOwner.lifecycle
        if (!loading && isActivePane && lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) {
            viewModel.startCorrectionSchedule(targetId)
        }
        val observer =
            LifecycleEventObserver { _, event ->
                when (event) {
                    Lifecycle.Event.ON_RESUME -> {
                        viewModel.restoreCorrectionSnapshot(targetId)
                        if (isActivePane) viewModel.startCorrectionSchedule(targetId)
                    }
                    Lifecycle.Event.ON_PAUSE, Lifecycle.Event.ON_STOP ->
                        viewModel.stopCorrectionSchedule(targetId)
                    else -> Unit
                }
            }
        lifecycle.addObserver(observer)
        onDispose {
            lifecycle.removeObserver(observer)
            viewModel.stopCorrectionSchedule(targetId)
        }
    }
}

/**
 * 设置 viewport snapshot 保存 — 提取以降低 [WritingPaneEditorContent] 长度。
 */
@Composable
private fun SetupViewportSnapshot(
    targetId: String,
    viewportState: com.xiwei.sujian.feature.editor.layout.EditorViewportState,
    coordinator: com.xiwei.sujian.feature.editor.window.EditorWindowHost,
) {
    androidx.compose.runtime.DisposableEffect(targetId, viewportState) {
        onDispose {
            val anchor = viewportState.snapshotAnchor()
            coordinator.sessionCoordinator.saveProjectionSnapshot(
                targetId,
                com.xiwei.sujian.feature.editor.projection.ProjectionSnapshot(anchor),
            )
        }
    }
}

/**
 * 设置 input snapshot 收集器 — 提取以降低 [WritingPaneEditorContent] 长度。
 *
 * #694 评论 5693864609 问题2：本地视觉先看到 composition 生命周期，
 * 再由 bridge 把最终正文提交 Core。
 *
 * #694 评论 5694645209 问题1：先调 bridge 拿 [InputSnapshotOutcome]，
 * 再传 visualState.onInputSnapshotResolved —
 * 不再让视觉层在 bridge 之前把 composition == null 当成"commit 已成功"。
 */
@Composable
private fun SetupInputSnapshotCollector(
    bridge: com.xiwei.sujian.feature.editor.input.EditorTextFieldStateBridge,
    visualState: ComposeEditorVisualState,
) {
    androidx.compose.runtime.LaunchedEffect(bridge) {
        androidx.compose.runtime.snapshotFlow {
            com.xiwei.sujian.feature.editor.input.EditorInputSnapshot(
                text = bridge.state.text.toString(),
                selection = bridge.state.selection,
                composition = bridge.state.composition,
            )
        }.collect { snapshot ->
            // #694 评论 5694645209 问题1：先调 bridge 拿 outcome，再传 visualState 收口。
            // bridge 决定是否存在 pending authoritative / Core 是否接受本地 commit，
            // 视觉层根据 outcome 决定是否 finishCompositionCommit / 取消本次 composition local visual state。
            val outcome = bridge.onInputSnapshot(snapshot)
            visualState.onInputSnapshotResolved(snapshot, outcome)
        }
    }
}

/**
 * 设置 committed text 收集器 — 提取以降低 [WritingPaneEditorContent] 长度。
 */
@Composable
private fun SetupCommittedTextCollector(
    targetId: String,
    coordinator: com.xiwei.sujian.feature.editor.window.EditorWindowHost,
    viewModel: com.xiwei.sujian.feature.editor.presentation.EditorViewModel,
    bridge: com.xiwei.sujian.feature.editor.input.EditorTextFieldStateBridge,
) {
    val lastCommittedText by coordinator.lastCommittedTextFlow.collectAsStateWithLifecycle()
    androidx.compose.runtime.LaunchedEffect(targetId, lastCommittedText) {
        val committed = lastCommittedText
        if (committed != null &&
            committed != bridge.mirroredText &&
            bridge.state.composition == null
        ) {
            val snapshot = coordinator.queryTargetSnapshot(targetId)
            if (snapshot != null && snapshot.text != bridge.mirroredText) {
                viewModel.applyAuthoritativeToBridge(
                    targetId,
                    snapshot.text,
                    snapshot.selectionAnchorUtf8,
                    snapshot.selectionHeadUtf8,
                )
            }
        }
    }
}

/**
 * 收集 UTF-16 搜索高亮 — 提取以降低 [WritingPaneEditorContent] 长度。
 */
@Composable
private fun collectSearchHighlightsUtf16(
    coordinator: com.xiwei.sujian.feature.editor.window.EditorWindowHost,
    targetId: String,
    bridge: com.xiwei.sujian.feature.editor.input.EditorTextFieldStateBridge,
): List<com.xiwei.sujian.feature.editor.projection.TextRange> {
    val decorations = coordinator.getTargetDecorations(targetId)
    val authoritativeText = bridge.mirroredText
    return decorations?.searchHighlightsUtf8?.map { (start, end) ->
        val r =
            com.xiwei.sujian.feature.editor.input.TextOffsetUtils
                .utf16TextRangeForUtf8(authoritativeText, start, end)
        com.xiwei.sujian.feature.editor.projection.TextRange(r.start, r.end)
    } ?: emptyList()
}

/**
 * #641 评论 问题6d：编辑器 TextStyle 构造 — 字号/行距/首行缩进写进 Compose paragraph/text style。
 */
@Composable
private fun rememberEditorTextStyle(
    settings: com.xiwei.sujian.feature.editor.presentation.EditorSettingsState,
): androidx.compose.ui.text.TextStyle {
    val fontSizeSp =
        androidx.compose.ui.unit.TextUnit(
            settings.fontSize,
            androidx.compose.ui.unit.TextUnitType.Sp,
        )
    val lineHeightSp =
        androidx.compose.ui.unit.TextUnit(
            settings.fontSize * settings.lineSpacingMultiplier,
            androidx.compose.ui.unit.TextUnitType.Sp,
        )
    val textIndent =
        if (settings.autoIndentEnabled) {
            androidx.compose.ui.text.style.TextIndent(
                firstLine =
                    androidx.compose.ui.unit.TextUnit(
                        settings.autoIndentWidth * settings.fontSize,
                        androidx.compose.ui.unit.TextUnitType.Sp,
                    ),
                restLine =
                    androidx.compose.ui.unit.TextUnit(
                        0f,
                        androidx.compose.ui.unit.TextUnitType.Sp,
                    ),
            )
        } else {
            null
        }
    return androidx.compose.ui.text.TextStyle(
        fontSize = fontSizeSp,
        lineHeight = lineHeightSp,
        textIndent = textIndent,
        // Issue #717 评论 5741910919：显式指定 LineBreak.Simple。
        // 配合 OutputTransformation 在长西文单词内部插入 U+200B，
        // 让换行算法能在这些零宽空格处断行，避免整词推到下一行留下大块空白。
        lineBreak = androidx.compose.ui.text.style.LineBreak.Simple,
    )
}

/**
 * target 创建与输入回调绑定（输入回调经 rememberUpdatedState 始终指向最新 VM）。
 *
 * #644 评论 5462826712 第8节：去掉 content 参数。target 注册只做：
 * 身份/profile/persistent/onEditorApplied/commit/cancel，不再 updateText(content)。
 */
@Composable
private fun rememberWritingPaneTarget(
    currentViewModel: EditorViewModel,
    coordinator: com.xiwei.sujian.feature.editor.window.EditorWindowHost,
    targetId: String,
): EditableTextTarget {
    val target =
        remember(targetId) {
            EditableTextTarget(targetId = targetId)
        }
    target.onEditorApplied = { event ->
        currentViewModel.onEditorApplied(event)
    }
    target.onCommit = { }
    target.onCancel = { }
    target.updateProfile(TextEditorProfile.DocumentBody)
    target.updatePersistent(true)

    androidx.compose.runtime.DisposableEffect(targetId) {
        coordinator.registerTarget(target)
        onDispose {
            coordinator.detachWindowBinding(coordinator.windowId, targetId)
        }
    }
    return target
}

/**
 * #630 评论 5329388516: WritingPane showEditor 门槛 — 纯函数。
 */
internal fun shouldShowEditorForWritingPane(
    loading: Boolean,
    settingsReady: Boolean,
    isCurrentChapter: Boolean,
): Boolean = !loading && settingsReady && isCurrentChapter

/** #595 一：显式 Factory 注入进程级容器依赖 + 会话层协调器。 */
@Composable
private fun rememberWritingPaneViewModel(
    context: android.content.Context,
    deps: com.xiwei.sujian.app.di.SujianAppDependencies,
    coordinator: com.xiwei.sujian.feature.editor.window.EditorWindowHost,
): EditorViewModel {
    val viewModel: EditorViewModel =
        viewModel(
            factory =
                EditorViewModel.Factory(
                    context.applicationContext as android.app.Application,
                    deps,
                    coordinator.sessionCoordinator,
                ),
        )
    androidx.compose.runtime.LaunchedEffect(Unit) {
        viewModel.initialize(
            deps.projectRepository,
            deps.settingsRepository,
            deps.syncRepository,
            deps.syncStatusRepository,
            coordinator.sessionCoordinator,
            appServiceBridge = deps.appServiceBridge,
        )
    }
    return viewModel
}
