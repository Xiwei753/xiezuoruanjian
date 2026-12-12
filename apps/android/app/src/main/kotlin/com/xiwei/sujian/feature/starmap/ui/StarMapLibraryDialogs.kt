package com.xiwei.sujian.feature.starmap.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.xiwei.sujian.R

private data class FolderPickerOption(
    val folder: StarMapLibraryFolder,
    val depth: Int,
)

@Composable
private fun FolderPickerRow(
    label: String,
    depth: Int,
    selected: Boolean,
    onClick: () -> Unit,
) {
    Row(
        modifier =
            Modifier
                .fillMaxWidth()
                .clickable(onClick = onClick)
                .padding(start = (depth * 16).dp, top = 10.dp, bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
            color =
                if (selected) {
                    MaterialTheme.colorScheme.primary
                } else {
                    MaterialTheme.colorScheme.onSurface
                },
            modifier = Modifier.weight(1f),
        )
        if (selected) {
            Text(
                text = stringResource(R.string.starmap_library_current),
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.primary,
            )
        }
    }
}

/**
 * 新建文件夹 / 子文件夹对话框；名称只在确认时 trim 后提交，空名不创建。
 */
@Composable
internal fun StarMapLibraryFolderDialog(
    isSubfolder: Boolean,
    name: String,
    onNameChange: (String) -> Unit,
    onDismiss: () -> Unit,
    onCreate: (String) -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Text(
                stringResource(
                    if (isSubfolder) {
                        R.string.starmap_library_new_subfolder
                    } else {
                        R.string.starmap_library_new_folder
                    },
                ),
            )
        },
        text = {
            OutlinedTextField(
                value = name,
                onValueChange = onNameChange,
                singleLine = true,
                label = { Text(stringResource(R.string.starmap_library_folder_name)) },
            )
        },
        confirmButton = {
            TextButton(
                onClick = {
                    val trimmed = name.trim()
                    if (trimmed.isNotEmpty()) {
                        onCreate(trimmed)
                    }
                    onDismiss()
                },
                enabled = name.isNotBlank(),
            ) { Text(stringResource(R.string.action_create)) }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) }
        },
    )
}

/** 把素材移动到目标文件夹（null = 根层）；候选文件夹按 Core 的 parentFolderId 展平。 */
@Composable
internal fun StarMapLibraryMoveToFolderDialog(
    entryTitle: String,
    currentParentFolderId: String?,
    folders: List<StarMapLibraryFolder>,
    onDismiss: () -> Unit,
    onMove: (parentFolderId: String?) -> Unit,
) {
    val options = remember(folders) { flattenFolders(folders) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.starmap_library_move_to_folder, entryTitle)) },
        text = {
            LazyColumn(modifier = Modifier.heightIn(max = 360.dp)) {
                item {
                    FolderPickerRow(
                        label = stringResource(R.string.starmap_library_root),
                        depth = 0,
                        selected = currentParentFolderId == null,
                        onClick = {
                            onMove(null)
                            onDismiss()
                        },
                    )
                }
                items(options.size, key = { options[it].folder.folderId }) { index ->
                    val option = options[index]
                    FolderPickerRow(
                        label = option.folder.name,
                        depth = option.depth + 1,
                        selected = currentParentFolderId == option.folder.folderId,
                        onClick = {
                            onMove(option.folder.folderId)
                            onDismiss()
                        },
                    )
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) }
        },
    )
}

/** 素材实例在哪些星图里被引用；点击一行跳回对应宿主画布。 */
@Composable
internal fun StarMapLibraryReferencesDialog(
    title: String,
    references: List<StarMapLibraryReference>,
    onDismiss: () -> Unit,
    onOpenReference: (StarMapLibraryReference) -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.starmap_library_reference_title, title)) },
        text = {
            if (references.isEmpty()) {
                Text(
                    text = stringResource(R.string.starmap_library_no_reference),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            } else {
                StarMapLibraryReferenceList(references = references, onOpenReference = onOpenReference)
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_close)) }
        },
    )
}

@Composable
private fun StarMapLibraryReferenceList(
    references: List<StarMapLibraryReference>,
    onOpenReference: (StarMapLibraryReference) -> Unit,
) {
    LazyColumn(modifier = Modifier.heightIn(max = 360.dp)) {
        items(references.size, key = { index ->
            val reference = references[index]
            "${reference.starmapId}:${reference.instanceId}"
        }) { index ->
            val reference = references[index]
            StarMapLibraryReferenceRow(reference = reference, onClick = { onOpenReference(reference) })
        }
    }
}

@Composable
private fun StarMapLibraryReferenceRow(
    reference: StarMapLibraryReference,
    onClick: () -> Unit,
) {
    Column(
        modifier =
            Modifier
                .fillMaxWidth()
                .clickable(onClick = onClick)
                .padding(vertical = 8.dp),
    ) {
        Text(
            text = referenceScopeLabel(reference),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Text(
            text = referenceLocationLabel(reference),
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** 实例所属作用域：全局库或某个作品库。 */
@Composable
private fun referenceScopeLabel(reference: StarMapLibraryReference): String =
    if (reference.projectId == null) {
        stringResource(R.string.starmap_library_scope_global)
    } else {
        stringResource(R.string.starmap_library_scope_project, reference.projectId)
    }

/** 实例在宿主星图中的位置描述（星图嵌入或节点实例）。 */
@Composable
private fun referenceLocationLabel(reference: StarMapLibraryReference): String =
    if (isStarMapLibraryKind(reference.targetKind)) {
        "${stringResource(
            R.string.starmap_library_scope_starmap_embed,
            reference.starmapId,
            reference.instanceId,
        )}"
    } else {
        "${stringResource(
            R.string.starmap_library_scope_starmap_node,
            reference.starmapId,
            reference.instanceId,
        )}"
    }

private fun flattenFolders(folders: List<StarMapLibraryFolder>): List<FolderPickerOption> {
    val folderIds = folders.mapTo(mutableSetOf()) { it.folderId }
    val foldersByParent = folders.groupBy { folder -> folder.parentFolderId?.takeIf { it in folderIds } }
    val visited = mutableSetOf<String>()
    val options = mutableListOf<FolderPickerOption>()

    fun addLevel(
        parentFolderId: String?,
        depth: Int,
    ) {
        foldersByParent[parentFolderId].orEmpty().forEach { folder ->
            if (!visited.add(folder.folderId)) return@forEach
            options += FolderPickerOption(folder, depth)
            addLevel(folder.folderId, depth + 1)
        }
    }

    addLevel(null, 0)
    folders
        .filterNot { it.folderId in visited }
        .forEach { folder ->
            if (visited.add(folder.folderId)) {
                options += FolderPickerOption(folder, 0)
            }
        }
    return options
}
