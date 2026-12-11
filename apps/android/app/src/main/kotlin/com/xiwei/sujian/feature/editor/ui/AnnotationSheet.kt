package com.xiwei.sujian.feature.editor.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.xiwei.sujian.R
import com.xiwei.sujian.feature.editor.presentation.AnnotationCoordinatorState
import com.xiwei.sujian.feature.editor.presentation.AnnotationObjectRef
import com.xiwei.sujian.feature.editor.presentation.AnnotationSearchTarget
import com.xiwei.sujian.feature.editor.presentation.AnnotationUiLink
import com.xiwei.sujian.feature.editor.presentation.AnnotationUiTag

/**
 * 批注面板 — 标签、命名实体、链接与反链。
 *
 * 面板本体只负责 LazyColumn 结构；各区块拆到
 * [AnnotationSheetHeader]/[AnnotationTagRow]/[AnnotationNameSection] 等私有 Composable，
 * 单函数不承担全部渲染。回调集中到 [AnnotationSheetActions]，调用点只需传状态和动作。
 */
data class AnnotationSheetActions(
    val onDismiss: () -> Unit,
    val onTagToggled: (tagId: String, selected: Boolean) -> Unit,
    val onCreateTag: (name: String) -> Unit,
    val onRegisterName: () -> Unit,
    val onNameChanged: (String) -> Unit,
    val onSearchChanged: (String) -> Unit,
    val onObjectLink: (AnnotationObjectRef) -> Unit,
    val onDeleteLink: (linkId: String) -> Unit,
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AnnotationSheet(
    state: AnnotationCoordinatorState,
    actions: AnnotationSheetActions,
) {
    val onDismiss = actions.onDismiss
    val onTagToggled = actions.onTagToggled
    val onCreateTag = actions.onCreateTag
    val onSearchChanged = actions.onSearchChanged
    val onObjectLink = actions.onObjectLink
    var newTagName by remember(state.projectId) { mutableStateOf("") }

    ModalBottomSheet(onDismissRequest = onDismiss) {
        LazyColumn(
            modifier = Modifier.fillMaxWidth().heightIn(max = 680.dp).padding(horizontal = 20.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            item { AnnotationSheetHeader(state) }

            item { AnnotationSectionDivider(stringResource(R.string.annotation_tags)) }
            if (state.tags.isEmpty()) {
                item { AnnotationEmptyHint(stringResource(R.string.annotation_no_tags)) }
            }
            items(state.tags, key = { it.id }) { tag ->
                AnnotationTagRow(
                    tag = tag,
                    selected = tag.id in state.selectedTagIds,
                    enabled = !state.isSaving,
                    onToggled = onTagToggled,
                )
            }
            item {
                AnnotationTagCreator(
                    name = newTagName,
                    enabled = !state.isSaving,
                    onNameChange = { newTagName = it },
                    onCreate = {
                        onCreateTag(newTagName)
                        newTagName = ""
                    },
                )
            }

            item {
                AnnotationNameSection(
                    state = state,
                    onNameChanged = actions.onNameChanged,
                    onRegisterName = actions.onRegisterName,
                )
            }

            item {
                AnnotationLinkSearchField(
                    state = state,
                    onSearchChanged = onSearchChanged,
                )
            }
            items(
                state.linkSearchResults,
                key = { "${it.ref.projectId}:${it.ref.kind}:${it.ref.objectId}" },
            ) { target ->
                AnnotationLinkSearchRow(
                    target = target,
                    enabled = !state.isSaving,
                    onClick = {
                        onObjectLink(target.ref)
                        onSearchChanged("")
                    },
                )
            }

            item { AnnotationOutgoingLinksHeader(empty = state.outgoingLinks.isEmpty()) }
            items(state.outgoingLinks, key = { "out:${it.id}" }) { link ->
                AnnotationOutgoingLinkRow(
                    link = link,
                    enabled = !state.isSaving,
                    onDelete = { actions.onDeleteLink(link.id) },
                )
            }

            item { AnnotationBacklinksHeader(empty = state.backlinks.isEmpty()) }
            items(state.backlinks, key = { "back:${it.id}" }) { link ->
                AnnotationBacklinkRow(link)
            }
            item { Spacer(Modifier.padding(bottom = 18.dp)) }
        }
    }
}

/** 面板头部 — 标题、目标、选中文本、加载与错误。 */
@Composable
private fun AnnotationSheetHeader(state: AnnotationCoordinatorState) {
    Text(
        text = stringResource(R.string.annotation_sheet_title),
        style = MaterialTheme.typography.headlineSmall,
    )
    Text(state.targetLabel, style = MaterialTheme.typography.bodySmall)
    if (state.selectedText.isNotBlank()) {
        Text(
            text = state.selectedText,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.primary,
            maxLines = 3,
        )
    }
    if (state.isLoading) {
        CircularProgressIndicator(modifier = Modifier.padding(top = 8.dp))
    }
    state.error?.let { error ->
        Text(error, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
    }
}

/** 区块分隔线 + 区块标题。 */
@Composable
private fun AnnotationSectionDivider(title: String) {
    HorizontalDivider()
    Text(title, style = MaterialTheme.typography.titleMedium)
}

/** 空列表提示。 */
@Composable
private fun AnnotationEmptyHint(message: String) {
    Text(message, style = MaterialTheme.typography.bodySmall)
}

/** 标签行 — 勾选绑定到当前目标。 */
@Composable
private fun AnnotationTagRow(
    tag: AnnotationUiTag,
    selected: Boolean,
    enabled: Boolean,
    onToggled: (tagId: String, selected: Boolean) -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Checkbox(
            checked = selected,
            onCheckedChange = { onToggled(tag.id, it) },
            enabled = enabled,
        )
        Text(tag.name, modifier = Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
        tag.color?.let { Text(it, style = MaterialTheme.typography.labelSmall) }
    }
}

/** 新建标签输入行。 */
@Composable
private fun AnnotationTagCreator(
    name: String,
    enabled: Boolean,
    onNameChange: (String) -> Unit,
    onCreate: () -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        OutlinedTextField(
            value = name,
            onValueChange = onNameChange,
            modifier = Modifier.weight(1f),
            label = { Text(stringResource(R.string.annotation_new_tag)) },
            singleLine = true,
        )
        TextButton(
            enabled = name.isNotBlank() && enabled,
            onClick = onCreate,
        ) {
            Text(stringResource(R.string.action_create))
        }
    }
}

/** 命名实体注册区块。 */
@Composable
private fun AnnotationNameSection(
    state: AnnotationCoordinatorState,
    onNameChanged: (String) -> Unit,
    onRegisterName: () -> Unit,
) {
    HorizontalDivider()
    Text(stringResource(R.string.annotation_register_name), style = MaterialTheme.typography.titleMedium)
    OutlinedTextField(
        value = state.nameDraft,
        onValueChange = onNameChanged,
        modifier = Modifier.fillMaxWidth(),
        label = { Text(stringResource(R.string.annotation_name_hint)) },
        singleLine = true,
    )
    Button(
        onClick = onRegisterName,
        enabled = state.nameDraft.isNotBlank() && !state.isSaving,
        modifier = Modifier.padding(top = 4.dp),
    ) {
        Text(stringResource(R.string.action_create))
    }
}

/** 链接搜索输入区块。 */
@Composable
private fun AnnotationLinkSearchField(
    state: AnnotationCoordinatorState,
    onSearchChanged: (String) -> Unit,
) {
    HorizontalDivider()
    Text(stringResource(R.string.annotation_links), style = MaterialTheme.typography.titleMedium)
    OutlinedTextField(
        value = state.linkSearchQuery,
        onValueChange = onSearchChanged,
        modifier = Modifier.fillMaxWidth(),
        label = { Text(stringResource(R.string.annotation_search_links_hint)) },
        singleLine = true,
    )
}

/** 链接搜索结果行。 */
@Composable
private fun AnnotationLinkSearchRow(
    target: AnnotationSearchTarget,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    TextButton(
        onClick = onClick,
        enabled = enabled,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(modifier = Modifier.fillMaxWidth()) {
            Text(target.title, style = MaterialTheme.typography.bodyMedium)
            Text(target.subtitle, style = MaterialTheme.typography.bodySmall)
        }
    }
}

/** 出链区块标题与空态。 */
@Composable
private fun AnnotationOutgoingLinksHeader(empty: Boolean) {
    Text(stringResource(R.string.annotation_outgoing), style = MaterialTheme.typography.titleSmall)
    if (empty) {
        Text(stringResource(R.string.annotation_no_links), style = MaterialTheme.typography.bodySmall)
    }
}

/** 出链行 — 可删除。 */
@Composable
private fun AnnotationOutgoingLinkRow(
    link: AnnotationUiLink,
    enabled: Boolean,
    onDelete: () -> Unit,
) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(link.label, modifier = Modifier.weight(1f), style = MaterialTheme.typography.bodySmall)
        TextButton(onClick = onDelete, enabled = enabled) {
            Text(stringResource(R.string.annotation_remove_link))
        }
    }
}

/** 反链区块标题与空态。 */
@Composable
private fun AnnotationBacklinksHeader(empty: Boolean) {
    HorizontalDivider()
    Text(stringResource(R.string.annotation_backlinks), style = MaterialTheme.typography.titleSmall)
    if (empty) {
        Text(stringResource(R.string.annotation_no_backlinks), style = MaterialTheme.typography.bodySmall)
    }
}

/** 反链行。 */
@Composable
private fun AnnotationBacklinkRow(link: AnnotationUiLink) {
    Text(link.label, style = MaterialTheme.typography.bodySmall)
}
