//! 写作概览、热力图与速度曲线。

use super::*;

impl StatsApi {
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
}
