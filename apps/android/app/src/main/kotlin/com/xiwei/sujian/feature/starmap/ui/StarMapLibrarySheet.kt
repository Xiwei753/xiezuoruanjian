package com.xiwei.sujian.feature.starmap.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.xiwei.sujian.R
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

internal data class StarMapLibraryReference(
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

private data class ReferencesDialogState(
    val title: String,
    val references: List<StarMapLibraryReference>,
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
        StarMapLibraryFolderDialog(
            isSubfolder = request.parentFolderId != null,
            name = folderName,
            onNameChange = { folderName = it },
            onDismiss = { folderDialog = null },
            onCreate = { name -> createFolder(request.scopeJson, request.parentFolderId, name) },
        )
    }

    folderMoveRequest?.let { request ->
        StarMapLibraryMoveToFolderDialog(
            entryTitle = request.entry.title,
            currentParentFolderId = request.entry.parentFolderId,
            folders = request.folders,
            onDismiss = { folderMoveRequest = null },
            onMove = { parentFolderId -> moveEntry(request.entry, request.entry.scopeJson, parentFolderId) },
        )
    }

    referencesDialog?.let { state ->
        StarMapLibraryReferencesDialog(
            title = state.title,
            references = state.references,
            onDismiss = { referencesDialog = null },
            onOpenReference = { reference ->
                actions.onOpenReference(
                    reference.starmapId,
                    reference.instanceId,
                    reference.targetKind,
                    reference.assetId,
                )
                referencesDialog = null
            },
        )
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
