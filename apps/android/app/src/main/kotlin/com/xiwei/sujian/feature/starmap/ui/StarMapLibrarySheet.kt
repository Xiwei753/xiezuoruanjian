package com.xiwei.sujian.feature.starmap.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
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
import com.xiwei.sujian.core.interop.common.BridgeResult
import com.xiwei.sujian.feature.starmap.data.StarMapRepository
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

private const val GLOBAL_LIBRARY_SCOPE_JSON = "{\"kind\":\"global\"}"
private const val LIBRARY_JSON_ASSET_ID = "assetId"
private const val CORE_NOT_LOADED_MESSAGE = "Core 尚未加载" // i18n-exempt

/** 素材库中的一个可插入目标；本体 ID 与画布实例 ID 不混用。 */
internal data class StarMapLibraryTarget(
    val kind: String,
    val assetId: String,
    val title: String,
    val entryId: String = "",
    val parentFolderId: String? = null,
    val scopeJson: String = GLOBAL_LIBRARY_SCOPE_JSON,
    val scopeKind: String = "global",
    val projectId: String? = null,
    val targetKind: String = kind,
) {
    val isStarmap: Boolean get() = isStarMapLibraryKind(kind)

    /** Core 只接受原始 target.kind；UI 展示使用归一化后的 [kind]。 */
    fun targetJson(): String =
        JSONObject()
            .put("kind", targetKind.ifBlank { if (isStarmap) "starMap" else "node" })
            .put(LIBRARY_JSON_ASSET_ID, assetId)
            .toString()
}

/** 素材库对宿主的回调集合；宽屏常驻栏和窄屏抽屉共用，避免两处各传一份回调。 */
internal data class StarMapLibraryActions(
    val onOpen: (StarMapLibraryTarget) -> Unit,
    val onInsert: (StarMapLibraryTarget) -> Unit,
    val onOpenReference: (starmapId: String, instanceId: String, kind: String, assetId: String) -> Unit,
)

internal data class StarMapLibraryFolder(
    val folderId: String,
    val parentFolderId: String?,
    val name: String,
    val scopeJson: String,
)

internal data class StarMapLibraryList(
    val entries: List<StarMapLibraryTarget> = emptyList(),
    val folders: List<StarMapLibraryFolder> = emptyList(),
    val error: String? = null,
)

private data class StarMapLibraryReference(
    val targetKind: String,
    val assetId: String,
    val projectId: String?,
    val starmapId: String,
    val instanceId: String,
)

private data class FolderDialogTarget(
    val scopeJson: String,
    val parentFolderId: String?,
)

private data class FolderMoveRequest(
    val entry: StarMapLibraryTarget,
    val folders: List<StarMapLibraryFolder>,
)

private data class FolderPickerOption(
    val folder: StarMapLibraryFolder,
    val depth: Int,
)

private data class ReferencesDialogState(
    val title: String,
    val references: List<StarMapLibraryReference>,
)

private data class LibraryRowActions(
    val onOpen: (StarMapLibraryTarget) -> Unit,
    val onInsert: (StarMapLibraryTarget) -> Unit,
    val onCopy: (StarMapLibraryTarget) -> Unit,
    val onMoveOwnership: ((StarMapLibraryTarget) -> Unit)?,
    val onMoveToFolder: (StarMapLibraryTarget) -> Unit,
    val onShowReferences: (StarMapLibraryTarget) -> Unit,
    val onCreateSubfolder: (StarMapLibraryFolder) -> Unit,
)

internal fun isStarMapLibraryKind(kind: String): Boolean = kind.equals("starmap", ignoreCase = true)

/**
 * 星图素材库抽屉（#1037）。
 *
 * 全局库和当前作品库同时展示；文件夹按 Core 的 parentFolderId 递归展开。
 * 单击打开素材本体，插入、复制、移动归属与引用位置都在素材菜单中完成，
 * Android 端不保存任何素材本体或归属状态。
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun StarMapLibrarySheet(
    repository: StarMapRepository,
    projectId: String?,
    onDismiss: () -> Unit,
    actions: StarMapLibraryActions,
) {
    ModalBottomSheet(onDismissRequest = onDismiss) {
        StarMapLibraryPanel(
            repository = repository,
            projectId = projectId,
            actions = actions,
            modifier = Modifier.fillMaxWidth(),
            contentPadding = PaddingValues(start = 20.dp, end = 20.dp, bottom = 24.dp),
        )
    }
}

@Suppress("LongMethod", "CyclomaticComplexMethod", "CognitiveComplexMethod")
@Composable
private fun StarMapLibraryPanel(
    repository: StarMapRepository,
    projectId: String?,
    actions: StarMapLibraryActions,
    modifier: Modifier,
    contentPadding: PaddingValues,
) {
    val projectScope =
        projectId?.takeIf { it.isNotBlank() }
            ?.let { "{\"kind\":\"project\",\"projectId\":${JSONObject.quote(it)}}" }
    val coroutineScope = rememberCoroutineScope()
    var reloadToken by remember { mutableIntStateOf(0) }
    var globalLibrary by remember { mutableStateOf(StarMapLibraryList()) }
    var projectLibrary by remember { mutableStateOf(StarMapLibraryList()) }
    var expandedFolders by remember { mutableStateOf<Set<String>>(emptySet()) }
    var folderDialog by remember { mutableStateOf<FolderDialogTarget?>(null) }
    var folderName by remember { mutableStateOf("") }
    var folderMoveRequest by remember { mutableStateOf<FolderMoveRequest?>(null) }
    var referencesDialog by remember { mutableStateOf<ReferencesDialogState?>(null) }
    var actionError by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(repository, projectScope, reloadToken) {
        globalLibrary = loadLibrary(repository, GLOBAL_LIBRARY_SCOPE_JSON)
        projectLibrary = projectScope?.let { loadLibrary(repository, it) } ?: StarMapLibraryList()
    }

    fun runLibraryAction(action: suspend () -> BridgeResult<*>) {
        coroutineScope.launch {
            actionError = null
            when (val result = withContext(Dispatchers.IO) { action() }) {
                is BridgeResult.Success -> reloadToken++
                is BridgeResult.Error -> actionError = result.message.ifBlank { result.code ?: "操作失败" } // i18n-exempt
                BridgeResult.NotLoaded -> actionError = CORE_NOT_LOADED_MESSAGE
            }
        }
    }

    fun showReferences(target: StarMapLibraryTarget) {
        coroutineScope.launch {
            actionError = null
            when (
                val result =
                    withContext(Dispatchers.IO) {
                        repository.listStarmapAssetReferencesJson(target.targetJson())
                    }
            ) {
                is BridgeResult.Success -> {
                    try {
                        referencesDialog =
                            ReferencesDialogState(
                                title = target.title,
                                references = parseReferences(result.data, target),
                            )
                    } catch (e: Exception) {
                        actionError = e.message ?: "引用位置解析失败" // i18n-exempt
                    }
                }
                is BridgeResult.Error ->
                    actionError = result.message.ifBlank { result.code ?: "读取引用位置失败" } // i18n-exempt
                BridgeResult.NotLoaded -> actionError = CORE_NOT_LOADED_MESSAGE
            }
        }
    }

    fun moveEntry(
        target: StarMapLibraryTarget,
        scopeJson: String,
        parentFolderId: String?,
    ) {
        if (target.entryId.isBlank()) {
            actionError = "素材记录缺少 entryId" // i18n-exempt
            return
        }
        if (parentFolderId != null) {
            expandedFolders = expandedFolders + parentFolderId
        }
        runLibraryAction {
            repository.moveStarmapLibraryEntry(target.entryId, scopeJson, parentFolderId)
        }
    }

    fun createFolder(
        scopeJson: String,
        parentFolderId: String?,
        name: String,
    ) {
        if (parentFolderId != null) {
            expandedFolders = expandedFolders + parentFolderId
        }
        runLibraryAction {
            repository.createStarmapLibraryFolder(scopeJson, parentFolderId, name)
        }
    }

    val openEntry: (StarMapLibraryTarget) -> Unit = { target ->
        if (target.isStarmap) {
            actions.onOpen(target)
        } else {
            // 节点素材没有独立画布；单击先展示它在哪些画布中有实例。
            showReferences(target)
        }
    }
    val toggleFolder: (String) -> Unit = { folderId ->
        expandedFolders =
            if (folderId in expandedFolders) {
                expandedFolders - folderId
            } else {
                expandedFolders + folderId
            }
    }
    val copyEntry: (StarMapLibraryTarget) -> Unit = { target ->
        runLibraryAction {
            repository.copyStarmapLibraryAsset(target.targetJson(), target.scopeJson, null)
        }
    }

    fun libraryFoldersFor(target: StarMapLibraryTarget): List<StarMapLibraryFolder> =
        if (target.scopeKind == "project") projectLibrary.folders else globalLibrary.folders
    val moveToFolder: (StarMapLibraryTarget) -> Unit = { target ->
        folderMoveRequest = FolderMoveRequest(target, libraryFoldersFor(target))
    }

    LazyColumn(
        modifier = modifier,
        contentPadding = contentPadding,
    ) {
        item {
            Text(
                text = stringResource(R.string.starmap_library_title),
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = stringResource(R.string.starmap_library_hint),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(top = 4.dp, bottom = 8.dp),
            )
        }
        actionError?.let { message ->
            item {
                Text(
                    text = message,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.padding(vertical = 6.dp),
                )
            }
        }
        item {
            LibrarySectionHeader(
                title = stringResource(R.string.starmap_library_global_title),
                onCreateFolder = {
                    folderDialog = FolderDialogTarget(GLOBAL_LIBRARY_SCOPE_JSON, null)
                    folderName = ""
                },
            )
        }
        libraryItemRows(
            library = globalLibrary,
            expandedFolderIds = expandedFolders,
            onToggleFolder = toggleFolder,
            actions =
                LibraryRowActions(
                    onOpen = openEntry,
                    onInsert = actions.onInsert,
                    onCopy = copyEntry,
                    onMoveOwnership =
                        projectScope?.let { otherScope ->
                            { target -> moveEntry(target, otherScope, null) }
                        },
                    onMoveToFolder = moveToFolder,
                    onShowReferences = ::showReferences,
                    onCreateSubfolder = { folder ->
                        folderDialog = FolderDialogTarget(folder.scopeJson, folder.folderId)
                        folderName = ""
                    },
                ),
        )
        item {
            HorizontalDivider(Modifier.padding(vertical = 8.dp))
            LibrarySectionHeader(
                title = stringResource(R.string.starmap_library_project_title),
                onCreateFolder =
                    projectScope?.let {
                        {
                            folderDialog = FolderDialogTarget(it, null)
                            folderName = ""
                        }
                    },
            )
            if (projectScope == null) {
                Text(
                    text = stringResource(R.string.starmap_library_no_project_hint),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(vertical = 8.dp),
                )
            }
        }
        libraryItemRows(
            library = projectLibrary,
            expandedFolderIds = expandedFolders,
            onToggleFolder = toggleFolder,
            actions =
                LibraryRowActions(
                    onOpen = openEntry,
                    onInsert = actions.onInsert,
                    onCopy = copyEntry,
                    onMoveOwnership = { target -> moveEntry(target, GLOBAL_LIBRARY_SCOPE_JSON, null) },
                    onMoveToFolder = moveToFolder,
                    onShowReferences = ::showReferences,
                    onCreateSubfolder = { folder ->
                        folderDialog = FolderDialogTarget(folder.scopeJson, folder.folderId)
                        folderName = ""
                    },
                ),
        )
    }

    folderDialog?.let { request ->
        AlertDialog(
            onDismissRequest = { folderDialog = null },
            title = {
                Text(
                    stringResource(
                        if (request.parentFolderId == null) {
                            R.string.starmap_library_new_folder
                        } else {
                            R.string.starmap_library_new_subfolder
                        },
                    ),
                )
            },
            text = {
                OutlinedTextField(
                    value = folderName,
                    onValueChange = { folderName = it },
                    singleLine = true,
                    label = { Text(stringResource(R.string.starmap_library_folder_name)) },
                )
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        val name = folderName.trim()
                        if (name.isNotEmpty()) {
                            createFolder(request.scopeJson, request.parentFolderId, name)
                        }
                        folderDialog = null
                    },
                    enabled = folderName.isNotBlank(),
                ) { Text(stringResource(R.string.action_create)) }
            },
            dismissButton = {
                TextButton(onClick = { folderDialog = null }) { Text(stringResource(R.string.action_cancel)) }
            },
        )
    }

    folderMoveRequest?.let { request ->
        val options = remember(request.folders) { flattenFolders(request.folders) }
        AlertDialog(
            onDismissRequest = { folderMoveRequest = null },
            title = { Text(stringResource(R.string.starmap_library_move_to_folder, request.entry.title)) },
            text = {
                LazyColumn(modifier = Modifier.heightIn(max = 360.dp)) {
                    item {
                        FolderPickerRow(
                            label = stringResource(R.string.starmap_library_root),
                            depth = 0,
                            selected = request.entry.parentFolderId == null,
                            onClick = {
                                moveEntry(request.entry, request.entry.scopeJson, null)
                                folderMoveRequest = null
                            },
                        )
                    }
                    items(options.size, key = { options[it].folder.folderId }) { index ->
                        val option = options[index]
                        FolderPickerRow(
                            label = option.folder.name,
                            depth = option.depth + 1,
                            selected = request.entry.parentFolderId == option.folder.folderId,
                            onClick = {
                                moveEntry(request.entry, request.entry.scopeJson, option.folder.folderId)
                                folderMoveRequest = null
                            },
                        )
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { folderMoveRequest = null }) { Text(stringResource(R.string.action_cancel)) }
            },
        )
    }

    referencesDialog?.let { state ->
        AlertDialog(
            onDismissRequest = { referencesDialog = null },
            title = { Text(stringResource(R.string.starmap_library_reference_title, state.title)) },
            text = {
                if (state.references.isEmpty()) {
                    Text(
                        text = stringResource(R.string.starmap_library_no_reference),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                } else {
                    LazyColumn(modifier = Modifier.heightIn(max = 360.dp)) {
                        items(state.references.size, key = { index ->
                            val reference = state.references[index]
                            "${reference.starmapId}:${reference.instanceId}"
                        }) { index ->
                            val reference = state.references[index]
                            Column(
                                modifier =
                                    Modifier
                                        .fillMaxWidth()
                                        .clickable {
                                            actions.onOpenReference(
                                                reference.starmapId,
                                                reference.instanceId,
                                                reference.targetKind,
                                                reference.assetId,
                                            )
                                            referencesDialog = null
                                        }
                                        .padding(vertical = 8.dp),
                            ) {
                                Text(
                                    text =
                                        if (reference.projectId == null) {
                                            stringResource(R.string.starmap_library_scope_global)
                                        } else {
                                            stringResource(
                                                R.string.starmap_library_scope_project,
                                                reference.projectId,
                                            )
                                        },
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                                Text(
                                    text =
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
                                        },
                                    style = MaterialTheme.typography.bodyMedium,
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { referencesDialog = null }) { Text(stringResource(R.string.action_close)) }
            },
        )
    }
}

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

@Suppress("LongMethod")
private fun LazyListScope.libraryItemRows(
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
private fun LibrarySectionHeader(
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

private suspend fun loadLibrary(
    repository: StarMapRepository,
    scopeJson: String,
): StarMapLibraryList =
    withContext(Dispatchers.IO) {
        when (val result = repository.listStarmapLibraryJson(scopeJson)) {
            is BridgeResult.Success -> parseLibrary(result.data, scopeJson)
            is BridgeResult.Error -> StarMapLibraryList(error = result.message)
            BridgeResult.NotLoaded -> StarMapLibraryList(error = CORE_NOT_LOADED_MESSAGE)
        }
    }

private fun parseLibrary(
    json: String,
    fallbackScopeJson: String,
): StarMapLibraryList {
    return try {
        val root = JSONObject(json)
        val entries =
            root.optJSONArray("entries")
                ?: return StarMapLibraryList(error = "素材库数据缺少 entries") // i18n-exempt
        val folders = root.optJSONArray("folders") ?: JSONArray()
        StarMapLibraryList(
            entries = parseLibraryEntries(entries, fallbackScopeJson),
            folders = parseLibraryFolders(folders, fallbackScopeJson),
        )
    } catch (e: Exception) {
        StarMapLibraryList(error = e.message ?: "素材库解析失败") // i18n-exempt
    }
}

/** 解析一条素材记录；缺少 entry/target 或 kind/assetId 的记录直接跳过。 */
private fun parseLibraryEntry(
    view: JSONObject,
    fallbackScopeJson: String,
): StarMapLibraryTarget? {
    val entry = view.optJSONObject("entry") ?: return null
    val target = entry.optJSONObject("target") ?: return null
    val targetKind = target.optString("kind")
    val assetId = target.optString(LIBRARY_JSON_ASSET_ID)
    if (targetKind.isBlank() || assetId.isBlank()) return null
    val scope = entry.optJSONObject("scope")
    return StarMapLibraryTarget(
        kind = if (isStarMapLibraryKind(targetKind)) "starmap" else "node",
        assetId = assetId,
        title = view.optString("title").ifBlank { assetId },
        entryId = entry.optString("entryId"),
        parentFolderId = entry.optionalString("parentFolderId"),
        scopeJson = scope?.toString() ?: fallbackScopeJson,
        scopeKind = scope?.optionalString("kind") ?: "global",
        projectId = scope?.optionalString("projectId"),
        targetKind = targetKind,
    )
}

private fun parseLibraryEntries(
    entries: JSONArray,
    fallbackScopeJson: String,
): List<StarMapLibraryTarget> {
    val targets = ArrayList<StarMapLibraryTarget>(entries.length())
    for (index in 0 until entries.length()) {
        val view = entries.optJSONObject(index) ?: continue
        val target = parseLibraryEntry(view, fallbackScopeJson)
        if (target != null) {
            targets += target
        }
    }
    return targets
}

private fun parseLibraryFolders(
    folders: JSONArray,
    fallbackScopeJson: String,
): List<StarMapLibraryFolder> {
    val libraryFolders = ArrayList<StarMapLibraryFolder>(folders.length())
    for (index in 0 until folders.length()) {
        val folder = folders.optJSONObject(index) ?: continue
        val folderId = folder.optString("folderId")
        if (folderId.isBlank()) continue
        val folderName = folder.optString("name").ifBlank { "文件夹" } // i18n-exempt
        libraryFolders +=
            StarMapLibraryFolder(
                folderId = folderId,
                parentFolderId = folder.optionalString("parentFolderId"),
                name = folderName,
                scopeJson = folder.optJSONObject("scope")?.toString() ?: fallbackScopeJson,
            )
    }
    return libraryFolders
}

private fun parseReferences(
    json: String,
    fallback: StarMapLibraryTarget,
): List<StarMapLibraryReference> {
    val root = JSONArray(json)
    val references = ArrayList<StarMapLibraryReference>(root.length())
    for (index in 0 until root.length()) {
        val item = root.optJSONObject(index) ?: continue
        val starmapId = item.optString("starmapId")
        if (starmapId.isBlank()) continue
        val target = item.optJSONObject("target")
        references +=
            StarMapLibraryReference(
                targetKind = target?.optionalString("kind") ?: fallback.targetKind,
                assetId = target?.optionalString(LIBRARY_JSON_ASSET_ID) ?: fallback.assetId,
                projectId = item.optionalString("projectId"),
                starmapId = starmapId,
                instanceId = item.optString("instanceId"),
            )
    }
    return references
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

private fun JSONObject.optionalString(key: String): String? =
    if (!has(key) || isNull(key)) null else optString(key).takeIf { it.isNotBlank() }

/** 宽屏常驻左栏：全局库与当前作品库并列，与窄屏抽屉共享同一份 Core 数据。 */
@Composable
internal fun StarMapLibraryPane(
    repository: StarMapRepository,
    projectId: String?,
    actions: StarMapLibraryActions,
) {
    StarMapLibraryPanel(
        repository = repository,
        projectId = projectId,
        actions = actions,
        modifier =
            Modifier
                .width(248.dp)
                .fillMaxHeight()
                .background(MaterialTheme.colorScheme.surfaceContainerLow),
        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 12.dp),
    )
}
