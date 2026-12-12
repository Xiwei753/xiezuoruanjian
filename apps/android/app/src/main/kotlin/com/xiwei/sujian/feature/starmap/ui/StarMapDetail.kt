package com.xiwei.sujian.feature.starmap.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.CircularProgressIndicator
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
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.xiwei.sujian.R
import com.xiwei.sujian.app.di.LocalSujianAppDependencies
import com.xiwei.sujian.core.interop.common.BridgeResult
import com.xiwei.sujian.feature.starmap.data.StarMapRepository
import com.xiwei.sujian.feature.starmap.data.model.StarMapData
import com.xiwei.sujian.feature.starmap.data.model.StarMapGraphNode
import com.xiwei.sujian.feature.starmap.data.model.StarMapSelectionTarget
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** 详情页的宿主依赖与对外回调；聚合后画布、素材库不再重复传同样几组参数。 */
internal data class StarMapDetailHost(
    val starmapId: String,
    val projectId: String?,
    val repository: StarMapRepository,
    val onOpenStarmap: (starmapId: String, projectId: String?) -> Unit,
    val onOpenReference: (starmapId: String, instanceId: String, kind: String, assetId: String) -> Unit,
)

/** 星图详情 — 加载 phased snapshot 后由 Canvas 绘制。 */
@Composable
internal fun StarMapDetailScreen(
    starmapId: String,
    projectId: String?,
    target: StarMapSelectionTarget?,
    onOpenStarmap: (starmapId: String, projectId: String?) -> Unit,
    onOpenReference: (starmapId: String, instanceId: String, kind: String, assetId: String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val repository = LocalSujianAppDependencies.current.starmapRepository
    var reloadToken by remember { mutableIntStateOf(0) }
    var state by remember(starmapId) { mutableStateOf<StarMapDetailState>(StarMapDetailState.Loading) }

    LaunchedEffect(repository, starmapId, reloadToken) {
        state = StarMapDetailState.Loading
        state = loadStarMapDetail(repository, starmapId)
    }

    when (val current = state) {
        StarMapDetailState.Loading ->
            Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator()
            }
        StarMapDetailState.Failed ->
            StarMapMessage(
                title = stringResource(id = R.string.starmap_load_failed),
                actionLabel = stringResource(id = R.string.search_retry),
                onAction = { reloadToken++ },
                modifier = modifier.fillMaxSize(),
            )
        is StarMapDetailState.Ready ->
            StarMapDetailContent(
                host = StarMapDetailHost(starmapId, projectId, repository, onOpenStarmap, onOpenReference),
                data = current.data,
                target = target,
                onReload = { reloadToken++ },
                onNodeUpdated = { updated ->
                    state = StarMapDetailState.Ready(current.data.withUpdatedNode(updated))
                },
                modifier = modifier,
            )
    }
}

/** 加载成功后的详情内容：宽屏固定素材栏，窄屏抽屉，两条路径共用同一份 Core 数据。 */
@Composable
private fun StarMapDetailContent(
    host: StarMapDetailHost,
    data: StarMapData,
    target: StarMapSelectionTarget?,
    onReload: () -> Unit,
    onNodeUpdated: (StarMapGraphNode) -> Unit,
    modifier: Modifier = Modifier,
) {
    val writingSession = rememberStarMapWritingSession(host.starmapId, host.projectId)
    val libraryScope = rememberCoroutineScope()
    var librarySheetOpen by remember { mutableStateOf(false) }
    val isWideLayout = LocalConfiguration.current.screenWidthDp >= 840
    val libraryActions =
        StarMapLibraryActions(
            onOpen = { libraryTarget ->
                if (libraryTarget.isStarmap) {
                    librarySheetOpen = false
                    host.onOpenStarmap(libraryTarget.assetId, libraryTarget.projectId ?: host.projectId)
                }
            },
            onInsert = { libraryTarget ->
                libraryScope.launch {
                    val inserted = insertLibraryTarget(host.repository, host.starmapId, libraryTarget)
                    if (inserted is BridgeResult.Success) {
                        librarySheetOpen = false
                        onReload()
                    }
                }
            },
            onOpenReference = host.onOpenReference,
        )

    Row(modifier = modifier.fillMaxSize()) {
        if (isWideLayout) {
            StarMapLibraryPane(
                repository = host.repository,
                projectId = host.projectId,
                actions = libraryActions,
            )
        }
        Box(modifier = Modifier.weight(1f).fillMaxHeight()) {
            StarMapCanvas(
                host = host,
                data = data,
                target = target,
                onNodeUpdated = { updated ->
                    // 只有真实写操作成功后才开启/延续星图计时；选择、平移、
                    // 捏合和误触都不会从画布手势层直接开始计时。
                    writingSession.start()
                    // Issue #984：保存后立即用 Core 返回的节点刷新当前画布。
                    onNodeUpdated(updated)
                },
                modifier = Modifier.fillMaxSize(),
            )
            if (!isWideLayout) {
                TextButton(
                    onClick = { librarySheetOpen = true },
                    modifier =
                        Modifier
                            .align(Alignment.BottomStart)
                            .padding(16.dp),
                ) {
                    Text(stringResource(R.string.starmap_library_title))
                }
            }
        }
    }
    if (librarySheetOpen) {
        StarMapLibrarySheet(
            repository = host.repository,
            projectId = host.projectId,
            onDismiss = { librarySheetOpen = false },
            actions = libraryActions,
        )
    }
}

private fun StarMapData.withUpdatedNode(updated: StarMapGraphNode): StarMapData =
    copy(
        graph =
            graph.copy(
                nodes = graph.nodes.map { node -> if (node.id == updated.id) updated else node },
            ),
    )

/** 把素材库条目插入当前星图；写操作统一走 IO 调度，返回值用于判断是否刷新。 */
private suspend fun insertLibraryTarget(
    repository: StarMapRepository,
    starmapId: String,
    target: StarMapLibraryTarget,
): BridgeResult<*> =
    withContext(Dispatchers.IO) {
        if (target.isStarmap) {
            repository.addStarmapReference(starmapId, target.assetId, 0f, 0f)
        } else {
            repository.addStarmapNodeReference(starmapId, target.assetId, 0f, 0f)
        }
    }

private sealed interface StarMapDetailState {
    data object Loading : StarMapDetailState

    data class Ready(val data: StarMapData) : StarMapDetailState

    data object Failed : StarMapDetailState
}

private suspend fun loadStarMapDetail(
    repository: StarMapRepository,
    starmapId: String,
): StarMapDetailState =
    withContext(Dispatchers.IO) {
        when (val result = repository.getStarmapPhasedSnapshot(starmapId)) {
            is BridgeResult.Success -> StarMapDetailState.Ready(result.data.data)
            is BridgeResult.Error, BridgeResult.NotLoaded -> StarMapDetailState.Failed
        }
    }
