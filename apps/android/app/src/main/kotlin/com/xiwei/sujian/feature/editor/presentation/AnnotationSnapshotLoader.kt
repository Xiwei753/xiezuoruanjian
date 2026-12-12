package com.xiwei.sujian.feature.editor.presentation

import com.xiwei.sujian.core.interop.annotations.AnnotationBridge
import com.xiwei.sujian.core.interop.annotations.findBacklinks
import com.xiwei.sujian.core.interop.annotations.getChapterAnnotations
import com.xiwei.sujian.core.interop.annotations.listBindingsForTarget
import com.xiwei.sujian.core.interop.annotations.listLinksForSource
import com.xiwei.sujian.core.interop.annotations.listNamedEntries
import com.xiwei.sujian.core.interop.annotations.listTags
import com.xiwei.sujian.feature.editor.input.TextOffsetUtils
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.writer_core.AnnotationObjectKindDto
import uniffi.writer_core.AnnotationTargetDto
import uniffi.writer_core.ChapterAnnotationsDto

/** 当前注解目标上下文（章节/对象/选区 + Core baseline）。 */
internal data class TargetContext(
    val projectId: String,
    val chapterId: String? = null,
    val revision: Long = 0L,
    val text: String? = null,
    val selectedByteRange: Pair<Int, Int>? = null,
    val objectRef: AnnotationObjectRef? = null,
    val targetLabel: String,
    val baselineId: String? = null,
)

/**
 * 注解快照加载 — 只负责 Core 查询与 UI 状态组装，不持有协调器可变状态；
 * 章节 baseline 回写与错误展示由调用方通过回调完成。
 */
internal class AnnotationSnapshotLoader(private val bridge: AnnotationBridge) {
    suspend fun loadChapterAnnotations(
        projectId: String,
        chapterId: String,
        revision: Long,
        text: String,
        baselineId: String?,
    ): ChapterAnnotationsDto {
        suspend fun fetch(id: String): ChapterAnnotationsDto =
            withContext(Dispatchers.IO) {
                requireData(bridge.getChapterAnnotations(projectId, chapterId, revision, text, id))
            }

        return try {
            fetch(baselineId.orEmpty())
        } catch (error: Exception) {
            if (baselineId.isNullOrEmpty()) throw error
            fetch("")
        }
    }

    suspend fun load(
        context: TargetContext,
        uiState: () -> AnnotationCoordinatorState,
        onChapterSnapshot: (String?) -> Unit,
    ): AnnotationCoordinatorState {
        val tags = requireData(bridge.listTags(context.projectId)).filter { it.deletedAtMs == null }
        val chapterSnapshot = loadChapterSnapshot(context)
        if (chapterSnapshot != null) onChapterSnapshot(chapterSnapshot.baselineId)
        val ref = resolveRef(context, chapterSnapshot)
        val bindings = loadBindings(context, ref)
        val outgoing = loadOutgoingLinks(ref)
        val backlinks = loadBacklinks(ref)
        val entries = requireData(bridge.listNamedEntries(context.projectId)).filter { it.deletedAtMs == null }
        val text = context.text.orEmpty()
        val namedEntriesById = entries.associateBy { it.entryId }
        val activeTagIds = tags.mapTo(mutableSetOf()) { it.tagId }
        val tagRanges = buildTagRanges(chapterSnapshot, activeTagIds, text)
        val linkedRanges = buildLinkedRanges(chapterSnapshot, text, namedEntriesById)
        val linkRanges = linkedRanges.map { it.range }
        val selectedIds = bindings.filter { it.deletedAtMs == null }.map { it.tagId }.toSet()
        val currentState = uiState()
        return AnnotationCoordinatorState(
            isSheetOpen = currentState.isSheetOpen,
            projectId = context.projectId,
            targetLabel = context.targetLabel,
            selectedText = currentState.selectedText,
            nameDraft = currentState.nameDraft,
            tags = tags.map { AnnotationUiTag(it.tagId, it.name, it.color) },
            selectedTagIds = selectedIds,
            outgoingLinks = outgoing.filter { it.deletedAtMs == null }.map { it.toUi() },
            backlinks = backlinks.filter { it.deletedAtMs == null }.map { it.toUi() },
            namedEntries = entries.map { it.canonicalName },
            tagRanges = tagRanges,
            linkRanges = linkRanges,
            linkedRanges = linkedRanges,
            linkSearchQuery = currentState.linkSearchQuery,
            linkSearchResults = currentState.linkSearchResults,
            isLoading = false,
            isSaving = false,
        )
    }

    private suspend fun loadChapterSnapshot(context: TargetContext): ChapterAnnotationsDto? {
        if (context.chapterId == null || context.text == null) return null
        return loadChapterAnnotations(
            context.projectId,
            context.chapterId,
            context.revision,
            context.text,
            context.baselineId,
        )
    }

    private fun resolveRef(
        context: TargetContext,
        chapterSnapshot: ChapterAnnotationsDto?,
    ): AnnotationObjectRef? {
        context.objectRef?.let { return it }
        val anchors = chapterSnapshot?.anchors ?: return null
        val (start, end) = context.selectedByteRange ?: return null
        val anchor =
            anchors.firstOrNull {
                it.startByte.toInt() == start && it.endByte.toInt() == end && it.deletedAtMs == null
            } ?: return null
        return AnnotationObjectRef(AnnotationObjectKind.TextAnchor, context.projectId, anchor.anchorId)
    }

    private suspend fun loadBindings(
        context: TargetContext,
        ref: AnnotationObjectRef?,
    ) = if (ref != null) requireData(bridge.listBindingsForTarget(context.projectId, ref.toDto())) else emptyList()

    private suspend fun loadOutgoingLinks(ref: AnnotationObjectRef?) =
        if (ref != null) requireData(bridge.listLinksForSource(ref.toDto())) else emptyList()

    private suspend fun loadBacklinks(ref: AnnotationObjectRef?) =
        if (ref != null) {
            requireData(
                bridge.findBacklinks(
                    AnnotationTargetDto(objectRef = ref.toDto(), canvasRoute = null),
                ),
            )
        } else {
            emptyList()
        }

    private fun buildLinkedRanges(
        chapterSnapshot: ChapterAnnotationsDto?,
        text: String,
        namedEntriesById: Map<String, uniffi.writer_core.AnnotationNamedEntryDto>,
    ): List<AnnotationUiLinkedRange> =
        buildManualLinkedRanges(chapterSnapshot, text, namedEntriesById) +
            buildAutoLinkedRanges(chapterSnapshot, text, namedEntriesById)

    private fun buildManualLinkedRanges(
        chapterSnapshot: ChapterAnnotationsDto?,
        text: String,
        namedEntriesById: Map<String, uniffi.writer_core.AnnotationNamedEntryDto>,
    ): List<AnnotationUiLinkedRange> {
        val anchorById = chapterSnapshot?.anchors.orEmpty().associateBy { it.anchorId }
        return buildList {
            chapterSnapshot?.links.orEmpty()
                .filter { it.deletedAtMs == null && it.source.kind == AnnotationObjectKindDto.TEXT_ANCHOR }
                .groupBy { it.source.objectId }
                .forEach { (anchorId, links) ->
                    manualLinkedRange(anchorById, anchorId, links, text, namedEntriesById)?.let(::add)
                }
        }
    }

    private fun manualLinkedRange(
        anchorById: Map<String, uniffi.writer_core.AnnotationTextAnchorDto>,
        anchorId: String,
        links: List<uniffi.writer_core.AnnotationObjectLinkDto>,
        text: String,
        namedEntriesById: Map<String, uniffi.writer_core.AnnotationNamedEntryDto>,
    ): AnnotationUiLinkedRange? {
        val anchor = anchorById[anchorId]?.takeIf { it.deletedAtMs == null } ?: return null
        val range = anchor.toUiRange(text) ?: return null
        val targets =
            links.mapNotNull { link ->
                linkTargetToUi(link.target, link.label, namedEntriesById)
            }
        if (targets.isEmpty()) return null
        return AnnotationUiLinkedRange(range, targets, AnnotationLinkOrigin.Manual)
    }

    private fun buildAutoLinkedRanges(
        chapterSnapshot: ChapterAnnotationsDto?,
        text: String,
        namedEntriesById: Map<String, uniffi.writer_core.AnnotationNamedEntryDto>,
    ): List<AnnotationUiLinkedRange> =
        buildList {
            chapterSnapshot?.autoMatches.orEmpty().forEach { match ->
                autoLinkedRange(match, text, namedEntriesById)?.let(::add)
            }
        }

    private fun autoLinkedRange(
        match: uniffi.writer_core.AnnotationAutoMatchDto,
        text: String,
        namedEntriesById: Map<String, uniffi.writer_core.AnnotationNamedEntryDto>,
    ): AnnotationUiLinkedRange? {
        val range = match.toUiRange(text) ?: return null
        val targets =
            match.candidates.map { candidate ->
                val ref = candidate.toUi()
                AnnotationUiLinkTarget(
                    ref = ref,
                    label = namedEntriesById[ref.objectId]?.canonicalName ?: ref.objectId,
                )
            }
        if (targets.isEmpty()) return null
        return AnnotationUiLinkedRange(range, targets, AnnotationLinkOrigin.Automatic)
    }
}

private fun buildTagRanges(
    chapterSnapshot: ChapterAnnotationsDto?,
    activeTagIds: Set<String>,
    text: String,
): List<AnnotationUiRange> {
    val activeBindings = chapterSnapshot?.bindings.orEmpty().filter { it.deletedAtMs == null }
    return chapterSnapshot?.anchors.orEmpty().mapNotNull { anchor ->
        val hasTag =
            activeBindings.any { binding ->
                binding.target.objectId == anchor.anchorId && binding.tagId in activeTagIds
            }
        if (!hasTag || anchor.deletedAtMs != null) null else anchor.toUiRange(text)
    }
}

private fun uniffi.writer_core.AnnotationTextAnchorDto.toUiRange(text: String): AnnotationUiRange? {
    val range = TextOffsetUtils.utf16TextRangeForUtf8(text, startByte.toInt(), endByte.toInt())
    return if (range.collapsed || range.end > text.length) null else AnnotationUiRange(range.start, range.end)
}

private fun uniffi.writer_core.AnnotationAutoMatchDto.toUiRange(text: String): AnnotationUiRange? {
    val range = TextOffsetUtils.utf16TextRangeForUtf8(text, startByte.toInt(), endByte.toInt())
    return if (range.collapsed || range.end > text.length) null else AnnotationUiRange(range.start, range.end)
}

private fun uniffi.writer_core.AnnotationObjectLinkDto.toUi(): AnnotationUiLink {
    val ref = target.objectRef?.toUi()
    val displayLabel =
        label?.takeIf { it.isNotEmpty() }
            ?: ref?.objectId
            ?: target.canvasRoute?.let { "星图跳转 · ${it.target.nodeId ?: it.target.anchorId ?: it.starmapId}" } // i18n-exempt
            ?: "链接目标" // i18n-exempt
    return AnnotationUiLink(
        id = linkId,
        label = displayLabel,
        target = ref,
    )
}

/**
 * 链接目标转 UI — 对象引用与画布导航路径都可能存在（Issue #1060）。
 *
 * 展示标签优先使用 Core 记录的 label；对象引用再回退到专名；画布导航回退到终点 ID。
 */
private fun linkTargetToUi(
    target: AnnotationTargetDto,
    label: String?,
    namedEntriesById: Map<String, uniffi.writer_core.AnnotationNamedEntryDto>,
): AnnotationUiLinkTarget? {
    val ref = target.objectRef?.toUi()
    val route = target.canvasRoute
    if (ref == null && route == null) return null
    val displayLabel =
        label?.takeIf { it.isNotEmpty() }
            ?: ref?.let { namedEntriesById[it.objectId]?.canonicalName ?: it.objectId }
            ?: route?.let { "星图跳转 · ${it.target.nodeId ?: it.target.anchorId ?: it.starmapId}" } // i18n-exempt
            ?: "链接目标" // i18n-exempt
    return AnnotationUiLinkTarget(ref = ref, label = displayLabel, canvasRoute = route)
}
