package com.xiwei.sujian.feature.starmap.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.xiwei.sujian.R
import com.xiwei.sujian.app.di.LocalSujianAppDependencies
import com.xiwei.sujian.feature.stats.data.WritingStatsRepository
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/** 回放 JSON 的固定字段名；具体契约由 Core 决定，Android 端只读不重算。 */
private const val JSON_DEVICE_ID = "deviceId"
private const val JSON_POSITION = "position"
private const val NODE_POINT_PREFIX = "node:"
private const val EMBED_POINT_PREFIX = "embed:"

private val StarMapProofEdgeColor = Color(0xFF9AA4B2)
private val StarMapProofLinkColor = Color(0xFF7C8BE0)
private val StarMapProofNodeColor = Color(0xFFD8DEF0)
private val StarMapProofActiveNodeColor = Color(0xFF4F6DF5)
private val StarMapProofEmbedFillColor = Color(0xFFE7E0FF)
private val StarMapProofEmbedBorderColor = Color(0xFF6F7FD8)
private val StarMapProofNodeLabelStyle = TextStyle(fontSize = 10.sp, color = Color(0xFF30343B))

/**
 * Issue #1036：星图创作记录 / 手写证明回放。
 *
 * 只渲染 Core 返回的历史图状态；拖动时间轴、播放、设备分支切换都重新向
 * Core 请求目标位置，Android 端不重算事件顺序，也不修改真实星图。
 */
@Composable
fun StarMapProofReplayDialog(
    starMapId: String,
    onDismiss: () -> Unit,
) {
    val repository = LocalSujianAppDependencies.current.statsRepository
    val scope = rememberCoroutineScope()
    val textMeasurer = rememberTextMeasurer()
    val state = remember(starMapId) { StarMapProofReplayState(starMapId, repository, scope) }

    LaunchedEffect(starMapId) { state.requestFrame(0) }

    LaunchedEffect(state.playing, state.speed) {
        while (state.playing && state.position < state.totalEvents) {
            delay((200f / state.speed.coerceAtLeast(0.25f)).toLong())
            state.requestFrame((state.position + 1).coerceAtMost(state.totalEvents))
            if (state.position >= state.totalEvents) state.playing = false
        }
    }

    StarMapProofReplayDialogContent(state, textMeasurer, onDismiss)
}

/**
 * 回放对话框的可变状态与请求动作。
 *
 * 拖动、播放、分支切换只改这里的 Compose 状态并重新向 Core 请求帧；
 * 回放请求仍按点击时刻的 deviceId / position 组装，和旧实现一致。
 */
private class StarMapProofReplayState(
    private val starMapId: String,
    private val repository: WritingStatsRepository,
    private val scope: CoroutineScope,
) {
    var frame by mutableStateOf<JSONObject?>(null)
    var deviceId by mutableStateOf("")
    var position by mutableIntStateOf(0)
    var totalEvents by mutableIntStateOf(0)
    var playing by mutableStateOf(false)
    var speed by mutableFloatStateOf(1f)
    var errorRes by mutableStateOf<Int?>(null)

    val graph: JSONObject? get() = frame?.optJSONObject("state")?.optJSONObject("graph")
    val event: JSONObject? get() = frame?.optJSONObject("event")
    val branches: JSONArray? get() = frame?.optJSONArray("branches")
    val frameErrors: JSONArray? get() = frame?.optJSONArray("errors")
    val historyComplete: Boolean get() = frame?.optBoolean("historyComplete", true) ?: true
    val legacyEventCount: Int get() = frame?.optInt("legacyEventCount", 0) ?: 0
    val valid: Boolean get() = frame?.optBoolean("valid", true) ?: true

    suspend fun requestFrame(target: Int) {
        val request =
            JSONObject()
                .put("starmapId", starMapId)
                .put(JSON_DEVICE_ID, deviceId)
                .put("targetPosition", target.coerceAtLeast(0))
                .put("includeTrajectory", true)
        val raw = repository.replayStarMapProof(request.toString())
        if (raw == null) {
            errorRes = R.string.starmap_proof_read_failed
            return
        }
        val parsed = runCatching { JSONObject(raw) }.getOrNull()
        if (parsed == null) {
            errorRes = R.string.starmap_proof_format_error
            return
        }
        if (deviceId.isEmpty()) {
            deviceId = parsed.optString(JSON_DEVICE_ID)
        }
        frame = parsed
        totalEvents = parsed.optInt("totalEvents", 0)
        position = parsed.optInt(JSON_POSITION, target)
        errorRes = null
    }

    fun togglePlayback() {
        if (position >= totalEvents) position = 0
        playing = !playing
    }

    fun selectBranch(branchId: String) {
        playing = false
        deviceId = branchId
        position = 0
        scope.launch { requestFrame(0) }
    }

    fun seekTo(value: Float) {
        playing = false
        position = value.toInt()
    }

    fun requestCurrentFrame() {
        scope.launch { requestFrame(position) }
    }

    fun cycleSpeed() {
        speed = if (speed >= 4f) 0.5f else speed * 2f
    }
}

@Composable
private fun StarMapProofReplayDialogContent(
    state: StarMapProofReplayState,
    textMeasurer: TextMeasurer,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.starmap_proof_title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                StarMapProofCanvas(
                    graph = state.graph,
                    activeObjectId = state.event?.optString("objectId").orEmpty(),
                    textMeasurer = textMeasurer,
                    modifier =
                        Modifier
                            .fillMaxWidth()
                            .height(300.dp),
                )
                StarMapProofBranchRow(
                    branches = state.branches,
                    selectedDeviceId = state.deviceId,
                    onSelect = state::selectBranch,
                )
                StarMapProofPlaybackControls(state)
                StarMapProofEventLine(state.event)
                StarMapProofReplayStatus(state)
            }
        },
        confirmButton = {
            TextButton(onClick = state::requestCurrentFrame) {
                Text(stringResource(R.string.starmap_proof_jump_to_time))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(stringResource(R.string.starmap_proof_close)) }
        },
    )
}

@Composable
private fun StarMapProofCanvas(
    graph: JSONObject?,
    activeObjectId: String,
    textMeasurer: TextMeasurer,
    modifier: Modifier,
) {
    Canvas(modifier = modifier) {
        val model = buildStarMapProofGraph(graph, activeObjectId) ?: return@Canvas
        drawStarMapProofSegments(model.edges, model.projection, StarMapProofEdgeColor, 2f)
        drawStarMapProofSegments(model.links, model.projection, StarMapProofLinkColor, 1.5f)
        drawStarMapProofNodes(model, textMeasurer)
        drawStarMapProofEmbeds(model)
    }
}

@Composable
private fun StarMapProofBranchRow(
    branches: JSONArray?,
    selectedDeviceId: String,
    onSelect: (String) -> Unit,
) {
    if (branches != null && branches.length() > 1) {
        Row(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            for (index in 0 until branches.length()) {
                val branch = branches.optJSONObject(index) ?: continue
                val branchId = branch.optString(JSON_DEVICE_ID)
                OutlinedButton(onClick = { onSelect(branchId) }) {
                    Text(
                        text =
                            if (branchId == selectedDeviceId) {
                                "✓ ${branchId.take(8)} · ${branch.optInt("eventCount")}"
                            } else {
                                "${branchId.take(8)} · ${branch.optInt("eventCount")}"
                            },
                    )
                }
            }
        }
    }
}

@Composable
private fun StarMapProofPlaybackControls(state: StarMapProofReplayState) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        OutlinedButton(
            onClick = { state.togglePlayback() },
            enabled = state.totalEvents > 0,
        ) {
            Text(
                if (state.playing) {
                    stringResource(R.string.starmap_proof_pause)
                } else {
                    stringResource(R.string.starmap_proof_play)
                },
            )
        }
        Text("${state.position} / ${state.totalEvents}")
        OutlinedButton(onClick = { state.cycleSpeed() }) {
            Text("${state.speed}x")
        }
    }
    Slider(
        value = state.position.toFloat(),
        onValueChange = { value -> state.seekTo(value) },
        onValueChangeFinished = { state.requestCurrentFrame() },
        valueRange = 0f..state.totalEvents.coerceAtLeast(1).toFloat(),
    )
}

@Composable
private fun StarMapProofEventLine(event: JSONObject?) {
    Text(
        text =
            event?.let {
                val kind =
                    if (it.optString("textInputKind") == "whole_save") {
                        stringResource(R.string.starmap_proof_whole_saved_suffix)
                    } else {
                        ""
                    }
                "${it.optString("actor")} · ${it.optString("entrypoint")} · " +
                    "${it.optString("operation")} ${it.optString("objectType")}$kind"
            } ?: stringResource(R.string.starmap_proof_initial_state),
        style = MaterialTheme.typography.bodySmall,
    )
}

@Composable
private fun StarMapProofReplayStatus(state: StarMapProofReplayState) {
    if (!state.historyComplete) {
        Text(
            text =
                if (state.legacyEventCount > 0) {
                    stringResource(R.string.starmap_proof_legacy_events, state.legacyEventCount)
                } else {
                    stringResource(R.string.starmap_proof_history_incomplete)
                },
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
    if (!state.valid) {
        StarMapProofValidationErrors(state.frameErrors)
    }
    state.errorRes?.let {
        Text(
            stringResource(it),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.error,
        )
    }
}

@Composable
private fun StarMapProofValidationErrors(errors: JSONArray?) {
    val messages = mutableListOf<String>()
    if (errors != null) {
        for (index in 0 until errors.length()) {
            val message = errors.optString(index)
            if (message.isNotEmpty()) messages.add(message)
        }
    }
    Text(
        text = stringResource(R.string.starmap_proof_validation_failed, messages.joinToString("\n")),
        style = MaterialTheme.typography.labelSmall,
        color = MaterialTheme.colorScheme.error,
    )
}

/** 世界坐标到画布坐标的等比投影；平移与缩放的公式保持原实现。 */
private class StarMapProofProjection(
    val points: Map<String, Offset>,
    private val minX: Float,
    private val minY: Float,
    private val maxX: Float,
    private val maxY: Float,
) {
    fun screen(
        point: Offset,
        size: Size,
    ): Offset {
        val spanX = (maxX - minX).coerceAtLeast(1f)
        val spanY = (maxY - minY).coerceAtLeast(1f)
        val scale = minOf((size.width - 48f) / spanX, (size.height - 48f) / spanY).coerceIn(0.2f, 2.2f)
        return Offset(
            x = size.width / 2 + (point.x - (minX + maxX) / 2) * scale,
            y = size.height / 2 + (point.y - (minY + maxY) / 2) * scale,
        )
    }

    fun endpoint(path: JSONObject?): Offset? {
        val segments = path?.optJSONArray("segments")
        if (segments != null && segments.length() > 0) {
            val last = segments.optJSONObject(segments.length() - 1)
            if (last != null) {
                val point = pointForSegment(last)
                if (point != null) return point
            }
        }
        val nodeId = path?.optJSONObject("target")?.optString("nodeId").orEmpty()
        return if (nodeId.isNotEmpty()) points[NODE_POINT_PREFIX + nodeId] else null
    }

    private fun pointForSegment(segment: JSONObject): Offset? =
        when (segment.optString("type")) {
            "enterEmbed" -> points[EMBED_POINT_PREFIX + segment.optString("instanceId")]
            "enterPortal" -> points[NODE_POINT_PREFIX + segment.optString("nodeId")]
            else -> null
        }
}

/** 收集节点/嵌入的世界坐标与包围盒；一个落点都没有时返回 null（画布空白）。 */
private class StarMapProofBounds {
    var minX = 0f
    var minY = 0f
    var maxX = 1f
    var maxY = 1f
    var seen = false

    fun include(point: Offset) {
        if (!seen) {
            minX = point.x
            minY = point.y
            maxX = point.x
            maxY = point.y
            seen = true
        }
        minX = minOf(minX, point.x)
        minY = minOf(minY, point.y)
        maxX = maxOf(maxX, point.x)
        maxY = maxOf(maxY, point.y)
    }
}

private data class StarMapProofSegment(
    val start: Offset,
    val end: Offset,
)

private data class StarMapProofNode(
    val title: String,
    val center: Offset,
    val active: Boolean,
)

private class StarMapProofGraph(
    val projection: StarMapProofProjection,
    val edges: List<StarMapProofSegment>,
    val links: List<StarMapProofSegment>,
    val nodes: List<StarMapProofNode>,
    val embeds: List<Offset>,
)

private fun buildStarMapProofGraph(
    graph: JSONObject?,
    activeObjectId: String,
): StarMapProofGraph? {
    if (graph == null) return null
    val nodes = graph.optJSONArray("nodes") ?: return null
    val embeds = graph.optJSONArray("embeds")
    val projection = projectStarMapProofPoints(nodes, embeds) ?: return null
    val edges = graph.optJSONArray("edges") ?: return null
    return StarMapProofGraph(
        projection = projection,
        edges = projectStarMapProofSegments(edges, projection, "from", "to"),
        links = projectStarMapProofSegments(graph.optJSONArray("links"), projection, "source", "target"),
        nodes = projectStarMapProofNodes(nodes, projection, activeObjectId),
        embeds = projectStarMapProofEmbeds(embeds),
    )
}

private fun projectStarMapProofPoints(
    nodes: JSONArray,
    embeds: JSONArray?,
): StarMapProofProjection? {
    val points = LinkedHashMap<String, Offset>()
    val bounds = StarMapProofBounds()
    for (index in 0 until nodes.length()) {
        val node = nodes.optJSONObject(index) ?: continue
        val position = node.optJSONObject(JSON_POSITION) ?: continue
        val offset = position.toOffset()
        points[NODE_POINT_PREFIX + node.optString("id")] = offset
        bounds.include(offset)
    }
    if (embeds != null) {
        for (index in 0 until embeds.length()) {
            val embed = embeds.optJSONObject(index) ?: continue
            val position = embed.optJSONObject(JSON_POSITION) ?: continue
            val offset = position.toOffset()
            points[EMBED_POINT_PREFIX + embed.optString("instanceId")] = offset
            bounds.include(offset)
        }
    }
    if (!bounds.seen) return null
    return StarMapProofProjection(points, bounds.minX, bounds.minY, bounds.maxX, bounds.maxY)
}

private fun projectStarMapProofNodes(
    nodes: JSONArray,
    projection: StarMapProofProjection,
    activeObjectId: String,
): List<StarMapProofNode> {
    val result = ArrayList<StarMapProofNode>(nodes.length())
    for (index in 0 until nodes.length()) {
        val node = nodes.optJSONObject(index) ?: continue
        val id = node.optString("id")
        val center = projection.points[NODE_POINT_PREFIX + id] ?: continue
        result +=
            StarMapProofNode(
                title = node.optString("title").ifEmpty { id },
                center = center,
                active = id == activeObjectId,
            )
    }
    return result
}

private fun projectStarMapProofSegments(
    edges: JSONArray?,
    projection: StarMapProofProjection,
    fromKey: String,
    toKey: String,
): List<StarMapProofSegment> {
    if (edges == null) return emptyList()
    val result = ArrayList<StarMapProofSegment>(edges.length())
    for (index in 0 until edges.length()) {
        val edge = edges.optJSONObject(index) ?: continue
        val start = projection.endpoint(edge.optJSONObject(fromKey)) ?: continue
        val end = projection.endpoint(edge.optJSONObject(toKey)) ?: continue
        result += StarMapProofSegment(start, end)
    }
    return result
}

private fun projectStarMapProofEmbeds(embeds: JSONArray?): List<Offset> {
    if (embeds == null) return emptyList()
    val result = ArrayList<Offset>(embeds.length())
    for (index in 0 until embeds.length()) {
        val embed = embeds.optJSONObject(index) ?: continue
        val position = embed.optJSONObject(JSON_POSITION) ?: continue
        result += position.toOffset()
    }
    return result
}

private fun JSONObject.toOffset(): Offset =
    Offset(
        x = optDouble("x", 0.0).toFloat(),
        y = optDouble("y", 0.0).toFloat(),
    )

private fun DrawScope.drawStarMapProofSegments(
    segments: List<StarMapProofSegment>,
    projection: StarMapProofProjection,
    color: Color,
    strokeWidth: Float,
) {
    segments.forEach { segment ->
        drawLine(
            color = color,
            start = projection.screen(segment.start, size),
            end = projection.screen(segment.end, size),
            strokeWidth = strokeWidth,
        )
    }
}

private fun DrawScope.drawStarMapProofNodes(
    graph: StarMapProofGraph,
    textMeasurer: TextMeasurer,
) {
    graph.nodes.forEach { node ->
        val center = graph.projection.screen(node.center, size)
        drawCircle(
            color = if (node.active) StarMapProofActiveNodeColor else StarMapProofNodeColor,
            radius = if (node.active) 14f else 10f,
            center = center,
        )
        drawText(
            textMeasurer = textMeasurer,
            text = node.title,
            topLeft = center + Offset(12f, -8f),
            style = StarMapProofNodeLabelStyle,
            maxLines = 1,
        )
    }
}

private fun DrawScope.drawStarMapProofEmbeds(graph: StarMapProofGraph) {
    graph.embeds.forEach { point ->
        val center = graph.projection.screen(point, size)
        drawCircle(color = StarMapProofEmbedFillColor, radius = 16f, center = center)
        drawCircle(
            color = StarMapProofEmbedBorderColor,
            radius = 16f,
            center = center,
            style = Stroke(width = 2f),
        )
    }
}
