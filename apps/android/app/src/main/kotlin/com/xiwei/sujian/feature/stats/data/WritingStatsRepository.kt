package com.xiwei.sujian.feature.stats.data
import com.xiwei.sujian.core.interop.common.BridgeResult
import com.xiwei.sujian.feature.stats.data.interop.StatsBridge
import com.xiwei.sujian.feature.stats.data.model.ContributionActorStats
import com.xiwei.sujian.feature.stats.data.model.ContributionCounts
import com.xiwei.sujian.feature.stats.data.model.ContributionStats
import com.xiwei.sujian.feature.stats.data.model.ProjectWritingStatsSummary
import com.xiwei.sujian.feature.stats.data.model.WritingStatsSummary
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import uniffi.writer_core.EditorChangeDto
import uniffi.writer_core.EditorTransactionCauseDto
import uniffi.writer_core.WritingActivitySegmentInputDto

/**
 * WritingStatsRepository — 统计仓库层
 *
 * 对统计领域 Bridge 的封装，提供统一的统计读取接口。
 * UI 层通过此 Repository 访问统计数据，不直接引用 AppServiceProvider 或 BridgeResult。
 *
 * #618 六：revision 只读计数 — 每次统计事件成功写入递增一次。统计页 ViewModel 用它判断
 * 是否真的需要重新查询（revision 未变则复用已加载数据，不再每次切回都重跑两遍 Core 查询）。
 * 统计数据只由本地写入事件产生（app-meta/stats 路径在 Core 同步中全量黑名单，同步不会
 * 替换统计文件），因此同步完成不需要额外 invalidate；若未来出现外部替换路径，
 * 在应用新数据的位置调用 [invalidate] 即可，它内部同样只递增 revision。
 *
 * #843：编辑器写事件改**进程级串行 writer actor**。
 * 输入热路径（IME/Key → Core EditResult → onEditorApplied）在 UI/input 主线程，
 * Core 事件直接追加写入 JSONL，无缓冲，不需要 flush。
 * 公开热路径只 `trySend(Record(...))` 后立即返回；唯一 actor 在注入的
 * [writerScope]（进程级 SupervisorJob + Dispatchers.IO，见 SujianAppDependencies）
 * 串行调用 [StatsBridge.recordEditorChangeStats]，成功后再 markChanged()。
 * Core 的 record_editor_change_stats 内部做 cause → EventSource 映射，
 * Android 不再自己拼 source/session_id/device_id。
 *
 * #843 复核评论 6045538399：读取方在查 Core 前先 [awaitPendingWrites]，把 Barrier 发进同一个
 * actor 队列 —— 输入仍完全异步，只有真的要读统计时才等前面的 Record 收口，避免查询先于
 * 写入而把旧数据当最新结果；有 Record 写 Core 失败时 barrier 返回 false，读取方据此显示
 * 统计读取失败，而不是拿缺数据的结果冒充完整结果。
 */
class WritingStatsRepository(
    private val statsBridge: StatsBridge,
    writerScope: CoroutineScope,
) {
    /** #843：writer actor 串行命令。 */
    sealed interface StatsWriteCommand {
        data class Record(val seq: Long, val event: PendingWritingEvent) : StatsWriteCommand

        /** Issue #981：已测量的前台写作计时片段，与编辑事件共用同一串行 actor。 */
        data class ActivitySegment(val seq: Long, val segment: WritingActivitySegmentInputDto) : StatsWriteCommand

        /**
         * #843 复核评论 6045538399：查询 barrier — actor 处理到 Barrier 时，它前面的 Record 已全部执行完。
         * [barrierSeq] 是入队 Barrier 时的序号快照，actor 据此判断 1..=barrierSeq 有无脏事件。
         * [ack] 完成时 true=干净 / false=有失败。
         */
        data class Barrier(val barrierSeq: Long, val ack: CompletableDeferred<Boolean>) : StatsWriteCommand
    }

    /** 保存时冻结的证明批次：只包含本次正文 revision 之前的编辑事件。 */
    data class ProofBatchSnapshot(
        val snapshotRevision: Long,
        val eventIds: List<String>,
    )

    private data class ProofBatchRef(
        val seq: Long,
        val eventId: String,
        val projectId: String,
        val volumeId: String,
        val chapterId: String,
        val newRevision: Long,
    )

    private val recentProofRefs = ArrayList<ProofBatchRef>()

    /** #843：待写事件负载（typed editor-change）。 */
    data class PendingWritingEvent(
        val projectId: String,
        val volumeId: String,
        val chapterId: String,
        val cause: EditorTransactionCauseDto,
        val insertedChars: Int,
        val deletedChars: Int,
        val eventId: String,
        val occurredAtMs: Long,
        val changes: List<EditorChangeDto> = emptyList(),
        val sessionId: String = "",
        val baselineText: String? = null,
        val baseRevision: Long = 0,
        val newRevision: Long = 0,
        val oldSelectionAnchor: Int = 0,
        val oldSelectionHead: Int = 0,
        val newSelectionAnchor: Int = 0,
        val newSelectionHead: Int = 0,
        val beforeTextSha256: String = "",
        val afterTextSha256: String = "",
    )

    private val _revision = MutableStateFlow(0L)

    /** 统计数据变更计数：事件成功写入即递增，供 UI 判断是否需要重新读取。 */
    val revision: StateFlow<Long> = _revision.asStateFlow()

    /**
     * #843 复核评论 6045538399：序号分配与入队共用同一把锁。
     *
     * barrier 判脏问的是「1..=barrierSeq 有没有失败」。只有「seq 分配」和「入队」在同一个
     * 临界区里完成，才能保证 seq <= barrierSeq 的 Record 一定排在 Barrier 前面被处理：
     * 否则一条先在别处拿到 seq、晚于 Barrier 才入队的 Record 会绕过 barrier 的判脏。
     * 临界区内只有内存操作（Channel 无界，trySend 不挂起），不引入 I/O 等待。
     */
    private val enqueueLock = Any()

    /** #843 复核评论 6045538399：待写事件序号，只在 [enqueueLock] 临界区内读写。 */
    private var seqCounter = 0L

    /** #843 复核评论 6045538399：最早的失败序号（0 = 至今无失败）。只在 actor 中读写，无需同步。 */
    private var firstFailedSeq = 0L

    private val commands = Channel<StatsWriteCommand>(Channel.UNLIMITED)

    init {
        writerScope.launch {
            for (cmd in commands) {
                when (cmd) {
                    is StatsWriteCommand.Record -> {
                        val result =
                            statsBridge.recordEditorChangeStats(
                                cmd.event.projectId,
                                cmd.event.volumeId,
                                cmd.event.chapterId,
                                cmd.event.cause,
                                cmd.event.insertedChars,
                                cmd.event.deletedChars,
                                cmd.event.eventId,
                                cmd.event.occurredAtMs,
                                cmd.event.changes,
                                cmd.event.sessionId,
                                cmd.event.baselineText,
                                cmd.event.baseRevision,
                                cmd.event.newRevision,
                                cmd.event.oldSelectionAnchor,
                                cmd.event.oldSelectionHead,
                                cmd.event.newSelectionAnchor,
                                cmd.event.newSelectionHead,
                                cmd.event.beforeTextSha256,
                                cmd.event.afterTextSha256,
                            )
                        if (result is BridgeResult.Success) {
                            markChanged()
                        } else {
                            // #843 复核评论 6045538399：保留最早失败序号，barrier 据此判断 1..=barrierSeq
                            // 有无脏事件；只记最早一条，更晚的失败不能把更早的缺失洗掉。
                            if (firstFailedSeq == 0L) {
                                firstFailedSeq = cmd.seq
                            }
                        }
                    }
                    is StatsWriteCommand.Barrier -> {
                        // actor 处理到 Barrier 时，前面的 Record 已全部执行完（Channel FIFO）。
                        // 1..=barrierSeq 有脏事件 → false；否则 true。
                        val clean = firstFailedSeq == 0L || firstFailedSeq > cmd.barrierSeq
                        cmd.ack.complete(clean)
                    }
                    is StatsWriteCommand.ActivitySegment -> {
                        val result = statsBridge.recordWritingActivitySegment(cmd.segment)
                        if (result is BridgeResult.Success) {
                            markChanged()
                        } else if (firstFailedSeq == 0L) {
                            firstFailedSeq = cmd.seq
                        }
                    }
                }
            }
        }
    }

    private fun markChanged() {
        _revision.update { it + 1L }
    }

    /** 外部路径（如同步应用新数据）替换统计数据后调用 — 仅递增 revision。 */
    fun invalidate() {
        markChanged()
    }

    fun getWritingStatsSummary(
        startDate: String,
        endDate: String,
    ): WritingStatsSummary? {
        return when (val result = statsBridge.getWritingStatsSummary(startDate, endDate)) {
            is BridgeResult.Success -> result.data
            else -> null
        }
    }

    fun getWritingStatsByProject(
        startDate: String,
        endDate: String,
    ): ProjectWritingStatsSummary? {
        return when (val result = statsBridge.getWritingStatsByProject(startDate, endDate)) {
            is BridgeResult.Success -> result.data
            else -> null
        }
    }

    /**
     * Issue #1010：贡献来源统计。Core 返回序列化好的快照，这里只做结构解析，
     * 不重算任何数字。解析失败返回 null，由 UI 如实展示为空。
     */
    fun getContributionStats(
        startDate: String,
        endDate: String,
    ): ContributionStats? {
        val result = statsBridge.getContributionStatsJson(startDate, endDate)
        if (result !is BridgeResult.Success) return null
        return runCatching { parseContributionStats(result.data) }.getOrNull()
    }

    private fun parseContributionStats(json: String): ContributionStats {
        val root = JSONObject(json)
        val actorsJson = root.optJSONArray("actors")
        val actors =
            buildList {
                if (actorsJson != null) {
                    for (index in 0 until actorsJson.length()) {
                        val item = actorsJson.getJSONObject(index)
                        add(
                            ContributionActorStats(
                                actor = item.optString("actor"),
                                counts = parseContributionCounts(item.optJSONObject("counts")),
                                retainedChars = item.optLong("retainedChars"),
                            ),
                        )
                    }
                }
            }
        return ContributionStats(
            total = parseContributionCounts(root.optJSONObject("total")),
            actors = actors,
            retainedTotalChars = root.optLong("retainedTotalChars"),
            historyScope = root.optString("historyScope").ifEmpty { null },
        )
    }

    private fun parseContributionCounts(json: JSONObject?): ContributionCounts {
        if (json == null) return ContributionCounts()
        return ContributionCounts(
            insertedChars = json.optLong("insertedChars"),
            deletedChars = json.optLong("deletedChars"),
            modifiedChars = json.optLong("modifiedChars"),
            operations = json.optLong("operations"),
            createdObjects = json.optLong("createdObjects"),
            updatedObjects = json.optLong("updatedObjects"),
            deletedObjects = json.optLong("deletedObjects"),
            linkedObjects = json.optLong("linkedObjects"),
            unlinkedObjects = json.optLong("unlinkedObjects"),
        )
    }

    /**
     * #843：编辑器写事件热路径 — 只 enqueue 后立即返回。
     * 唯一 actor 在注入的 IO scope 串行调用 StatsBridge，成功后才 markChanged()。
     * Core 的 record_editor_change_stats 内部做 cause → EventSource 映射，
     * 事件直接追加写入 JSONL，无缓冲，不需要 flush。
     */
    fun snapshotProofBatch(
        projectId: String,
        volumeId: String,
        chapterId: String,
        snapshotRevision: Long,
    ): ProofBatchSnapshot {
        synchronized(enqueueLock) {
            val ids = ArrayList<String>()
            var highest = 0L
            for (ref in recentProofRefs) {
                if (ref.projectId != projectId || ref.volumeId != volumeId || ref.chapterId != chapterId) {
                    continue
                }
                if (ref.newRevision > snapshotRevision) continue
                ids.add(ref.eventId)
                highest = maxOf(highest, ref.newRevision)
            }
            return ProofBatchSnapshot(highest, ids)
        }
    }

    /** 正文 durable 回执确认后，只删除本次请求实际提交的 event ID。 */
    fun acknowledgeProofEvents(eventIds: List<String>) {
        if (eventIds.isEmpty()) return
        synchronized(enqueueLock) {
            val acknowledged = eventIds.toHashSet()
            recentProofRefs.removeAll { it.eventId in acknowledged }
        }
    }

    fun recordEditorChangeStats(
        projectId: String,
        volumeId: String,
        chapterId: String,
        cause: EditorTransactionCauseDto,
        insertedChars: Int,
        deletedChars: Int,
        eventId: String,
        occurredAtMs: Long,
        changes: List<EditorChangeDto> = emptyList(),
        sessionId: String = "",
        baselineText: String? = null,
        baseRevision: Long = 0,
        newRevision: Long = 0,
        oldSelectionAnchor: Int = 0,
        oldSelectionHead: Int = 0,
        newSelectionAnchor: Int = 0,
        newSelectionHead: Int = 0,
        beforeTextSha256: String = "",
        afterTextSha256: String = "",
    ) {
        synchronized(enqueueLock) {
            val seq = ++seqCounter
            commands.trySend(
                StatsWriteCommand.Record(
                    seq,
                    PendingWritingEvent(
                        projectId = projectId,
                        volumeId = volumeId,
                        chapterId = chapterId,
                        cause = cause,
                        insertedChars = insertedChars,
                        deletedChars = deletedChars,
                        eventId = eventId,
                        occurredAtMs = occurredAtMs,
                        changes = changes,
                        sessionId = sessionId,
                        baselineText = baselineText,
                        baseRevision = baseRevision,
                        newRevision = newRevision,
                        oldSelectionAnchor = oldSelectionAnchor,
                        oldSelectionHead = oldSelectionHead,
                        newSelectionAnchor = newSelectionAnchor,
                        newSelectionHead = newSelectionHead,
                        beforeTextSha256 = beforeTextSha256,
                        afterTextSha256 = afterTextSha256,
                    ),
                ),
            )
            recentProofRefs.add(
                ProofBatchRef(
                    seq = seq,
                    eventId = eventId,
                    projectId = projectId,
                    volumeId = volumeId,
                    chapterId = chapterId,
                    newRevision = newRevision,
                ),
            )
        }
    }

    fun recordStarMapWritingSegment(
        starmapId: String,
        projectId: String?,
        sessionId: String,
        startAtMs: Long,
        endAtMs: Long,
        pauseReason: String,
        eventId: String,
    ) {
        recordWritingActivitySegment(
            WritingActivitySegmentInputDto(
                platform = "android",
                projectId = projectId.orEmpty(),
                volumeId = "",
                chapterId = "",
                starmapId = starmapId,
                sessionId = sessionId,
                startAtMs = startAtMs,
                endAtMs = endAtMs,
                pauseReason = pauseReason,
                eventId = eventId,
            ),
        )
    }

    /** Issue #981：计时片段也走同一 actor，保证与编辑事件同序，查询 barrier 覆盖它。 */
    fun recordWritingActivitySegment(segment: WritingActivitySegmentInputDto) {
        synchronized(enqueueLock) {
            commands.trySend(StatsWriteCommand.ActivitySegment(++seqCounter, segment))
        }
    }

    /** Issue #1008：回放前先等编辑事件落盘，再从 Core 取已校验的正文帧。 */
    suspend fun replayChapterProof(requestJson: String): String? {
        awaitPendingWrites()
        return withContext(Dispatchers.IO) {
            when (val result = statsBridge.replayChapterProof(requestJson)) {
                is BridgeResult.Success -> result.data
                else -> null
            }
        }
    }

    /** Issue #1036：回放星图手写证明；先等统计写入落盘，避免刚拖动完看不到。 */
    suspend fun replayStarMapProof(requestJson: String): String? {
        awaitPendingWrites()
        return withContext(Dispatchers.IO) {
            when (val result = statsBridge.replayStarMapProof(requestJson)) {
                is BridgeResult.Success -> result.data
                else -> null
            }
        }
    }

    /** Issue #1036：星图统计 JSON。 */
    suspend fun getStarMapStats(
        startDate: String,
        endDate: String,
        projectId: String?,
    ): String? =
        withContext(Dispatchers.IO) {
            when (val result = statsBridge.getStarMapStats(startDate, endDate, projectId)) {
                is BridgeResult.Success -> result.data
                else -> null
            }
        }

    /** Issue #1008：导出证明包 JSON（包含历史正文）。 */
    suspend fun exportChapterProof(
        chapterId: String,
        deviceId: String,
    ): String? {
        awaitPendingWrites()
        return withContext(Dispatchers.IO) {
            when (val result = statsBridge.exportChapterProof(chapterId, deviceId)) {
                is BridgeResult.Success -> result.data
                else -> null
            }
        }
    }

    /**
     * #843 复核评论 6045538399：等待所有已入队的 Record 写入完成。
     *
     * 把 Barrier 发进同一个 Channel，actor 串行处理到 Barrier 时前面的 Record 已全部执行完。
     * 返回 true=全部成功 / false=有失败（某条 Record 写 Core 失败，或那条脏事件仍留在待写区间）。
     * 不另开第二个 channel，不轮询 revision；顺序由现有唯一 actor 保证。
     * 语义与 Harmony 的 `SerialStatsDrain.flushThrough(barrier)` 一致。
     */
    suspend fun awaitPendingWrites(): Boolean {
        val ack = CompletableDeferred<Boolean>()
        // 序号快照与 Barrier 入队同处一个临界区：快照之后才分配 seq 的 Record 一定排在
        // Barrier 后面，不会被误判成「已覆盖且干净」。
        synchronized(enqueueLock) {
            commands.trySend(StatsWriteCommand.Barrier(seqCounter, ack))
        }
        return ack.await()
    }
}
