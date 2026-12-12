package com.xiwei.sujian.feature.starmap.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.xiwei.sujian.R
import com.xiwei.sujian.app.di.LocalSujianAppDependencies
import com.xiwei.sujian.core.designsystem.component.SujianListItem
import com.xiwei.sujian.core.interop.common.BridgeResult
import com.xiwei.sujian.feature.starmap.data.StarMapRepository
import com.xiwei.sujian.feature.starmap.data.model.StarMapMeta
import com.xiwei.sujian.feature.starmap.data.model.StarMapSelectionTarget
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * 星图入口。
 *
 * - [starmapId] 为空时画星图列表，保留一级「星图」根页；
 * - 搜索结果带 starmapId 时画最小可用详情：节点按 Core position 绘制，
 *   连线端点由 target path 解析，嵌入按自身 position 绘制。
 *
 * 数据全部来自 [StarMapRepository]，不在 Android 端另建星图数据层。
 */
@Composable
fun StarMapScreen(
    starmapId: String?,
    projectId: String?,
    target: StarMapSelectionTarget?,
    onOpenStarmap: (starmapId: String, projectId: String?) -> Unit,
    modifier: Modifier = Modifier,
) {
    var referenceDestination by remember(starmapId, projectId, target) {
        mutableStateOf<StarMapReferenceDestination?>(null)
    }
    val onOpenReference: (String, String, String, String) -> Unit =
        { hostStarmapId, instanceId, kind, assetId ->
            if (isStarMapLibraryKind(kind)) {
                onOpenStarmap(assetId, null)
            } else {
                // 节点实例没有独立路由：保留宿主画布并把实例 ID 作为选择目标。
                referenceDestination =
                    StarMapReferenceDestination(
                        starmapId = hostStarmapId,
                        projectId = projectId,
                        target = StarMapSelectionTarget.Node(instanceId),
                        instanceId = instanceId,
                    )
            }
        }
    val openedReference = referenceDestination
    if (openedReference != null) {
        StarMapDetailScreen(
            starmapId = openedReference.starmapId,
            projectId = openedReference.projectId,
            target = openedReference.target,
            onOpenStarmap = onOpenStarmap,
            onOpenReference = onOpenReference,
            modifier = modifier,
        )
    } else if (starmapId == null) {
        StarMapRootScreen(onOpenStarmap = onOpenStarmap, modifier = modifier)
    } else {
        StarMapDetailScreen(
            starmapId = starmapId,
            projectId = projectId,
            target = target,
            onOpenStarmap = onOpenStarmap,
            onOpenReference = onOpenReference,
            modifier = modifier,
        )
    }
}

/** 一级星图根页 — 读取现有星图列表，点击进入详情。 */
@Composable
private fun StarMapRootScreen(
    onOpenStarmap: (String, String?) -> Unit,
    modifier: Modifier = Modifier,
) {
    val repository = LocalSujianAppDependencies.current.starmapRepository
    var reloadToken by remember { mutableIntStateOf(0) }
    var state by remember { mutableStateOf<StarMapListState>(StarMapListState.Loading) }
    var proofStarMapId by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(repository, reloadToken) {
        state = StarMapListState.Loading
        state = loadStarMaps(repository)
    }

    when (val current = state) {
        StarMapListState.Loading ->
            Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator()
            }
        is StarMapListState.Failed ->
            StarMapMessage(
                title = stringResource(id = R.string.starmap_load_failed),
                actionLabel = stringResource(id = R.string.search_retry),
                onAction = { reloadToken++ },
                modifier = modifier.fillMaxSize(),
            )
        is StarMapListState.Ready -> {
            if (current.maps.isEmpty()) {
                StarMapMessage(
                    title = stringResource(id = R.string.starmap_empty),
                    modifier = modifier.fillMaxSize(),
                )
            } else {
                LazyColumn(
                    modifier = modifier.fillMaxSize(),
                    contentPadding = PaddingValues(vertical = 8.dp),
                ) {
                    items(current.maps, key = { it.starmapId }) { map ->
                        SujianListItem(
                            headline = map.title,
                            supportingText = map.description.takeIf { it.isNotBlank() },
                            onClick = { onOpenStarmap(map.starmapId, map.projectId) },
                            trailingContent = {
                                TextButton(onClick = { proofStarMapId = map.starmapId }) {
                                    Text(stringResource(R.string.starmap_creation_record))
                                }
                            },
                        )
                    }
                }
            }
        }
    }

    proofStarMapId?.let { id ->
        StarMapProofReplayDialog(starMapId = id, onDismiss = { proofStarMapId = null })
    }
}

private sealed interface StarMapListState {
    data object Loading : StarMapListState

    data class Ready(val maps: List<StarMapMeta>) : StarMapListState

    data object Failed : StarMapListState
}

/** 素材引用跳转到宿主画布时的最小路由状态；实例 ID 保留给后续精确选择。 */
private data class StarMapReferenceDestination(
    val starmapId: String,
    val projectId: String?,
    val target: StarMapSelectionTarget?,
    val instanceId: String,
)

private suspend fun loadStarMaps(repository: StarMapRepository): StarMapListState =
    withContext(Dispatchers.IO) {
        when (val result = repository.listStarmaps()) {
            is BridgeResult.Success -> StarMapListState.Ready(result.data)
            is BridgeResult.Error, BridgeResult.NotLoaded -> StarMapListState.Failed
        }
    }

@Composable
internal fun StarMapMessage(
    title: String,
    modifier: Modifier = Modifier,
    actionLabel: String? = null,
    onAction: (() -> Unit)? = null,
) {
    Column(
        modifier = modifier.padding(32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = title,
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (actionLabel != null && onAction != null) {
            Spacer(Modifier.height(8.dp))
            TextButton(onClick = onAction) {
                Text(actionLabel)
            }
        }
    }
}
