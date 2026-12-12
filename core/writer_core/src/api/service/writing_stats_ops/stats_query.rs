//! 写作统计查询 API。
//!
//! 从 [`super`] 拆出：今日/指定区间汇总、当前速度与会话节奏、写作档案、
//! 统计面板、Explorer 快照与热度日历。日历口径仍由 Core 本地时区决定。

use super::*;

impl WriterCoreApi {
    /// 「今天」的写作汇总。日历日由 Core 本地时区口径决定，平台端不传日期。
    pub fn get_today_writing_stats_summary(
        &self,
    ) -> ApiResult<crate::api::types::WritingStatsSummaryDto> {
        let value = self
            .core_write()
            .get_today_writing_stats_summary()
            .map_err(Into::<WriterError>::into)?;
        serde_json::from_value(value).map_err(Into::into)
    }

    /// 今日写作进度按作品汇总，与全局汇总使用同一日历口径。
    pub fn get_today_project_writing_stats_summary(
        &self,
        project_id: &str,
    ) -> ApiResult<serde_json::Value> {
        self.core_write()
            .get_stats_api()
            .get_today_stats_summary_for_project(Some(project_id))
            .map_err(Into::into)
    }

    pub fn get_today_project_writing_stats_summary_json(
        &self,
        project_id: &str,
    ) -> ApiResult<String> {
        Self::json_string(&self.get_today_project_writing_stats_summary(project_id)?)
    }

    /// 「当前写作速度」：以调用时刻为终点，回看 `window_seconds` 秒的纯输入速度。
    #[allow(clippy::cast_possible_truncation)]
    pub fn get_current_writing_speed(
        &self,
        window_seconds: u32,
    ) -> ApiResult<crate::api::types::CurrentWritingSpeedDto> {
        let speed = self
            .core_write()
            .get_current_writing_speed(window_seconds)
            .map_err(Into::<WriterError>::into)?;
        Ok(crate::api::types::CurrentWritingSpeedDto {
            window_seconds: speed.window_seconds,
            sampled_at_ms: speed.sampled_at_ms,
            chars_typed: speed.chars_typed,
            chars_per_minute: speed.chars_per_minute as f32,
        })
    }

    pub fn get_writing_session_pace_json(&self, launched_at_ms: i64) -> ApiResult<String> {
        let pace = self
            .core_write()
            .get_stats_api()
            .get_session_pace_at(launched_at_ms, chrono::Utc::now().timestamp_millis())
            .map_err(Into::<WriterError>::into)?;
        Self::json_string(&pace)
    }

    pub fn checkpoint_writing_session_pace(&self, launched_at_ms: i64) -> ApiResult<()> {
        self.core_write()
            .get_stats_api()
            .checkpoint_elapsed_pace(launched_at_ms, chrono::Utc::now().timestamp_millis())
            .map_err(Into::<WriterError>::into)
    }

    #[allow(dead_code)] // 保留入口: 平台端按特性裁剪后仍保留的统计入口。
    pub(crate) fn sample_and_checkpoint_writing_session_pace(
        &self,
        launched_at_ms: i64,
    ) -> ApiResult<crate::api::types::WritingSessionPaceDto> {
        self.core_write()
            .get_stats_api()
            .sample_and_checkpoint_elapsed_pace(
                launched_at_ms,
                chrono::Utc::now().timestamp_millis(),
            )
            .map_err(Into::<WriterError>::into)
    }

    pub fn calculate_word_count(&self, text: &str) -> u32 {
        self.core_write().calculate_word_count(text)
    }

    pub fn get_writing_stats_summary(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> ApiResult<crate::api::types::WritingStatsSummaryDto> {
        let value = self
            .core_write()
            .get_writing_stats_summary(start_date, end_date)
            .map_err(Into::<WriterError>::into)?;
        serde_json::from_value(value).map_err(Into::into)
    }

    pub fn get_writing_stats_by_project(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> ApiResult<crate::api::types::ProjectStatsSummaryDto> {
        let value = self
            .core_write()
            .get_writing_stats_by_project(start_date, end_date)
            .map_err(Into::<WriterError>::into)?;
        serde_json::from_value(value).map_err(Into::into)
    }

    pub fn get_writing_stats_by_chapter(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> ApiResult<crate::api::types::ChapterStatsSummaryDto> {
        let value = self
            .core_write()
            .get_writing_stats_by_chapter(start_date, end_date)
            .map_err(Into::<WriterError>::into)?;
        serde_json::from_value(value).map_err(Into::into)
    }

    pub fn get_writing_stats_by_device(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> ApiResult<crate::api::types::DeviceStatsSummaryDto> {
        let value = self
            .core_write()
            .get_writing_stats_by_device(start_date, end_date)
            .map_err(Into::<WriterError>::into)?;
        serde_json::from_value(value).map_err(Into::into)
    }

    pub fn get_writing_speed_curve(
        &self,
        start_date: &str,
        end_date: &str,
        bucket_minutes: u32,
    ) -> ApiResult<crate::api::types::SpeedCurveSummaryDto> {
        let value = self
            .core_write()
            .get_writing_speed_curve(start_date, end_date, bucket_minutes)
            .map_err(Into::<WriterError>::into)?;
        serde_json::from_value(value).map_err(Into::into)
    }

    /// 单作品写作档案（#934）：开写日期、累计人工码字、单日最高纪录。
    pub fn get_project_writing_lifetime_stats(
        &self,
        project_id: &str,
    ) -> ApiResult<crate::api::types::ProjectWritingLifetimeStatsDto> {
        let stats = self
            .core_write()
            .get_project_writing_lifetime_stats(project_id)
            .map_err(Into::<WriterError>::into)?;
        Ok(crate::api::types::ProjectWritingLifetimeStatsDto {
            project_id: stats.project_id,
            created_at: stats.created_at,
            first_written_at: stats
                .first_written_at_ms
                .and_then(chrono::DateTime::from_timestamp_millis)
                .map(|dt| dt.to_rfc3339()),
            current_word_count: stats.current_word_count,
            total_human_typed_chars: stats.total_human_typed_chars,
            best_writing_day: stats.best_writing_day,
            best_writing_day_chars: stats.best_writing_day_chars,
            writing_days: stats.writing_days,
            history_scope: stats.history_scope,
        })
    }

    /// 统计面板一次性快照（#935）：一次读取，今日 / 本周 / 本月 + 本周排行 + 曲线。
    pub fn get_writing_stats_dashboard(
        &self,
    ) -> ApiResult<crate::api::types::WritingStatsDashboardDto> {
        let value = self
            .core_write()
            .get_writing_stats_dashboard()
            .map_err(Into::<WriterError>::into)?;
        serde_json::from_value(value).map_err(Into::into)
    }

    pub fn get_writing_stats_dashboard_json(&self) -> ApiResult<String> {
        let value = self.get_writing_stats_dashboard()?;
        Self::json_string(&value)
    }

    /// 统计页 Explorer 一次性快照（#944）：生涯摘要 + 四张时段卡 + 选中时段详情。
    ///
    /// `preset` 取 `"last7Days"` / `"last30Days"` / `"last6Months"` /
    /// `"lifetime"` / `"custom"`；`custom_start` / `custom_end` 是可选的自选
    /// 闭区间（同给同给，`custom` 必给）。参数非法返回错误，不做静默兜底。
    pub fn get_writing_stats_explorer(
        &self,
        preset: &str,
        custom_start: Option<&str>,
        custom_end: Option<&str>,
    ) -> ApiResult<crate::api::types::WritingStatsExplorerDto> {
        self.writing_stats_explorer(preset, custom_start, custom_end, false)
    }

    pub(crate) fn writing_stats_explorer(
        &self,
        preset: &str,
        custom_start: Option<&str>,
        custom_end: Option<&str>,
        elapsed_pace: bool,
    ) -> ApiResult<crate::api::types::WritingStatsExplorerDto> {
        let (mut snapshot, history) = self
            .core_read()
            .get_stats_api()
            .get_explorer_snapshot_with_history(preset, custom_start, custom_end, elapsed_pace)
            .map_err(Into::<WriterError>::into)?;
        let range = &snapshot.selected.range;
        snapshot.contributions = Some(self.contribution_stats(
            &range.start_date,
            &range.end_date,
            None,
            None,
            None,
            None,
            Some(&history),
        )?);
        snapshot.star_map =
            Some(self.starmap_stats(&range.start_date, &range.end_date, None, Some(&history))?);
        Ok(snapshot)
    }

    pub fn get_elapsed_writing_stats_explorer_json(
        &self,
        preset: &str,
        custom_start: Option<&str>,
        custom_end: Option<&str>,
    ) -> ApiResult<String> {
        let snapshot = self.writing_stats_explorer(preset, custom_start, custom_end, true)?;
        Self::json_string(&snapshot)
    }

    /// 每日码字日历（#956）：指定公历年的逐日人工输入真值。
    ///
    /// 与 Explorer 同源：本机分区与已同步设备分区按 `event_id` 去重后的
    /// 全部已到达事件。非法年份返回结构化错误，不造零数据。
    pub fn get_writing_stats_heatmap(
        &self,
        year: i32,
    ) -> ApiResult<crate::api::types::WritingStatsHeatmapDto> {
        self.core_read()
            .get_writing_stats_heatmap(year)
            .map_err(Into::<WriterError>::into)
    }

    pub fn get_writing_stats_heatmap_json(&self, year: i32) -> ApiResult<String> {
        let snapshot = self.get_writing_stats_heatmap(year)?;
        Self::json_string(&snapshot)
    }
}
