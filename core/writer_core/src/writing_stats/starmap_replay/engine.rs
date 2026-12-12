//! 星图证明回放状态机。

use super::*;

impl StarMapReplaySession {
    pub(crate) fn initialize_baseline(&mut self) {
        // 第一条星图事件的 baseline 已参与事件哈希，是唯一可独立证明的起点。
        // 位置 0 的检查点只是它的缓存，必须在首条事件通过哈希链校验后核对。
        if let Some(baseline) = self
            .events
            .first()
            .and_then(|event| event.replay_delta.as_ref())
            .and_then(|delta| delta.baseline.as_ref())
        {
            self.cursor_state = baseline.state();
            self.baseline_state = self.cursor_state.clone();
            self.cursor_checkpoint_position = 0;
            self.history_complete = baseline.history_complete;
            return;
        }
        if self.events.is_empty() {
            return;
        }
        // 旧分支没有已签名的首条 baseline：位置 0 快照只能用于显示，
        // 不能作为可信手写来源。
        self.baseline_error = Some(
            "starmap baseline cannot be independently verified from the signed first event"
                .to_string(),
        );
        self.history_complete = false;
        let mut used_unverified_checkpoint = false;
        if self
            .checkpoint_headers
            .iter()
            .any(|header| header.position == 0)
        {
            if let Ok(Some(checkpoint)) =
                load_checkpoint_at(&self.root, &self.device_id, &self.request.starmap_id, 0)
            {
                self.cursor_state = checkpoint.state.clone();
                self.baseline_state = checkpoint.state.clone();
                self.cursor_checkpoint_position = 0;
                used_unverified_checkpoint = true;
            }
        }
        let starts_with_create = self.events.first().is_some_and(|event| {
            event.object_type == ContributionObjectType::StarMap
                && event.operation == ContributionOperation::Create
        });
        // 跨设备接力：新设备分支没有自己的创建历史时，以其它设备封存的真实
        // 图为基线；但缺少首条签名 baseline 时同样只能用于显示。
        if !used_unverified_checkpoint && !starts_with_create {
            if let Ok(Some(other)) =
                crate::writing_stats::starmap_checkpoint::find_other_branch_baseline(
                    &self.root,
                    &self.request.starmap_id,
                    &self.device_id,
                )
            {
                self.cursor_state = other.state;
                self.baseline_state = self.cursor_state.clone();
                self.cursor_checkpoint_position = 0;
            }
        }
        self.remove_position_zero_checkpoint();
    }

    pub(crate) fn remove_position_zero_checkpoint(&mut self) {
        self.checkpoint_headers
            .retain(|header| header.position != 0);
        self.checkpoint_cache.remove(&0);
        self.checkpoint_validation.remove(&0);
        self.checkpoint_positions.remove(&0);
    }

    /// 首条事件通过哈希链校验后，用其中已签名的 baseline 核对位置 0 快照。
    pub(crate) fn verify_baseline_checkpoint(&mut self) {
        let Some(baseline) = self
            .events
            .first()
            .and_then(|event| event.replay_delta.as_ref())
            .and_then(|delta| delta.baseline.as_ref())
        else {
            return;
        };
        if self.prefix_validation.valid.get(1).copied() != Some(true) {
            self.baseline_error = Some(
                "starmap first-event baseline cannot be verified because the event chain is invalid"
                    .to_string(),
            );
            self.remove_position_zero_checkpoint();
            return;
        }
        if !self
            .checkpoint_headers
            .iter()
            .any(|header| header.position == 0)
        {
            return;
        }
        let expected = state_sha256(&baseline.state());
        match load_checkpoint_at(&self.root, &self.device_id, &self.request.starmap_id, 0) {
            Ok(Some(checkpoint))
                if checkpoint.state_sha256 == expected && checkpoint.hash_matches() =>
            {
                // 不在这里直接标记 validation=true：让 position 0 首次使用时走完整的
                // state_root/快照校验，避免绕过 v4 状态根检查。
                self.checkpoint_cache.insert(0, Arc::new(checkpoint));
            }
            _ => {
                self.baseline_error = Some(
                    "starmap baseline checkpoint at position 0 does not match the signed first-event baseline"
                        .to_string(),
                );
                self.remove_position_zero_checkpoint();
            }
        }
    }

    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    pub fn branches(&self) -> &[StarMapReplayBranch] {
        &self.branches
    }

    pub fn total_events(&self) -> u64 {
        self.events.len() as u64
    }

    /// 指定回放位置的真实事件链头；position 0 为基线，返回空串。
    pub fn event_chain_head_at(&self, position: u64) -> String {
        usize::try_from(position)
            .ok()
            .map(|position| self.hash_at_position(position))
            .unwrap_or_default()
    }

    pub(crate) fn resolve_target_position(&self, request: &StarMapReplayRequest) -> usize {
        let total = self.events.len();
        if let Some(position) = request.target_position {
            return usize::try_from(position).unwrap_or(total).min(total);
        }
        if let Some(index) = request.target_index {
            return index.saturating_add(1).min(total);
        }
        if let Some(time_ms) = request.target_time_ms {
            // 前缀最大时间单调递增；只选「该前缀所有事件都不晚于目标时间」
            // 的最长提交前缀，避免把时间更晚但先提交的操作带进画面。
            let count = self
                .time_index
                .partition_point(|timestamp| *timestamp <= time_ms);
            return count.saturating_sub(1).min(total);
        }
        total
    }

    pub(crate) fn latest_checkpoint_position_at_or_before(&self, target: u64) -> Option<u64> {
        self.checkpoint_headers
            .iter()
            .filter(|header| header.position <= target)
            .map(|header| header.position)
            .max()
    }

    /// 只扫描轻量 headers，选出 `(from, to]` 中最近的检查点位置。
    pub(crate) fn latest_checkpoint_position_in_range(&self, from: u64, to: u64) -> Option<u64> {
        self.checkpoint_headers
            .iter()
            .filter(|header| header.position >= from && header.position <= to)
            .map(|header| header.position)
            .max()
    }

    /// 载入检查点整图；缓存用 `Arc` 共享，调用方只在自己需要恢复游标时克隆状态。
    pub(crate) fn load_checkpoint(&mut self, position: u64) -> Option<Arc<StarMapProofCheckpoint>> {
        if let Some(cached) = self.checkpoint_cache.get(&position) {
            return Some(Arc::clone(cached));
        }
        let checkpoint = load_checkpoint_at(
            &self.root,
            &self.device_id,
            &self.request.starmap_id,
            position,
        )
        .ok()
        .flatten()?;
        let checkpoint = Arc::new(checkpoint);
        self.checkpoint_cache
            .insert(position, Arc::clone(&checkpoint));
        Some(checkpoint)
    }

    /// 独立重放事件到 `position`，得到该位置的真实整图摘要。
    ///
    /// 向前验证时复用当前游标状态，只补 `cursor_position..position`；
    /// 向后验证才从基线重放，避免大跨度跳转每次都从 0 开始。
    pub(crate) fn reconstructed_state_hash(&self, position: u64) -> Option<String> {
        let position = usize::try_from(position).ok()?;
        if position == 0 {
            return Some(state_sha256(&self.baseline_state));
        }
        let (start, base) = if position >= self.cursor_position {
            (self.cursor_position, &self.cursor_state)
        } else {
            (0, &self.baseline_state)
        };
        let events = self.events.get(start..position)?;
        let mut state = IndexedProofState::from_state(base);
        for event in events {
            let delta = event.replay_delta.as_ref()?;
            state.apply_delta(delta).ok()?;
        }
        Some(state_sha256(&state.to_state()))
    }

    /// 按需校验某个检查点的完整状态，并缓存结论。
    ///
    /// 事件链和对象级连续性由 `open` 一次性完成；这里才比较整图摘要，
    /// 因此只有随机跳转/导出会支付完整状态成本。
    pub(crate) fn validate_checkpoint_at(&mut self, position: u64) -> bool {
        if let Some(valid) = self.checkpoint_validation.get(&position) {
            return *valid;
        }
        let Some(header) = self
            .checkpoint_headers
            .iter()
            .find(|header| header.position == position)
            .cloned()
        else {
            return false;
        };
        let mut valid = checkpoint_header_anchors(
            &self.events,
            &self.prefix_validation,
            header.position,
            &header.event_chain_head,
        );
        let expected_root = (!header.state_root.is_empty())
            .then(|| self.prefix_validation.state_roots.get(&position).cloned())
            .flatten();
        if valid {
            valid = self.load_checkpoint(position).is_some_and(|checkpoint| {
                let root_ok = if header.state_root.is_empty() {
                    true
                } else {
                    expected_root.as_deref() == Some(header.state_root.as_str())
                        && StateCommitment::from_state(&checkpoint.state).root_hex()
                            == header.state_root
                };
                !checkpoint.state_sha256.is_empty()
                    && checkpoint.state_sha256 == header.state_sha256
                    && checkpoint.hash_matches()
                    && root_ok
            });
        }
        if valid && position > 0 && header.state_root.is_empty() {
            let expected = self
                .checkpoint_replay_hashes
                .get(&position)
                .cloned()
                .or_else(|| self.reconstructed_state_hash(position));
            valid = expected.is_some_and(|hash| hash == header.state_sha256);
        }
        self.checkpoint_validation.insert(position, valid);
        valid
    }

    pub(crate) fn restore_checkpoint(&mut self, position: u64) -> bool {
        let Ok(cursor_position) = usize::try_from(position) else {
            return false;
        };
        if !self.validate_checkpoint_at(position) {
            return false;
        }
        let Some(checkpoint) = self.load_checkpoint(position) else {
            self.checkpoint_validation.insert(position, false);
            return false;
        };
        self.cursor_state = checkpoint.state.clone();
        self.cursor_position = cursor_position;
        self.cursor_checkpoint_position = position;
        self.chain_head = self.hash_at_position(self.cursor_position);
        true
    }

    pub(crate) fn reset_to_baseline(&mut self) {
        self.cursor_state = self.baseline_state.clone();
        self.cursor_position = 0;
        self.cursor_checkpoint_position = 0;
        self.chain_head.clear();
    }

    pub(crate) fn reset_cursor_to(&mut self, target: u64) {
        // 重新定位后旧目标的断链错误不再属于当前帧；从检查点/基线重建。
        self.errors.clear();
        if let Some(position) = self.latest_checkpoint_position_at_or_before(target) {
            if self.restore_checkpoint(position) {
                return;
            }
            self.errors.push(format!(
                "starmap checkpoint hash mismatch at position {position}"
            ));
        }
        self.reset_to_baseline();
    }

    pub(crate) fn hash_at_position(&self, position: usize) -> String {
        position
            .checked_sub(1)
            .and_then(|index| self.events.get(index))
            .and_then(|event| event.replay_delta.as_ref())
            .and_then(|delta| delta.event_hash.clone())
            .unwrap_or_default()
    }

    pub(crate) fn apply_to(&mut self, target: usize) {
        if target < self.cursor_position {
            self.reset_cursor_to(target as u64);
        } else if (target - self.cursor_position) as u64 >= STARMAP_CHECKPOINT_INTERVAL {
            // 大跨度向前定位：只挑 `(cursor, target]` 中最新的检查点，
            // 校验一次后恢复，再应用剩余增量。相邻小步播放不读完整快照。
            if let Some(position) = self.latest_checkpoint_position_in_range(
                (self.cursor_position + 1) as u64,
                target as u64,
            ) {
                self.restore_checkpoint(position);
            }
        }
        // 连续向前播放只需要应用增量事件；既不读取整图快照，也不深拷贝
        // 检查点状态。检查点只用于回退/随机跳转/大跨度前进定位。
        for index in self.cursor_position..target {
            let event = self.events[index].clone();
            let Some(delta) = event.replay_delta.clone() else {
                self.errors.push(format!(
                    "event {} has no starmap replay delta",
                    event.event_id
                ));
                continue;
            };
            let legacy = delta.format_version == LEGACY_STARMAP_PROOF_FORMAT_VERSION;
            let v2 = delta.format_version == LEGACY_V2_STARMAP_PROOF_FORMAT_VERSION;
            let positioned = legacy || v2 || event.replay_position.is_some();
            if positioned {
                if let Some(prev) = delta.prev_event_hash.as_deref() {
                    if prev != self.chain_head {
                        self.errors.push(format!(
                            "event {} previous hash does not match branch chain",
                            event.event_id
                        ));
                    }
                } else if !self.chain_head.is_empty() {
                    self.errors.push(format!(
                        "event {} missing previous hash in non-empty branch",
                        event.event_id
                    ));
                }
                let computed = if legacy {
                    // v1 保留原算法与设备级位置，不静默改写历史来源。
                    compute_legacy_replay_event_hash(
                        &self.chain_head,
                        &event.event_id,
                        event.replay_position.unwrap_or(index as u64),
                        &delta,
                    )
                } else {
                    let identity = ReplayEventIdentity {
                        event_id: &event.event_id,
                        actor: event.actor,
                        entrypoint: event.entrypoint,
                        occurred_at_ms: event.occurred_at_ms,
                        origin_device_id: &event.origin_device_id,
                        project_id: &event.project_id,
                        transaction_id: &event.transaction_id,
                        replay_order: event.replay_order,
                        text_input_kind: event.text_input_kind,
                        platform: &event.platform,
                        device_class: &event.device_class,
                        branch_position: index as u64,
                    };
                    if v2 {
                        compute_v2_replay_event_hash(&self.chain_head, &identity, &delta)
                    } else if delta.format_version == LEGACY_V3_STARMAP_PROOF_FORMAT_VERSION {
                        compute_replay_event_hash(&self.chain_head, &identity, &delta)
                    } else {
                        compute_v4_replay_event_hash(&self.chain_head, &identity, &delta)
                    }
                };
                if delta.event_hash.as_deref() != Some(computed.as_str()) {
                    self.errors.push(format!(
                        "event {} hash mismatch (possible tampering)",
                        event.event_id
                    ));
                }
                let current_before = state_object_for_delta(&self.cursor_state, &delta);
                if let Some(expected) = delta.before_state_hash.as_deref() {
                    if proof_object_sha256(current_before.as_ref()) != expected {
                        self.errors.push(format!(
                            "event {} before state does not match replay state",
                            event.event_id
                        ));
                    }
                }
            }
            if let Err(error) = self.cursor_state.apply_delta(&delta) {
                self.errors.push(format!("{}: {error}", event.event_id));
                continue;
            }
            if positioned {
                let current_after = state_object_for_delta(&self.cursor_state, &delta);
                if let Some(expected) = delta.after_state_hash.as_deref() {
                    if proof_object_sha256(current_after.as_ref()) != expected {
                        self.errors.push(format!(
                            "event {} after state does not match replay state",
                            event.event_id
                        ));
                    }
                }
                self.chain_head = delta.event_hash.clone().unwrap_or_default();
            } else {
                // 完全没有回放元数据的事件不能冒充链的一部分。
                self.chain_head.clear();
            }
            let position = index as u64 + 1;
            if self.collect_checkpoint_hashes
                && self.checkpoint_positions.contains(&position)
                && !self.checkpoint_replay_hashes.contains_key(&position)
            {
                let hash = state_sha256(&self.cursor_state);
                self.checkpoint_replay_hashes.insert(position, hash);
            }
        }
        self.cursor_position = target;
    }

    pub(crate) fn prefix_error_at(&self, target: u64) -> Option<String> {
        let first = self.prefix_validation.first_invalid_position;
        if first == u64::MAX || target < first {
            return None;
        }
        Some(format!("event chain validation failed at position {first}"))
    }

    pub fn frame_at(&mut self, request: &StarMapReplayRequest) -> StarMapReplayFrame {
        let target = self.resolve_target_position(request);
        self.apply_to(target);
        if let Some(error) = self.prefix_error_at(target as u64) {
            if !self.errors.iter().any(|existing| existing == &error) {
                self.errors.push(error);
            }
        }

        let current_event = target
            .checked_sub(1)
            .and_then(|index| self.events.get(index));
        let event_info = current_event.map(|event| StarMapReplayEventInfo {
            event_id: event.event_id.clone(),
            transaction_id: event.transaction_id.clone(),
            replay_order: event.replay_order,
            timestamp_ms: event.occurred_at_ms,
            actor: event.actor,
            entrypoint: event.entrypoint,
            operation: event.operation,
            object_type: event.object_type,
            object_id: event.object_id.clone(),
            text_input_kind: event.text_input_kind,
        });
        let trajectory = if request.include_trajectory {
            current_event
                .and_then(|event| event.replay_delta.as_ref())
                .map(|delta| delta.trajectory.clone())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let first_timestamp_ms = self.events.first().map(|event| event.occurred_at_ms);
        let last_timestamp_ms = self.events.last().map(|event| event.occurred_at_ms);
        let next_timestamp_ms = self.events.get(target).map(|event| event.occurred_at_ms);
        let mut errors = self.errors.clone();
        if let Some(error) = &self.baseline_error {
            if !errors.iter().any(|existing| existing == error) {
                errors.push(error.clone());
            }
        }
        let valid = errors.is_empty();
        StarMapReplayFrame {
            starmap_id: self.request.starmap_id.clone(),
            device_id: self.device_id.clone(),
            proof_format_version: if self.legacy_event_count > 0 {
                LEGACY_STARMAP_PROOF_FORMAT_VERSION
            } else {
                STARMAP_PROOF_FORMAT_VERSION
            },
            legacy_event_count: self.legacy_event_count,
            position: target as u64,
            total_events: self.events.len() as u64,
            event: event_info,
            state: self.cursor_state.clone(),
            trajectory,
            branches: self.branches.clone(),
            first_timestamp_ms,
            last_timestamp_ms,
            next_timestamp_ms,
            checkpoint_position: self.cursor_checkpoint_position,
            history_complete: self.history_complete,
            valid,
            errors: std::mem::take(&mut errors),
        }
    }
}
