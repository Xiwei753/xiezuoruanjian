package com.xiwei.sujian.feature.stats.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.xiwei.sujian.R
import com.xiwei.sujian.app.di.LocalSujianAppDependencies
import com.xiwei.sujian.core.designsystem.component.SujianCard
import com.xiwei.sujian.core.designsystem.theme.LocalSujianDimensions
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.time.LocalDate

/**
 * #618 六：统计页 UI。
 *
 * 数据状态放进 NavEntry 级 [StatsViewModel]（复用 Navigation 3 多 back stack 的
 * ViewModelStore），页面重新进入时只做一次 revision 判断，不再每次切回都重新跑
 * 两遍 Core 查询。查询与状态读取全部走容器里的唯一 [WritingStatsRepository]，
 * 不再绕回 AppServiceProvider 取第二个 Bridge 入口。
 */
@Composable
fun StatsScreen(modifier: Modifier = Modifier) {
    val deps = LocalSujianAppDependencies.current
    val vm: StatsViewModel =
        viewModel(factory = StatsViewModel.Factory(deps.statsRepository))
    val uiState by vm.uiState.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val dims = LocalSujianDimensions.current

    LaunchedEffect(Unit) {
        vm.refreshIfNeeded()
    }

    // Issue #1036：星图创作也进入统一统计。正文与星图分开显示，但共用同一
    // 时间范围；端侧只展示 Core 返回的数字，不重算操作/字数/时长。
    val starMapStatsJson by produceState<String?>(initialValue = null, deps.statsRepository) {
        val today = LocalDate.now()
        value =
            withContext(Dispatchers.IO) {
                deps.statsRepository.getStarMapStats(
                    startDate = today.minusDays(29).toString(),
                    endDate = today.toString(),
                    projectId = null,
                )
            }
    }

    if (uiState.loading) {
        Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Text(stringResource(id = R.string.loading), style = MaterialTheme.typography.bodyLarge)
        }
        return
    }

    val starMapStats =
        remember(starMapStatsJson) {
            starMapStatsJson?.let { raw -> runCatching { JSONObject(raw) }.getOrNull() }
        }

    LazyColumn(
        contentPadding = PaddingValues(horizontal = dims.space16, vertical = dims.space8),
        modifier = modifier.fillMaxSize(),
    ) {
        item {
            Text(stringResource(id = R.string.stats_recent_30_days), style = MaterialTheme.typography.titleMedium)
            Spacer(modifier = Modifier.height(dims.space16))
        }

        uiState.summary?.let { s ->
            item {
                SujianCard(
                    modifier = Modifier.fillMaxWidth().padding(bottom = dims.space12),
                ) {
                    Column(modifier = Modifier.padding(dims.space16)) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            StatItem(
                                stringResource(id = R.string.stats_manual_and_verified),
                                "${s.totalHumanTypedChars} / ${s.totalVerifiedTypedChars}",
                            )
                            StatItem(stringResource(id = R.string.stats_active_days), "${s.daysCount}")
                            StatItem(
                                stringResource(id = R.string.stats_active_duration),
                                formatDuration(s.totalActiveSeconds, context),
                            )
                            StatItem(stringResource(id = R.string.stats_session_count), "${s.totalSessions}")
                        }
                    }
                }
            }
        }

        uiState.contributions?.let { contributions ->
            if (contributions.actors.isNotEmpty()) {
                item {
                    SujianCard(
                        modifier = Modifier.fillMaxWidth().padding(bottom = dims.space12),
                    ) {
                        Column(modifier = Modifier.padding(dims.space16)) {
                            Text(
                                stringResource(id = R.string.stats_contribution_sources),
                                style = MaterialTheme.typography.titleSmall,
                            )
                            Text(
                                stringResource(
                                    R.string.stats_contribution_retained_total,
                                    contributions.retainedTotalChars,
                                ),
                                style = MaterialTheme.typography.bodySmall,
                            )
                            Spacer(modifier = Modifier.height(dims.space8))
                            contributions.actors.forEach { actor ->
                                Text(
                                    stringResource(
                                        R.string.stats_contribution_actor_line,
                                        actorLabel(actor.actor),
                                        actor.counts.operations,
                                        actor.counts.insertedChars,
                                        actor.counts.deletedChars,
                                        actor.counts.modifiedChars,
                                        actor.retainedChars,
                                    ),
                                    style = MaterialTheme.typography.bodySmall,
                                )
                            }
                            Text(
                                stringResource(
                                    R.string.stats_contribution_object_ops,
                                    contributions.total.createdObjects,
                                    contributions.total.updatedObjects,
                                    contributions.total.deletedObjects,
                                    contributions.total.linkedObjects,
                                    contributions.total.unlinkedObjects,
                                ),
                                style = MaterialTheme.typography.bodySmall,
                            )
                        }
                    }
                }
            }
        }

        starMapStats?.let { stats ->
            item {
                SujianCard(
                    modifier = Modifier.fillMaxWidth().padding(bottom = dims.space12),
                ) {
                    Column(modifier = Modifier.padding(dims.space16)) {
                        Text(
                            stringResource(R.string.stats_starmap_recent_title),
                            style = MaterialTheme.typography.titleSmall,
                        )
                        Text(
                            stringResource(
                                R.string.stats_starmap_summary,
                                stats.optLong("currentChars"),
                                stats.optLong("totalOperations"),
                            ),
                            style = MaterialTheme.typography.bodySmall,
                        )
                        Text(
                            stringResource(
                                R.string.stats_starmap_breakdown,
                                stats.optLong("humanOperations"),
                                stats.optLong("aiOperations"),
                                formatDuration(stats.optLong("activeSeconds"), context),
                            ),
                            style = MaterialTheme.typography.bodySmall,
                        )
                        val starMaps = stats.optJSONArray("starmaps")
                        if (starMaps != null) {
                            for (index in 0 until minOf(3, starMaps.length())) {
                                val mapItem = starMaps.optJSONObject(index) ?: continue
                                Text(
                                    stringResource(
                                        R.string.stats_starmap_item,
                                        mapItem.optString("title"),
                                        mapItem.optLong("currentChars"),
                                        mapItem.optLong("totalOperations"),
                                    ),
                                    style = MaterialTheme.typography.bodySmall,
                                )
                            }
                        }
                    }
                }
            }
        }

        if (uiState.projects.isNotEmpty()) {
            item {
                Text(stringResource(id = R.string.stats_by_project), style = MaterialTheme.typography.titleSmall)
                Spacer(modifier = Modifier.height(dims.space8))
            }
            items(uiState.projects, key = { it.projectId ?: "" }) { item ->
                SujianCard(
                    modifier = Modifier.fillMaxWidth().padding(bottom = dims.space8),
                ) {
                    Column(modifier = Modifier.padding(dims.space16)) {
                        Text(item.projectTitle ?: "", style = MaterialTheme.typography.titleSmall)
                        Text(
                            stringResource(
                                R.string.stats_project_item,
                                item.netDeltaChars ?: 0,
                                formatDuration(item.activeSeconds ?: 0, context),
                            ),
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                }
            }
        }

        if (uiState.loadFailed) {
            item {
                Box(modifier = Modifier.fillMaxSize().padding(dims.space32), contentAlignment = Alignment.Center) {
                    Text(stringResource(id = R.string.stats_load_failed), style = MaterialTheme.typography.bodyLarge)
                }
            }
        } else if (uiState.summary == null && uiState.projects.isEmpty()) {
            item {
                Box(modifier = Modifier.fillMaxSize().padding(dims.space32), contentAlignment = Alignment.Center) {
                    Text(stringResource(id = R.string.stats_no_data), style = MaterialTheme.typography.bodyLarge)
                }
            }
        }
    }
}

@Composable
private fun StatItem(
    label: String,
    value: String,
) {
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Text(value, style = MaterialTheme.typography.titleMedium)
        Text(label, style = MaterialTheme.typography.bodySmall)
    }
}

@Composable
private fun actorLabel(actor: String): String =
    when (actor) {
        "human" -> stringResource(id = R.string.stats_contribution_human)
        "ai" -> stringResource(id = R.string.stats_contribution_ai)
        "system" -> stringResource(id = R.string.stats_contribution_system)
        else -> stringResource(id = R.string.stats_contribution_unknown)
    }

private fun formatDuration(
    seconds: Long,
    context: android.content.Context,
): String {
    if (seconds < 60) return context.getString(R.string.duration_seconds, seconds)
    val minutes = seconds / 60
    if (minutes < 60) return context.getString(R.string.duration_minutes, minutes)
    val hours = minutes / 60
    val remainMinutes = minutes % 60
    return if (remainMinutes > 0) {
        context.getString(
            R.string.duration_hours_minutes,
            hours,
            remainMinutes,
        )
    } else {
        context.getString(R.string.duration_hours, hours)
    }
}
