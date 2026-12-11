package com.xiwei.sujian.feature.editor.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import com.xiwei.sujian.R
import com.xiwei.sujian.feature.stats.data.WritingStatsRepository
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.text.DateFormat
import java.util.Date

/**
 * Issue #1008：手写证明回放。
 *
 * 只渲染 Core `replayChapterProof` 返回的正文、选区和校验结果；拖动时间轴
 * 按章节内事件位置定位，播放间隔由相邻事件真实时间差和倍速计算。
 */
@Composable
internal fun ProofReplayDialog(
    chapterId: String,
    repository: WritingStatsRepository,
    onDismiss: () -> Unit,
) {
    val state = remember(chapterId) { ProofReplayState() }
    val parseError = stringResource(R.string.proof_replay_parse_failed)
    val exportFailed = stringResource(R.string.proof_replay_export_failed)

    LaunchedEffect(chapterId, state.deviceId, state.currentPosition) {
        val request =
            JSONObject()
                .put("chapterId", chapterId)
                .put("deviceId", state.deviceId)
        if (state.currentPosition >= 0) {
            request.put("targetIndex", state.currentPosition)
        }
        state.applyFrame(repository.replayChapterProof(request.toString()), parseError)
    }

    LaunchedEffect(
        state.playing,
        state.currentPosition,
        state.framePosition,
        state.totalEvents,
        state.playbackSpeed,
        state.timestampMs,
        state.nextTimestampMs,
    ) {
        advancePlayback(state)
    }

    ProofReplayContent(
        state = state,
        chapterId = chapterId,
        repository = repository,
        exportFailed = exportFailed,
        onDismiss = onDismiss,
    )
}

@Composable
private fun ProofReplayContent(
    state: ProofReplayState,
    chapterId: String,
    repository: WritingStatsRepository,
    exportFailed: String,
    onDismiss: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    Dialog(onDismissRequest = onDismiss) {
        Surface(
            shape = MaterialTheme.shapes.large,
            tonalElevation = 6.dp,
            modifier = Modifier.fillMaxWidth().padding(16.dp),
        ) {
            Column(
                modifier = Modifier.padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text(stringResource(R.string.proof_replay_title), style = MaterialTheme.typography.titleLarge)
                ProofReplayTransportControls(
                    playing = state.playing,
                    totalEvents = state.totalEvents,
                    currentPosition = state.currentPosition,
                    onToggle = state::togglePlay,
                    onPrevious = state::previous,
                    onNext = state::next,
                )
                if (state.branches.size > 1) {
                    ProofReplayBranchSelector(
                        branches = state.branches,
                        selectedDeviceId = state.deviceId,
                        onSelect = state::selectBranch,
                    )
                }
                ProofReplaySpeedSelector(
                    playbackSpeed = state.playbackSpeed,
                    onSpeedSelected = state::setSpeed,
                )
                Slider(
                    value = state.currentPosition.coerceAtLeast(0).toFloat(),
                    onValueChange = state::seek,
                    valueRange = 0f..state.totalEvents.coerceAtLeast(1).toFloat(),
                    steps = (state.totalEvents - 1).coerceAtLeast(0),
                    enabled = state.totalEvents > 0,
                )
                ProofReplayStatus(
                    currentPosition = state.currentPosition,
                    totalEvents = state.totalEvents,
                    source = state.source,
                    timestampMs = state.timestampMs,
                )
                ProofReplayFrameBody(text = state.text, errors = state.errors)
                ProofReplayValidation(valid = state.valid)
                ProofReplayExport(exportJson = state.exportJson)
                ProofReplayFooter(
                    enabled = state.totalEvents > 0,
                    onExport = {
                        scope.launch {
                            state.exportJson =
                                repository.exportChapterProof(chapterId, state.deviceId)
                                    ?: exportFailed
                        }
                    },
                    onDismiss = onDismiss,
                )
            }
        }
    }
}

@Composable
private fun ProofReplayTransportControls(
    playing: Boolean,
    totalEvents: Int,
    currentPosition: Int,
    onToggle: () -> Unit,
    onPrevious: () -> Unit,
    onNext: () -> Unit,
) {
    Row(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Button(onClick = onToggle, enabled = totalEvents > 0) {
            Text(
                if (playing) {
                    stringResource(R.string.proof_replay_pause)
                } else {
                    stringResource(R.string.proof_replay_play)
                },
            )
        }
        OutlinedButton(onClick = onPrevious, enabled = currentPosition > 0) {
            Text(stringResource(R.string.proof_replay_previous))
        }
        OutlinedButton(onClick = onNext, enabled = currentPosition < totalEvents) {
            Text(stringResource(R.string.proof_replay_next))
        }
    }
}

@Composable
private fun ProofReplayBranchSelector(
    branches: List<String>,
    selectedDeviceId: String,
    onSelect: (String) -> Unit,
) {
    Row(
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Text(stringResource(R.string.proof_replay_branches), style = MaterialTheme.typography.bodySmall)
        branches.forEach { id ->
            TextButton(onClick = { onSelect(id) }) {
                Text(
                    id,
                    color =
                        if (selectedDeviceId == id) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            MaterialTheme.colorScheme.onSurface
                        },
                )
            }
        }
    }
}

@Composable
private fun ProofReplaySpeedSelector(
    playbackSpeed: Float,
    onSpeedSelected: (Float) -> Unit,
) {
    Row(
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Text(stringResource(R.string.proof_replay_speed), style = MaterialTheme.typography.bodySmall)
        listOf(0.5f, 1f, 2f, 4f).forEach { speed ->
            TextButton(onClick = { onSpeedSelected(speed) }) {
                Text(
                    if (speed == speed.toInt().toFloat()) "${speed.toInt()}x" else "${speed}x",
                    color =
                        if (playbackSpeed == speed) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            MaterialTheme.colorScheme.onSurface
                        },
                )
            }
        }
    }
}

@Composable
private fun ProofReplayStatus(
    currentPosition: Int,
    totalEvents: Int,
    source: String,
    timestampMs: Long,
) {
    Text(
        stringResource(
            R.string.proof_replay_position,
            currentPosition.coerceAtLeast(0),
            totalEvents,
            source,
        ),
        style = MaterialTheme.typography.bodySmall,
    )
    Text(
        if (timestampMs > 0) {
            stringResource(
                R.string.proof_replay_occurred_at,
                DateFormat.getDateTimeInstance().format(Date(timestampMs)),
            )
        } else {
            stringResource(R.string.proof_replay_time_unknown)
        },
        style = MaterialTheme.typography.bodySmall,
    )
}

@Composable
private fun ProofReplayFrameBody(
    text: String,
    errors: String,
) {
    Text(
        text = text.ifEmpty { stringResource(R.string.proof_replay_empty) },
        style = MaterialTheme.typography.bodyLarge,
        modifier =
            Modifier
                .fillMaxWidth()
                .heightIn(min = 220.dp, max = 420.dp)
                .verticalScroll(rememberScrollState()),
    )
    if (errors.isNotEmpty()) {
        Text(
            errors,
            color = MaterialTheme.colorScheme.error,
            style = MaterialTheme.typography.bodySmall,
        )
    }
}

@Composable
private fun ProofReplayExport(exportJson: String) {
    if (exportJson.isEmpty()) return
    Text(
        exportJson,
        fontFamily = FontFamily.Monospace,
        style = MaterialTheme.typography.bodySmall,
        modifier =
            Modifier
                .fillMaxWidth()
                .heightIn(max = 160.dp)
                .verticalScroll(rememberScrollState()),
    )
}

@Composable
private fun ProofReplayValidation(valid: Boolean) {
    Text(
        if (valid) {
            stringResource(R.string.proof_replay_valid)
        } else {
            stringResource(R.string.proof_replay_invalid)
        },
        color =
            if (valid) {
                MaterialTheme.colorScheme.primary
            } else {
                MaterialTheme.colorScheme.error
            },
        style = MaterialTheme.typography.bodySmall,
    )
}

@Composable
private fun ProofReplayFooter(
    enabled: Boolean,
    onExport: () -> Unit,
    onDismiss: () -> Unit,
) {
    Row(
        horizontalArrangement = Arrangement.End,
        modifier = Modifier.fillMaxWidth(),
    ) {
        TextButton(onClick = onExport, enabled = enabled) {
            Text(stringResource(R.string.proof_replay_export))
        }
        TextButton(onClick = onDismiss) {
            Text(stringResource(R.string.proof_replay_close))
        }
    }
}

private suspend fun advancePlayback(state: ProofReplayState) {
    if (!state.playing) return
    if (state.currentPosition < 0) {
        state.currentPosition = 0
        return
    }
    if (state.currentPosition != state.framePosition) return
    while (state.playing) {
        if (state.currentPosition >= state.totalEvents) {
            state.playing = false
            break
        }
        val delta = state.nextTimestampMs - state.timestampMs
        val baseDelay = if (delta in 1L..60_000L) delta else 260L
        val wait = (baseDelay / state.playbackSpeed).toLong().coerceIn(40L, 2_000L)
        delay(wait)
        if (!state.playing) break
        state.currentPosition += 1
    }
}

private data class ProofReplayFrame(
    val text: String,
    val branches: List<String>,
    val position: Int,
    val totalEvents: Int,
    val timestampMs: Long,
    val nextTimestampMs: Long,
    val source: String,
    val valid: Boolean,
    val errors: String,
)

private fun parseProofReplayFrame(raw: String): ProofReplayFrame {
    val frame = JSONObject(raw)
    val frameErrors = frame.optJSONArray("errors")
    val message =
        if (frameErrors == null) {
            ""
        } else {
            (0 until frameErrors.length()).joinToString("\n") { frameErrors.optString(it) }
        }
    val branchArray = frame.optJSONArray("branches")
    val branches =
        if (branchArray == null) {
            emptyList()
        } else {
            (0 until branchArray.length()).mapNotNull {
                branchArray.optJSONObject(it)?.optString("deviceId")?.takeIf(String::isNotEmpty)
            }
        }
    return ProofReplayFrame(
        text = frame.optString("text"),
        branches = branches,
        position = frame.optInt("position", 0),
        totalEvents = frame.optInt("totalEvents", 0),
        timestampMs = frame.optLong("timestampMs", 0L),
        nextTimestampMs = frame.optLong("nextTimestampMs", 0L),
        source = frame.optString("source"),
        valid = frame.optBoolean("valid"),
        errors = message,
    )
}

private class ProofReplayState {
    var deviceId by mutableStateOf("")
    var branches by mutableStateOf(emptyList<String>())
    var currentPosition by mutableIntStateOf(-1)
    var totalEvents by mutableIntStateOf(0)
    var framePosition by mutableIntStateOf(-1)
    var timestampMs by mutableLongStateOf(0L)
    var nextTimestampMs by mutableLongStateOf(0L)
    var playbackSpeed by mutableFloatStateOf(1f)
    var text by mutableStateOf("")
    var source by mutableStateOf("")
    var valid by mutableStateOf(false)
    var errors by mutableStateOf("")
    var playing by mutableStateOf(false)
    var exportJson by mutableStateOf("")

    fun applyFrame(
        raw: String?,
        parseErrorMessage: String,
    ) {
        if (raw == null) return
        val frame =
            runCatching { parseProofReplayFrame(raw) }
                .getOrElse {
                    errors = parseErrorMessage
                    return
                }
        text = frame.text
        branches = frame.branches
        currentPosition = frame.position
        framePosition = frame.position
        totalEvents = frame.totalEvents
        timestampMs = frame.timestampMs
        nextTimestampMs = frame.nextTimestampMs
        source = frame.source
        valid = frame.valid
        errors = frame.errors
    }

    fun togglePlay() {
        if (!playing && currentPosition < 0) currentPosition = 0
        playing = !playing
    }

    fun previous() {
        playing = false
        if (currentPosition > 0) currentPosition -= 1
    }

    fun next() {
        playing = false
        if (currentPosition < totalEvents) currentPosition += 1
    }

    fun selectBranch(id: String) {
        playing = false
        deviceId = id
        currentPosition = -1
    }

    fun setSpeed(speed: Float) {
        playbackSpeed = speed
    }

    fun seek(position: Float) {
        playing = false
        currentPosition = position.toInt()
    }
}
