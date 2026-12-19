package com.xiwei.sujian.feature.editor.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.xiwei.sujian.R
import com.xiwei.sujian.app.di.LocalSujianAppDependencies
import com.xiwei.sujian.feature.editor.presentation.AnnotationCoordinator
import com.xiwei.sujian.feature.editor.presentation.AnnotationCoordinatorState
import com.xiwei.sujian.feature.editor.presentation.AnnotationLinkOpenResult
import com.xiwei.sujian.feature.editor.presentation.AnnotationLinkOrigin
import com.xiwei.sujian.feature.editor.presentation.AnnotationResolvedLinkTarget
import com.xiwei.sujian.feature.editor.presentation.annotationSelectionRequest
import androidx.compose.ui.text.TextRange as ComposeTextRange

/** 正文顶部动作 — 批注面板与写作回放同排右对齐，避免互相遮挡。 */
@Composable
internal fun WritingPaneEditorToolbar(
    onOpenSheet: () -> Unit,
    onOpenReplay: () -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.End,
    ) {
        TextButton(onClick = onOpenSheet) {
            Text(stringResource(R.string.annotation_sheet_title))
        }
        WritingPaneReplayButton(onClick = onOpenReplay)
    }
}

/** 预览态（无编辑器工具栏）写作回放入口 — 保持与工具栏相同的右对齐行。 */
@Composable
internal fun WritingPaneReplayAction(onOpenReplay: () -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.End,
    ) {
        WritingPaneReplayButton(onClick = onOpenReplay)
    }
}

@Composable
private fun WritingPaneReplayButton(onClick: () -> Unit) {
    TextButton(onClick = onClick) {
        Text(stringResource(R.string.writing_replay_title))
    }
}

/**
 * 批注会话绑定 — 持有 coordinator、可观察状态与正文动作。
 *
 * 状态以 [State]/[MutableState] 暴露：正文列与对话框各自读 `.value`，
 * 避免把状态快照提前固化成过期值。
 */
internal class WritingPaneAnnotationSession(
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
internal class AnnotationLinkState(
    val choices: MutableState<AnnotationLinkOpenResult?>,
    val message: MutableState<String?>,
    val messages: AnnotationLinkMessages,
)

/**
 * 批注会话与覆盖层 — 从正文编辑面拆出的独立职责：
 * 创建 [AnnotationCoordinator]、收集状态、接线链接/选区动作并渲染链接对话框与批注面板。
 */
internal object WritingPaneAnnotationUi {
    @Composable
    fun rememberSession(
        params: WritingPaneEditorContentParams,
        currentText: () -> String,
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
                text = currentText(),
            )
        }
        return buildSession(
            params = params,
            currentText = currentText,
            coordinator = annotationCoordinator,
            state = annotationState,
            linkState = linkState,
        )
    }

    /** 用当前组合的 params/currentText 重建动作绑定；状态容器保持 remember 身份。 */
    fun buildSession(
        params: WritingPaneEditorContentParams,
        currentText: () -> String,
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
                    text = currentText(),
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
                coordinator.openSelection(
                    annotationSelectionRequest(
                        projectId = params.chapter.projectId,
                        chapterId = params.chapter.chapterId,
                        revision = params.sessionState.revision,
                        text = currentText(),
                        utf16Selection = range.start to range.end,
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
                        onSearchChanged = annotation.coordinator::onLinkSearchChanged,
                        onObjectLink = annotation.coordinator::addObjectLink,
                        onDeleteLink = annotation.coordinator::deleteLink,
                    ),
            )
        }
    }
}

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
