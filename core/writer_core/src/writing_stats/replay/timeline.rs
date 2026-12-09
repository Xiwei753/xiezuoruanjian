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

impl ChapterTimeline {
    fn new(sessions: Vec<ProofReplaySession>) -> Self {
        let mut original_by_text = HashMap::<(&str, &str), Vec<Step>>::new();
        for (device, session) in sessions.iter().enumerate() {
            for (index, event) in session.events.iter().enumerate() {
                if event.source == EventSource::SyncRemote || !session.chain_errors.is_empty() {
                    continue;
                }
                if let Some(proof) = event
                    .proof
                    .as_ref()
                    .filter(|p| !p.after_text_sha256.is_empty())
                {
                    original_by_text
                        .entry((&session.device_id, &proof.after_text_sha256))
                        .or_default()
                        .push(Step {
                            device,
                            event: index,
                        });
                }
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
                let Some(originals) = original_by_text.get(&(
                    proof.sync_source_device_id.as_str(),
                    proof.after_text_sha256.as_str(),
                )) else {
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
                if let Some(original) = original.filter(|original| original.device != device) {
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
        let mut steps = Vec::new();
        let mut discontinuities = Vec::new();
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
                    let after = |step| {
                        event_at(step)
                            .proof
                            .as_ref()
                            .map(|proof| &proof.after_text_sha256)
                    };
                    after(previous) == after(step)
                });
            if redundant_mirror || !seen.insert(event.event_id.as_str()) {
                continue;
            }
            let discontinuity = steps.last().is_some_and(|&previous| {
                let prior = event_at(previous);
                match (prior.proof.as_ref(), event.proof.as_ref()) {
                    (Some(left), Some(right)) if !left.after_text_sha256.is_empty() => {
                        left.after_text_sha256 != right.before_text_sha256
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
