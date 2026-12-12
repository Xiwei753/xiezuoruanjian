package com.xiwei.sujian.feature.starmap.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.xiwei.sujian.R
import com.xiwei.sujian.core.interop.common.BridgeResult
import com.xiwei.sujian.feature.starmap.data.StarMapRepository
import com.xiwei.sujian.feature.starmap.data.model.StarMapGraphNode
import com.xiwei.sujian.feature.starmap.data.model.StarMapNodeContentData
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * 节点编辑对话框的可变状态与保存流程。
 *
 * 从 Composable 局部函数提出来，输入校验、脏检查与错误映射各自成组，
 * 界面函数只负责读状态和转发点击；字段仍跟随 node 变化重置。
 */
private class StarMapNodeEditorState(
    private val starmapId: String,
    private val repository: StarMapRepository,
    private val node: StarMapGraphNode,
    private val scope: CoroutineScope,
) {
    var title by mutableStateOf(node.title)
    var body by mutableStateOf(node.contentBody.orEmpty())
    var saving by mutableStateOf(false)
    var errorDetail by mutableStateOf<String?>(null)

    // 引用类型只允许改名称；保存时不传 content，Core 会保留原引用。
    val editableBody: Boolean =
        node.contentKind == null ||
            node.contentKind == StarMapNodeContentData.TYPE_EMPTY ||
            node.contentKind == StarMapNodeContentData.TYPE_INLINE
    val trimmedTitle: String get() = title.trim()
    val canSave: Boolean get() = trimmedTitle.isNotEmpty() && !saving

    fun save(
        onDismiss: () -> Unit,
        onSaved: (StarMapGraphNode) -> Unit,
    ) {
        if (saving) return
        val trimmed = trimmedTitle
        if (trimmed.isEmpty()) return
        val titleChanged = trimmed != node.title
        // 名称与正文分别更新：只有正文确实变化才发送 content。
        // 原样比较（含换行），不做 trim；empty 节点新增正文时才转 inline。
        val bodyChanged = editableBody && body != node.contentBody.orEmpty()
        if (!titleChanged && !bodyChanged) {
            onDismiss()
            return
        }
        val content =
            if (bodyChanged) {
                StarMapNodeContentData(
                    type = StarMapNodeContentData.TYPE_INLINE,
                    summary = node.contentSummary,
                    // Issue #984：正文不 trim，段落空白与连续空行原样交给 Core。
                    body = body,
                )
            } else {
                null
            }
        saving = true
        errorDetail = null
        scope.launch {
            val result =
                withContext(Dispatchers.IO) {
                    repository.updateStarmapNode(
                        starmapId = starmapId,
                        nodeId = node.id,
                        title = if (titleChanged) trimmed else null,
                        content = content,
                    )
                }
            saving = false
            applySaveResult(result, onSaved)
        }
    }

    private fun applySaveResult(
        result: BridgeResult<StarMapGraphNode>,
        onSaved: (StarMapGraphNode) -> Unit,
    ) {
        when (result) {
            is BridgeResult.Success -> onSaved(result.data)
            is BridgeResult.Error -> errorDetail = result.envelope.rawError ?: result.message
            is BridgeResult.NotLoaded -> errorDetail = result.envelope.rawError ?: result.envelope.errorCode
        }
    }
}

@Composable
internal fun StarMapNodeEditorDialog(
    starmapId: String,
    repository: StarMapRepository,
    node: StarMapGraphNode,
    onDismiss: () -> Unit,
    onSaved: (StarMapGraphNode) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val state =
        remember(node.id, node.title, node.contentBody, node.contentKind) {
            StarMapNodeEditorState(starmapId, repository, node, scope)
        }

    AlertDialog(
        onDismissRequest = { if (!state.saving) onDismiss() },
        title = { Text(stringResource(R.string.starmap_node_edit_title)) },
        text = { StarMapNodeEditorFields(state) },
        confirmButton = {
            TextButton(
                onClick = { state.save(onDismiss, onSaved) },
                enabled = state.canSave,
            ) {
                Text(
                    if (state.saving) {
                        stringResource(R.string.status_saving)
                    } else {
                        stringResource(R.string.action_save)
                    },
                )
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss, enabled = !state.saving) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

@Composable
private fun StarMapNodeEditorFields(state: StarMapNodeEditorState) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        OutlinedTextField(
            value = state.title,
            onValueChange = { state.title = it },
            modifier = Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.starmap_node_name_label)) },
            singleLine = true,
            isError = state.trimmedTitle.isEmpty(),
            supportingText =
                if (state.trimmedTitle.isEmpty()) {
                    { Text(stringResource(R.string.starmap_node_title_required)) }
                } else {
                    null
                },
        )
        if (state.editableBody) {
            OutlinedTextField(
                value = state.body,
                onValueChange = { state.body = it },
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 120.dp),
                label = { Text(stringResource(R.string.starmap_node_body_label)) },
                singleLine = false,
                minLines = 4,
                maxLines = 8,
            )
        }
        state.errorDetail?.let { detail ->
            Text(
                text = stringResource(R.string.error_save_failed, detail),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.error,
            )
        }
    }
}
