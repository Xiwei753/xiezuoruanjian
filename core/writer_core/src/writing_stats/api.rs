//! # 写作统计 API 模块
//!
//! 所有查询方法走同一个「load events -> project_events -> 取需要的部分」入口。
//! 不再封装 `StatsAggregator`，直接持有 `StatsStore`。
//!
//! ## 返回格式
//!
//! 既有查询方法返回 `serde_json::Value`，便于直接序列化为 JSON 响应；
//! Explorer 一次性快照（#944）返回强类型 DTO，由服务层统一转 JSON。

use crate::api::types::{
    DateRangeDto, WritingSessionPaceDto, WritingStatsExplorerDto, WritingStatsHeatmapDayDto,
    WritingStatsHeatmapDto, WritingStatsLifetimeDto, WritingStatsPeriodCardDto,
    WritingStatsRecordDto, WritingStatsRecordsDto, WritingStatsSelectedPeriodDto,
    WritingStatsTrendDto, WritingStatsTrendPointDto,
};
use crate::error::Result;
use crate::writing_stats::ai_usage::AiUsageEvent;
use crate::writing_stats::ai_usage_store::AiUsageStore;
use crate::writing_stats::calendar::{self, StatsPreset};
use crate::writing_stats::contribution::{ContributionEvent, CurrentTextSnapshot};
use crate::writing_stats::contribution_store::ContributionStore;
use crate::writing_stats::projection::{
    apply_measured_session_breakdown, bucket_trend, merge_contribution_retained,
    project_all_time_stats_with_sessions, project_contribution_history,
    project_contribution_retained, project_events, project_lifetime_stats,
    project_measured_session_breakdown, project_measured_sessions, project_range_stats,
    project_range_stats_with_sessions, ContributionStatsAgg, CurrentWritingSpeed,
    ProjectLifetimeStatsAgg, RangeStatsAgg, StatsProjection, StatsRecord, StatsSummary,
    TrendGranularity,
};
use crate::writing_stats::store::StatsStore;
use crate::writing_stats::{
    DateRange, EventSource, Platform, WritingActivitySegment, WritingInputEvent,
};
use serde_json::Value;
use std::path::Path;

/// 每日码字日历（#956）接受的公历年份范围：早于此范围或过远的年份直接报错，
/// 不伪造成全年零数据。
pub(crate) const HEATMAP_MIN_YEAR: i32 = 1970;
pub(crate) const HEATMAP_MAX_YEAR: i32 = 2100;

/// 校验每日日历查询的年份范围；Core 查询与 FFI 参数校验共用同一份规则。
pub(crate) fn validate_heatmap_year(year: i32) -> Result<()> {
    if (HEATMAP_MIN_YEAR..=HEATMAP_MAX_YEAR).contains(&year) {
        return Ok(());
    }
    Err(crate::Error::Other(format!("invalid heatmap year: {year}")))
}

/// 把写作汇总构造成稳定 camelCase JSON —— 现有区间查询与面板快照共用同一口径。
fn summary_json(range: &DateRange, summary: &StatsSummary) -> Value {
    serde_json::json!({
        "range": {
            "startDate": range.start_date,
            "endDate": range.end_date,
        },
        "totalHumanTypedChars": summary.total_human_typed_chars,
        "totalVerifiedTypedChars": summary.total_verified_typed_chars,
        "totalPastedChars": summary.total_pasted_chars,
        "totalDeletedChars": summary.total_deleted_chars,
        "totalAiInsertedChars": summary.total_ai_inserted_chars,
        "totalNetDeltaChars": summary.total_net_delta_chars,
        "totalActiveSeconds": summary.total_active_seconds,
        "totalSessions": summary.total_sessions,
        "daysCount": summary.days_count,
    })
}

/// 过滤出业务日落在 `[start_date, end_date]` 内的事件副本。
fn events_within(
    events: &[WritingInputEvent],
    start_date: &str,
    end_date: &str,
) -> Vec<WritingInputEvent> {
    events
        .iter()
        .filter(|e| {
            let date = e.business_date();
            date.as_str() >= start_date && date.as_str() <= end_date
        })
        .cloned()
        .collect()
}

/// 作品排行记录（与既有区间 Getter 同形的 camelCase 字段）。
fn project_records_json(projection: &StatsProjection) -> Vec<Value> {
    projection
        .per_project
        .values()
        .filter(|p| !p.project_id.is_empty())
        .map(|p| {
            serde_json::json!({
                "projectId": p.project_id,
                "humanTypedChars": p.human_typed_chars,
                "pastedChars": p.pasted_chars,
                "deletedChars": p.deleted_chars,
                "aiInsertedChars": p.ai_inserted_chars,
                "netDeltaChars": p.net_delta_chars,
                "activeSeconds": p.active_seconds,
            })
        })
        .collect()
}

/// 章节排行记录（与既有区间 Getter 同形的 camelCase 字段）。
fn chapter_records_json(projection: &StatsProjection) -> Vec<Value> {
    projection
        .per_chapter
        .values()
        .filter(|c| !c.chapter_id.is_empty())
        .map(|c| {
            serde_json::json!({
                "chapterId": c.chapter_id,
                "humanTypedChars": c.human_typed_chars,
                "pastedChars": c.pasted_chars,
                "deletedChars": c.deleted_chars,
                "aiInsertedChars": c.ai_inserted_chars,
                "netDeltaChars": c.net_delta_chars,
                "activeSeconds": c.active_seconds,
            })
        })
        .collect()
}

/// 设备记录（含 platform / deviceClass / sessionsCount）。
fn device_records_json(projection: &StatsProjection) -> Vec<Value> {
    projection
        .per_device
        .values()
        .map(|d| {
            serde_json::json!({
                "deviceId": d.device_id,
                "platform": d.platform,
                "deviceClass": d.device_class,
                "humanTypedChars": d.human_typed_chars,
                "pastedChars": d.pasted_chars,
                "deletedChars": d.deleted_chars,
                "aiInsertedChars": d.ai_inserted_chars,
                "netDeltaChars": d.net_delta_chars,
                "activeSeconds": d.active_seconds,
                "sessionsCount": d.sessions_count,
            })
        })
        .collect()
}

/// 速度曲线分桶（与既有区间 Getter 同形的 camelCase 字段）。
fn speed_buckets_json(projection: &StatsProjection) -> Vec<Value> {
    projection
        .speed_curve
        .iter()
        .map(|b| {
            serde_json::json!({
                "startMs": b.start_ms,
                "endMs": b.end_ms,
                "charsTyped": b.chars_typed,
                "charsPerMinute": b.chars_per_minute,
            })
        })
        .collect()
}

// Only auto playback may reuse a recently checked disk view. Other processes may
// still write the workspace, so even a continuously playing timeline rechecks it.
const CHAPTER_REPLAY_RECHECK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(2);

struct CachedChapterReplay {
    generation: u64,
    disk_fingerprint: u64,
    checked_at: std::time::Instant,
    timeline: std::sync::Arc<crate::writing_stats::replay::ChapterReplay>,
}

/// 写作统计 API 入口 — 直接持有 `StatsStore`，所有查询走 projection。
pub struct StatsApi {
    /// Qt creation timeline is a cross-device read projection, not a proof cache.
    starmap_creation_history: std::sync::Mutex<
        Option<(
            u64,
            String,
            crate::writing_stats::starmap_creation_history::CreationHistory,
        )>,
    >,
    store: StatsStore,
    contribution_store: ContributionStore,
    ai_usage_store: AiUsageStore,
    /// 章节/设备 → 已验证的时间线与磁盘检查时刻。
    replay_cache:
        std::sync::Mutex<std::collections::HashMap<(String, String), CachedChapterReplay>>,
    /// 旧事件库迁移失败状态。
    ///
    /// 非空表示旧单机事件库尚未完整并入按设备分区的新事件库：
    /// 此时读取查询必须显式失败（统计页显示明确原因），不能把旧历史
    /// 静默当成 0 字。下一次查询会重试迁移，成功后清除。
    migration_error: std::sync::Mutex<Option<String>>,
    /// 星图回放会话缓存：代数 + (starmapId|deviceId) -> 共享游标。
    starmap_replay_cache: std::sync::Mutex<
        std::collections::HashMap<
            String,
            (
                u64,
                std::sync::Arc<
                    std::sync::Mutex<crate::writing_stats::starmap_replay::StarMapReplaySession>,
                >,
            ),
        >,
    >,
}

mod dto_helpers;
use dto_helpers::*;
mod explorer;
mod pace;
mod proof_stats;
mod starmap_stats;
mod summary_stats;

impl StatsApi {
    pub fn new(app_data_root: &Path) -> Self {
        // 迁移：把旧版事件库和旧连续性缺口一次性并入本机分区的新格式。
        let migration_error = if let Err(e) =
            crate::writing_stats::migration::migrate_stats_event_store(app_data_root)
        {
            eprintln!("[writing_stats] stats migration failed: {}", e);
            Some(e.to_string())
        } else {
            None
        };
        Self {
            store: StatsStore::new(app_data_root),
            contribution_store: ContributionStore::new(app_data_root),
            ai_usage_store: AiUsageStore::new(app_data_root),
            replay_cache: std::sync::Mutex::new(std::collections::HashMap::new()),
            migration_error: std::sync::Mutex::new(migration_error),
            starmap_creation_history: std::sync::Mutex::new(None),
            starmap_replay_cache: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }

    pub fn store(&self) -> &StatsStore {
        &self.store
    }

    pub fn contribution_store(
        &self,
    ) -> &crate::writing_stats::contribution_store::ContributionStore {
        &self.contribution_store
    }

    /// 读取查询前的迁移闸门：失败时显式报错并允许下一次重试。
    ///
    /// 迁移成功前不能把新目录当成唯一事实源；`record_event` 不受此限制，
    /// 迁移重试会按 `event_id`/事务事件身份幂等并入旧数据，不会重复计数。
    fn ensure_migrated(&self) -> Result<()> {
        let pending = self
            .migration_error
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if pending.is_none() {
            return Ok(());
        }
        match crate::writing_stats::migration::migrate_stats_event_store(self.store.app_data_root())
        {
            Ok(()) => {
                *self
                    .migration_error
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
                Ok(())
            }
            Err(e) => {
                *self
                    .migration_error
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(e.to_string());
                Err(crate::Error::Other(format!(
                    "writing stats migration incomplete: {e}"
                )))
            }
        }
    }

    /// 统计数据的真实覆盖范围。
    ///
    /// - `localEvents`：只有本机事件，且统计设备同步没有报错；
    /// - `syncedDevices`：已包含其它设备的事件，且同步没有报错；
    /// - `partialSync`：任一统计设备同步组最近同步失败，历史可能不完整。
    ///
    /// 不因「同步开关已打开」就宣称全量成功：只有真实拿到的事件参与聚合。
    pub fn history_scope(&self) -> String {
        if self.stats_sync_incomplete() {
            return "partialSync".to_string();
        }
        let local_origin = self.store.load_origin_device_id();
        let has_remote_data = match self.store.list_event_origins() {
            Ok(origins) => origins
                .iter()
                .any(|origin| Some(origin.as_str()) != local_origin.as_deref()),
            Err(e) => {
                eprintln!("[writing_stats] list event origins failed: {e}");
                false
            }
        };
        if has_remote_data {
            "syncedDevices".to_string()
        } else {
            "localEvents".to_string()
        }
    }

    /// 任一统计设备同步组最近一次同步是否报错。
    ///
    /// 读不到组状态时按「未报错」处理，避免把正常的首次同步误标为不完整。
    fn stats_sync_incomplete(&self) -> bool {
        let groups_dir = self.store.app_data_root().join("app-meta/sync/groups");
        let Ok(entries) = std::fs::read_dir(&groups_dir) else {
            return false;
        };
        for entry in entries {
            let Ok(entry) = entry else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("stats-device-") {
                continue;
            }
            if !entry
                .file_type()
                .map(|file_type| file_type.is_dir())
                .unwrap_or(false)
            {
                continue;
            }
            let state_path = entry.path().join("state.local.json");
            let Ok(bytes) = std::fs::read(&state_path) else {
                continue;
            };
            let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
                continue;
            };
            let last_error = value
                .get("last_error")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            if !last_error.is_empty() {
                return true;
            }
        }
        false
    }

    /// 「今天」的写作汇总 —— 今天是哪一天由 **Core 的本地日历口径**决定。
    pub fn record_event(&self, event: WritingInputEvent) -> Result<()> {
        self.store.record_event(event)?;
        Ok(())
    }

    /// 幂等记录对象贡献事件。调用方必须在业务写入成功之后调用。
    pub fn record_contribution_events(&self, events: Vec<ContributionEvent>) -> Result<usize> {
        self.contribution_store.record_events(events)
    }

    pub fn load_contribution_events(&self) -> Result<Vec<ContributionEvent>> {
        self.contribution_store.load_all_events()
    }

    fn load_global_events_range(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> Result<Vec<WritingInputEvent>> {
        let mut events = self.store.load_events_range(start_date, end_date)?;
        let contributions = self
            .contribution_store
            .load_events_range(start_date, end_date)?;
        events.extend(self.starmap_global_input_events(&contributions));
        Ok(events)
    }

    fn load_global_events_all(&self) -> Result<Vec<WritingInputEvent>> {
        Ok(self.load_global_events_and_contributions()?.0)
    }

    fn load_global_events_and_contributions(
        &self,
    ) -> Result<(Vec<WritingInputEvent>, Vec<ContributionEvent>)> {
        let mut events = self.store.load_all_events()?;
        let contributions = self.contribution_store.load_all_events()?;
        events.extend(self.starmap_global_input_events(&contributions));
        Ok((events, contributions))
    }

    fn load_global_events_for_project(&self, project_id: &str) -> Result<Vec<WritingInputEvent>> {
        let mut events = self.store.load_events_for_project(project_id)?;
        let contributions = self
            .contribution_store
            .load_events_for_project(project_id)?;
        events.extend(self.starmap_global_input_events(&contributions));
        Ok(events)
    }

    /// 把星图人类/AI 文字贡献转换成现有 WritingInputEvent 口径，合并进全局统计。
    ///
    /// 只转换星图对象事件；标签/锚点等非星图对象不进入“正文 + 星图”总账。
    /// 删除事件单独记为 Deleted，既保留历史输入贡献，又不把回退字算成新输入。
    fn starmap_global_input_events(
        &self,
        contribution_events: &[ContributionEvent],
    ) -> Vec<WritingInputEvent> {
        use crate::writing_stats::contribution::{
            ContributionObjectType, ContributionOperation, MutationActor,
        };
        let mut synthetic = Vec::new();
        for event in contribution_events {
            if matches!(
                event.operation,
                ContributionOperation::Link
                    | ContributionOperation::Unlink
                    | ContributionOperation::Copy
            ) {
                // 引用/取消引用及共享内容传播只用于画布结构与回放，
                // 已存在的正文不能被再次计入创作字数。
                continue;
            }
            if !matches!(
                event.object_type,
                ContributionObjectType::StarMap
                    | ContributionObjectType::StarMapNode
                    | ContributionObjectType::StarMapEdge
                    | ContributionObjectType::StarMapEmbed
                    | ContributionObjectType::StarMapLink
            ) {
                continue;
            }
            let starmap_id = if event.object_type == ContributionObjectType::StarMap {
                event.object_id.clone()
            } else {
                event.container_id.clone().unwrap_or_default()
            };
            if starmap_id.is_empty() {
                continue;
            }
            // 来源平台必须来自事件自身/设备元数据；旧事件无平台时诚实记为
            // Unknown，不能把安卓/鸿蒙星图贡献伪装成桌面。
            let platform = Platform::from_str_name(&event.platform).unwrap_or(Platform::Unknown);
            let push_event = |source: EventSource,
                              inserted: u32,
                              deleted: u32,
                              ai_inserted: u32,
                              suffix: &str,
                              out: &mut Vec<WritingInputEvent>| {
                let mut input = WritingInputEvent::with_identity(
                    format!("starmap:{}:{suffix}", event.event_id),
                    event.occurred_at_ms,
                    &event.origin_device_id,
                    platform,
                    &event.device_class,
                    &event.project_id,
                    "",
                    "",
                    source,
                    inserted,
                    deleted,
                    0,
                    ai_inserted,
                    0,
                    "",
                );
                if !event.local_date.is_empty() {
                    input.local_date = event.local_date.clone();
                }
                input.starmap_id = Some(starmap_id.clone());
                // 只有平台真实编辑事件才可支撑逐字/速度口径；对象提交不是。
                input.verified_typed = event.text_input_kind
                    == Some(crate::writing_stats::contribution::ContributionTextInputKind::Typed);
                out.push(input);
            };
            // 作者身份由 MutationActor 确认：人工创作/编辑的文字必须进入
            // 全局人工创作统计。整段保存是否属于“逐字手写证明”由
            // `text_input_kind` 单独标记，不能因此把人工贡献抹成未知来源。
            match event.actor {
                MutationActor::Human => {
                    if event.inserted_chars > 0 {
                        push_event(
                            EventSource::HumanTyped,
                            event.inserted_chars,
                            0,
                            0,
                            "inserted",
                            &mut synthetic,
                        );
                    }
                    if event.deleted_chars > 0 {
                        push_event(
                            EventSource::Deleted,
                            0,
                            event.deleted_chars,
                            0,
                            "deleted",
                            &mut synthetic,
                        );
                    }
                }
                MutationActor::Ai => {
                    if event.inserted_chars > 0 {
                        push_event(
                            EventSource::AiInserted,
                            0,
                            0,
                            event.inserted_chars,
                            "ai",
                            &mut synthetic,
                        );
                    }
                    if event.deleted_chars > 0 {
                        // AI 删除不是人工删除；只保留净变化。
                        push_event(
                            EventSource::Unknown,
                            0,
                            event.deleted_chars,
                            0,
                            "ai-deleted",
                            &mut synthetic,
                        );
                    }
                }
                MutationActor::Unknown | MutationActor::System => {
                    if event.inserted_chars > 0 {
                        push_event(
                            EventSource::Unknown,
                            event.inserted_chars,
                            0,
                            0,
                            "unknown-inserted",
                            &mut synthetic,
                        );
                    }
                    if event.deleted_chars > 0 {
                        push_event(
                            EventSource::Unknown,
                            0,
                            event.deleted_chars,
                            0,
                            "unknown-deleted",
                            &mut synthetic,
                        );
                    }
                }
            }
        }
        synthetic
    }

    /// 星图统计：历史操作量 + 当前保留文字 + 真实星图前台时长。
    pub fn record_ai_usage_events(&self, events: Vec<AiUsageEvent>) -> Result<usize> {
        self.ai_usage_store.record_events(events)
    }

    /// 幂等记录一条 AI 方向事件。
    pub fn record_ai_usage_event(&self, event: AiUsageEvent) -> Result<usize> {
        self.record_ai_usage_events(vec![event])
    }

    pub fn load_ai_usage_events(&self) -> Result<Vec<AiUsageEvent>> {
        self.ai_usage_store.load_all_events()
    }

    /// 贡献统计查询：历史操作量 + 当前保留内容来源。
    /// `current_texts` 是磁盘上真实对象文字的当前快照，用于和完整事件历史
    /// 对账；没有快照的对象视为已删除，不计入当前保留字数。
    #[allow(clippy::too_many_arguments)]
    fn load_global_events_in_window(
        &self,
        start_ms: i64,
        end_ms: i64,
        origin: Option<&str>,
    ) -> Result<Vec<WritingInputEvent>> {
        let mut events = self
            .store
            .load_events_in_window_for_origin(start_ms, end_ms, origin)?;
        let contributions = match origin {
            Some(id) => self.contribution_store.load_events_for_origin(id)?,
            None => self.contribution_store.load_all_events()?,
        };
        let contributions: Vec<_> = contributions
            .into_iter()
            .filter(|event| {
                event.occurred_at_ms >= start_ms
                    && event.occurred_at_ms <= end_ms
                    && origin.is_none_or(|id| event.origin_device_id == id)
            })
            .collect();
        events.extend(self.starmap_global_input_events(&contributions));
        Ok(events)
    }

    pub fn get_current_speed(&self, window_seconds: u32) -> Result<CurrentWritingSpeed> {
        self.ensure_migrated()?;
        let now_ms = chrono::Utc::now().timestamp_millis();
        let window_seconds = window_seconds.max(1);
        let start_ms = now_ms - i64::from(window_seconds) * 1_000;

        let events = self.load_global_events_in_window(start_ms, now_ms, None)?;
        let proj = project_events(&events, 60, Some(window_seconds));
        Ok(proj.current_speed.unwrap_or(CurrentWritingSpeed {
            window_seconds,
            sampled_at_ms: now_ms,
            chars_typed: 0,
            chars_per_minute: 0.0,
        }))
    }

    /// 本机当前的业务日历日（本地时区，非 UTC）。
    pub fn today_date() -> String {
        crate::writing_stats::calendar::local_today_date()
    }
}

/// 完整事件集合的最早业务日（不受查询区间截断）。
///
/// 用于区分「该日早于统计起点、覆盖未知」与「已确认覆盖且确实没写」。
fn events_coverage_anchor(events: &[WritingInputEvent]) -> Option<String> {
    events
        .iter()
        .map(|event| event.business_date())
        .filter(|date| !date.is_empty())
        .min()
}

/// 生成一段闭区间内的逐日热力格，供全年日历与 Explorer 选中时段共用。
///
/// - `daily_human_typed_chars` 必须是该区间的逐日人工输入投影；
/// - `coverage_anchor` 必须来自未截断的完整事件集合；
/// - 未来未到 / 已确认（可为真实 0）/ 覆盖不完整或同步失败三种状态在此判定；
/// - `intensity` 按本区间正数日的分位阈值分级，端侧不重算。
fn build_heatmap_days(
    start_date: &str,
    end_date: &str,
    daily_human_typed_chars: &std::collections::BTreeMap<String, u64>,
    coverage_anchor: Option<&str>,
    today: &str,
    sync_incomplete: bool,
) -> Result<Vec<WritingStatsHeatmapDayDto>> {
    let positive: Vec<u64> = daily_human_typed_chars
        .values()
        .copied()
        .filter(|value| *value > 0)
        .collect();
    let thresholds = heatmap_intensity_thresholds(positive);

    let start = calendar::parse_date(start_date)?;
    let end = calendar::parse_date(end_date)?;
    let mut days = Vec::new();
    let mut date = start;
    while date <= end {
        let date_str = date.format("%Y-%m-%d").to_string();
        let human_typed_chars = daily_human_typed_chars.get(&date_str).copied().unwrap_or(0);
        // 单元格覆盖状态：未来未到 / 已确认（可为真实 0）/ 覆盖不完整或同步失败。
        let status = if date_str.as_str() > today {
            "future"
        } else if human_typed_chars > 0 {
            "known"
        } else if sync_incomplete {
            "unknown"
        } else if coverage_anchor.is_some_and(|anchor| date_str.as_str() >= anchor) {
            "known"
        } else {
            "unknown"
        };
        days.push(WritingStatsHeatmapDayDto {
            date: date_str,
            human_typed_chars,
            intensity: heatmap_intensity(human_typed_chars, thresholds),
            status: status.to_string(),
        });
        if date == end {
            break;
        }
        date = date.checked_add_days(chrono::Days::new(1)).ok_or_else(|| {
            crate::Error::Other(format!(
                "heatmap date overflow for {start_date}..={end_date}"
            ))
        })?;
    }
    Ok(days)
}

/// 每日码字热力图的强度阈值：给定范围正数日字数的 25% / 50% / 75% 分位（最近阶）。
///
/// 没有正数日时三个阈值都是 0（所有日期强度为 0）。所有正数相同（或只有
/// 一个正数日）时三个阈值相等：判定用严格小于，这些日期都会拿到最高强度 4，
/// 同一组数据的显示始终稳定，不出现除零或 NaN。
fn heatmap_intensity_thresholds(mut positive: Vec<u64>) -> [u64; 3] {
    if positive.is_empty() {
        return [0; 3];
    }
    positive.sort_unstable();
    let last = positive.len() - 1;
    let pick = |quarter: usize| -> u64 {
        let index = positive.len() * quarter / 4;
        positive[index.min(last)]
    };
    [pick(1), pick(2), pick(3)]
}

/// 单日强度：0（无输入）恒为 0；正数按分位阈值落入 1–4，最高档为 4。
fn heatmap_intensity(value: u64, thresholds: [u64; 3]) -> u8 {
    if value == 0 {
        return 0;
    }
    if value < thresholds[0] {
        1
    } else if value < thresholds[1] {
        2
    } else if value < thresholds[2] {
        3
    } else {
        4
    }
}

/// 组装一张时段卡；`custom` 未选择日期时返回空卡而不是报错。
fn period_card(
    preset: StatsPreset,
    events: &[WritingInputEvent],
    segments: &[WritingActivitySegment],
    today: &str,
    first_writing_date: Option<&str>,
    custom_range: Option<&DateRange>,
) -> Result<WritingStatsPeriodCardDto> {
    if preset == StatsPreset::Custom && custom_range.is_none() {
        return Ok(WritingStatsPeriodCardDto {
            preset: preset.as_str().to_string(),
            has_selection: false,
            range: None,
            total_human_typed_chars: 0,
            verified_typed_chars: 0,
            total_active_seconds: 0,
            writing_days: 0,
            average_chars_per_day: None,
            timed_human_typed_chars: 0,
            measured_writing_seconds: 0,
            average_chars_per_hour: None,
            has_measured_timing: false,
        });
    }
    let range = calendar::resolve_range(preset, today, first_writing_date, custom_range)?;
    let stats =
        project_range_stats_with_sessions(events, segments, &range.start_date, &range.end_date)?;
    // 卡片日均按区间自然日历天数均摊（含无输入日），不按实际写作天数。
    let calendar_days = calendar::day_span_inclusive(&range.start_date, &range.end_date)?;
    Ok(WritingStatsPeriodCardDto {
        preset: preset.as_str().to_string(),
        has_selection: true,
        range: Some(date_range_dto(&range)),
        total_human_typed_chars: stats.total_human_typed_chars,
        verified_typed_chars: stats.verified_typed_chars,
        total_active_seconds: stats.total_active_seconds,
        writing_days: stats.writing_days,
        average_chars_per_day: average_chars_per_day(stats.total_human_typed_chars, calendar_days),
        timed_human_typed_chars: stats.timed_human_typed_chars,
        measured_writing_seconds: stats.total_active_seconds,
        average_chars_per_hour: average_chars_per_hour(
            stats.timed_human_typed_chars,
            stats.total_active_seconds,
        ),
        has_measured_timing: stats.total_active_seconds > 0,
    })
}

/// 选中时段的趋势粒度：短区间按天、半年按周、生涯按月，自选按跨度。
fn trend_granularity(preset: StatsPreset, range: &DateRange) -> Result<TrendGranularity> {
    Ok(match preset {
        StatsPreset::Last7Days | StatsPreset::Last30Days => TrendGranularity::Day,
        StatsPreset::Last6Months => TrendGranularity::Week,
        StatsPreset::Lifetime => TrendGranularity::Month,
        StatsPreset::Custom => TrendGranularity::for_span(&range.start_date, &range.end_date)?,
    })
}

/// 「陪伴 N 天」：首次写作日到今天（含两端）的自然日历天数。
///
/// 没有人工输入的历史返回 0；未来日期（系统时钟被改快）不产出反向跨度。
fn elapsed_calendar_days(first_writing_date: Option<&str>, today: &str) -> Result<u64> {
    match first_writing_date {
        Some(first) if first <= today => calendar::day_span_inclusive(first, today),
        _ => Ok(0),
    }
}

/// 平均每天字数 = 时间范围内人工输入 / 该范围的自然日历天数（含无输入日）。
///
/// 分母是该范围的「陪伴天数」，不是实际写作天数：有效区间没有写字时为 0；
/// 分母为 0（完全空生涯，没有首次输入日）时为 null。
fn average_chars_per_day(total_chars: u64, calendar_days: u64) -> Option<f64> {
    if calendar_days == 0 {
        return None;
    }
    Some(total_chars as f64 / calendar_days as f64)
}

/// 真实平均写作速度（字/时）= 计时覆盖的人工输入 × 3600 / 已测量秒数。
///
/// 历史统计传入计时覆盖的输入和已测量秒数；实时会话传入会话输入和经过秒数。
/// 没有计时样本时返回 null，界面显示「—」。
fn writing_session_pace(first_ms: i64, now_ms: i64, chars_typed: u64) -> WritingSessionPaceDto {
    let elapsed_seconds = now_ms.abs_diff(first_ms) / 1_000;
    WritingSessionPaceDto {
        chars_typed,
        elapsed_seconds,
        chars_per_hour: average_chars_per_hour(chars_typed, elapsed_seconds),
    }
}

fn counts_for_pace(event: &WritingInputEvent, device_id: &str) -> bool {
    event.device_id == device_id
        && event.source == EventSource::HumanTyped
        && event.verified_typed
        && event.inserted_chars > 0
}

fn average_chars_per_hour(timed_chars: u64, measured_seconds: u64) -> Option<f64> {
    if measured_seconds == 0 {
        return None;
    }
    Some(timed_chars as f64 * 3600.0 / measured_seconds as f64)
}

#[cfg(test)]
mod replay_disk_view_tests {
    use super::{StatsApi, CHAPTER_REPLAY_RECHECK_INTERVAL};
    use crate::writing_stats::{
        checkpoint::{append_checkpoint, ProofCheckpoint},
        proof::content_hash_of_text,
        replay::ProofReplayRequest,
    };

    #[test]
    fn manual_seek_detects_a_checkpoint_replaced_without_an_event_write() {
        let root = tempfile::tempdir().unwrap();
        let make_checkpoint = |text: &str| {
            ProofCheckpoint::new(
                "chapter",
                "desk",
                0,
                "session",
                1,
                text,
                &content_hash_of_text(text),
                "",
                "base",
            )
        };
        append_checkpoint(root.path(), &make_checkpoint("start")).unwrap();
        let stats = StatsApi::new(root.path());
        let request = ProofReplayRequest {
            chapter_id: "chapter".into(),
            device_id: "desk".into(),
            target_index: Some(0),
            ..Default::default()
        };
        assert_eq!(stats.replay_chapter_proof(&request).unwrap().text, "start");
        let checkpoint_path =
            crate::writing_stats::checkpoint::checkpoint_path(root.path(), "desk", "chapter");
        std::fs::remove_file(checkpoint_path).unwrap();
        append_checkpoint(root.path(), &make_checkpoint("new checkpoint")).unwrap();
        assert_eq!(
            stats.replay_chapter_proof(&request).unwrap().text,
            "new checkpoint"
        );
    }

    #[test]
    fn automatic_replay_reuses_a_recent_view_but_rechecks_after_expiry() {
        let root = tempfile::tempdir().unwrap();
        let checkpoint = ProofCheckpoint::new(
            "chapter",
            "desk",
            0,
            "session",
            1,
            "start",
            &content_hash_of_text("start"),
            "",
            "base",
        );
        append_checkpoint(root.path(), &checkpoint).unwrap();
        let stats = StatsApi::new(root.path());
        let request = ProofReplayRequest {
            chapter_id: "chapter".into(),
            device_id: "desk".into(),
            target_index: Some(0),
            ..Default::default()
        };
        assert_eq!(stats.replay_chapter_proof(&request).unwrap().text, "start");
        let key = ("chapter".to_owned(), "desk".to_owned());
        let checked_at = || stats.replay_cache.lock().unwrap()[&key].checked_at;
        let first = checked_at();
        assert_eq!(
            stats
                .replay_chapter_proof_frame(&request, true)
                .unwrap()
                .text,
            "start"
        );
        assert_eq!(
            checked_at(),
            first,
            "automatic stepping must not renew the disk check"
        );
        let expired = first - CHAPTER_REPLAY_RECHECK_INTERVAL;
        stats
            .replay_cache
            .lock()
            .unwrap()
            .get_mut(&key)
            .unwrap()
            .checked_at = expired;
        stats.replay_chapter_proof_frame(&request, true).unwrap();
        assert!(checked_at() > expired);
        let recent = std::time::Instant::now() - std::time::Duration::from_millis(100);
        stats
            .replay_cache
            .lock()
            .unwrap()
            .get_mut(&key)
            .unwrap()
            .checked_at = recent;
        stats.replay_chapter_proof(&request).unwrap();
        assert!(checked_at() > recent, "manual seeking always checks disk");
    }
}
