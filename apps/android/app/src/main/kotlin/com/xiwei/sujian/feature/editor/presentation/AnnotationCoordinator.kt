package com.xiwei.sujian.feature.editor.presentation

import com.xiwei.sujian.core.interop.annotations.AnnotationBridge
import com.xiwei.sujian.core.interop.annotations.AnnotationEditContext
import com.xiwei.sujian.core.interop.annotations.applyAnnotationEdits
import com.xiwei.sujian.core.interop.annotations.createLink
import com.xiwei.sujian.core.interop.annotations.createNamedEntry
import com.xiwei.sujian.core.interop.annotations.createTag
import com.xiwei.sujian.core.interop.annotations.createTextAnchor
import com.xiwei.sujian.core.interop.annotations.deleteLink
import com.xiwei.sujian.core.interop.annotations.findBacklinks
import com.xiwei.sujian.core.interop.annotations.getChapterAnnotations
import com.xiwei.sujian.core.interop.annotations.listBindingsForTarget
import com.xiwei.sujian.core.interop.annotations.listLinksForSource
import com.xiwei.sujian.core.interop.annotations.listNamedEntries
import com.xiwei.sujian.core.interop.annotations.listTags
import com.xiwei.sujian.core.interop.annotations.resolveLink
import com.xiwei.sujian.core.interop.annotations.setTagBindings
import com.xiwei.sujian.core.interop.common.BridgeResult
import com.xiwei.sujian.feature.editor.input.TextOffsetUtils
import com.xiwei.sujian.feature.search.data.SearchRepository
import com.xiwei.sujian.feature.search.data.model.SearchContext
import com.xiwei.sujian.feature.search.data.model.SearchHit
import com.xiwei.sujian.feature.search.data.model.SearchScopes
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import uniffi.writer_core.AnnotationEditDto
import uniffi.writer_core.AnnotationLinkResolutionStateDto
import uniffi.writer_core.AnnotationObjectKindDto
import uniffi.writer_core.AnnotationObjectRefDto
import uniffi.writer_core.AnnotationTargetDto
import uniffi.writer_core.ChapterAnnotationsDto
import uniffi.writer_core.EditorTransactionCauseDto
import uniffi.writer_core.StarMapTargetPathDto

/**
 * 注解/链接可指向的对象种类 — 与 Core `AnnotationObjectKindDto` 一一对应（Issue #1060）。
 *
 * 共享素材 [NodeAsset] 与画布实例 [NodeInstance]/[EmbedInstance]/[CanvasAnchor] 是不同身份：
 * 标签和链接按 assetId 绑定到共享素材；画布实例必须同时带 `starmapId` 才能定位。
 */
enum class AnnotationObjectKind {
    Project,
    Volume,
    Chapter,
    TextAnchor,
    StarMap,
    NodeAsset,
    NodeInstance,
    EmbedInstance,
    CanvasAnchor,
    NamedEntry,
}

/**
 * 平台侧稳定对象引用。
 *
 * `projectId` 为空表示全局素材域；`starmapId` 只用于画布实例和画布锚点；
 * `anchorId` 只用于画布锚点。
 */
data class AnnotationObjectRef(
    val kind: AnnotationObjectKind,
    val projectId: String,
    val objectId: String,
    val starmapId: String? = null,
    val anchorId: String? = null,
)

data class AnnotationUiTag(
    val id: String,
    val name: String,
    val color: String?,
)

data class AnnotationUiLink(
    val id: String,
    val label: String,
    val target: AnnotationObjectRef?,
)

data class AnnotationUiRange(
    val start: Int,
    val end: Int,
)

enum class AnnotationLinkOrigin {
    Manual,
    Automatic,
}

/**
 * 链接目标 — 对象引用或画布导航路径（Issue #1060）。
 *
 * Core 的 [AnnotationTargetDto] 二选一：`objectRef` 指向稳定对象，
 * `canvasRoute` 保留从当前画布到目标节点的完整穿越路径。两者都为空表示无效目标。
 */
data class AnnotationUiLinkTarget(
    val ref: AnnotationObjectRef? = null,
    val label: String,
    val canvasRoute: StarMapTargetPathDto? = null,
) {
    fun toDto(): AnnotationTargetDto =
        AnnotationTargetDto(
            objectRef = ref?.toDto(),
            canvasRoute = canvasRoute,
        )
}

data class AnnotationUiLinkedRange(
    val range: AnnotationUiRange,
    val targets: List<AnnotationUiLinkTarget>,
    val origin: AnnotationLinkOrigin,
)

data class AnnotationResolvedLinkTarget(
    val target: AnnotationUiLinkTarget,
    val state: AnnotationLinkResolutionStateDto,
)

data class AnnotationLinkOpenResult(
    val origin: AnnotationLinkOrigin,
    val targets: List<AnnotationResolvedLinkTarget>,
)

data class AnnotationSearchTarget(
    val title: String,
    val subtitle: String,
    val ref: AnnotationObjectRef,
)

data class AnnotationCoordinatorState(
    val isSheetOpen: Boolean = false,
    val isLoading: Boolean = false,
    val isSaving: Boolean = false,
    val projectId: String? = null,
    val targetLabel: String = "",
    val selectedText: String = "",
    val nameDraft: String = "",
    val tags: List<AnnotationUiTag> = emptyList(),
    val selectedTagIds: Set<String> = emptySet(),
    val outgoingLinks: List<AnnotationUiLink> = emptyList(),
    val backlinks: List<AnnotationUiLink> = emptyList(),
    val namedEntries: List<String> = emptyList(),
    val tagRanges: List<AnnotationUiRange> = emptyList(),
    val linkRanges: List<AnnotationUiRange> = emptyList(),
    val linkedRanges: List<AnnotationUiLinkedRange> = emptyList(),
    val linkSearchQuery: String = "",
    val linkSearchResults: List<AnnotationSearchTarget> = emptyList(),
    val error: String? = null,
)

private const val NO_ANNOTATION_TARGET_ERROR = "No annotation target is open"

data class AnnotationSelectionRequest(
    val projectId: String,
    val chapterId: String,
    val revision: Long,
    val text: String,
    val startByte: Int,
    val endByte: Int,
    val chapterTitle: String,
)

data class AnnotationEditFact(
    val projectId: String,
    val chapterId: String,
    val baseRevision: Long,
    val newRevision: Long,
    val cause: EditorTransactionCauseDto,
    val oldText: String,
    val newText: String,
    val offsetMap: com.xiwei.sujian.feature.editor.projection.OffsetMap?,
)

/** Maps Core annotation snapshots and committed editor transactions for the active chapter. */
class AnnotationCoordinator(
    private val bridge: AnnotationBridge,
    private val searchRepository: SearchRepository,
    private val scope: CoroutineScope,
) {
    private val _state = MutableStateFlow(AnnotationCoordinatorState())
    val state: StateFlow<AnnotationCoordinatorState> = _state.asStateFlow()
    private val mutationMutex = Mutex()
    private val snapshotLoader = AnnotationSnapshotLoader(bridge)
    private var targetContext: TargetContext? = null
    private var requestGeneration = 0L

    fun loadChapter(
        projectId: String,
        chapterId: String,
        revision: Long,
        text: String,
    ) {
        targetContext =
            TargetContext(
                projectId = projectId,
                chapterId = chapterId,
                revision = revision,
                text = text,
                objectRef = AnnotationObjectRef(AnnotationObjectKind.Chapter, projectId, chapterId),
                targetLabel = chapterId,
            )
        reload()
    }

    fun openChapter(
        projectId: String,
        chapterId: String,
        revision: Long,
        text: String,
        title: String,
    ) {
        loadChapter(projectId, chapterId, revision, text)
        _state.update { it.copy(isSheetOpen = true, targetLabel = title) }
    }

    fun openSelection(request: AnnotationSelectionRequest) {
        val start = minOf(request.startByte, request.endByte).coerceAtLeast(0)
        val end = maxOf(request.startByte, request.endByte).coerceAtLeast(start)
        val selection = TextOffsetUtils.utf16TextRangeForUtf8(request.text, start, end)
        targetContext =
            TargetContext(
                projectId = request.projectId,
                chapterId = request.chapterId,
                revision = request.revision,
                text = request.text,
                selectedByteRange = start to end,
                targetLabel = request.chapterTitle,
            )
        _state.update {
            it.copy(
                isSheetOpen = true,
                projectId = request.projectId,
                targetLabel = request.chapterTitle,
                selectedText = request.text.substring(selection.start, selection.end),
                nameDraft = request.text.substring(selection.start, selection.end),
                error = null,
            )
        }
        reload()
    }

    fun openObject(
        ref: AnnotationObjectRef,
        label: String,
    ) {
        targetContext =
            TargetContext(
                projectId = ref.projectId,
                objectRef = ref,
                targetLabel = label,
            )
        _state.update {
            it.copy(
                isSheetOpen = true,
                projectId = ref.projectId,
                targetLabel = label,
                selectedText = "",
                nameDraft = "",
                linkSearchQuery = "",
                linkSearchResults = emptyList(),
                error = null,
            )
        }
        reload()
    }

    fun dismissSheet() {
        _state.update { it.copy(isSheetOpen = false, error = null) }
    }

    /** Resolve the manual or automatic targets at a text offset; manual links take precedence. */
    fun resolveLinkedText(
        utf16Offset: Int,
        onResolved: (AnnotationLinkOpenResult) -> Unit,
    ) {
        val context = targetContext ?: return
        val linkedRanges = _state.value.linkedRanges
        val hitRanges =
            linkedRanges.filter { linkedRange ->
                utf16Offset in linkedRange.range.start until linkedRange.range.end ||
                    (utf16Offset > 0 && utf16Offset - 1 in linkedRange.range.start until linkedRange.range.end)
            }
        val manual = hitRanges.filter { it.origin == AnnotationLinkOrigin.Manual }
        val selectedRanges = manual.ifEmpty { hitRanges.filter { it.origin == AnnotationLinkOrigin.Automatic } }
        val origin = if (manual.isNotEmpty()) AnnotationLinkOrigin.Manual else AnnotationLinkOrigin.Automatic
        val targets =
            selectedRanges
                .flatMap { it.targets }
                .filter { it.ref != null || it.canvasRoute != null }
                .distinctBy { it.stableKey() }
        if (targets.isEmpty()) return

        scope.launch {
            val resolved =
                runCatching {
                    withContext(Dispatchers.IO) {
                        targets.mapNotNull { target ->
                            val dto = target.toDto()
                            val resolution = requireData(bridge.resolveLink(dto))
                            AnnotationResolvedLinkTarget(target, resolution.state)
                        }
                    }
                }.getOrElse { error ->
                    _state.update { it.copy(error = error.message ?: "Could not resolve link target") }
                    return@launch
                }
            if (sameAnnotationTarget(targetContext, context)) {
                onResolved(AnnotationLinkOpenResult(origin, resolved))
            }
        }
    }

    fun onNameDraftChanged(value: String) {
        _state.update { it.copy(nameDraft = value) }
    }

    fun onLinkSearchChanged(value: String) {
        _state.update { it.copy(linkSearchQuery = value, linkSearchResults = emptyList()) }
        val context = targetContext ?: return
        val query = value.trim()
        if (query.isEmpty()) return
        scope.launch {
            val results =
                runCatching {
                    withContext(Dispatchers.IO) {
                        searchRepository.searchPage(
                            query = query,
                            scope = SearchScopes.All,
                            limit = 25,
                            cursor = null,
                            searchContext =
                                SearchContext(
                                    originScreen = "writing",
                                    currentProjectId = context.projectId,
                                    currentChapterId = context.chapterId,
                                ),
                        ).items.mapNotNull { hit -> toAnnotationSearchTarget(hit, targetContext?.objectRef) }
                    }
                }.getOrElse { error ->
                    _state.update { it.copy(error = error.message ?: "Search failed") }
                    emptyList()
                }
            if (targetContext === context) {
                _state.update { it.copy(linkSearchResults = results) }
            }
        }
    }

    fun toggleTag(
        tagId: String,
        enabled: Boolean,
    ) {
        scope.launch {
            mutationMutex.withLock {
                mutate {
                    val ref = ensureObjectRef() ?: error("Select a chapter range or object first")
                    val selected = _state.value.selectedTagIds.toMutableSet()
                    if (enabled) selected += tagId else selected -= tagId
                    requireData(bridge.setTagBindings(ref.requireProjectId(), ref, selected.toList()))
                    Unit
                }
            }
        }
    }

    fun createTag(name: String) {
        val cleanedName = name.trim()
        if (cleanedName.isEmpty()) return
        scope.launch {
            mutationMutex.withLock {
                mutate {
                    val context = targetContext ?: error(NO_ANNOTATION_TARGET_ERROR)
                    val created = requireData(bridge.createTag(context.projectId, cleanedName))
                    val ref = ensureObjectRef()
                    if (ref != null) {
                        val tagIds = _state.value.selectedTagIds + created.tagId
                        requireData(bridge.setTagBindings(context.projectId, ref, tagIds.toList()))
                    }
                    Unit
                }
            }
        }
    }

    fun addObjectLink(target: AnnotationObjectRef) {
        scope.launch {
            mutationMutex.withLock {
                mutate {
                    val source = ensureObjectRef() ?: error("Select a chapter range or object first")
                    requireData(
                        bridge.createLink(
                            source,
                            AnnotationTargetDto(objectRef = target.toDto(), canvasRoute = null),
                        ),
                    )
                    Unit
                }
            }
        }
    }

    fun deleteLink(linkId: String) {
        scope.launch {
            mutationMutex.withLock {
                mutate {
                    val context = targetContext ?: error(NO_ANNOTATION_TARGET_ERROR)
                    requireData(bridge.deleteLink(context.projectId, linkId))
                    Unit
                }
            }
        }
    }

    fun registerName() {
        val canonicalName = _state.value.nameDraft.trim()
        if (canonicalName.isEmpty()) return
        scope.launch {
            mutationMutex.withLock {
                mutate {
                    val context = targetContext ?: error(NO_ANNOTATION_TARGET_ERROR)
                    requireData(bridge.createNamedEntry(context.projectId, canonicalName))
                    Unit
                }
            }
        }
    }

    /** Called for every committed Core edit; range remapping uses its actual offset map. */
    suspend fun onEditFact(fact: AnnotationEditFact) {
        val projectId = fact.projectId
        val chapterId = fact.chapterId
        val baseRevision = fact.baseRevision
        val newRevision = fact.newRevision
        val cause = fact.cause
        val oldText = fact.oldText
        val newText = fact.newText
        val edits = fact.toAnnotationEdits() ?: return
        var context = targetContext.matchingChapter(projectId, chapterId) ?: return
        val baselineId =
            resolveAnnotationBaseline(snapshotLoader, _state, baseRevision, oldText, context) ?: return
        val latestContext = targetContext.matchingChapter(projectId, chapterId) ?: return
        if (!latestContext.sameRevisionAndText(context)) return
        context = latestContext.copy(baselineId = latestContext.baselineId ?: baselineId)
        targetContext = context
        val activeBaselineId = context.baselineId ?: return
        try {
            withContext(Dispatchers.IO) {
                requireData(
                    bridge.applyAnnotationEdits(
                        AnnotationEditContext(
                            projectId = projectId,
                            chapterId = chapterId,
                            baselineId = activeBaselineId,
                            baseRevision = baseRevision,
                            textRevision = newRevision,
                        ),
                        cause,
                        edits,
                    ),
                )
            }
        } catch (error: Exception) {
            _state.update { it.copy(error = error.message ?: "Could not update annotation ranges") }
            return
        }
        val updatedContext = targetContext
        if (updatedContext != null && updatedContext.matchesChapter(projectId, chapterId)) {
            targetContext = updatedContext.copy(revision = newRevision, text = newText)
            reload()
        }
    }

    private suspend fun mutate(block: suspend () -> Unit) {
        _state.update { it.copy(isSaving = true, error = null) }
        try {
            withContext(Dispatchers.IO) { block() }
            refresh()
        } catch (error: Exception) {
            _state.update { it.copy(isSaving = false, error = error.message ?: "Annotation update failed") }
        }
    }

    private fun reload() {
        val context = targetContext ?: return
        val generation = ++requestGeneration
        _state.update { it.copy(projectId = context.projectId, isLoading = true, error = null) }
        scope.launch {
            try {
                val data = withContext(Dispatchers.IO) { loadSnapshot(context) }
                if (generation == requestGeneration) {
                    _state.value = data.copy(isSheetOpen = _state.value.isSheetOpen)
                }
            } catch (error: Exception) {
                if (generation == requestGeneration) {
                    _state.update {
                        it.copy(
                            isLoading = false,
                            isSaving = false,
                            error = error.message ?: "Could not load annotations",
                        )
                    }
                }
            }
        }
    }

    private suspend fun refresh() {
        val context = targetContext ?: return
        val data = withContext(Dispatchers.IO) { loadSnapshot(context) }
        _state.value = data.copy(isSheetOpen = _state.value.isSheetOpen)
    }

    private suspend fun loadSnapshot(context: TargetContext): AnnotationCoordinatorState =
        snapshotLoader.load(
            context = context,
            uiState = { _state.value },
            onChapterSnapshot = { baselineId ->
                if (targetContext === context) {
                    targetContext = context.copy(baselineId = baselineId)
                }
            },
        )

    private suspend fun ensureObjectRef(): AnnotationObjectRefDto? {
        val context = targetContext ?: return null
        context.objectRef?.let { return it.toDto() }
        val range = context.selectedByteRange ?: return null
        val chapter = context.chapterId ?: return null
        val text = context.text ?: return null
        val matchingAnchor =
            snapshotLoader.loadChapterAnnotations(
                context.projectId,
                chapter,
                context.revision,
                text,
                context.baselineId,
            ).anchors.firstOrNull { anchor ->
                anchor.startByte.toInt() == range.first &&
                    anchor.endByte.toInt() == range.second &&
                    anchor.deletedAtMs == null
            }
        if (matchingAnchor != null) {
            val ref = AnnotationObjectRef(AnnotationObjectKind.TextAnchor, context.projectId, matchingAnchor.anchorId)
            targetContext = context.copy(objectRef = ref)
            return ref.toDto()
        }
        val anchor =
            requireData(
                bridge.createTextAnchor(
                    context.projectId,
                    chapter,
                    range.first,
                    range.second,
                    context.revision,
                    text,
                ),
            )
        val ref = AnnotationObjectRef(AnnotationObjectKind.TextAnchor, context.projectId, anchor.anchorId)
        targetContext = context.copy(objectRef = ref)
        return ref.toDto()
    }
}

private fun toAnnotationSearchTarget(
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

/** 当前注解目标上下文（章节/对象/选区 + Core baseline）。 */
private data class TargetContext(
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
private class AnnotationSnapshotLoader(private val bridge: AnnotationBridge) {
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

/** 目标上下文仍是发起请求时的同一章节版本 — 防止晚到结果覆盖新目标。 */
private fun sameAnnotationTarget(
    latest: TargetContext?,
    context: TargetContext,
): Boolean {
    if (latest == null) return false
    if (latest.projectId != context.projectId) return false
    if (latest.chapterId != context.chapterId) return false
    if (latest.revision != context.revision) return false
    return latest.text == context.text
}

private suspend fun resolveAnnotationBaseline(
    loader: AnnotationSnapshotLoader,
    state: MutableStateFlow<AnnotationCoordinatorState>,
    baseRevision: Long,
    oldText: String,
    context: TargetContext,
): String? {
    context.baselineId?.let { return it }
    val chapterId = context.chapterId ?: return null
    return try {
        withContext(Dispatchers.IO) {
            loader.loadChapterAnnotations(
                projectId = context.projectId,
                chapterId = chapterId,
                revision = baseRevision,
                text = oldText,
                baselineId = null,
            ).baselineId
        }
    } catch (error: Exception) {
        state.update { it.copy(error = error.message ?: "Could not establish annotation baseline") }
        null
    }
}

private fun AnnotationObjectRef.toDto(): AnnotationObjectRefDto =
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

private fun uniffi.writer_core.AnnotationObjectRefDto.toUi(): AnnotationObjectRef =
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

private fun AnnotationUiLinkTarget.stableKey(): String =
    ref?.let {
        "${it.kind}:${it.projectId}:${it.starmapId.orEmpty()}:${it.objectId}:${it.anchorId.orEmpty()}"
    } ?: "route:${canvasRoute?.starmapId}:${canvasRoute?.target?.nodeId.orEmpty()}"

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

private fun uniffi.writer_core.AnnotationTextAnchorDto.toUiRange(text: String): AnnotationUiRange? {
    val range = TextOffsetUtils.utf16TextRangeForUtf8(text, startByte.toInt(), endByte.toInt())
    return if (range.collapsed || range.end > text.length) null else AnnotationUiRange(range.start, range.end)
}

private fun uniffi.writer_core.AnnotationAutoMatchDto.toUiRange(text: String): AnnotationUiRange? {
    val range = TextOffsetUtils.utf16TextRangeForUtf8(text, startByte.toInt(), endByte.toInt())
    return if (range.collapsed || range.end > text.length) null else AnnotationUiRange(range.start, range.end)
}

private fun <T> requireData(result: BridgeResult<T>): T =
    when (result) {
        is BridgeResult.Success -> result.data
        is BridgeResult.Error -> error(result.envelope.rawError ?: result.message)
        BridgeResult.NotLoaded -> error("Annotation service is unavailable")
    }

private fun AnnotationObjectRefDto.requireProjectId(): String =
    projectId ?: error("Annotation object is missing projectId")

private fun annotationEditRanges(
    oldText: String,
    newText: String,
    offsetMap: com.xiwei.sujian.feature.editor.projection.OffsetMap,
): List<AnnotationEditDto> {
    val entries = offsetMap.entries.sortedBy { it.oldByteOffset }
    val result = mutableListOf<AnnotationEditDto>()
    var oldCursor = 0
    var newCursor = 0
    entries.forEach { entry ->
        val oldStart = entry.oldByteOffset.coerceAtLeast(oldCursor)
        val newStart = entry.newByteOffset.coerceAtLeast(newCursor)
        if (oldStart != oldCursor || newStart != newCursor) {
            result +=
                AnnotationEditDto(
                    oldStartByte = oldCursor.toUInt(),
                    oldEndByte = oldStart.toUInt(),
                    newStartByte = newCursor.toUInt(),
                    newEndByte = newStart.toUInt(),
                )
        }
        oldCursor = oldStart + entry.length
        newCursor = newStart + entry.length
    }
    val oldLength = oldText.toByteArray(Charsets.UTF_8).size
    val newLength = newText.toByteArray(Charsets.UTF_8).size
    if (oldCursor != oldLength || newCursor != newLength) {
        result +=
            AnnotationEditDto(
                oldStartByte = oldCursor.toUInt(),
                oldEndByte = oldLength.toUInt(),
                newStartByte = newCursor.toUInt(),
                newEndByte = newLength.toUInt(),
            )
    }
    return result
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

private fun AnnotationEditFact.toAnnotationEdits(): List<AnnotationEditDto>? {
    val offsetMap = offsetMap ?: return null
    if (oldText == newText) return null
    return annotationEditRanges(oldText, newText, offsetMap).takeIf { it.isNotEmpty() }
}

private fun TargetContext?.matchingChapter(
    projectId: String,
    chapterId: String,
): TargetContext? = this?.takeIf { it.matchesChapter(projectId, chapterId) }

private fun TargetContext.matchesChapter(
    projectId: String,
    chapterId: String,
): Boolean = this.projectId == projectId && this.chapterId == chapterId

private fun TargetContext.sameRevisionAndText(other: TargetContext): Boolean =
    revision == other.revision && text == other.text
