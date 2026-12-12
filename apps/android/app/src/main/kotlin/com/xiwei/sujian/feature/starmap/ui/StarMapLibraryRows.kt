package com.xiwei.sujian.feature.starmap.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.xiwei.sujian.R
import com.xiwei.sujian.core.designsystem.component.SujianOverflowMenu
import com.xiwei.sujian.core.designsystem.component.SujianOverflowMenuItem

internal data class LibraryRowActions(
    val onOpen: (StarMapLibraryTarget) -> Unit,
    val onInsert: (StarMapLibraryTarget) -> Unit,
    val onCopy: (StarMapLibraryTarget) -> Unit,
    val onMoveOwnership: ((StarMapLibraryTarget) -> Unit)?,
    val onMoveToFolder: (StarMapLibraryTarget) -> Unit,
    val onShowReferences: (StarMapLibraryTarget) -> Unit,
    val onCreateSubfolder: (StarMapLibraryFolder) -> Unit,
)

@Suppress("LongMethod")
internal fun LazyListScope.libraryItemRows(
    library: StarMapLibraryList,
    expandedFolderIds: Set<String>,
    onToggleFolder: (String) -> Unit,
    actions: LibraryRowActions,
) {
    if (library.error != null) {
        item {
            Text(
                text = library.error,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.error,
                modifier = Modifier.padding(vertical = 6.dp),
            )
        }
        return
    }
    if (library.entries.isEmpty() && library.folders.isEmpty()) {
        item {
            Text(
                text = stringResource(R.string.starmap_library_empty),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(vertical = 6.dp),
            )
        }
        return
    }

    val folderIds = library.folders.mapTo(mutableSetOf()) { it.folderId }
    val foldersByParent =
        library.folders.groupBy { folder -> folder.parentFolderId?.takeIf { it in folderIds } }
    val entriesByParent =
        library.entries.groupBy { entry -> entry.parentFolderId?.takeIf { it in folderIds } }
    val visitedFolders = mutableSetOf<String>()

    fun addLevel(
        parentFolderId: String?,
        depth: Int,
    ) {
        foldersByParent[parentFolderId].orEmpty().forEach { folder ->
            if (!visitedFolders.add(folder.folderId)) return@forEach
            val hasChildren =
                foldersByParent[folder.folderId].orEmpty().isNotEmpty() ||
                    entriesByParent[folder.folderId].orEmpty().isNotEmpty()
            item(key = "folder:${folder.folderId}") {
                LibraryFolderRow(
                    folder = folder,
                    depth = depth,
                    expanded = folder.folderId in expandedFolderIds,
                    hasChildren = hasChildren,
                    onToggle = { onToggleFolder(folder.folderId) },
                    actions = actions,
                )
            }
            if (folder.folderId in expandedFolderIds) {
                addLevel(folder.folderId, depth + 1)
            }
        }
        entriesByParent[parentFolderId].orEmpty().forEach { entry ->
            item(key = "entry:${entry.entryId.ifBlank { "${entry.kind}:${entry.assetId}:$depth" }}") {
                LibraryEntryRow(entry = entry, depth = depth, actions = actions)
            }
        }
    }

    addLevel(null, 0)

    // 目录数据异常（父文件夹缺失/成环）时仍把未显示素材落到根层，避免素材消失。
    library.folders
        .filterNot { it.folderId in visitedFolders }
        .forEach { folder ->
            if (!visitedFolders.add(folder.folderId)) return@forEach
            item(key = "folder:${folder.folderId}") {
                LibraryFolderRow(
                    folder = folder,
                    depth = 0,
                    expanded = false,
                    hasChildren = false,
                    onToggle = { onToggleFolder(folder.folderId) },
                    actions = actions,
                )
            }
        }
}

@Composable
private fun LibraryFolderRow(
    folder: StarMapLibraryFolder,
    depth: Int,
    expanded: Boolean,
    hasChildren: Boolean,
    onToggle: () -> Unit,
    actions: LibraryRowActions,
) {
    var menuExpanded by remember(folder.folderId) { mutableStateOf(false) }
    Row(
        modifier =
            Modifier
                .fillMaxWidth()
                .heightIn(min = 44.dp)
                .clickable(enabled = hasChildren, onClick = onToggle)
                .padding(start = (4 + depth * 16).dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text(
            text =
                if (!hasChildren) {
                    "·"
                } else if (expanded) {
                    "▾"
                } else {
                    "▸"
                },
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.width(18.dp),
        )
        Text(
            text = stringResource(R.string.starmap_library_folder_suffix),
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Text(
            text = folder.name,
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        SujianOverflowMenu(
            expanded = menuExpanded,
            onExpandedChange = { menuExpanded = it },
            contentDescription = stringResource(R.string.starmap_library_folder_actions),
        ) {
            SujianOverflowMenuItem(
                text = stringResource(R.string.starmap_library_new_subfolder),
                onClick = {
                    menuExpanded = false
                    actions.onCreateSubfolder(folder)
                },
            )
        }
    }
}

@Composable
private fun LibraryEntryRow(
    entry: StarMapLibraryTarget,
    depth: Int,
    actions: LibraryRowActions,
) {
    Row(
        modifier =
            Modifier
                .fillMaxWidth()
                .heightIn(min = 44.dp)
                .clickable { actions.onOpen(entry) }
                .padding(start = (4 + depth * 16).dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text(
            text =
                if (entry.isStarmap) {
                    stringResource(R.string.starmap_library_graph_suffix)
                } else {
                    stringResource(R.string.starmap_library_point_suffix)
                },
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.width(18.dp),
        )
        Text(
            text = entry.title,
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        LibraryEntryActionsMenu(entry, actions)
    }
}

@Composable
private fun LibraryEntryActionsMenu(
    entry: StarMapLibraryTarget,
    actions: LibraryRowActions,
) {
    var menuExpanded by remember(entry.entryId) { mutableStateOf(false) }
    SujianOverflowMenu(
        expanded = menuExpanded,
        onExpandedChange = { menuExpanded = it },
        contentDescription = stringResource(R.string.starmap_library_asset_actions),
    ) {
        SujianOverflowMenuItem(
            text = stringResource(R.string.starmap_library_insert_canvas),
            onClick = {
                menuExpanded = false
                actions.onInsert(entry)
            },
        )
        SujianOverflowMenuItem(
            text = stringResource(R.string.action_copy),
            onClick = {
                menuExpanded = false
                actions.onCopy(entry)
            },
        )
        actions.onMoveOwnership?.let { moveOwnership ->
            SujianOverflowMenuItem(
                text =
                    if (entry.scopeKind == "project") {
                        stringResource(R.string.starmap_library_move_global)
                    } else {
                        stringResource(R.string.starmap_library_move_project)
                    },
                onClick = {
                    menuExpanded = false
                    moveOwnership(entry)
                },
            )
        }
        SujianOverflowMenuItem(
            text = stringResource(R.string.starmap_library_move_folder),
            onClick = {
                menuExpanded = false
                actions.onMoveToFolder(entry)
            },
        )
        SujianOverflowMenuItem(
            text = stringResource(R.string.starmap_library_view_reference),
            onClick = {
                menuExpanded = false
                actions.onShowReferences(entry)
            },
        )
    }
}

@Composable
internal fun LibrarySectionHeader(
    title: String,
    onCreateFolder: (() -> Unit)?,
) {
    Row(
        modifier =
            Modifier
                .fillMaxWidth()
                .padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = title,
            style = MaterialTheme.typography.titleSmall,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.weight(1f),
        )
        if (onCreateFolder != null) {
            TextButton(onClick = onCreateFolder) { Text(stringResource(R.string.starmap_library_new_folder_plain)) }
        }
    }
}
