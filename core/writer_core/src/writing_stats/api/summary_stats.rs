//! 按作品/章节/设备维度聚合统计。

use super::*;

impl StatsApi {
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
}
