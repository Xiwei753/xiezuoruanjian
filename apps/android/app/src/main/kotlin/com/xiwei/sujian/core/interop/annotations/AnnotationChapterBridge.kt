package com.xiwei.sujian.core.interop.annotations

import com.xiwei.sujian.core.interop.common.BridgeResult
import uniffi.writer_core.AnnotationAutoMatchDto
import uniffi.writer_core.AnnotationEditDto
import uniffi.writer_core.ChapterAnnotationsDto
import uniffi.writer_core.EditorTransactionCauseDto

fun AnnotationBridge.getChapterAnnotations(
    projectId: String,
    chapterId: String,
    textRevision: Long,
    text: String,
    baselineId: String = "",
): BridgeResult<ChapterAnnotationsDto> =
    holder.wrapResult {
        holder.service.getChapterAnnotations(projectId, chapterId, textRevision.toULong(), text, baselineId)
    }

data class AnnotationEditContext(
    val projectId: String,
    val chapterId: String,
    val baselineId: String,
    val baseRevision: Long,
    val textRevision: Long,
)

fun AnnotationBridge.applyAnnotationEdits(
    context: AnnotationEditContext,
    cause: EditorTransactionCauseDto,
    edits: List<AnnotationEditDto>,
): BridgeResult<Boolean> =
    holder.wrapResult {
        holder.service.applyAnnotationEdits(
            context.projectId,
            context.chapterId,
            context.baselineId,
            context.baseRevision.toULong(),
            context.textRevision.toULong(),
            cause,
            edits,
        )
    }

fun AnnotationBridge.findAutoNameLinks(
    projectId: String,
    chapterId: String,
    textRevision: Long,
    text: String,
): BridgeResult<List<AnnotationAutoMatchDto>> =
    holder.wrapResult {
        holder.service.findAutoNameLinks(projectId, chapterId, textRevision.toULong(), text)
    }
