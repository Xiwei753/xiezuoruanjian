package com.xiwei.sujian.core.interop.annotations

import com.xiwei.sujian.core.interop.common.BridgeResult
import uniffi.writer_core.AnnotationTextAnchorDto

fun AnnotationBridge.createTextAnchor(
    projectId: String,
    chapterId: String,
    startByte: Int,
    endByte: Int,
    textRevision: Long,
    text: String,
): BridgeResult<AnnotationTextAnchorDto> =
    holder.wrapResult {
        holder.service.createTextAnchor(
            projectId,
            chapterId,
            startByte.toUInt(),
            endByte.toUInt(),
            textRevision.toULong(),
            text,
        )
    }

fun AnnotationBridge.getTextAnchor(
    projectId: String,
    anchorId: String,
): BridgeResult<AnnotationTextAnchorDto?> = holder.wrapResult { holder.service.getTextAnchor(projectId, anchorId) }
