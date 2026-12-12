//! 贡献、证明与章节回放查询。

use super::*;

impl StatsApi {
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

}
