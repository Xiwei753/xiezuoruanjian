package com.xiwei.sujian.feature.editor.presentation

import com.xiwei.sujian.core.interop.common.BridgeResult
import com.xiwei.sujian.feature.editor.input.TextOffsetUtils
import com.xiwei.sujian.feature.search.data.model.SearchHit
import uniffi.writer_core.AnnotationObjectKindDto
import uniffi.writer_core.AnnotationObjectRefDto

internal fun toAnnotationSearchTarget(
    hit: SearchHit,
    currentObjectRef: AnnotationObjectRef?,
): AnnotationSearchTarget? {
    val target = hit.target
    val projectId = target.projectId ?: return null
    val ref =
        when {
            // #1060：搜索结果指向画布实例，实例必须带 starmapId 才能定位所在画布。
            target.nodeId != null -> {
                val starmapId = target.starmapId ?: return null
                AnnotationObjectRef(
                    AnnotationObjectKind.NodeInstance,
                    projectId,
                    target.nodeId,
                    starmapId = starmapId,
                )
            }
            target.embedId != null -> {
                val starmapId = target.starmapId ?: return null
                AnnotationObjectRef(
                    AnnotationObjectKind.EmbedInstance,
                    projectId,
                    target.embedId,
                    starmapId = starmapId,
                )
            }
            target.chapterId != null ->
                AnnotationObjectRef(AnnotationObjectKind.Chapter, projectId, target.chapterId)
            target.volumeId != null -> AnnotationObjectRef(AnnotationObjectKind.Volume, projectId, target.volumeId)
            target.starmapId != null ->
                AnnotationObjectRef(AnnotationObjectKind.StarMap, projectId, target.starmapId)
            else -> AnnotationObjectRef(AnnotationObjectKind.Project, projectId, projectId)
        }
    if (currentObjectRef == ref) return null
    return AnnotationSearchTarget(hit.title, hit.path, ref)
}

internal fun AnnotationObjectRef.toDto(): AnnotationObjectRefDto =
    AnnotationObjectRefDto(
        kind =
            when (kind) {
                AnnotationObjectKind.Project -> AnnotationObjectKindDto.PROJECT
                AnnotationObjectKind.Volume -> AnnotationObjectKindDto.VOLUME
                AnnotationObjectKind.Chapter -> AnnotationObjectKindDto.CHAPTER
                AnnotationObjectKind.TextAnchor -> AnnotationObjectKindDto.TEXT_ANCHOR
                AnnotationObjectKind.StarMap -> AnnotationObjectKindDto.STAR_MAP
                AnnotationObjectKind.NodeAsset -> AnnotationObjectKindDto.NODE_ASSET
                AnnotationObjectKind.NodeInstance -> AnnotationObjectKindDto.NODE_INSTANCE
                AnnotationObjectKind.EmbedInstance -> AnnotationObjectKindDto.EMBED_INSTANCE
                AnnotationObjectKind.CanvasAnchor -> AnnotationObjectKindDto.CANVAS_ANCHOR
                AnnotationObjectKind.NamedEntry -> AnnotationObjectKindDto.NAMED_ENTRY
            },
        projectId = projectId.takeIf { it.isNotEmpty() },
        starmapId = starmapId?.takeIf { it.isNotEmpty() },
        objectId = objectId,
        anchorId = anchorId?.takeIf { it.isNotEmpty() },
    )

internal fun uniffi.writer_core.AnnotationObjectRefDto.toUi(): AnnotationObjectRef =
    AnnotationObjectRef(
        kind =
            when (kind) {
                AnnotationObjectKindDto.PROJECT -> AnnotationObjectKind.Project
                AnnotationObjectKindDto.VOLUME -> AnnotationObjectKind.Volume
                AnnotationObjectKindDto.CHAPTER -> AnnotationObjectKind.Chapter
                AnnotationObjectKindDto.TEXT_ANCHOR -> AnnotationObjectKind.TextAnchor
                AnnotationObjectKindDto.STAR_MAP -> AnnotationObjectKind.StarMap
                AnnotationObjectKindDto.NODE_ASSET -> AnnotationObjectKind.NodeAsset
                AnnotationObjectKindDto.NODE_INSTANCE -> AnnotationObjectKind.NodeInstance
                AnnotationObjectKindDto.EMBED_INSTANCE -> AnnotationObjectKind.EmbedInstance
                AnnotationObjectKindDto.CANVAS_ANCHOR -> AnnotationObjectKind.CanvasAnchor
                AnnotationObjectKindDto.NAMED_ENTRY -> AnnotationObjectKind.NamedEntry
            },
        projectId = projectId.orEmpty(),
        objectId = objectId,
        starmapId = starmapId,
        anchorId = anchorId,
    )

internal fun AnnotationUiLinkTarget.stableKey(): String =
    ref?.let {
        "${it.kind}:${it.projectId}:${it.starmapId.orEmpty()}:${it.objectId}:${it.anchorId.orEmpty()}"
    } ?: "route:${canvasRoute?.starmapId}:${canvasRoute?.target?.nodeId.orEmpty()}"

internal fun <T> requireData(result: BridgeResult<T>): T =
    when (result) {
        is BridgeResult.Success -> result.data
        is BridgeResult.Error -> error(result.envelope.rawError ?: result.message)
        BridgeResult.NotLoaded -> error("Annotation service is unavailable")
    }

internal fun AnnotationObjectRefDto.requireProjectId(): String =
    projectId ?: error("Annotation object is missing projectId")

/**
 * 由 UTF-16 显示选区构造批注请求 — UI 只持显示坐标，Core 边界统一用 UTF-8 字节偏移。
 *
 * 与 [AnnotationCoordinator.openSelection] 的字节范围语义保持一致：
 * 起点/终点分别换算，不在平台层做额外裁剪。`utf16Selection` 的 first 是起点，
 * second 是终点。
 */
internal fun annotationSelectionRequest(
    projectId: String,
    chapterId: String,
    revision: Long,
    text: String,
    utf16Selection: Pair<Int, Int>,
    chapterTitle: String,
): AnnotationSelectionRequest =
    AnnotationSelectionRequest(
        projectId = projectId,
        chapterId = chapterId,
        revision = revision,
        text = text,
        startByte = TextOffsetUtils.utf8OffsetForCharIndex(text, utf16Selection.first),
        endByte = TextOffsetUtils.utf8OffsetForCharIndex(text, utf16Selection.second),
        chapterTitle = chapterTitle,
    )
