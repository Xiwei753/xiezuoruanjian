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
    pub fn get_today_stats_summary(&self) -> Result<Value> {
        self.get_today_stats_summary_for_project(None)
    }

    pub(crate) fn get_today_stats_summary_for_project(
        &self,
        project_id: Option<&str>,
    ) -> Result<Value> {
        let today = crate::writing_stats::calendar::local_today_date();
        let range = DateRange {
            start_date: today.clone(),
            end_date: today,
        };
        self.get_stats_summary_for_project(&range, project_id)
    }

    pub fn get_stats_summary(&self, range: &DateRange) -> Result<Value> {
        self.get_stats_summary_for_project(range, None)
    }

    fn get_stats_summary_for_project(
        &self,
        range: &DateRange,
        project_id: Option<&str>,
    ) -> Result<Value> {
        self.ensure_migrated()?;
        let mut events = self.load_global_events_range(&range.start_date, &range.end_date)?;
        let mut segments = self
            .store
            .load_segments_range(&range.start_date, &range.end_date)?;
        if let Some(project_id) = project_id {
            events.retain(|event| event.project_id == project_id);
            segments.retain(|segment| segment.project_id == project_id);
        }
        let measured = project_measured_sessions(
            &events,
            &segments,
            Some((&range.start_date, &range.end_date)),
        )?;
        let mut proj = project_events(&events, 60, None);
        proj.summary.total_active_seconds = measured.total_active_seconds;
        proj.summary.total_sessions = u32::try_from(measured.session_count).unwrap_or(u32::MAX);

        Ok(summary_json(range, &proj.summary))
    }

    pub fn get_stats_by_project(&self, range: &DateRange) -> Result<Value> {
        self.ensure_migrated()?;
        let events = self.load_global_events_range(&range.start_date, &range.end_date)?;
        let segments = self
            .store
            .load_segments_range(&range.start_date, &range.end_date)?;
        let breakdown = project_measured_session_breakdown(
            &segments,
            Some((&range.start_date, &range.end_date)),
        );
        let mut proj = project_events(&events, 60, None);
        apply_measured_session_breakdown(&mut proj, &breakdown);
        let projects: Vec<Value> = proj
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
            .collect();

        Ok(serde_json::json!({
            "range": {
                "startDate": range.start_date,
                "endDate": range.end_date,
            },
            "projects": projects,
        }))
    }

    pub fn get_stats_by_chapter(&self, range: &DateRange) -> Result<Value> {
        self.ensure_migrated()?;
        let events = self.load_global_events_range(&range.start_date, &range.end_date)?;
        let segments = self
            .store
            .load_segments_range(&range.start_date, &range.end_date)?;
        let breakdown = project_measured_session_breakdown(
            &segments,
            Some((&range.start_date, &range.end_date)),
        );
        let mut proj = project_events(&events, 60, None);
        apply_measured_session_breakdown(&mut proj, &breakdown);
        let chapters: Vec<Value> = proj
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
            .collect();

        Ok(serde_json::json!({
            "range": {
                "startDate": range.start_date,
                "endDate": range.end_date,
            },
            "chapters": chapters,
        }))
    }

    pub fn get_stats_by_device(&self, range: &DateRange) -> Result<Value> {
        self.ensure_migrated()?;
        let events = self.load_global_events_range(&range.start_date, &range.end_date)?;
        let segments = self
            .store
            .load_segments_range(&range.start_date, &range.end_date)?;
        let breakdown = project_measured_session_breakdown(
            &segments,
            Some((&range.start_date, &range.end_date)),
        );
        let mut proj = project_events(&events, 60, None);
        apply_measured_session_breakdown(&mut proj, &breakdown);
        let devices: Vec<Value> = proj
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
            .collect();

        Ok(serde_json::json!({
            "range": {
                "startDate": range.start_date,
                "endDate": range.end_date,
            },
            "devices": devices,
        }))
    }

    pub fn get_stats_by_device_class(&self, range: &DateRange) -> Result<Value> {
        self.ensure_migrated()?;
        let events = self.load_global_events_range(&range.start_date, &range.end_date)?;
        let segments = self
            .store
            .load_segments_range(&range.start_date, &range.end_date)?;
        let breakdown = project_measured_session_breakdown(
            &segments,
            Some((&range.start_date, &range.end_date)),
        );
        let mut proj = project_events(&events, 60, None);
        apply_measured_session_breakdown(&mut proj, &breakdown);
        let classes: Vec<Value> = proj
            .per_device_class
            .values()
            .map(|c| {
                serde_json::json!({
                    "deviceClass": c.device_class,
                    "deviceCount": c.device_count,
                    "totalHumanTypedChars": c.total_human_typed_chars,
                    "totalNetDeltaChars": c.total_net_delta_chars,
                    "activeSeconds": c.active_seconds,
                })
            })
            .collect();

        Ok(serde_json::json!({
            "range": {
                "startDate": range.start_date,
                "endDate": range.end_date,
            },
            "deviceClasses": classes,
        }))
    }

    /// 单个作品的历史写作档案（#934）。
    ///
    /// 只读本地事件历史（`events.local` 不同步），不写任何缓存账本；
    /// 作品没有任何人工输入时返回全 0 且无首次写作日期。
    pub fn get_project_lifetime_stats(&self, project_id: &str) -> Result<ProjectLifetimeStatsAgg> {
        self.ensure_migrated()?;
        let events = self.load_global_events_for_project(project_id)?;
        Ok(project_lifetime_stats(&events, project_id))
    }

    /// 统计页 Explorer 一次性快照（#944）：生涯摘要 + 四张时段卡 + 当前选中时段详情。
    ///
    /// 一次 [`StatsStore::load_all_events`] 读盘，所有时段共用同一份事件：
    /// 不逐卡重复扫描事件文件，也不让端侧各自算天数、纪录或趋势。
    ///
    /// - `preset` 固定为 `"last7Days"` / `"last30Days"` / `"last6Months"` /
    ///   `"lifetime"` / `"custom"`；`custom` 必须带有效自选区间；
    /// - `custom_start` / `custom_end` 是可选的用户自选闭区间（同给同给）；
    /// - 生涯/纪录/平均/趋势的口径全部由 Core 决定，端侧只做展示。
    pub fn get_explorer_snapshot(
        &self,
        preset: &str,
        custom_start: Option<&str>,
        custom_end: Option<&str>,
    ) -> Result<WritingStatsExplorerDto> {
        let (snapshot, _) =
            self.get_explorer_snapshot_with_history(preset, custom_start, custom_end, false)?;
        Ok(snapshot)
    }

    /// Shares this query's merged contribution facts with its two detail projections.
    pub(crate) fn get_explorer_snapshot_with_history(
        &self,
        preset: &str,
        custom_start: Option<&str>,
        custom_end: Option<&str>,
        elapsed_pace: bool,
    ) -> Result<(WritingStatsExplorerDto, Vec<ContributionEvent>)> {
        self.ensure_migrated()?;
        let (preset, custom_range) =
            calendar::parse_explorer_query(preset, custom_start, custom_end)?;
        let today = calendar::local_today_date();

        let (events, contributions) = self.load_global_events_and_contributions()?;
        let segments = self.store.load_all_segments()?;
        let career = project_all_time_stats_with_sessions(&events, &segments)?;
        let history_scope = self.history_scope();
        // 覆盖起点必须来自完整事件集合，不能用被区间截断后的 daily 投影。
        let coverage_anchor = events_coverage_anchor(&events);
        let first_writing_date = career.daily_human_typed_chars.keys().next().cloned();
        let last_writing_date = career.daily_human_typed_chars.keys().next_back().cloned();

        let elapsed_days = elapsed_calendar_days(first_writing_date.as_deref(), &today)?;
        let lifetime = WritingStatsLifetimeDto {
            total_human_typed_chars: career.total_human_typed_chars,
            verified_typed_chars: career.verified_typed_chars,
            first_writing_date: first_writing_date.clone(),
            last_writing_date,
            elapsed_calendar_days: elapsed_days,
            writing_days: career.writing_days,
            // 生涯日均按自然日历天数（首次写作日到今天）均摊，不排除休息日。
            average_chars_per_day: average_chars_per_day(
                career.total_human_typed_chars,
                elapsed_days,
            ),
            timed_human_typed_chars: career.timed_human_typed_chars,
            measured_writing_seconds: career.total_active_seconds,
            average_chars_per_hour: average_chars_per_hour(
                career.timed_human_typed_chars,
                career.total_active_seconds,
            ),
            has_measured_timing: career.total_active_seconds > 0,
        };

        // 四张时段卡顺序固定：近七天、近三十天、近半年、自选区间。
        let mut period_cards = Vec::with_capacity(calendar::PERIOD_CARD_PRESETS.len());
        for card_preset in calendar::PERIOD_CARD_PRESETS {
            period_cards.push(period_card(
                card_preset,
                &events,
                &segments,
                &today,
                first_writing_date.as_deref(),
                custom_range.as_ref(),
            )?);
        }

        let range = calendar::resolve_range(
            preset,
            &today,
            first_writing_date.as_deref(),
            custom_range.as_ref(),
        )?;
        // 生涯在上面已经聚合过，直接复用；其余时段在区间过滤后独立聚合。
        let selected_stats = match preset {
            StatsPreset::Lifetime => career,
            _ => project_range_stats_with_sessions(
                &events,
                &segments,
                &range.start_date,
                &range.end_date,
            )?,
        };
        let granularity = trend_granularity(preset, &range)?;
        let points = if preset == StatsPreset::Lifetime && first_writing_date.is_none() {
            // 完全没有人工输入时没有「首次写作所在月」，返回空点列，
            // 不靠补一个 0 月冒充生涯起点。
            Vec::new()
        } else {
            bucket_trend(
                &selected_stats.daily_human_typed_chars,
                granularity,
                &range.start_date,
                &range.end_date,
            )?
            .into_iter()
            .map(|point| WritingStatsTrendPointDto {
                date: point.date,
                human_typed_chars: point.human_typed_chars,
            })
            .collect()
        };

        // 选中时段的日均按区间自然日历天数均摊（含无输入日），与时段卡同口径。
        let selected_days = calendar::day_span_inclusive(&range.start_date, &range.end_date)?;
        // 逐日热力格与 selected 同一份区间投影，和 trend 的周/月聚合无关。
        let heatmap_days = build_heatmap_days(
            &range.start_date,
            &range.end_date,
            &selected_stats.daily_human_typed_chars,
            coverage_anchor.as_deref(),
            &today,
            history_scope == "partialSync",
        )?;

        let mut snapshot = WritingStatsExplorerDto {
            history_scope,
            lifetime,
            period_cards,
            selected: WritingStatsSelectedPeriodDto {
                preset: preset.as_str().to_string(),
                range: date_range_dto(&range),
                total_human_typed_chars: selected_stats.total_human_typed_chars,
                verified_typed_chars: selected_stats.verified_typed_chars,
                total_active_seconds: selected_stats.total_active_seconds,
                writing_days: selected_stats.writing_days,
                average_chars_per_day: average_chars_per_day(
                    selected_stats.total_human_typed_chars,
                    selected_days,
                ),
                timed_human_typed_chars: selected_stats.timed_human_typed_chars,
                measured_writing_seconds: selected_stats.total_active_seconds,
                average_chars_per_hour: average_chars_per_hour(
                    selected_stats.timed_human_typed_chars,
                    selected_stats.total_active_seconds,
                ),
                has_measured_timing: selected_stats.total_active_seconds > 0,
                heatmap_days,
                records: records_dto(&selected_stats),
                trend: WritingStatsTrendDto {
                    granularity: granularity.as_str().to_string(),
                    points,
                },
            },
            contributions: None,
            star_map: None,
        };
        if elapsed_pace {
            let days = self.elapsed_pace_days(&events)?;
            let project = |range: Option<&DateRangeDto>| {
                let (chars, ms) = days
                    .iter()
                    .filter(|(day, _)| {
                        range.is_none_or(|r| **day >= r.start_date && **day <= r.end_date)
                    })
                    .fold((0u64, 0u64), |(chars, ms), (_, &(c, t))| {
                        (chars + c, ms + t)
                    });
                let seconds = ms / 1_000;
                (
                    chars,
                    seconds,
                    average_chars_per_hour(chars, seconds),
                    seconds > 0,
                )
            };
            let lifetime = &mut snapshot.lifetime;
            (
                lifetime.timed_human_typed_chars,
                lifetime.measured_writing_seconds,
                lifetime.average_chars_per_hour,
                lifetime.has_measured_timing,
            ) = project(None);
            let selected = &mut snapshot.selected;
            (
                selected.timed_human_typed_chars,
                selected.measured_writing_seconds,
                selected.average_chars_per_hour,
                selected.has_measured_timing,
            ) = project(Some(&selected.range));
            for card in &mut snapshot.period_cards {
                if let Some(range) = &card.range {
                    (
                        card.timed_human_typed_chars,
                        card.measured_writing_seconds,
                        card.average_chars_per_hour,
                        card.has_measured_timing,
                    ) = project(Some(range));
                }
            }
        }
        Ok((snapshot, contributions))
    }

    /// 每日码字日历快照（#956）：指定公历年的逐日人工输入真值。
    ///
    /// 与 Explorer 一样一次 [`StatsStore::load_all_events`] 读盘，复用
    /// `project_range_stats` 的 `daily_human_typed_chars` 投影；不把周/月
    /// 趋势点拆成假每日值。已过但无记录的日期为 0；未来日期按日期字段
    /// 原样给出，由端侧标记为「未到」而不是「没写作」。
    ///
    /// `intensity` 由 Core 从该年正数日的字数分布分级（0–4，见
    /// [`heatmap_intensity_thresholds`]），端侧不重算人工字数；非法年份
    /// 返回结构化错误，不造全年零数据。
    pub fn get_heatmap_snapshot(&self, year: i32) -> Result<WritingStatsHeatmapDto> {
        self.ensure_migrated()?;
        validate_heatmap_year(year)?;
        let start_date = format!("{year:04}-01-01");
        let end_date = format!("{year:04}-12-31");

        let events = self.load_global_events_all()?;
        // 覆盖范围与 Explorer 同源：更早未建立记录、或统计同步失败的区间不能画成真实 0。
        let history_scope = self.history_scope();
        let sync_incomplete = history_scope == "partialSync";
        let coverage_anchor = events_coverage_anchor(&events);
        let today = calendar::local_today_date();
        let stats = project_range_stats(&events, &start_date, &end_date)?;
        let days = build_heatmap_days(
            &start_date,
            &end_date,
            &stats.daily_human_typed_chars,
            coverage_anchor.as_deref(),
            &today,
            sync_incomplete,
        )?;

        Ok(WritingStatsHeatmapDto {
            year,
            start_date,
            end_date,
            history_scope,
            days,
        })
    }

    /// 统计面板一次性快照（#935）：一次读盘，按 Core 本地业务日历切分
    /// 今日 / 本周（周一开始）/ 本月，本周范围的作品、章节、设备与速度曲线
    /// 都从同一份投影取。
    ///
    /// 面板不再逐个 Getter 重复 `load_events_range + project_events` 连续扫描
    /// 事件文件；日期口径统一由 Core 日历决定，平台端不自己算周一起始。
    pub fn get_dashboard_snapshot(&self) -> Result<Value> {
        self.ensure_migrated()?;
        let today = crate::writing_stats::calendar::local_today_date();
        let week_start = crate::writing_stats::calendar::week_start_date(&today)?;
        let month_start = crate::writing_stats::calendar::month_start_date(&today)?;

        // 一次读盘覆盖本周与本月的最早起点；两个范围外的事件不参与。
        let load_start = if week_start <= month_start {
            week_start.as_str()
        } else {
            month_start.as_str()
        };
        let events = self.load_global_events_range(load_start, &today)?;

        let today_events = events_within(&events, &today, &today);
        let week_events = events_within(&events, &week_start, &today);
        let month_events = events_within(&events, &month_start, &today);

        let segments = self.store.load_segments_range(load_start, &today)?;
        let measured_today =
            project_measured_sessions(&today_events, &segments, Some((&today, &today)))?;
        let measured_week =
            project_measured_sessions(&week_events, &segments, Some((&week_start, &today)))?;
        let measured_month =
            project_measured_sessions(&month_events, &segments, Some((&month_start, &today)))?;

        let mut today_summary = project_events(&today_events, 60, None).summary;
        let mut week_projection = project_events(&week_events, 60, None);
        let mut month_summary = project_events(&month_events, 60, None).summary;
        let week_breakdown =
            project_measured_session_breakdown(&segments, Some((&week_start, &today)));
        apply_measured_session_breakdown(&mut week_projection, &week_breakdown);
        week_projection.summary.total_active_seconds = measured_week.total_active_seconds;
        week_projection.summary.total_sessions =
            u32::try_from(measured_week.session_count).unwrap_or(u32::MAX);
        today_summary.total_active_seconds = measured_today.total_active_seconds;
        today_summary.total_sessions =
            u32::try_from(measured_today.session_count).unwrap_or(u32::MAX);
        month_summary.total_active_seconds = measured_month.total_active_seconds;
        month_summary.total_sessions =
            u32::try_from(measured_month.session_count).unwrap_or(u32::MAX);

        let today_range = DateRange {
            start_date: today.clone(),
            end_date: today.clone(),
        };
        let week_range = DateRange {
            start_date: week_start,
            end_date: today.clone(),
        };
        let month_range = DateRange {
            start_date: month_start,
            end_date: today,
        };

        Ok(serde_json::json!({
            // 顶层 range 描述排行/曲线所在的统计口径：本周。
            "range": {
                "startDate": week_range.start_date,
                "endDate": week_range.end_date,
            },
            "today": summary_json(&today_range, &today_summary),
            "week": summary_json(&week_range, &week_projection.summary),
            "month": summary_json(&month_range, &month_summary),
            "projects": project_records_json(&week_projection),
            "chapters": chapter_records_json(&week_projection),
            "devices": device_records_json(&week_projection),
            "speedCurve": {
                "range": {
                    "startDate": week_range.start_date,
                    "endDate": week_range.end_date,
                },
                "bucketMinutes": 60,
                "buckets": speed_buckets_json(&week_projection),
            },
        }))
    }

    pub fn get_speed_curve(&self, range: &DateRange, bucket_minutes: u32) -> Result<Value> {
        // 钳到至少 1 分钟，避免 bucket_ms = 0 导致速度曲线死循环
        let bucket_minutes = bucket_minutes.max(1);
        self.ensure_migrated()?;
        let events = self.load_global_events_range(&range.start_date, &range.end_date)?;
        let proj = project_events(&events, bucket_minutes, None);

        let bucket_json: Vec<Value> = proj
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
            .collect();

        Ok(serde_json::json!({
            "range": {
                "startDate": range.start_date,
                "endDate": range.end_date,
            },
            "bucketMinutes": bucket_minutes,
            "buckets": bucket_json,
        }))
    }

    /// 记录写作事件 — 只持久化事件，不再调 aggregate_single_event。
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
    pub fn get_starmap_stats(
        &self,
        start_date: &str,
        end_date: &str,
        project_id: Option<&str>,
        current_texts: &[CurrentTextSnapshot],
        metas: &[crate::writing_stats::projection::StarMapStatsMeta],
    ) -> Result<crate::writing_stats::projection::StarMapStatsAgg> {
        self.ensure_migrated()?;
        let events = self
            .contribution_store
            .load_events_range(start_date, end_date)?;
        self.starmap_stats_from_history(
            start_date,
            end_date,
            project_id,
            current_texts,
            metas,
            &events,
        )
    }

    /// The projection also accepts complete history: it applies the same business-date bounds.
    pub(crate) fn starmap_stats_from_history(
        &self,
        start_date: &str,
        end_date: &str,
        project_id: Option<&str>,
        current_texts: &[CurrentTextSnapshot],
        metas: &[crate::writing_stats::projection::StarMapStatsMeta],
        events: &[ContributionEvent],
    ) -> Result<crate::writing_stats::projection::StarMapStatsAgg> {
        let segments = self.store.load_segments_range(start_date, end_date)?;
        Ok(crate::writing_stats::projection::project_starmap_stats(
            events,
            &segments,
            current_texts,
            metas,
            start_date,
            end_date,
            project_id,
        ))
    }

    pub fn replay_starmap_creation_history_json(
        &self,
        request: &crate::writing_stats::starmap_creation_history::CreationHistoryRequest,
    ) -> Result<String> {
        let generation = self.contribution_store.storage_fingerprint();
        let mut cache = self
            .starmap_creation_history
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !cache
            .as_ref()
            .is_some_and(|(cached, id, _)| *cached == generation && id == &request.starmap_id)
        {
            *cache = Some((
                generation,
                request.starmap_id.clone(),
                crate::writing_stats::starmap_creation_history::CreationHistory::open(
                    &self.contribution_store,
                    &request.starmap_id,
                )?,
            ));
        }
        let (_, _, session) = cache
            .as_mut()
            .ok_or_else(|| crate::error::Error::Other("missing creation history session".into()))?;
        Ok(serde_json::to_string(&session.frame(request)?)?)
    }

    pub fn replay_starmap_proof(
        &self,
        request: &crate::writing_stats::starmap_replay::StarMapReplayRequest,
    ) -> Result<crate::writing_stats::starmap_replay::StarMapReplayFrame> {
        // 同步直接落盘不会经过本地追加，不能用 generation 文件判断失效。
        let generation = self.contribution_store.storage_fingerprint();
        let key = format!("{}|{}", request.starmap_id, request.device_id);
        let session = {
            let mut cache = self
                .starmap_replay_cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match cache.get(&key) {
                Some((cached, session)) if *cached == generation => session.clone(),
                _ => {
                    let session = std::sync::Arc::new(std::sync::Mutex::new(
                        crate::writing_stats::starmap_replay::StarMapReplaySession::open(
                            &self.contribution_store,
                            request,
                        )?,
                    ));
                    cache.insert(key, (generation, session.clone()));
                    session
                }
            }
        };
        let mut session = session
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Ok(session.frame_at(request))
    }

    pub fn export_starmap_proof(
        &self,
        starmap_id: &str,
        device_id: &str,
    ) -> Result<crate::writing_stats::starmap_replay::StarMapProofExportPackage> {
        crate::writing_stats::starmap_replay::export_starmap_proof(
            &self.contribution_store,
            starmap_id,
            device_id,
        )
    }

    pub fn list_starmap_proof_checkpoints(
        &self,
        device_id: &str,
        starmap_id: &str,
    ) -> Result<Vec<crate::writing_stats::starmap_checkpoint::StarMapProofCheckpoint>> {
        crate::writing_stats::starmap_checkpoint::load_starmap_checkpoints(
            self.contribution_store.app_data_root(),
            device_id,
            starmap_id,
        )
    }

    /// 幂等记录一批 AI 方向事件。请求输入与模型响应输出分别是独立事件，
    /// 调用方在请求发出 / 响应完成时各调用一次，不随对象修改数量复制。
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
    pub fn get_contribution_stats(
        &self,
        start_date: &str,
        end_date: &str,
        project_id: Option<&str>,
        actor: Option<&str>,
        object_type: Option<&str>,
        device_id: Option<&str>,
        current_texts: &[CurrentTextSnapshot],
    ) -> Result<ContributionStatsAgg> {
        let all_events = self.contribution_store.load_all_events()?;
        self.contribution_stats_from_history(
            start_date,
            end_date,
            project_id,
            actor,
            object_type,
            device_id,
            current_texts,
            &all_events,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn contribution_stats_from_history(
        &self,
        start_date: &str,
        end_date: &str,
        project_id: Option<&str>,
        actor: Option<&str>,
        object_type: Option<&str>,
        device_id: Option<&str>,
        current_texts: &[CurrentTextSnapshot],
        all_events: &[ContributionEvent],
    ) -> Result<ContributionStatsAgg> {
        // 当前保留内容来自完整历史；素材归属以当前快照为准，原先在其它
        // 项目或设备发生的编辑不能丢掉。日期、项目、设备只过滤历史操作量。
        let retained = project_contribution_retained(all_events, current_texts, actor, object_type);

        // 历史操作量按查询条件过滤；范围外事件仍保留在保留来源投影中。
        let mut events: Vec<_> = all_events
            .iter()
            .filter(|event| {
                let date = if event.local_date.is_empty() {
                    crate::writing_stats::calendar::local_date_at(event.occurred_at_ms)
                        .unwrap_or_default()
                } else {
                    event.local_date.clone()
                };
                !date.is_empty()
                    && date.as_str() >= start_date
                    && date.as_str() <= end_date
                    && project_id.is_none_or(|value| event.project_id == value)
                    && actor.is_none_or(|value| event.actor.as_str() == value)
                    && object_type.is_none_or(|value| event.object_type.as_str() == value)
                    && device_id.is_none_or(|value| event.origin_device_id == value)
            })
            .cloned()
            .collect();
        events.sort_by(|left, right| {
            left.occurred_at_ms
                .cmp(&right.occurred_at_ms)
                .then_with(|| left.event_id.cmp(&right.event_id))
        });

        // AI 请求输入 / 模型响应输出只按各自事件自带的日期、项目、设备和
        // actor 过滤。对象类型过滤不适用于 AI 会话事实，指定对象类型时不混入
        // 方向统计。
        let ai_usage_events: Vec<_> = self
            .ai_usage_store
            .load_all_events()?
            .into_iter()
            .filter(|event| {
                let date = event.business_date();
                !date.is_empty()
                    && date.as_str() >= start_date
                    && date.as_str() <= end_date
                    && project_id.is_none_or(|value| event.project_id == value)
                    && actor.is_none_or(|value| value == "ai")
                    && object_type.is_none()
                    && device_id.is_none_or(|value| event.origin_device_id == value)
            })
            .collect();
        let mut stats = project_contribution_history(&events, &ai_usage_events);
        merge_contribution_retained(&mut stats, &retained);
        Ok(stats)
    }

    /// 记录一次带证明细节的编辑事务；seq/哈希链由 store 串行补齐。
    pub fn record_proof_event(
        &self,
        event: WritingInputEvent,
        baseline_text: Option<&str>,
    ) -> Result<bool> {
        self.store.record_proof_event(event, baseline_text)
    }

    /// 按因果顺序批量写入同一章 journal 的本批证明事件。
    ///
    /// 序号/哈希仍由 store 串行补齐，但只在整批末尾对涉及的日分区各做一次
    /// `sync_all`，避免每个按键事件一次 fsync。
    pub(crate) fn record_proof_events(
        &self,
        items: Vec<(WritingInputEvent, Option<String>)>,
    ) -> Result<usize> {
        self.store.record_proof_events(items)
    }

    /// 本机某章节是否已有逐字证明事件。
    pub fn has_chapter_proof(&self, device_id: &str, chapter_id: &str) -> Result<bool> {
        self.store.has_chapter_proof(device_id, chapter_id)
    }

    /// 首次同步导入时写有来源标记的基线；不是人工输入事件。
    pub fn record_sync_import_baseline(
        &self,
        chapter_id: &str,
        text: &str,
        sync_event_id: &str,
        source_device_id: &str,
    ) -> Result<()> {
        self.store
            .record_sync_import_baseline(chapter_id, text, sync_event_id, source_device_id)
    }

    /// 封存无法重建原始事实的证明连续性缺口，并用当前真实正文建立新链基线。
    pub fn seal_proof_continuity_gap(
        &self,
        project_id: &str,
        volume_id: &str,
        chapter_id: &str,
        transaction_id: &str,
        event_id: &str,
        missing_fields: &[String],
        phase: &str,
        text: &str,
    ) -> Result<()> {
        self.store.seal_proof_continuity_gap(
            project_id,
            volume_id,
            chapter_id,
            transaction_id,
            event_id,
            missing_fields,
            phase,
            text,
        )
    }

    /// 读取某章节已封存的证明连续性缺口。
    pub fn load_proof_continuity_gaps(
        &self,
        device_id: &str,
        chapter_id: &str,
    ) -> Result<Vec<crate::writing_stats::proof::ProofContinuityGap>> {
        self.ensure_migrated()?;
        crate::writing_stats::checkpoint::load_continuity_gaps(
            self.store.app_data_root(),
            device_id,
            chapter_id,
        )
    }

    /// 正文保存后写入完整正文检查点。
    pub fn record_chapter_checkpoint(
        &self,
        project_id: &str,
        volume_id: &str,
        chapter_id: &str,
        text: &str,
        session_id: &str,
    ) -> Result<()> {
        self.store
            .record_chapter_checkpoints(project_id, volume_id, chapter_id, text, session_id)
    }

    /// 按章节回放证明事件，返回目标时刻的正文/选区与校验结果。
    pub fn replay_chapter_proof(
        &self,
        request: &crate::writing_stats::replay::ProofReplayRequest,
    ) -> Result<crate::writing_stats::replay::ProofReplayFrame> {
        self.replay_chapter_proof_frame(request, false)
    }

    pub(crate) fn replay_chapter_proof_frame(
        &self,
        request: &crate::writing_stats::replay::ProofReplayRequest,
        auto_advance: bool,
    ) -> Result<crate::writing_stats::replay::ProofReplayFrame> {
        let device_id = request.device_id.as_str();
        if matches!(device_id, "." | "..") || device_id.contains(['/', '\\']) {
            return Err(crate::Error::Other(
                "invalid proof replay device identifier".into(),
            ));
        }
        self.ensure_migrated()?;
        // Caller-provided text is not shared workspace state.
        if request.baseline_text.is_some() {
            let timeline = crate::writing_stats::replay::ChapterReplay::open(&self.store, request)?;
            return Ok(timeline.frame_at(request));
        }
        let generation = self.store.proof_generation();
        let key = (request.chapter_id.clone(), request.device_id.clone());
        let use_recent_disk_view = auto_advance && request.target_index.is_some();
        if use_recent_disk_view {
            let cached = self
                .replay_cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get(&key)
                .filter(|cached| {
                    cached.generation == generation
                        && cached.checked_at.elapsed() < CHAPTER_REPLAY_RECHECK_INTERVAL
                })
                .map(|cached| cached.timeline.clone());
            if let Some(timeline) = cached {
                return Ok(timeline.frame_at(request));
            }
        }
        let checked_at = std::time::Instant::now();
        let disk_fingerprint = self
            .store
            .replay_storage_fingerprint(&request.chapter_id, &request.device_id)?;
        let cached = self
            .replay_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get_mut(&key)
            .filter(|cached| {
                cached.generation == generation && cached.disk_fingerprint == disk_fingerprint
            })
            .map(|cached| {
                cached.checked_at = checked_at;
                cached.timeline.clone()
            });
        if let Some(timeline) = cached {
            return Ok(timeline.frame_at(request));
        }
        let timeline = std::sync::Arc::new(crate::writing_stats::replay::ChapterReplay::open(
            &self.store,
            request,
        )?);
        let frame = timeline.frame_at(request);
        self.replay_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(
                key,
                CachedChapterReplay {
                    generation,
                    disk_fingerprint,
                    checked_at,
                    timeline,
                },
            );
        Ok(frame)
    }

    /// 导出离线可校验的章节证明包。
    pub fn export_chapter_proof(
        &self,
        chapter_id: &str,
        device_id: &str,
    ) -> Result<crate::writing_stats::replay::ProofExportPackage> {
        self.ensure_migrated()?;
        crate::writing_stats::replay::export_chapter_proof(&self.store, chapter_id, device_id)
    }

    /// 列出某设备/章节的完整正文检查点。
    pub fn load_proof_checkpoints(
        &self,
        device_id: &str,
        chapter_id: &str,
    ) -> Result<Vec<crate::writing_stats::checkpoint::ProofCheckpoint>> {
        crate::writing_stats::checkpoint::load_checkpoints(
            self.store.app_data_root(),
            device_id,
            chapter_id,
        )
    }

    /// 记录一段平台已测量的前台写作计时切片。
    ///
    /// Core 负责补齐设备身份、按本地日期切分并幂等持久化；平台端只上报
    /// 单调时钟测得的真实片段，不自行计算速度。
    pub fn record_activity_segment(&self, segment: WritingActivitySegment) -> Result<()> {
        self.ensure_migrated()?;
        self.store.record_activity_segments(vec![segment])?;
        Ok(())
    }

    /// 批量记录计时切片（用于异步队列一次提交多段）。
    pub fn record_activity_segments(&self, segments: Vec<WritingActivitySegment>) -> Result<usize> {
        self.ensure_migrated()?;
        self.store.record_activity_segments(segments)
    }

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

    fn elapsed_pace_dir(&self) -> std::path::PathBuf {
        self.store
            .app_data_root()
            .join("stats")
            .join("elapsed-pace.local")
    }

    /// 仅保存本次会话的时钟区间，字数仍从既有事实记录读取。
    pub(crate) fn checkpoint_elapsed_pace(&self, launched_at_ms: i64, now_ms: i64) -> Result<()> {
        self.sample_and_checkpoint_elapsed_pace(launched_at_ms, now_ms)
            .map(|_| ())
    }

    pub(crate) fn sample_and_checkpoint_elapsed_pace(
        &self,
        launched_at_ms: i64,
        now_ms: i64,
    ) -> Result<WritingSessionPaceDto> {
        let (first, chars) = self.session_pace_sample(launched_at_ms, now_ms)?;
        let Some(first_ms) = first else {
            return Ok(WritingSessionPaceDto::default());
        };
        let dir = self.elapsed_pace_dir();
        std::fs::create_dir_all(&dir)?;
        crate::storage::atomic_write_string(
            &dir.join(format!("{launched_at_ms}.json")),
            &serde_json::to_string(&(first_ms, now_ms))?,
        )?;
        Ok(writing_session_pace(first_ms, now_ms, chars))
    }

    fn elapsed_pace_days(
        &self,
        events: &[WritingInputEvent],
    ) -> Result<std::collections::BTreeMap<String, (u64, u64)>> {
        let Some(device_id) = self.store.load_origin_device_id() else {
            return Ok(Default::default());
        };
        let files = match std::fs::read_dir(self.elapsed_pace_dir()) {
            Ok(files) => files,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Default::default()),
            Err(e) => return Err(e.into()),
        };
        let mut intervals: Vec<(i64, i64)> = Vec::new();
        for file in files {
            let path = file?.path();
            if path.extension().is_some_and(|ext| ext == "json") {
                intervals.push(serde_json::from_str(&std::fs::read_to_string(path)?)?);
            }
        }
        intervals.sort_unstable();
        let mut union: Vec<(i64, i64)> = Vec::new();
        for (start, end) in intervals {
            if let Some(last) = union.last_mut().filter(|last| start <= last.1) {
                last.1 = last.1.max(end);
            } else {
                union.push((start, end));
            }
        }
        let mut days = std::collections::BTreeMap::<String, (u64, u64)>::new();
        for &(start, end) in &union {
            let mut cursor = start;
            while cursor < end {
                let day = chrono::DateTime::from_timestamp_millis(cursor)
                    .ok_or_else(|| crate::Error::Other("invalid elapsed pace timestamp".into()))?
                    .with_timezone(&chrono::Local)
                    .format("%Y-%m-%d")
                    .to_string();
                let next = super::session::next_local_midnight_ms(cursor)?
                    .unwrap_or(end)
                    .min(end);
                days.entry(day).or_default().1 += next.abs_diff(cursor);
                cursor = next;
            }
        }
        for event in events
            .iter()
            .filter(|event| counts_for_pace(event, &device_id))
        {
            let time = event.timestamp_ms;
            let index = union.partition_point(|&(start, _)| start <= time);
            if index > 0 && time <= union[index - 1].1 {
                days.entry(event.business_date()).or_default().0 += u64::from(event.inserted_chars);
            }
        }
        Ok(days)
    }

    /// 本机本次启动的会话速度；从第一笔已验证输入开始，切换作品或休息不停表。
    pub(crate) fn get_session_pace_at(
        &self,
        launched_at_ms: i64,
        now_ms: i64,
    ) -> Result<WritingSessionPaceDto> {
        let (first_ms, chars_typed) = self.session_pace_sample(launched_at_ms, now_ms)?;
        let Some(first_ms) = first_ms else {
            return Ok(WritingSessionPaceDto::default());
        };
        Ok(writing_session_pace(first_ms, now_ms, chars_typed))
    }

    fn session_pace_sample(&self, launched_at_ms: i64, now_ms: i64) -> Result<(Option<i64>, u64)> {
        self.ensure_migrated()?;
        let Some(device_id) = self.store.load_origin_device_id() else {
            return Ok((None, 0));
        };
        if now_ms < launched_at_ms {
            return Ok((None, 0));
        }
        let events = self.load_global_events_in_window(launched_at_ms, now_ms, Some(&device_id))?;
        Ok(events
            .iter()
            .filter(|event| counts_for_pace(event, &device_id))
            .fold((None, 0u64), |(first_ms, chars), event| {
                let first_ms = first_ms.unwrap_or(event.timestamp_ms);
                (
                    Some(first_ms.min(event.timestamp_ms)),
                    chars + u64::from(event.inserted_chars),
                )
            }))
    }

    /// 「当前写作速度」：以调用时刻为终点的实时纯输入速度。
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

fn date_range_dto(range: &DateRange) -> DateRangeDto {
    DateRangeDto {
        start_date: range.start_date.clone(),
        end_date: range.end_date.clone(),
    }
}

fn record_dto(record: Option<&StatsRecord>) -> WritingStatsRecordDto {
    match record {
        Some(record) => WritingStatsRecordDto {
            date: Some(record.date.clone()),
            end_date: record.end_date.clone(),
            value: Some(record.value),
        },
        None => WritingStatsRecordDto {
            date: None,
            end_date: None,
            value: None,
        },
    }
}

fn records_dto(stats: &RangeStatsAgg) -> WritingStatsRecordsDto {
    WritingStatsRecordsDto {
        best_day: record_dto(stats.best_day.as_ref()),
        fastest_hour: record_dto(stats.fastest_hour.as_ref()),
        longest_session: record_dto(stats.longest_session.as_ref()),
        longest_streak: record_dto(stats.longest_streak.as_ref()),
    }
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
