package com.xiwei.sujian.feature.editor.presentation

// ! # 编辑器校对交互（从 EditorViewModel 拆分）
// !
// ! 当前章节的校对身份、手动单章扫描与建议采纳；状态真值在
// ! EditorCorrectionCoordinator，这里只做门控与事件发布。

import android.app.Application
import androidx.lifecycle.viewModelScope
import com.xiwei.sujian.R
import com.xiwei.sujian.feature.editor.session.CoreEditFactEvent
import com.xiwei.sujian.feature.editor.session.EditorAppliedEvent
import com.xiwei.sujian.feature.editor.session.EditorCorrectionAcceptResult
import com.xiwei.sujian.feature.editor.session.EditorCorrectionIdentity
import com.xiwei.sujian.feature.editor.session.EditorCorrectionSuggestion
import com.xiwei.sujian.feature.editor.session.EditorEditSource
import com.xiwei.sujian.feature.editor.session.toEditorOperationKind
import com.xiwei.sujian.feature.editor.session.toSessionDelta
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal fun EditorViewModel.currentCorrectionIdentity(): EditorCorrectionIdentity? {
    if (inputFrozen || isLoadingChapter) return null
    val session = currentSession ?: return null
    return EditorCorrectionIdentity(
        projectId = session.projectId,
        volumeId = session.volumeId,
        chapterId = session.chapterId,
        targetId = chapterTargetId(session.projectId, session.volumeId, session.chapterId),
    )
}

internal fun EditorViewModel.requestCorrectionChapterScan(targetId: String) {
    if (inputFrozen || isLoadingChapter) return
    val identity = this.currentCorrectionIdentity() ?: return
    if (identity.targetId != targetId) return
    val correction = correctionCoordinator ?: return
    val viewModel = this
    this.viewModelScope.launch {
        try {
            correction.checkChapter(identity)
        } finally {
            withContext(NonCancellable + Dispatchers.IO) {
                viewModel.removeReleasedCorrectionModelCopies()
            }
        }
    }
}

internal fun EditorViewModel.performAcceptCorrectionSuggestion(
    targetId: String,
    suggestion: EditorCorrectionSuggestion,
) {
    if (inputFrozen || isLoadingChapter) return
    val identity = this.currentCorrectionIdentity() ?: return
    if (identity.targetId != targetId) return
    val correction = correctionCoordinator ?: return
    val viewModel = this
    this.viewModelScope.launch {
        when (val result = correction.accept(identity, suggestion)) {
            is EditorCorrectionAcceptResult.Applied -> {
                viewModel.applyAuthoritativeToBridge(
                    targetId,
                    result.after.text,
                    result.after.selectionAnchorUtf8,
                    result.after.selectionHeadUtf8,
                )
                val edit = result.edit
                viewModel.onEditorApplied(
                    EditorAppliedEvent(
                        revision = edit.newRevision,
                        transactionId = edit.transactionId,
                        operationKind = edit.operationKind.toEditorOperationKind(),
                        source = EditorEditSource.PROGRAMMATIC,
                        cause = edit.cause,
                        contentChanged = edit.displayPatches.isNotEmpty(),
                        contentDelta = edit.contentDelta.toSessionDelta(),
                        selectionAnchorUtf8 = edit.newSelectionAnchor,
                        selectionHeadUtf8 = edit.newSelectionHead,
                        oldSelectionAnchorUtf8 = edit.oldSelectionAnchor,
                        oldSelectionHeadUtf8 = edit.oldSelectionHead,
                        changes = edit.changes,
                        beforeTextSha256 = edit.beforeTextSha256,
                        afterTextSha256 = edit.afterTextSha256,
                    ),
                )
                _editFactEvents.send(
                    CoreEditFactEvent(
                        targetId = targetId,
                        transactionId = edit.transactionId,
                        baseRevision = edit.baseRevision,
                        newRevision = edit.newRevision,
                        oldText = result.before.text,
                        newText = result.after.text,
                        cause = edit.cause,
                        operationKind = result.edit.operationKind,
                        offsetMap = edit.offsetMap,
                        oldSelectionHeadUtf8 = edit.oldSelectionHead,
                        newSelectionHeadUtf8 = edit.newSelectionHead,
                    ),
                )
                _correctionHintEvents.tryEmit(
                    getApplication<Application>().getString(R.string.editor_correction_applied),
                )
            }
            EditorCorrectionAcceptResult.Stale,
            EditorCorrectionAcceptResult.Rejected,
            -> Unit
        }
    }
}
