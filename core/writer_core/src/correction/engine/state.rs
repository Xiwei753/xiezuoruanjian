//! 校对扫描器的缓存状态与快照恢复。

use super::*;

impl CorrectionScanner {
    /// scanner's text. Checked between model windows, never inside one.
    pub(crate) fn revision_advanced_since_start(&self) -> Result<bool, WriterError> {
        let Some((session_id, text_revision)) = self
            .store
            .chapter_revision_progress(&self.project_id, &self.chapter_id)?
        else {
            return Ok(false);
        };
        Ok(session_id > self.session_id
            || (session_id == self.session_id && text_revision > self.text_revision))
    }

    pub(crate) fn ensure_scanner_current(&self) -> Result<(), WriterError> {
        if self.store.scanner_fingerprint(&self.project_id)? != self.scanner_fingerprint {
            return Err(WriterError::Other(
                "correction scanner configuration changed; retry the request".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn restore_snapshot(
        &self,
        slot: &ChapterCorrectionSlot,
        text: &str,
        scanner_fingerprint: &str,
        metrics: &mut CorrectionScanMetrics,
    ) -> Result<CorrectionChapterSnapshotDto, WriterError> {
        let mut guard = lock_slot(slot)?;
        if guard.scanning {
            metrics.observe_cache(&guard);
            metrics.cache_hit = metrics.cache_valid_segments > 0;
            // A scan has already prepared the newest text view. Restoring it
            // must never wait for the model, and an older revision must not be
            // presented with newer byte offsets.
            if guard.last_session_id == self.session_id && guard.last_revision == self.text_revision
            {
                return self.assemble_snapshot(&guard);
            }
            metrics.result = "stale";
            return self.unfinished_snapshot();
        }
        if self.is_stale(&guard) {
            metrics.observe_cache(&guard);
            metrics.result = "stale";
            return self.unfinished_snapshot();
        }
        let missing_synced_keys = guard
            .segments
            .iter()
            .any(|segment| segment.checked.is_some() && segment.synced_record_key.is_none());
        let had_legacy_pending = guard.legacy_publication_pending;
        self.prepare_state(
            &mut guard,
            text,
            &CorrectionCheckRequest::RestoreOnly,
            scanner_fingerprint,
        )?;
        metrics.observe_cache(&guard);
        metrics.cache_hit = metrics.cache_valid_segments > 0;
        // 旧版本 cache 的 publicationPending 只在当前 checked 内容仍可验证时
        // 一次性迁移到独立 publication 文件；此后 cache 不再承担待发布事务。
        let legacy_records: Vec<SyncedCorrectionRecord> =
            if had_legacy_pending || missing_synced_keys {
                // 旧 cache 已有 checked 但没有同步记录键：按当前仍可验证的
                // segment 内容构造一次强摘要记录，交给独立 publication 迁移。
                guard
                    .segments
                    .iter()
                    .enumerate()
                    .filter(|(_, segment)| !segment.dirty)
                    .filter_map(|(index, _)| self.synced_record_for_segment(&guard, index, text))
                    .collect()
            } else {
                Vec::new()
            };
        // 先保留旧标记与已投影的新 key：待发布 durable 之前不能清迁移材料。
        let snapshot = self.assemble_snapshot(&guard)?;
        if legacy_records.is_empty() {
            guard.legacy_publication_pending = false;
            guard.semantic_dirty |= had_legacy_pending;
            drop(guard);
            let mut save_guard = lock_slot(slot)?;
            if let Err(error) = save_guard.save() {
                log::warn!(
                    "[correction] restore projection cache save failed chapter_digest={} error={}",
                    content_fingerprint(&self.chapter_id),
                    error
                );
            }
            return Ok(snapshot);
        }
        drop(guard);
        let durable =
            self.store
                .enqueue_publication(&self.project_id, &self.chapter_id, &legacy_records);
        if !durable {
            log::warn!(
                "[correction] legacy pending migration enqueue incomplete chapter_digest={}",
                content_fingerprint(&self.chapter_id)
            );
            metrics.result = "publication-pending";
            self.store
                .retry_publications(&self.project_id, &self.chapter_id);
            return self.unfinished_snapshot();
        }
        self.store
            .retry_publications(&self.project_id, &self.chapter_id);
        let mut guard = lock_slot(slot)?;
        // durable 后重新核对 session/revision/scanner；期间有编辑/新扫描时
        // 不能把旧投影写进新 cache。
        if guard.last_session_id != self.session_id
            || guard.last_revision != self.text_revision
            || guard.needs_reconcile
            || self.is_stale(&guard)
        {
            drop(guard);
            metrics.result = "stale";
            return self.unfinished_snapshot();
        }
        guard.legacy_publication_pending = false;
        guard.semantic_dirty = true;
        if let Err(error) = guard.save() {
            log::warn!(
                "[correction] restore projection cache save failed chapter_digest={} error={}",
                content_fingerprint(&self.chapter_id),
                error
            );
        }
        drop(guard);
        Ok(snapshot)
    }

    pub(crate) fn is_stale(&self, guard: &ChapterCorrectionCacheState) -> bool {
        // Editor sessions are allocated monotonically by the platform. A
        // request from an older session can still be queued while a reopened
        // document is already scanning; it must never replace the newer
        // session's cache. A freshly loaded cache has session 0, which accepts
        // the first request after an application restart.
        if guard.last_session_id != 0 && self.session_id < guard.last_session_id {
            return true;
        }
        guard.last_session_id == self.session_id && self.text_revision < guard.last_revision
    }

    pub(crate) fn prepare_state(
        &self,
        guard: &mut ChapterCorrectionCacheState,
        text: &str,
        request: &CorrectionCheckRequest,
        scanner_fingerprint: &str,
    ) -> Result<(), WriterError> {
        if guard.scanner_fingerprint != scanner_fingerprint {
            guard.segments.clear();
            guard.carried_suggestions.clear();
            guard.scanner_fingerprint = scanner_fingerprint.to_string();
            guard.checked_mode = self.record_mode.to_string();
            guard.legacy_publication_pending = false;
            guard.needs_reconcile = true;
            guard.semantic_dirty = true;
            guard.last_session_id = 0;
            guard.last_revision = 0;
        }
        // 规则降级/推理失败不能确认模型覆盖：目标模式变化时清空 checked、
        // 标记 dirty，让下一次真实扫描重新建立覆盖；旧缓存未知模式也不会
        // 被继承为模型覆盖。
        if guard.checked_mode != self.record_mode {
            guard.carried_suggestions.clear();
            for segment in &mut guard.segments {
                segment.checked = None;
                segment.carried = None;
                segment.dirty = true;
            }
            guard.checked_mode = self.record_mode.to_string();
            guard.legacy_publication_pending = false;
            guard.needs_reconcile = true;
            guard.semantic_dirty = true;
        }

        let same_session = guard.last_session_id == self.session_id;
        match request {
            CorrectionCheckRequest::Edits {
                base_revision,
                edits,
            } => {
                if same_session && guard.last_revision == self.text_revision {
                    // A restore may already have rebuilt the index for this
                    // revision. Mark only unseen segments touched by the real
                    // transaction; never rescan the whole chapter.
                    mark_unseen_segments_in_edit_windows(guard, edits);
                } else if same_session
                    && guard.last_revision == *base_revision
                    && !guard.needs_reconcile
                {
                    reconcile_edits(text, guard, edits)?;
                } else {
                    reconcile_full(text, guard);
                    // A lost edit notification or a new editor session is not
                    // the normal path. The rebuilt index covers the whole
                    // chapter, but this transaction may only run locally;
                    // unseen segments elsewhere wait for a manual chapter
                    // check.
                    mark_unseen_segments_in_edit_windows(guard, edits);
                }
            }
            CorrectionCheckRequest::Pending => {
                apply_pending_windows(
                    text,
                    guard,
                    !same_session || guard.last_revision != self.text_revision,
                )?;
            }
            CorrectionCheckRequest::RestoreOnly
            | CorrectionCheckRequest::Range(_, _)
            | CorrectionCheckRequest::All => {
                apply_pending_windows(
                    text,
                    guard,
                    !same_session || guard.last_revision != self.text_revision,
                )?;
            }
        }
        // Issue #1064：在窗口重建/失效之后回填作品级校对结果。只填
        // `checked.is_none()` 且 text/context 指纹都匹配的 segment；不启动
        // 模型、不改正文，也不全量重写本地 cache。编辑事务的逐键映射不读
        // 同步目录（每笔都读目录会把按键路径变成 I/O 热路径）。
        if matches!(
            request,
            CorrectionCheckRequest::RestoreOnly
                | CorrectionCheckRequest::All
                | CorrectionCheckRequest::Pending
        ) {
            // Pending 是周期/手动的整章增量检查：先恢复可用同步覆盖，再判断
            // 是否真的有未检查段需要初始化模型；Edits 热路径仍不读同步目录。
            self.restore_synced_records(guard, text);
        }
        guard.last_session_id = self.session_id;
        guard.last_revision = self.text_revision;
        Ok(())
    }

    /// 用同步结果索引投影段：补未检查段，并对已有 checked 段重新选择
    /// 确定性赢家（同输入身份的不同 payload 按 record_key 字典序取最小）。
    /// 索引已在 scanner 构造时（章节 slot 锁外）构建，本函数不读盘、不复制
    /// 历史建议全集，只取当前内容键的候选。
    pub(crate) fn restore_synced_records(
        &self,
        guard: &mut ChapterCorrectionCacheState,
        text: &str,
    ) {
        let has_missing_keys = guard
            .segments
            .iter()
            .any(|segment| segment.checked.is_some() && segment.synced_record_key.is_none());
        if self.sync_index.is_empty() && !has_missing_keys {
            return;
        }
        let mut changed = false;
        for index in 0..guard.segments.len() {
            let (start, end, current_checked, current_key) = {
                let segment = &guard.segments[index];
                (
                    segment.start_byte as usize,
                    segment.end_byte as usize,
                    segment.checked.clone(),
                    segment.synced_record_key.clone(),
                )
            };
            if start >= end || end > text.len() {
                continue;
            }
            let (context_start, context_end) = context_range(text, start, end);
            let Some(segment_text) = text.get(start..end) else {
                continue;
            };
            let Some(context_text) = text.get(context_start..context_end) else {
                continue;
            };
            let candidates = self.sync_index.candidates(
                &synced_results::text_sha256(segment_text),
                &synced_results::text_sha256(context_text),
            );
            // 本地已检查结果的记录键也参与确定性比较；旧缓存缺键时按当前
            // segment 内容重建强摘要键，保留刚持久化的 key，只有真实失效才清。
            let local_candidate = match (&current_checked, &current_key) {
                (Some(suggestions), Some(key)) => Some((key.clone(), suggestions.clone())),
                (Some(suggestions), None) => self
                    .synced_record_for_segment(guard, index, text)
                    .map(|record| (record.record_key(), suggestions.clone())),
                _ => None,
            };
            if candidates.is_none() {
                let Some((key, suggestions)) = local_candidate else {
                    continue;
                };
                if !suggestions_match(text, start, end, &suggestions) {
                    if let Some(segment) = guard.segments.get_mut(index) {
                        segment.checked = None;
                        segment.carried = None;
                        segment.dirty = true;
                        segment.synced_record_key = None;
                        changed = true;
                    }
                    continue;
                }
                if current_key.is_none() {
                    if let Some(segment) = guard.segments.get_mut(index) {
                        segment.synced_record_key = Some(key);
                        changed = true;
                    }
                }
                continue;
            }
            let mut winner: Option<(String, Vec<CachedSuggestion>)> = local_candidate
                .filter(|(_, suggestions)| suggestions_match(text, start, end, suggestions));
            // 本地 checked 与当前 segment 内容不再匹配时必须显式失效；否则
            // 会一直保留旧 key/建议，永远等不到有效的同步赢家。
            let local_invalid = current_checked.is_some()
                && !winner.as_ref().is_some_and(|(_, suggestions)| {
                    suggestions_match(text, start, end, suggestions)
                });
            for (key, suggestions) in candidates.unwrap_or(&[]) {
                if !suggestions_match(text, start, end, suggestions) {
                    continue;
                }
                if winner
                    .as_ref()
                    .is_none_or(|(winner_key, _)| key < winner_key)
                {
                    winner = Some((key.clone(), suggestions.clone()));
                }
            }
            let Some((winner_key, suggestions)) = winner else {
                if local_invalid {
                    if let Some(segment) = guard.segments.get_mut(index) {
                        segment.checked = None;
                        segment.carried = None;
                        segment.dirty = true;
                        segment.synced_record_key = None;
                        changed = true;
                    }
                }
                continue;
            };
            let same = guard.segments.get(index).is_some_and(|segment| {
                segment.synced_record_key.as_deref() == Some(winner_key.as_str())
                    && segment.checked.as_ref() == Some(&suggestions)
            });
            if same {
                continue;
            }
            if let Some(segment) = guard.segments.get_mut(index) {
                segment.checked = Some(suggestions);
                segment.carried = None;
                segment.dirty = false;
                segment.synced_record_key = Some(winner_key);
                changed = true;
            }
        }
        // 投影变化必须写回持久 cache，重启后仍保持同一确定性赢家。
        guard.semantic_dirty |= changed;
    }

    /// 为本次成功写入的 segment 构造同步记录（只含派生结果，不含正文）。
    pub(crate) fn synced_record_for_segment(
        &self,
        guard: &ChapterCorrectionCacheState,
        index: usize,
        text: &str,
    ) -> Option<SyncedCorrectionRecord> {
        let suggestions = guard.segments.get(index)?.checked.clone()?;
        self.synced_record_for_suggestions(guard, index, text, &suggestions)
    }

    /// 冻结扫描结果时使用：不要求 segment.checked 已经投影，先按候选结果
    /// 构造记录，待待发布 durable 后再回写缓存。
    pub(crate) fn synced_record_for_suggestions(
        &self,
        guard: &ChapterCorrectionCacheState,
        index: usize,
        text: &str,
        suggestions: &[CachedSuggestion],
    ) -> Option<SyncedCorrectionRecord> {
        let segment = guard.segments.get(index)?;
        let start = segment.start_byte as usize;
        let end = segment.end_byte as usize;
        let segment_text = text.get(start..end)?;
        let (context_start, context_end) = context_range(text, start, end);
        let context_text = text.get(context_start..context_end)?;
        if !suggestions_match(text, start, end, suggestions) {
            return None;
        }
        Some(SyncedCorrectionRecord {
            schema_version: synced_results::SCHEMA_VERSION,
            project_id: self.project_id.clone(),
            chapter_id: self.chapter_id.clone(),
            mode: self.record_mode.to_string(),
            scanner_stable: self.scanner_stable.clone(),
            model_identity: self.model_identity.clone(),
            lexicon_identity: self.lexicon_identity.clone(),
            rules_identity: self.rules_identity.clone(),
            text_sha256: synced_results::text_sha256(segment_text),
            context_sha256: synced_results::text_sha256(context_text),
            suggestions: suggestions.to_vec(),
            checked: true,
        })
    }

    pub(crate) fn dirty_indices(
        &self,
        guard: &ChapterCorrectionCacheState,
        request: &CorrectionCheckRequest,
    ) -> Vec<usize> {
        match request {
            CorrectionCheckRequest::RestoreOnly => Vec::new(),
            // A segment stays `dirty` until a scan replaces its cached result.
            // Filtering by `checked.is_none()` would leave a dirty segment with
            // an older cached value unscanned forever, so pending/edits always
            // pick up every dirty segment.
            CorrectionCheckRequest::Edits { .. } | CorrectionCheckRequest::Pending => guard
                .segments
                .iter()
                .enumerate()
                // 未验证段（冷启动/整章重建）也必须进模型；只按 dirty 过滤会
                // 让初次 Pending 扫描永远找不到工作。
                .filter(|(_, segment)| segment.dirty || segment.checked.is_none())
                .map(|(index, _)| index)
                .collect(),
            CorrectionCheckRequest::All => guard
                .segments
                .iter()
                .enumerate()
                .filter(|(_, segment)| segment.dirty || segment.checked.is_none())
                .map(|(index, _)| index)
                .collect(),
            CorrectionCheckRequest::Range(range_start, range_end) => guard
                .segments
                .iter()
                .enumerate()
                .filter(|(_, segment)| {
                    (segment.dirty || segment.checked.is_none())
                        && (segment.start_byte as usize) < *range_end
                        && *range_start < segment.end_byte as usize
                })
                .map(|(index, _)| index)
                .collect(),
        }
    }

    /// Cache-miss compute entry: scans a merged dirty range with its context.
    /// Returned offsets are absolute in `text`; callers split them per segment.
    pub(crate) fn scan_range(
        &self,
        text: &str,
        start: usize,
        end: usize,
    ) -> Result<Vec<CorrectionDiagnostic>, WriterError> {
        let engine = self
            .engine
            .as_ref()
            .ok_or_else(|| WriterError::Other("correction engine is not available".into()))?;
        let (context_start, context_end) = context_range(text, start, end);
        engine
            .scan(&text[context_start..context_end])
            .map(|diagnostics| {
                diagnostics
                    .into_iter()
                    .map(|mut diagnostic| {
                        diagnostic.start_byte += context_start;
                        diagnostic.end_byte += context_start;
                        diagnostic
                    })
                    .collect()
            })
            .map_err(|error| WriterError::Other(error.to_string()))
    }

    pub(crate) fn assemble_snapshot(
        &self,
        guard: &ChapterCorrectionCacheState,
    ) -> Result<CorrectionChapterSnapshotDto, WriterError> {
        let mut diagnostics = Vec::new();
        let mut checked_ranges = Vec::new();
        for segment in &guard.segments {
            let suggestions = if segment.dirty {
                segment.carried.as_ref().or(segment.checked.as_ref())
            } else {
                segment.checked.as_ref()
            };
            let Some(suggestions) = suggestions else {
                continue;
            };
            if !segment.dirty {
                checked_ranges.push(CorrectionCheckedRangeDto {
                    start_byte: segment.start_byte,
                    end_byte: segment.end_byte,
                });
            }
            for suggestion in suggestions {
                let (start_byte, end_byte) =
                    absolute_suggestion_range(segment.start_byte, suggestion)?;
                diagnostics.push(CorrectionDiagnostic {
                    start_byte,
                    end_byte,
                    original: suggestion.original.clone(),
                    replacement: suggestion.replacement.clone(),
                    source: suggestion.source.clone(),
                    rule_id: suggestion.rule_id.clone(),
                    severity: suggestion.severity.clone(),
                    confidence: None,
                });
            }
        }
        checked_ranges.sort_by_key(|range| (range.start_byte, range.end_byte));
        checked_ranges.dedup();

        // Ignore choices are applied on the response so changing them never
        // requires rescanning the chapter.
        let candidates_before_ignore = diagnostics.len();
        let filtered = self.store.filter_ignored(
            &self.project_id,
            &self.chapter_id,
            self.text_revision,
            diagnostics,
        )?;
        let filtered_by_user_ignore = candidates_before_ignore.saturating_sub(filtered.len());
        record_correction_scan_event(
            "correction.candidates.filtered",
            vec![
                ("session_id", self.session_id.to_string()),
                ("text_revision", self.text_revision.to_string()),
                ("chapter_digest", content_fingerprint(&self.chapter_id)),
                ("filter_reason", "user_ignore".to_string()),
                (
                    "candidates_before_filter",
                    candidates_before_ignore.to_string(),
                ),
                ("candidates_filtered", filtered_by_user_ignore.to_string()),
                ("candidates_after_filter", filtered.len().to_string()),
            ],
        );
        let has_unchecked_segments = guard
            .segments
            .iter()
            .any(|segment| segment.dirty || segment.checked.is_none());
        let mut suggestions = filtered
            .into_iter()
            .map(|diagnostic| CorrectionSuggestionDto::try_from((diagnostic, self.text_revision)))
            .collect::<Result<Vec<_>, _>>()?;
        suggestions.sort_by_key(|suggestion| (suggestion.start_byte, suggestion.end_byte));
        Ok(CorrectionChapterSnapshotDto {
            text_revision: self.text_revision,
            suggestions,
            checked_ranges,
            has_unchecked_segments,
        })
    }

    /// Snapshot for a request that could not verify the current revision
    /// (stale scanner, scan aborted at a window boundary, or a restore that
    /// raced a newer scan). It carries no suggestions, but it must never claim
    /// the revision is fully checked: the dirty regions are still pending, and
    /// `has_unchecked_segments` is what tells the editor to request the model
    /// scan again (issue #1062 三.3).
    pub(crate) fn unfinished_snapshot(&self) -> Result<CorrectionChapterSnapshotDto, WriterError> {
        Ok(CorrectionChapterSnapshotDto {
            text_revision: self.text_revision,
            suggestions: Vec::new(),
            checked_ranges: Vec::new(),
            has_unchecked_segments: true,
        })
    }
}
