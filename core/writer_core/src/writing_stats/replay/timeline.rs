//! 章节时间线是已验证的设备事实的只读投影，不另外签发一条伪造的证明链。

use std::collections::{HashMap, HashSet};

use super::{
    checkpoint, load_chapter_events, EventSource, ProofReplayFrame, ProofReplayRequest,
    ProofReplaySession, StatsStore,
};

pub(crate) enum ChapterReplay {
    Proof(ProofReplaySession),
    Timeline(ChapterTimeline),
}

impl ChapterReplay {
    pub(crate) fn open(store: &StatsStore, request: &ProofReplayRequest) -> crate::Result<Self> {
        if !request.device_id.is_empty() {
            return ProofReplaySession::open(store, request).map(Self::Proof);
        }
        let by_device = load_chapter_events(store, &request.chapter_id)?;
        if by_device.is_empty() {
            // 保留只有检查点、缺口、无历史和损坏的既有区别。
            return ProofReplaySession::open_grouped(store, request, &by_device).map(Self::Proof);
        }
        let mut sessions = Vec::with_capacity(by_device.len());
        for device in by_device.keys() {
            let mut specific = request.clone();
            specific.device_id = device.clone();
            sessions.push(ProofReplaySession::open_grouped(
                store, &specific, &by_device,
            )?);
        }
        let mut timeline = ChapterTimeline::new(sessions);
        // 只有缺口的设备没有可插入的编辑步，但也不能让时间线漏报历史不完整。
        let device_records =
            checkpoint::list_proof_devices(store.app_data_root(), &request.chapter_id)?;
        for device in device_records {
            if !by_device.contains_key(&device) {
                timeline.complete &= checkpoint::load_continuity_gaps(
                    store.app_data_root(),
                    &device,
                    &request.chapter_id,
                )?
                .is_empty();
            }
        }
        Ok(Self::Timeline(timeline))
    }

    pub(crate) fn frame_at(&self, request: &ProofReplayRequest) -> ProofReplayFrame {
        match self {
            Self::Proof(proof) => proof.frame_at(request),
            Self::Timeline(timeline) => timeline.frame_at(request),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Step {
    device: usize,
    event: usize,
}

pub(crate) struct ChapterTimeline {
    sessions: Vec<ProofReplaySession>,
    steps: Vec<Step>,
    discontinuities: Vec<bool>,
    complete: bool,
}

/// 用一次顺序重放得到每条事件的规范化正文摘要（前、后），让旧版
/// `sha256:v1:` 与新 `content-v1:` 事件能在同一条时间线上比较。
fn canonical_event_digests(session: &ProofReplaySession) -> Vec<(String, String)> {
    let mut state = super::state::initial_state(
        &session.events,
        &session.seek_checkpoints,
        &session.gap_baselines,
        None,
        &session.baseline_text,
        0,
    );
    let mut digests = Vec::with_capacity(session.events.len());
    for event in &session.events {
        super::state::reset_at_gap_baseline(&mut state, event, &session.gap_baselines);
        let before = state.digest.digest();
        super::state::apply_event(&mut state, event);
        state.position += 1;
        let after = state.digest.digest();
        digests.push((before, after));
    }
    digests
}

impl ChapterTimeline {
    fn new(sessions: Vec<ProofReplaySession>) -> Self {
        let canonical_digests: Vec<Vec<(String, String)>> = sessions
            .iter()
            .map(canonical_event_digests)
            .collect();
        let mut original_by_text = HashMap::<(&str, &str), Vec<Step>>::new();
        for (device, session) in sessions.iter().enumerate() {
            for (index, event) in session.events.iter().enumerate() {
                if event.source == EventSource::SyncRemote || event.proof.is_none() {
                    continue;
                }
                let after = canonical_digests[device][index].1.as_str();
                original_by_text
                    .entry((session.device_id.as_str(), after))
                    .or_default()
                    .push(Step {
                        device,
                        event: index,
                    });
            }
        }
        let event_at = |step: Step| &sessions[step.device].events[step.event];
        let mut mirrored = HashMap::new();
        for (device, session) in sessions.iter().enumerate() {
            for (index, event) in session.events.iter().enumerate() {
                if event.source != EventSource::SyncRemote {
                    continue;
                }
                let Some(proof) = event.proof.as_ref() else {
                    continue;
                };
                let after = canonical_digests[device][index].1.as_str();
                let Some(originals) = original_by_text
                    .get(&(proof.sync_source_device_id.as_str(), after))
                else {
                    continue;
                };
                let original = originals
                    .iter()
                    .copied()
                    .find(|&candidate| event_at(candidate).event_id == proof.parent_event_id)
                    .or_else(|| {
                        originals.iter().rev().copied().find(|&candidate| {
                            event_at(candidate).timestamp_ms <= event.timestamp_ms
                        })
                    });
                // 同设备回声也要建立镜像关系，后续按“相同正文的重复步骤”
                // 去重，否则会再显示一遍整章同步块。
                if let Some(original) = original {
                    mirrored.insert(
                        Step {
                            device,
                            event: index,
                        },
                        original,
                    );
                }
            }
        }
        let mut next = vec![0; sessions.len()];
        let mut seen = HashSet::new();
        let mut steps: Vec<Step> = Vec::new();
        let mut discontinuities: Vec<bool> = Vec::new();
        let mut complete = sessions
            .iter()
            .all(|session| session.gaps.is_empty() && session.chain_errors.is_empty());
        loop {
            let heads = next
                .iter()
                .enumerate()
                .filter(|&(device, index)| *index < sessions[device].events.len())
                .map(|(device, &event)| Step { device, event });
            let order = |&step: &Step| (event_at(step).timestamp_ms, step.device);
            let ready = heads
                .clone()
                .filter(|node| {
                    mirrored
                        .get(node)
                        .is_none_or(|original| next[original.device] > original.event)
                })
                .min_by_key(order);
            // 不可靠的设备时钟或重复正文可能产生环；保留现场，不强行把镜像删掉。
            let Some(step) = ready.or_else(|| heads.min_by_key(order)) else {
                break;
            };
            let matched = mirrored
                .get(&step)
                .is_some_and(|source| next[source.device] > source.event);
            next[step.device] += 1;
            let event = event_at(step);
            // If replay is already showing the downloaded version, the receipt
            // adds nothing. Returning to that version after another edit is a
            // visible change, even when the original edit is already in history.
            let redundant_mirror = matched
                && steps.last().is_some_and(|&previous| {
                    canonical_digests[previous.device][previous.event].1
                        == canonical_digests[step.device][step.event].1
                });
            if redundant_mirror
                || !seen.insert((step.device, event.event_id.as_str()))
            {
                continue;
            }
            let discontinuity = steps.last().is_some_and(|&previous| {
                let prior = event_at(previous);
                match (prior.proof.as_ref(), event.proof.as_ref()) {
                    (Some(_), Some(_)) => {
                        canonical_digests[previous.device][previous.event].1
                            != canonical_digests[step.device][step.event].0
                    }
                    _ => previous.device != step.device,
                }
            });
            complete &= !discontinuity && event.source != EventSource::SyncRemote;
            steps.push(step);
            discontinuities.push(discontinuity);
        }
        Self {
            sessions,
            steps,
            discontinuities,
            complete,
        }
    }

    fn frame_at(&self, request: &ProofReplayRequest) -> ProofReplayFrame {
        let n = self.steps.len();
        let time_at = |step: Step| self.sessions[step.device].events[step.event].timestamp_ms;
        let position = request
            .target_index
            .map(|pos| pos.min(n))
            .unwrap_or_else(|| {
                request.target_time_ms.map_or(n, |time| {
                    self.steps
                        .iter()
                        .rposition(|&step| time_at(step) <= time)
                        .map_or(0, |i| i + 1)
                })
            });
        let first = self.steps[0];
        let step = position.checked_sub(1).map_or(first, |i| self.steps[i]);
        let session = &self.sessions[step.device];
        let mut branch_request = request.clone();
        // The last visible event owns the timeline tail. Its recovery checkpoint
        // is a snapshot, not another editing step or a newer event from another device.
        let recovered_tail = if request.target_index.is_none()
            && request.target_time_ms.is_none()
            && request.target_seq.is_none()
            && step.event + 1 == session.events.len()
        {
            let last_seq = session.events[step.event]
                .proof
                .as_ref()
                .map_or(0, |proof| proof.seq);
            session
                .gap_baselines
                .last_key_value()
                .filter(|(seq, _)| **seq >= last_seq)
                .map(|(&seq, _)| seq)
        } else {
            None
        };
        branch_request.target_index = recovered_tail.is_none().then_some(if position == 0 {
            step.event
        } else {
            step.event + 1
        });
        branch_request.target_seq = recovered_tail;
        branch_request.target_time_ms = None;
        let mut frame = session.frame_at(&branch_request);
        frame.position = position;
        frame.total_events = n;
        frame.first_timestamp_ms = time_at(first);
        frame.last_timestamp_ms = time_at(self.steps[n - 1]);
        frame.next_timestamp_ms = self.steps.get(position).copied().map(time_at);
        frame.timeline_discontinuity =
            recovered_tail.is_none() && position > 0 && self.discontinuities[position - 1];
        frame.history_complete = self.complete;
        if position == 0 || frame.timeline_discontinuity || recovered_tail.is_some() {
            frame.ink_edit = None;
        }
        if position == 0 {
            frame.event_id.clear();
            frame.event_device_id.clear();
            frame.source = EventSource::Unknown;
        }
        frame
    }
}
