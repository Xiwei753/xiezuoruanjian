package com.xiwei.sujian.core.interop.annotations

import com.xiwei.sujian.core.interop.common.BridgeResult
import uniffi.writer_core.AnnotationObjectRefDto
import uniffi.writer_core.AnnotationTagBindingDto
import uniffi.writer_core.AnnotationTagDto

fun AnnotationBridge.listTags(projectId: String): BridgeResult<List<AnnotationTagDto>> =
    holder.wrapResult { holder.service.listTags(projectId) }

fun AnnotationBridge.createTag(
    projectId: String,
    name: String,
    color: String? = null,
): BridgeResult<AnnotationTagDto> = holder.wrapResult { holder.service.createTag(projectId, name, color) }

fun AnnotationBridge.renameTag(
    projectId: String,
    tagId: String,
    name: String,
): BridgeResult<AnnotationTagDto> = holder.wrapResult { holder.service.renameTag(projectId, tagId, name) }

fun AnnotationBridge.deleteTag(
    projectId: String,
    tagId: String,
): BridgeResult<Boolean> = holder.wrapResult { holder.service.deleteTag(projectId, tagId) }

fun AnnotationBridge.mergeTags(
    projectId: String,
    sourceTagId: String,
    targetTagId: String,
): BridgeResult<Boolean> = holder.wrapResult { holder.service.mergeTags(projectId, sourceTagId, targetTagId) }

fun AnnotationBridge.setTagBindings(
    projectId: String,
    target: AnnotationObjectRefDto,
    tagIds: List<String>,
): BridgeResult<List<AnnotationTagBindingDto>> =
    holder.wrapResult { holder.service.setTagBindings(projectId, target, tagIds) }

fun AnnotationBridge.listBindingsForTarget(
    projectId: String,
    target: AnnotationObjectRefDto,
): BridgeResult<List<AnnotationTagBindingDto>> =
    holder.wrapResult { holder.service.listBindingsForTarget(projectId, target) }
