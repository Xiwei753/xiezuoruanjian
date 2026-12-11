package com.xiwei.sujian.feature.editor.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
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
import com.xiwei.sujian.feature.editor.presentation.AnnotationCoordinatorState
import com.xiwei.sujian.feature.editor.presentation.AnnotationLinkOpenResult
import com.xiwei.sujian.feature.editor.presentation.AnnotationLinkOrigin
import com.xiwei.sujian.feature.editor.presentation.AnnotationObjectKind
import com.xiwei.sujian.feature.editor.presentation.AnnotationObjectRef
import com.xiwei.sujian.feature.editor.presentation.AnnotationResolvedLinkTarget
import com.xiwei.sujian.feature.editor.presentation.AnnotationSelectionRequest
import com.xiwei.sujian.feature.editor.presentation.CorrectionResourceFeedbackLevel
import com.xiwei.sujian.feature.editor.presentation.EditorCorrectionResourceState
import com.xiwei.sujian.feature.editor.presentation.EditorUiState
import com.xiwei.sujian.feature.editor.presentation.EditorViewModel
import com.xiwei.sujian.feature.editor.presentation.confirmEditorAttached
import com.xiwei.sujian.feature.editor.presentation.isCurrentChapter
import com.xiwei.sujian.feature.editor.presentation.onEditorApplied
import com.xiwei.sujian.feature.editor.projection.TextRange
import com.xiwei.sujian.feature.editor.session.EditorCorrectionIgnoreScope
import com.xiwei.sujian.feature.editor.session.EditorCorrectionScanTrigger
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
private data class WritingPaneEditorContentParams(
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
 * [WritingPaneLayout] 每次组合都注入 editorContent，写作回放按钮叠在右上角。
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
            )
        }
        TextButton(
            onClick = { proofReplayOpen = true },
            modifier =
                Modifier
                    .align(Alignment.TopEnd)
                    .padding(top = 4.dp, end = 8.dp),
        ) {
            Text(stringResource(R.string.writing_replay_title))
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
            )
        EditorSurfaceMode.Preview -> WritingPaneEditorPreview(params = params)
    }
}

/** 非活动 target → 只读章节预览。 */
@Composable
private fun WritingPaneEditorPreview(params: WritingPaneEditorContentParams) {
    val previewState = params.coordinator.getChapterPreviewState(params.targetId)
    if (previewState != null && previewState.text.isNotEmpty()) {
        ReadonlyChapterPreview(previewState = previewState)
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
) {
    val bridge = params.viewModel.bridgeForTarget(params.targetId, params.uiState.content)
    val annotation = WritingPaneAnnotationUi.rememberSession(params = params, bridge = bridge)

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
    WritingPaneEditorColumn(bindings)
    WritingPaneAnnotationUi.AnnotationOverlays(bindings)
}

/** 正文编辑列的稳定绑定 — 聚合组合期 remembered 依赖。 */
private class WritingPaneEditorBindings(
    val params: WritingPaneEditorContentParams,
    val modifier: Modifier,
    val bridge: EditorTextFieldStateBridge,
    val annotation: WritingPaneAnnotationSession,
    val viewportState: EditorViewportState,
    val visualState: ComposeEditorVisualState,
)

/** 正文列 — 顶部动作、校对面板与编辑 Surface。 */
@Composable
private fun WritingPaneEditorColumn(bindings: WritingPaneEditorBindings) {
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
        CorrectionPanelUi.highlightsUtf16(
            text = bindings.bridge.state.text.toString(),
            suggestions = suggestions,
        )
    Column(modifier = bindings.modifier) {
        WritingPaneEditorToolbar(onOpenSheet = bindings.annotation.onOpenSheet)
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

@Composable
private fun WritingPaneCorrectionPanel(
    params: WritingPaneEditorContentParams,
    suggestions: List<EditorCorrectionSuggestion>,
    selected: EditorCorrectionSuggestion,
    onSelect: (EditorCorrectionSuggestion) -> Unit,
) {
    CorrectionPanelUi.SuggestionPanel(
        suggestions = suggestions,
        selectedSuggestion = selected,
        onSelect = onSelect,
        actions =
            CorrectionSuggestionActions(
                onReplace = { params.viewModel.acceptCorrectionSuggestion(params.targetId, selected) },
                onIgnoreOnce = {
                    params.viewModel.ignoreCorrectionSuggestion(
                        params.targetId,
                        selected,
                        EditorCorrectionIgnoreScope.ONCE,
                    )
                },
                onIgnoreChapter = {
                    params.viewModel.ignoreCorrectionSuggestion(
                        params.targetId,
                        selected,
                        EditorCorrectionIgnoreScope.CHAPTER,
                    )
                },
                onAddDictionary = {
                    params.viewModel.addCorrectionDictionaryEntry(params.targetId, selected.original)
                },
                onDisableRule = {
                    params.viewModel.ignoreCorrectionSuggestion(
                        params.targetId,
                        selected,
                        EditorCorrectionIgnoreScope.RULE,
                    )
                },
            ),
        modifier = Modifier.fillMaxWidth().padding(bottom = 8.dp),
    )
}

/** 正文顶部动作 — 打开批注面板。 */
@Composable
private fun WritingPaneEditorToolbar(onOpenSheet: () -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.End,
    ) {
        TextButton(onClick = onOpenSheet) {
            Text(stringResource(R.string.annotation_sheet_title))
        }
    }
}

/**
 * 校对资源状态区 — 资源行、管理对话框与导入选择器。
 *
 * 从正文列拆出：授权开关与 picker 状态只服务本区块。
 */
@Composable
private fun WritingPaneCorrectionResourceArea(params: WritingPaneEditorContentParams) {
    val viewModel = params.viewModel
    val resources by viewModel.correctionResourceState.collectAsStateWithLifecycle()
    var showCorrectionResources by rememberSaveable(params.targetId) { mutableStateOf(false) }
    var authorizedToUseResources by rememberSaveable(params.targetId) { mutableStateOf(false) }
    val modelPicker =
        rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
            if (uri != null && authorizedToUseResources) viewModel.importCorrectionModel(uri)
        }
    val dictionaryPicker =
        rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
            if (uris.isNotEmpty() && authorizedToUseResources) {
                viewModel.importCorrectionDictionaries(uris)
            }
        }
    val correctionProgress =
        params.correctionState.takeIf {
            it.belongsToTarget(
                targetId = params.targetId,
                projectId = params.chapter.projectId,
                chapterId = params.chapter.chapterId,
                sessionId = params.sessionState.sessionId,
            )
        }
    CorrectionPanelUi.StatusRow(
        state = resources,
        correction = correctionProgress,
        onManage = { showCorrectionResources = true },
        onCheckChapter = { viewModel.requestCorrectionChapter(params.targetId) },
        modifier = Modifier.fillMaxWidth().padding(bottom = 8.dp),
    )
    if (showCorrectionResources) {
        CorrectionPanelUi.ResourcesDialog(
            state = resources,
            authorized = authorizedToUseResources,
            onAuthorizedChange = { authorizedToUseResources = it },
            onImportModel = { modelPicker.launch(null) },
            onImportDictionaries = { dictionaryPicker.launch(arrayOf("*/*")) },
            onDismiss = { showCorrectionResources = false },
        )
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

/**
 * 批注会话绑定 — 持有 coordinator、可观察状态与正文动作。
 *
 * 状态以 [State]/[MutableState] 暴露：正文列与对话框各自读 `.value`，
 * 避免把状态快照提前固化成过期值。
 */
private class WritingPaneAnnotationSession(
    val coordinator: AnnotationCoordinator,
    val state: State<AnnotationCoordinatorState>,
    val linkChoices: MutableState<AnnotationLinkOpenResult?>,
    val linkMessage: MutableState<String?>,
    val onOpenSheet: () -> Unit,
    val onLinkedTextClick: (Int) -> Unit,
    val onSelectionAction: (ComposeTextRange) -> Unit,
    val onChooseTarget: (AnnotationResolvedLinkTarget) -> Unit,
)

/** 链接选择/错误状态与本地化文案 — 聚合成一个参数，避免长参数列表。 */
private class AnnotationLinkState(
    val choices: MutableState<AnnotationLinkOpenResult?>,
    val message: MutableState<String?>,
    val messages: AnnotationLinkMessages,
)

/**
 * 批注会话与覆盖层 — 从正文编辑面拆出的独立职责：
 * 创建 [AnnotationCoordinator]、收集状态、接线链接/选区动作并渲染链接对话框与批注面板。
 */
private object WritingPaneAnnotationUi {
    @Composable
    fun rememberSession(
        params: WritingPaneEditorContentParams,
        bridge: EditorTextFieldStateBridge,
    ): WritingPaneAnnotationSession {
        val appDependencies = LocalSujianAppDependencies.current
        val annotationScope = rememberCoroutineScope()
        val annotationCoordinator =
            remember(appDependencies.appServiceBridge, appDependencies.searchRepository, annotationScope) {
                AnnotationCoordinator(
                    bridge = appDependencies.appServiceBridge.annotationBridge,
                    searchRepository = appDependencies.searchRepository,
                    scope = annotationScope,
                )
            }
        val annotationState = annotationCoordinator.state.collectAsStateWithLifecycle()
        val linkState =
            AnnotationLinkState(
                choices = remember(params.targetId) { mutableStateOf<AnnotationLinkOpenResult?>(null) },
                message = remember(params.targetId) { mutableStateOf<String?>(null) },
                messages =
                    AnnotationLinkMessages(
                        canvasUnsupported = stringResource(R.string.canvas_link_unsupported_android),
                        unavailable = stringResource(R.string.annotation_link_target),
                        exists = stringResource(R.string.link_target_available),
                        projectNotDownloaded = stringResource(R.string.link_target_not_downloaded),
                        missing = stringResource(R.string.link_target_missing),
                    ),
            )
        LaunchedEffect(
            params.chapter.projectId,
            params.chapter.chapterId,
            params.sessionState.sessionId,
            params.uiState.chapterHash,
        ) {
            annotationCoordinator.loadChapter(
                projectId = params.chapter.projectId,
                chapterId = params.chapter.chapterId,
                revision = params.sessionState.revision,
                text = bridge.state.text.toString(),
            )
        }
        return buildSession(
            params = params,
            bridge = bridge,
            coordinator = annotationCoordinator,
            state = annotationState,
            linkState = linkState,
        )
    }

    /** 用当前组合的 params/bridge 重建动作绑定；状态容器保持 remember 身份。 */
    fun buildSession(
        params: WritingPaneEditorContentParams,
        bridge: EditorTextFieldStateBridge,
        coordinator: AnnotationCoordinator,
        state: State<AnnotationCoordinatorState>,
        linkState: AnnotationLinkState,
    ): WritingPaneAnnotationSession {
        fun openResolved(target: AnnotationResolvedLinkTarget) {
            openResolvedAnnotationTarget(
                target = target,
                coordinator = coordinator,
                onAnnotationTargetOpen = params.onAnnotationTargetOpen,
                messages = linkState.messages,
                onError = { linkState.message.value = it },
            )
        }
        return WritingPaneAnnotationSession(
            coordinator = coordinator,
            state = state,
            linkChoices = linkState.choices,
            linkMessage = linkState.message,
            onOpenSheet = {
                coordinator.openChapter(
                    projectId = params.chapter.projectId,
                    chapterId = params.chapter.chapterId,
                    revision = params.sessionState.revision,
                    text = bridge.state.text.toString(),
                    title = params.uiState.chapterTitle.ifBlank { params.chapter.chapterId },
                )
            },
            onLinkedTextClick = { offset ->
                coordinator.resolveLinkedText(offset) { result ->
                    if (result.targets.size == 1) {
                        openResolved(result.targets.single())
                    } else {
                        linkState.choices.value = result
                    }
                }
            },
            onSelectionAction = { range ->
                val text = bridge.state.text.toString()
                coordinator.openSelection(
                    AnnotationSelectionRequest(
                        projectId = params.chapter.projectId,
                        chapterId = params.chapter.chapterId,
                        revision = params.sessionState.revision,
                        text = text,
                        startByte = TextOffsetUtils.utf8OffsetForCharIndex(text, range.start),
                        endByte = TextOffsetUtils.utf8OffsetForCharIndex(text, range.end),
                        chapterTitle = params.uiState.chapterTitle.ifBlank { params.chapter.chapterId },
                    ),
                )
            },
            onChooseTarget = { target ->
                linkState.choices.value = null
                openResolved(target)
            },
        )
    }

    /** 批注覆盖层 — 链接选择/不可用提示与批注面板。 */
    @Composable
    fun AnnotationOverlays(bindings: WritingPaneEditorBindings) {
        val annotation = bindings.annotation
        annotation.linkChoices.value?.let { result ->
            AnnotationLinkTargetDialog(
                result = result,
                onDismiss = { annotation.linkChoices.value = null },
                onChoose = annotation.onChooseTarget,
            )
        }
        annotation.linkMessage.value?.let { message ->
            AlertDialog(
                onDismissRequest = { annotation.linkMessage.value = null },
                title = { Text(stringResource(R.string.annotation_link_unavailable_title)) },
                text = { Text(message) },
                confirmButton = {
                    TextButton(onClick = { annotation.linkMessage.value = null }) {
                        Text(stringResource(android.R.string.ok))
                    }
                },
            )
        }
        val annotationState = annotation.state.value
        if (annotationState.isSheetOpen) {
            AnnotationSheet(
                state = annotationState,
                actions =
                    AnnotationSheetActions(
                        onDismiss = annotation.coordinator::dismissSheet,
                        onTagToggled = annotation.coordinator::toggleTag,
                        onCreateTag = annotation.coordinator::createTag,
                        onRegisterName = annotation.coordinator::registerName,
                        onNameChanged = annotation.coordinator::onNameDraftChanged,
                        onSearchChanged = annotation.coordinator::onLinkSearchChanged,
                        onObjectLink = annotation.coordinator::addObjectLink,
                        onDeleteLink = annotation.coordinator::deleteLink,
                    ),
            )
        }
    }
}

/** 校对状态是否属于当前编辑 target/项目/章节/会话。 */
private fun EditorCorrectionState.belongsToTarget(
    targetId: String,
    projectId: String,
    chapterId: String,
    sessionId: ULong?,
): Boolean =
    this.targetId == targetId &&
        this.projectId == projectId &&
        this.chapterId == chapterId &&
        this.sessionId == sessionId

@Composable
private fun AnnotationLinkTargetDialog(
    result: AnnotationLinkOpenResult,
    onDismiss: () -> Unit,
    onChoose: (AnnotationResolvedLinkTarget) -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Text(
                if (result.origin == AnnotationLinkOrigin.Automatic) {
                    stringResource(R.string.annotation_link_choose_name_target)
                } else {
                    stringResource(R.string.annotation_link_choose_target)
                },
            )
        },
        text = {
            Column {
                result.targets.forEach { target ->
                    TextButton(
                        onClick = { onChoose(target) },
                        enabled = target.state.isOpenable(),
                    ) {
                        Text(
                            if (target.state.isOpenable()) {
                                target.target.label
                            } else {
                                "${target.target.label} · ${stringResource(target.state.displayMessageRes())}"
                            },
                        )
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) {
                Text(stringResource(android.R.string.cancel))
            }
        },
    )
}

private data class AnnotationLinkMessages(
    val canvasUnsupported: String,
    val unavailable: String,
    val exists: String,
    val projectNotDownloaded: String,
    val missing: String,
)

private fun openResolvedAnnotationTarget(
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

private fun AnnotationLinkResolutionStateDto.isOpenable(): Boolean = this == AnnotationLinkResolutionStateDto.EXISTS

private fun AnnotationLinkResolutionStateDto.displayMessage(messages: AnnotationLinkMessages): String =
    when (this) {
        AnnotationLinkResolutionStateDto.EXISTS -> messages.exists
        AnnotationLinkResolutionStateDto.PROJECT_NOT_DOWNLOADED -> messages.projectNotDownloaded
        else -> messages.missing
    }

private fun AnnotationLinkResolutionStateDto.displayMessageRes(): Int =
    when (this) {
        AnnotationLinkResolutionStateDto.EXISTS -> R.string.link_target_available
        AnnotationLinkResolutionStateDto.PROJECT_NOT_DOWNLOADED -> R.string.link_target_not_downloaded
        else -> R.string.link_target_missing
    }

/** 校对建议面板按钮动作 — 聚合 5 个回调，避免长参数列表。 */
private data class CorrectionSuggestionActions(
    val onReplace: () -> Unit,
    val onIgnoreOnce: () -> Unit,
    val onIgnoreChapter: () -> Unit,
    val onAddDictionary: () -> Unit,
    val onDisableRule: () -> Unit,
)

/**
 * 校对面板 UI — 资源状态、进度、资源对话框与建议面板。
 *
 * 按区块拆成独立私有 Composable 并集中在本对象内：WritingPaneRoute.kt 的顶层函数数
 * 已接近 detekt TooManyFunctions 文件阈值（30），拆出的子组件按职责归档，
 * 不再继续堆顶层函数。
 */
private object CorrectionPanelUi {
    /** 当前正文 target 的校对建议；身份或文本修订不匹配时为空。 */
    fun currentSuggestions(
        correctionState: EditorCorrectionState,
        targetId: String,
        projectId: String,
        chapterId: String,
        sessionId: ULong?,
        textRevision: Long,
    ): List<EditorCorrectionSuggestion> {
        val sameTarget = correctionState.belongsToTarget(targetId, projectId, chapterId, sessionId)
        return if (sameTarget && correctionState.textRevision == textRevision) {
            correctionState.suggestions
        } else {
            emptyList()
        }
    }

    /** UTF-8 校对建议 → UTF-16 显示范围；折叠或越界的建议丢弃。 */
    fun highlightsUtf16(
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

    @Composable
    fun StatusRow(
        state: EditorCorrectionResourceState,
        correction: EditorCorrectionState?,
        onManage: () -> Unit,
        onCheckChapter: () -> Unit,
        modifier: Modifier = Modifier,
    ) {
        Card(modifier = modifier) {
            Column(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(modifier = Modifier.weight(1f)) {
                        StatusLines(state = state, correction = correction)
                    }
                    TextButton(onClick = onManage, enabled = !state.preparing) {
                        Text(stringResource(R.string.editor_correction_resource_manage))
                    }
                    Button(
                        onClick = onCheckChapter,
                        enabled = state.bundledLexiconAvailable && !state.preparing,
                    ) {
                        Text(stringResource(R.string.editor_correction_resource_check_chapter))
                    }
                }
                state.feedback?.let { feedback ->
                    Text(
                        text = feedback.message,
                        style = MaterialTheme.typography.bodySmall,
                        color = correctionResourceFeedbackColor(feedback.level),
                    )
                }
            }
        }
    }

    /** 资源状态行文本 — 模型、词典与章节进度。 */
    @Composable
    fun StatusLines(
        state: EditorCorrectionResourceState,
        correction: EditorCorrectionState?,
    ) {
        Text(
            text = stringResource(R.string.editor_correction_resource_title),
            style = MaterialTheme.typography.labelLarge,
        )
        Text(
            text = modelStatus(state),
            style = MaterialTheme.typography.bodySmall,
        )
        Text(
            text =
                if (state.bundledLexiconAvailable) {
                    stringResource(R.string.editor_correction_resource_bundled_ready)
                } else {
                    stringResource(R.string.editor_correction_resource_bundled_unavailable)
                },
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Text(
            text =
                stringResource(
                    R.string.editor_correction_resource_dictionary_count,
                    state.dictionaryFiles.size,
                ),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (correction != null) {
            ProgressLines(correction)
        }
    }

    /** 模型配置状态文案 — 从状态行拆出以降低嵌套层级。 */
    @Composable
    fun modelStatus(state: EditorCorrectionResourceState): String {
        val modelName = state.activeModelDisplayName
        return when {
            state.modelConfigured && !state.modelFileAvailable ->
                stringResource(R.string.editor_correction_resource_model_unavailable)
            state.modelFileAvailable && modelName != null ->
                stringResource(R.string.editor_correction_resource_model_configured, modelName)
            state.modelFileAvailable ->
                stringResource(R.string.editor_correction_resource_model_configured_unknown)
            else -> stringResource(R.string.editor_correction_resource_missing_model)
        }
    }

    /**
     * Issue #1064：面板进度 — Core 的 checked_ranges 覆盖比例即已校对/待校对进度，
     * 另显示正在检查、待检查改动或最近一次检查的时间与来源。
     */
    @Composable
    fun ProgressLines(state: EditorCorrectionState) {
        if (state.totalByteCount > 0) {
            val checkedPercent =
                ((state.checkedByteCount.toLong() * 100L) / state.totalByteCount.toLong())
                    .toInt()
                    .coerceIn(0, 100)
            LinearProgressIndicator(
                progress = checkedPercent / 100f,
                modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
            )
            Text(
                text =
                    stringResource(
                        R.string.editor_correction_progress,
                        checkedPercent,
                        100 - checkedPercent,
                    ),
                style = MaterialTheme.typography.bodySmall,
            )
            val status =
                when {
                    state.scanInProgress -> stringResource(R.string.editor_correction_status_scanning)
                    state.lastScanCompletedAtMillis != null -> lastScanStatus(state)
                    state.hasPendingScanWork -> stringResource(R.string.editor_correction_status_pending)
                    else -> stringResource(R.string.editor_correction_status_not_checked)
                }
            Text(
                text = status,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        } else {
            Text(
                text = stringResource(R.string.editor_correction_status_not_checked),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }

    @Composable
    fun lastScanStatus(state: EditorCorrectionState): String {
        val completedAt =
            state.lastScanCompletedAtMillis
                ?: return stringResource(R.string.editor_correction_status_not_checked)
        val formatted =
            remember(completedAt) {
                java.text.DateFormat.getTimeInstance(java.text.DateFormat.SHORT)
                    .format(java.util.Date(completedAt))
            }
        return when (state.lastScanTrigger) {
            EditorCorrectionScanTrigger.MANUAL ->
                stringResource(R.string.editor_correction_status_last_manual, formatted)
            EditorCorrectionScanTrigger.PERIODIC ->
                stringResource(R.string.editor_correction_status_last_periodic, formatted)
            null -> stringResource(R.string.editor_correction_status_not_checked)
        }
    }

    @Composable
    fun ResourcesDialog(
        state: EditorCorrectionResourceState,
        authorized: Boolean,
        onAuthorizedChange: (Boolean) -> Unit,
        onImportModel: () -> Unit,
        onImportDictionaries: () -> Unit,
        onDismiss: () -> Unit,
    ) {
        AlertDialog(
            onDismissRequest = { if (!state.preparing) onDismiss() },
            title = { Text(stringResource(R.string.editor_correction_resource_title)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(stringResource(R.string.editor_correction_resource_license_help))
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Checkbox(checked = authorized, onCheckedChange = onAuthorizedChange)
                        Text(
                            text = stringResource(R.string.editor_correction_resource_authorization),
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                    Text(
                        text = stringResource(R.string.editor_correction_resource_dictionary_help),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    TextButton(
                        onClick = onImportModel,
                        enabled = authorized && !state.preparing,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(stringResource(R.string.editor_correction_resource_import_model))
                    }
                    TextButton(
                        onClick = onImportDictionaries,
                        enabled = authorized && !state.preparing,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(stringResource(R.string.editor_correction_resource_import_dictionaries))
                    }
                    if (state.preparing) {
                        Text(
                            text = stringResource(R.string.editor_correction_resource_preparing),
                            color = MaterialTheme.colorScheme.primary,
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                    state.feedback?.let { feedback ->
                        Text(
                            text = feedback.message,
                            color = correctionResourceFeedbackColor(feedback.level),
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = onDismiss, enabled = !state.preparing) {
                    Text(stringResource(R.string.action_cancel))
                }
            },
        )
    }

    @Composable
    fun correctionResourceFeedbackColor(level: CorrectionResourceFeedbackLevel) =
        when (level) {
            CorrectionResourceFeedbackLevel.Success -> MaterialTheme.colorScheme.primary
            CorrectionResourceFeedbackLevel.Warning -> MaterialTheme.colorScheme.tertiary
            CorrectionResourceFeedbackLevel.Error -> MaterialTheme.colorScheme.error
        }

    @Composable
    fun SuggestionPanel(
        suggestions: List<EditorCorrectionSuggestion>,
        selectedSuggestion: EditorCorrectionSuggestion,
        onSelect: (EditorCorrectionSuggestion) -> Unit,
        actions: CorrectionSuggestionActions,
        modifier: Modifier = Modifier,
    ) {
        Card(modifier = modifier) {
            Column(modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp)) {
                Text(
                    text = stringResource(R.string.editor_correction_suggestions),
                    style = MaterialTheme.typography.labelLarge,
                )
                SuggestionChips(
                    suggestions = suggestions,
                    selectedSuggestion = selectedSuggestion,
                    onSelect = onSelect,
                )
                SuggestionDetail(
                    selectedSuggestion = selectedSuggestion,
                    actions = actions,
                )
            }
        }
    }

    /** 建议切换 chips — 横向滚动，选中态决定容器/文字颜色。 */
    @Composable
    fun SuggestionChips(
        suggestions: List<EditorCorrectionSuggestion>,
        selectedSuggestion: EditorCorrectionSuggestion,
        onSelect: (EditorCorrectionSuggestion) -> Unit,
    ) {
        Row(
            modifier = Modifier.horizontalScroll(rememberScrollState()),
        ) {
            suggestions.forEach { suggestion ->
                SuggestionChip(
                    suggestion = suggestion,
                    isSelected = suggestion == selectedSuggestion,
                    onSelect = onSelect,
                )
            }
        }
    }

    @Composable
    fun SuggestionChip(
        suggestion: EditorCorrectionSuggestion,
        isSelected: Boolean,
        onSelect: (EditorCorrectionSuggestion) -> Unit,
    ) {
        Surface(
            modifier =
                Modifier
                    .padding(end = 6.dp, top = 6.dp, bottom = 4.dp)
                    .clickable { onSelect(suggestion) },
            shape = MaterialTheme.shapes.small,
            color =
                if (isSelected) {
                    MaterialTheme.colorScheme.secondaryContainer
                } else {
                    MaterialTheme.colorScheme.surfaceVariant
                },
        ) {
            Text(
                text = "${suggestion.original} → ${suggestion.replacement}",
                modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                style = MaterialTheme.typography.labelMedium,
                color =
                    if (isSelected) {
                        MaterialTheme.colorScheme.onSecondaryContainer
                    } else {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    },
            )
        }
    }

    /** 选中建议详情与操作按钮。 */
    @Composable
    fun SuggestionDetail(
        selectedSuggestion: EditorCorrectionSuggestion,
        actions: CorrectionSuggestionActions,
    ) {
        Text(
            text = "${selectedSuggestion.original} → ${selectedSuggestion.replacement}",
            style = MaterialTheme.typography.titleSmall,
        )
        Text(
            text =
                stringResource(
                    R.string.editor_correction_reason,
                    localizedCorrectionSource(selectedSuggestion.source),
                    localizedCorrectionRule(selectedSuggestion.ruleId),
                ),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        SeverityBadge(selectedSuggestion.severity)
        Spacer(modifier = Modifier.height(2.dp))
        Row(modifier = Modifier.horizontalScroll(rememberScrollState())) {
            TextButton(onClick = actions.onReplace) {
                Text(stringResource(R.string.editor_correction_replace))
            }
            TextButton(onClick = actions.onIgnoreOnce) {
                Text(stringResource(R.string.editor_correction_ignore_once))
            }
            TextButton(onClick = actions.onIgnoreChapter) {
                Text(stringResource(R.string.editor_correction_ignore_chapter))
            }
        }
        Row(modifier = Modifier.horizontalScroll(rememberScrollState())) {
            TextButton(onClick = actions.onAddDictionary) {
                Text(stringResource(R.string.editor_correction_add_dictionary))
            }
            TextButton(onClick = actions.onDisableRule) {
                Text(stringResource(R.string.editor_correction_disable_rule))
            }
        }
    }

    @Composable
    fun SeverityBadge(severity: String) {
        val (containerColor, contentColor) =
            when (severity) {
                "error" ->
                    MaterialTheme.colorScheme.errorContainer to
                        MaterialTheme.colorScheme.onErrorContainer
                "warning" ->
                    MaterialTheme.colorScheme.tertiaryContainer to
                        MaterialTheme.colorScheme.onTertiaryContainer
                "hint" ->
                    MaterialTheme.colorScheme.secondaryContainer to
                        MaterialTheme.colorScheme.onSecondaryContainer
                else ->
                    MaterialTheme.colorScheme.surfaceVariant to
                        MaterialTheme.colorScheme.onSurfaceVariant
            }
        Surface(shape = MaterialTheme.shapes.small, color = containerColor) {
            Text(
                text = localizedCorrectionSeverity(severity),
                modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp),
                color = contentColor,
                style = MaterialTheme.typography.labelSmall,
            )
        }
    }

    @Composable
    fun localizedCorrectionSource(source: String): String =
        when (source) {
            "confusion_word" -> stringResource(R.string.editor_correction_source_confusion_word)
            "proper_name" -> stringResource(R.string.editor_correction_source_proper_name)
            "neural_csc" -> stringResource(R.string.editor_correction_source_neural_csc)
            "rule" -> stringResource(R.string.editor_correction_source_rule)
            else -> if (source.isBlank()) stringResource(R.string.editor_correction_unknown) else source
        }

    @Composable
    fun localizedCorrectionRule(ruleId: String): String =
        when (ruleId) {
            "confusion.custom" -> stringResource(R.string.editor_correction_rule_confusion_custom)
            "proper.similarity" -> stringResource(R.string.editor_correction_rule_proper_similarity)
            "neural.macbert4csc" -> stringResource(R.string.editor_correction_rule_neural_macbert4csc)
            "punctuation.repeated" -> stringResource(R.string.editor_correction_rule_punctuation_repeated)
            "character.repeated" -> stringResource(R.string.editor_correction_rule_character_repeated)
            "fixed.should" -> stringResource(R.string.editor_correction_rule_fixed_should)
            "fixed.already" -> stringResource(R.string.editor_correction_rule_fixed_already)
            "particle.dei.urgent" -> stringResource(R.string.editor_correction_rule_particle_dei_urgent)
            "particle.dei.run" -> stringResource(R.string.editor_correction_rule_particle_dei_run)
            "particle.dei.slow" -> stringResource(R.string.editor_correction_rule_particle_dei_slow)
            else -> if (ruleId.isBlank()) stringResource(R.string.editor_correction_unknown) else ruleId
        }

    @Composable
    fun localizedCorrectionSeverity(severity: String): String =
        when (severity) {
            "error" -> stringResource(R.string.editor_correction_severity_error)
            "warning" -> stringResource(R.string.editor_correction_severity_warning)
            "hint" -> stringResource(R.string.editor_correction_severity_hint)
            else -> if (severity.isBlank()) stringResource(R.string.editor_correction_unknown) else severity
        }
}

@Composable
private fun WritingPaneCorrectionHintCollector(
    viewModel: EditorViewModel,
    context: android.content.Context,
) {
    LaunchedEffect(viewModel, context) {
        viewModel.correctionHintEvents.collect { message ->
            android.widget.Toast.makeText(context, message, android.widget.Toast.LENGTH_SHORT).show()
        }
    }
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
