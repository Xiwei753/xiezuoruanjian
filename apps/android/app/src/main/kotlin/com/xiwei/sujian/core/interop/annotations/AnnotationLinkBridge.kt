package com.xiwei.sujian.core.interop.annotations

import com.xiwei.sujian.core.interop.common.BridgeResult
import uniffi.writer_core.AnnotationLinkResolutionDto
import uniffi.writer_core.AnnotationObjectLinkDto
import uniffi.writer_core.AnnotationObjectRefDto
import uniffi.writer_core.AnnotationTargetDto

fun AnnotationBridge.createLink(
    source: AnnotationObjectRefDto,
    target: AnnotationTargetDto,
): BridgeResult<AnnotationObjectLinkDto> = holder.wrapResult { holder.service.createLink(source, target) }

fun AnnotationBridge.updateLink(
    projectId: String,
    linkId: String,
    source: AnnotationObjectRefDto,
    target: AnnotationTargetDto,
): BridgeResult<AnnotationObjectLinkDto> =
    holder.wrapResult { holder.service.updateLink(projectId, linkId, source, target) }

fun AnnotationBridge.deleteLink(
    projectId: String,
    linkId: String,
): BridgeResult<Boolean> = holder.wrapResult { holder.service.deleteLink(projectId, linkId) }

fun AnnotationBridge.resolveLink(target: AnnotationTargetDto): BridgeResult<AnnotationLinkResolutionDto> =
    holder.wrapResult { holder.service.resolveLink(target) }

fun AnnotationBridge.findBacklinks(target: AnnotationTargetDto): BridgeResult<List<AnnotationObjectLinkDto>> =
    holder.wrapResult { holder.service.findBacklinks(target) }

fun AnnotationBridge.listLinksForSource(source: AnnotationObjectRefDto): BridgeResult<List<AnnotationObjectLinkDto>> =
    holder.wrapResult { holder.service.listLinksForSource(source) }
