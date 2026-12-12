//! 回放帧状态推进与检查点/缺口恢复。

use super::*;

/// 后续 seek 才利用已验证 checkpoint 快进。
pub(super) fn validate_full_chain(
    events: &[WritingInputEvent],
    checkpoints: &[ProofCheckpoint],
    gap_baselines: &BTreeMap<u64, ProofCheckpoint>,
    baseline_text: &str,
) -> Vec<String> {
    let mut state = ReplayState {
        position: 0,
        seq: 0,
        event_id: String::new(),
        timestamp_ms: 0,
        text: baseline_text.to_string(),
        digest: ContentDigest::from_text(baseline_text),
        expected_content_hash: content_hash_of_text(baseline_text),
        previous_event_hash: String::new(),
        selection_anchor: 0,
        selection_head: 0,
        source: EventSource::Unknown,
        checkpoint_seq: 0,
        errors: Vec::new(),
    };
    if let Some(baseline) = checkpoints.iter().find(|checkpoint| {
        checkpoint.seq == 0 && validated_checkpoint_position(checkpoint, events).is_some()
    }) {
        state.text = baseline.text.clone();
        state.digest = ContentDigest::from_text(&baseline.text);
        state.expected_content_hash = baseline.content_hash.clone();
    }

    let checkpoint_by_seq: std::collections::HashMap<u64, &ProofCheckpoint> = checkpoints
        .iter()
        .filter(|checkpoint| checkpoint.reason != "continuity_gap")
        .map(|checkpoint| (checkpoint.seq, checkpoint))
        .collect();
    let mut errors = Vec::new();

    for event in events {
        reset_at_gap_baseline(&mut state, event, gap_baselines);
        let before_errors = state.errors.len();
        apply_event(&mut state, event);
        errors.extend(state.errors[before_errors..].iter().cloned());
        state.position += 1;
        let Some(proof) = event.proof.as_ref() else {
            continue;
        };
        if let Some(checkpoint) = checkpoint_by_seq.get(&proof.seq) {
            if checkpoint.text != state.text {
                errors.push(format!("检查点 {} 的正文与按事件重放结果不一致", proof.seq));
            }
            if checkpoint.content_hash != state.expected_content_hash {
                errors.push(format!("检查点 {} 的内容摘要与事件链不一致", proof.seq));
            }
        }
    }

    let last_seq = state.seq;
    for checkpoint in checkpoints
        .iter()
        .filter(|checkpoint| checkpoint.seq > 0 && checkpoint.reason != "continuity_gap")
    {
        if checkpoint.seq > last_seq {
            errors.push(format!("检查点 {} 没有对应的事件", checkpoint.seq));
        }
    }
    errors.dedup();
    errors
}

pub(super) fn target_position(
    events: &[WritingInputEvent],
    target_index: Option<usize>,
    target_seq: Option<u64>,
    target_time_ms: Option<i64>,
) -> usize {
    if let Some(index) = target_index {
        return index.min(events.len());
    }
    if let Some(target_seq) = target_seq {
        return events
            .iter()
            .position(|event| {
                event
                    .proof
                    .as_ref()
                    .is_some_and(|proof| proof.seq > target_seq)
            })
            .unwrap_or(events.len());
    }
    if let Some(target_time) = target_time_ms {
        return events
            .iter()
            .position(|event| event.timestamp_ms > target_time)
            .unwrap_or(events.len());
    }
    events.len()
}

/// 根据请求选择允许跨越的最后一个缺口基线。
///
/// - 默认“最新”请求：使用最新缺口。
/// - `target_seq`：只允许 seq 不大于目标的缺口。
/// - `target_time_ms`：只允许封存时间不晚于目标的缺口；封存时间不是原始事件时间。
/// - `target_index`：按事件索引定位，永不跨越尾部缺口；看缺口后状态请用默认/seq/time。
pub(super) fn request_gap_baseline<'a>(
    request: &ProofReplayRequest,
    gap_baselines: &'a BTreeMap<u64, ProofCheckpoint>,
) -> Option<&'a ProofCheckpoint> {
    // 与事件位置使用同一优先级，不能让次要的序号提前跨越缺口。
    if request.target_index.is_some() {
        return None;
    }
    if let Some(target_seq) = request.target_seq {
        return gap_baselines
            .range(..=target_seq)
            .next_back()
            .map(|(_, value)| value);
    }
    if let Some(target_time) = request.target_time_ms {
        return gap_baselines
            .values()
            .filter(|checkpoint| checkpoint.timestamp_ms <= target_time)
            .max_by_key(|checkpoint| checkpoint.seq);
    }
    gap_baselines.iter().next_back().map(|(_, value)| value)
}

pub(super) fn initial_state(
    events: &[WritingInputEvent],
    seek_checkpoints: &[(usize, ProofCheckpoint)],
    gap_baselines: &BTreeMap<u64, ProofCheckpoint>,
    gap_target: Option<&ProofCheckpoint>,
    baseline_text: &str,
    target: usize,
) -> ReplayState {
    if let Some(gap) = gap_target {
        let mut state = ReplayState {
            position: events
                .iter()
                .take_while(|event| {
                    event
                        .proof
                        .as_ref()
                        .is_some_and(|proof| proof.seq <= gap.seq)
                })
                .count(),
            seq: gap.seq,
            event_id: String::new(),
            timestamp_ms: gap.timestamp_ms,
            text: gap.text.clone(),
            digest: ContentDigest::from_text(&gap.text),
            expected_content_hash: gap.content_hash.clone(),
            previous_event_hash: String::new(),
            selection_anchor: 0,
            selection_head: 0,
            source: EventSource::Unknown,
            checkpoint_seq: gap.seq,
            errors: Vec::new(),
        };
        advance_state(&mut state, events, gap_baselines, target);
        return state;
    }

    // 检查点已按设备序号排序；有效检查点的事件位置同样单调。
    let limit = seek_checkpoints.partition_point(|(position, _)| *position <= target);
    let chosen = limit.checked_sub(1).map(|index| &seek_checkpoints[index]);
    let mut state = match chosen {
        Some(&(position, ref checkpoint)) => {
            let mut state = ReplayState {
                position,
                seq: checkpoint.seq,
                event_id: String::new(),
                timestamp_ms: checkpoint.timestamp_ms,
                text: checkpoint.text.clone(),
                digest: ContentDigest::from_text(&checkpoint.text),
                expected_content_hash: checkpoint.content_hash.clone(),
                previous_event_hash: checkpoint.event_hash.clone(),
                selection_anchor: 0,
                selection_head: 0,
                source: EventSource::Unknown,
                checkpoint_seq: checkpoint.seq,
                errors: Vec::new(),
            };
            // 检查点用于恢复正文；对应编辑事件仍是该帧的来源。
            if position > 0 {
                let event = &events[position - 1];
                if let Some(proof) = &event.proof {
                    apply_event_metadata(&mut state, event, proof);
                }
            }
            state
        }
        None => ReplayState {
            position: 0,
            seq: 0,
            event_id: String::new(),
            timestamp_ms: 0,
            text: baseline_text.to_string(),
            digest: ContentDigest::from_text(baseline_text),
            expected_content_hash: content_hash_of_text(baseline_text),
            previous_event_hash: String::new(),
            selection_anchor: 0,
            selection_head: 0,
            source: EventSource::Unknown,
            checkpoint_seq: 0,
            errors: Vec::new(),
        },
    };
    advance_state(&mut state, events, gap_baselines, target);
    state
}

pub(super) fn advance_state(
    state: &mut ReplayState,
    events: &[WritingInputEvent],
    gap_baselines: &BTreeMap<u64, ProofCheckpoint>,
    target: usize,
) {
    while state.position < target && state.position < events.len() {
        let event = &events[state.position];
        reset_at_gap_baseline(state, event, gap_baselines);
        apply_event(state, event);
        state.position += 1;
    }
}

/// 目标位于全部事件之后时，即使缺口之后还没有新事件，回放正文也必须
/// 停在缺口记录的新链基线上，不能返回缺口前的旧链尾。
pub(super) fn apply_trailing_gap_baseline(
    state: &mut ReplayState,
    target: usize,
    events_len: usize,
    gap_baselines: &BTreeMap<u64, ProofCheckpoint>,
) {
    if target < events_len {
        return;
    }
    let Some((&gap_seq, checkpoint)) = gap_baselines.iter().next_back() else {
        return;
    };
    if state.seq > gap_seq {
        return;
    }
    state.seq = gap_seq;
    state.event_id.clear();
    state.timestamp_ms = checkpoint.timestamp_ms;
    state.text = checkpoint.text.clone();
    state.digest = ContentDigest::from_text(&checkpoint.text);
    state.expected_content_hash = checkpoint.content_hash.clone();
    state.previous_event_hash.clear();
    state.selection_anchor = 0;
    state.selection_head = 0;
    state.source = EventSource::Unknown;
    state.checkpoint_seq = gap_seq;
}

/// 跨过连续性缺口时，把回放状态重置到缺口记录的新链基线。
pub(super) fn reset_at_gap_baseline(
    state: &mut ReplayState,
    event: &WritingInputEvent,
    gap_baselines: &BTreeMap<u64, ProofCheckpoint>,
) {
    let Some(proof) = event.proof.as_ref() else {
        return;
    };
    let Some((&gap_seq, checkpoint)) = gap_baselines.range(..proof.seq).next_back() else {
        return;
    };
    if state.seq > gap_seq {
        return;
    }
    state.seq = gap_seq;
    state.event_id.clear();
    state.timestamp_ms = checkpoint.timestamp_ms;
    state.text = checkpoint.text.clone();
    state.digest = ContentDigest::from_text(&checkpoint.text);
    state.expected_content_hash = checkpoint.content_hash.clone();
    state.previous_event_hash.clear();
    state.selection_anchor = 0;
    state.selection_head = 0;
    state.source = EventSource::Unknown;
    state.checkpoint_seq = gap_seq;
}

/// 检查点为正文跳转索引；位置 0 是没有对应编辑事件的基线。
pub(super) fn validated_checkpoint_position(
    checkpoint: &ProofCheckpoint,
    events: &[WritingInputEvent],
) -> Option<usize> {
    if checkpoint.text_sha256 != text_sha256(&checkpoint.text) {
        return None;
    }
    if checkpoint.seq == 0 {
        return (checkpoint.content_hash == content_hash_of_text(&checkpoint.text)
            && checkpoint.event_hash.is_empty())
        .then_some(0);
    }
    let index = events.partition_point(|event| {
        event
            .proof
            .as_ref()
            .is_some_and(|proof| proof.seq < checkpoint.seq)
    });
    let proof = events
        .get(index)?
        .proof
        .as_ref()
        .filter(|proof| proof.seq == checkpoint.seq)?;
    let checkpoint_digest = ContentDigest::from_text(&checkpoint.text);
    (proof.event_hash == checkpoint.event_hash
        && proof.after_content_hash == checkpoint.content_hash
        && (proof.after_text_sha256.is_empty()
            || text_digest_matches(
                &proof.after_text_sha256,
                &checkpoint.text,
                &checkpoint_digest,
            )))
    .then_some(index + 1)
}

pub(super) fn apply_event(state: &mut ReplayState, event: &WritingInputEvent) {
    let Some(proof) = event.proof.as_ref() else {
        return;
    };
    if proof.starts_new_chain && state.position > 0 {
        if !proof.before_text_sha256.is_empty()
            && !text_digest_matches(&proof.before_text_sha256, &state.text, &state.digest)
        {
            state
                .errors
                .push(format!("事件 {} 新链基线正文摘要不一致", event.event_id));
        }
        state.digest = ContentDigest::from_text(&state.text);
        state.expected_content_hash = content_hash_of_text(&state.text);
        state.previous_event_hash.clear();
    }
    if proof.seq <= state.seq {
        state.errors.push(format!(
            "事件 {} 的序号 {} 未超过上一条 {}",
            event.event_id, proof.seq, state.seq
        ));
    }
    if proof.before_content_hash != state.expected_content_hash {
        state.errors.push(format!(
            "事件 {} 的 before_content_hash 与回放状态不一致",
            event.event_id
        ));
    }
    if !proof.before_text_sha256.is_empty()
        && !text_digest_matches(&proof.before_text_sha256, &state.text, &state.digest)
    {
        state.errors.push(format!(
            "事件 {} 的 before_text_sha256 与回放正文不一致",
            event.event_id
        ));
    }
    if !proof.prev_event_hash.is_empty() && proof.prev_event_hash != state.previous_event_hash {
        state
            .errors
            .push(format!("事件 {} 的 prev_event_hash 断裂", event.event_id));
    }
    if compute_event_hash(event) != proof.event_hash {
        state
            .errors
            .push(format!("事件 {} 的 event_hash 校验失败", event.event_id));
    }
    if let Err(error) = apply_changes(&mut state.text, &proof.changes) {
        state
            .errors
            .push(format!("事件 {} 应用失败: {error}", event.event_id));
        return;
    }
    if let Err(error) = state.digest.apply_changes(&proof.changes) {
        state
            .errors
            .push(format!("事件 {} 摘要更新失败: {error}", event.event_id));
        return;
    }
    let after = chain_content_hash(&proof.before_content_hash, &proof.changes);
    if after != proof.after_content_hash {
        state.errors.push(format!(
            "事件 {} 的 after_content_hash 与变更不一致",
            event.event_id
        ));
    }
    if !proof.after_text_sha256.is_empty()
        && !text_digest_matches(&proof.after_text_sha256, &state.text, &state.digest)
    {
        state.errors.push(format!(
            "事件 {} 的 after_text_sha256 与回放正文不一致",
            event.event_id
        ));
    }
    state.seq = proof.seq;
    state.expected_content_hash = proof.after_content_hash.clone();
    state.previous_event_hash = proof.event_hash.clone();
    apply_event_metadata(state, event, proof);
}

pub(super) fn apply_event_metadata(
    state: &mut ReplayState,
    event: &WritingInputEvent,
    proof: &crate::writing_stats::proof::ProofEditPayload,
) {
    state.event_id.clone_from(&event.event_id);
    state.timestamp_ms = event.timestamp_ms;
    state.selection_anchor =
        u32::try_from(proof.new_selection.anchor.index.value()).unwrap_or(u32::MAX);
    state.selection_head =
        u32::try_from(proof.new_selection.head.index.value()).unwrap_or(u32::MAX);
    state.source = event.source.clone();
}
