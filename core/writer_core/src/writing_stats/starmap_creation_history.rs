//! Read-only, cross-device creation timeline. It is a presentation projection,
//! not a new proof chain; device-specific proof replay and export are unchanged.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::writing_stats::contribution::{ContributionEvent, ContributionObjectType};
use crate::writing_stats::contribution_store::ContributionStore;
use crate::writing_stats::starmap_proof::{StarMapProofObject, StarMapProofState};
use crate::writing_stats::starmap_replay::{is_starmap_event, sort_events};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreationHistoryRequest {
    pub starmap_id: String,
    #[serde(default)]
    pub target_position: usize,
    #[serde(default)]
    pub focus_starmap_id: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreationHistoryFrame<'a> {
    root_starmap_id: &'a str,
    starmap_id: String,
    position: usize,
    total_events: usize,
    history_complete: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    event: Option<CreationStep<'a>>,
    state: StarMapProofState,
    focus_path: Vec<FocusStep>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CreationStep<'a> {
    device_id: &'a str,
    platform: &'a str,
    device_class: &'a str,
    object_id: &'a str,
    starmap_id: &'a str,
    actor: crate::writing_stats::contribution::MutationActor,
    entrypoint: crate::writing_stats::contribution::MutationEntrypoint,
    operation: crate::writing_stats::contribution::ContributionOperation,
    object_type: crate::writing_stats::contribution::ContributionObjectType,
    text_input_kind: Option<crate::writing_stats::contribution::ContributionTextInputKind>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct FocusStep {
    starmap_id: String,
    label: String,
}

type States = HashMap<String, StarMapProofState>;

// Only graph identity and embed reachability are needed to index the timeline.
// Keep graph bodies in one incremental cursor, not one full snapshot per step.
pub struct CreationHistory {
    root: String,
    baselines: States,
    events: Vec<ContributionEvent>,
    positions: Vec<usize>,
    complete: bool,
    cursor: usize,
    states: States,
}

impl CreationHistory {
    pub fn open(store: &ContributionStore, root: &str) -> Result<Self> {
        if root.trim().is_empty() {
            return Err(Error::Other("creation history requires a star map".into()));
        }
        Self::from_events(root, store.load_all_events()?)
    }

    fn from_events(root: &str, events: Vec<ContributionEvent>) -> Result<Self> {
        let mut streams: BTreeMap<(String, String), Vec<ContributionEvent>> = BTreeMap::new();
        let mut potential_children: HashMap<String, HashSet<String>> = HashMap::new();
        for event in events {
            let Some(delta) = &event.replay_delta else {
                continue;
            };
            if !is_starmap_event(&event, &delta.starmap_id) {
                continue;
            }
            let children = potential_children
                .entry(delta.starmap_id.clone())
                .or_default();
            for object in [&delta.before, &delta.after].into_iter().flatten() {
                if let StarMapProofObject::Embed { embed } = object {
                    children.insert(embed.target_starmap_id.clone());
                }
            }
            if let Some(baseline) = &delta.baseline {
                children.extend(
                    baseline
                        .graph
                        .embeds
                        .iter()
                        .map(|embed| embed.target_starmap_id.clone()),
                );
            }
            streams
                .entry((delta.starmap_id.clone(), event.origin_device_id.clone()))
                .or_default()
                .push(event);
        }
        let mut relevant = HashSet::from([root.to_owned()]);
        let mut pending = vec![root.to_owned()];
        while let Some(host) = pending.pop() {
            if let Some(children) = potential_children.get(&host) {
                for child in children {
                    if relevant.insert(child.clone()) {
                        pending.push(child.clone());
                    }
                }
            }
        }
        // Device clock skew may change cross-device order, but never reorder
        // a verified device/map chain. Merge only the current head per stream.
        let mut streams = streams
            .into_iter()
            .filter(|((map, _), _)| relevant.contains(map))
            .map(|(_, mut events)| {
                sort_events(&mut events);
                VecDeque::from(events)
            })
            .collect::<Vec<_>>();
        fn key(e: &ContributionEvent, i: usize) -> (i64, String, u32, String, usize) {
            (
                e.occurred_at_ms,
                e.transaction_id.clone(),
                e.replay_order.unwrap_or(u32::MAX),
                e.event_id.clone(),
                i,
            )
        }
        let mut heads = BinaryHeap::new();
        for (i, events) in streams.iter().enumerate() {
            if let Some(event) = events.front() {
                heads.push(Reverse(key(event, i)));
            }
        }
        let mut events = Vec::new();
        let mut seen = HashSet::new();
        while let Some(Reverse((_, _, _, _, i))) = heads.pop() {
            if let Some(event) = streams[i].pop_front() {
                if seen.insert((event.origin_device_id.clone(), event.event_id.clone())) {
                    events.push(event);
                }
            }
            if let Some(event) = streams[i].front() {
                heads.push(Reverse(key(event, i)));
            }
        }

        let mut baselines = States::new();
        let mut complete = true;
        for event in &events {
            let Some(delta) = &event.replay_delta else {
                continue;
            };
            complete &= delta.format_version
                != crate::writing_stats::starmap_proof::LEGACY_STARMAP_PROOF_FORMAT_VERSION;
            if !baselines.contains_key(&delta.starmap_id) {
                let state = match &delta.baseline {
                    Some(baseline) => {
                        complete &= baseline.history_complete;
                        baseline.state()
                    }
                    None => {
                        complete &= delta.object_type == crate::writing_stats::contribution::ContributionObjectType::StarMap
                            && delta.operation == crate::writing_stats::contribution::ContributionOperation::Create;
                        StarMapProofState::empty(&delta.starmap_id)
                    }
                };
                baselines.insert(delta.starmap_id.clone(), state);
            }
        }

        let mut projected = baselines.clone();
        let mut positions = Vec::new();
        let mut reachable = reachable_maps(&projected, root);
        for (index, event) in events.iter().enumerate() {
            let Some(delta) = &event.replay_delta else {
                continue;
            };
            let owner_visible = reachable.contains(&delta.starmap_id);
            apply(&mut projected, event)?;
            // Only embeds change containment. Recompute from the projected
            // graph: a different device's before snapshot may not match it.
            if owner_visible && delta.object_type == ContributionObjectType::StarMapEmbed {
                reachable = reachable_maps(&projected, root);
            }
            if owner_visible {
                positions.push(index);
            }
        }
        Ok(Self {
            root: root.to_owned(),
            states: baselines.clone(),
            baselines,
            events,
            positions,
            cursor: 0,
            complete,
        })
    }

    pub fn frame(&mut self, request: &CreationHistoryRequest) -> Result<CreationHistoryFrame<'_>> {
        let position = request.target_position.min(self.positions.len());
        let event_index = position.checked_sub(1).map(|i| self.positions[i]);
        let cursor_target = event_index.map_or(0, |i| i + 1);
        if cursor_target < self.cursor {
            self.states = self.baselines.clone();
            self.cursor = 0;
        }
        for event in &self.events[self.cursor..cursor_target] {
            apply(&mut self.states, event)?;
        }
        self.cursor = cursor_target;
        let event = event_index.and_then(|i| self.events.get(i));
        let automatic = event
            .and_then(|e| e.replay_delta.as_ref())
            .map_or(self.root.as_str(), |delta| delta.starmap_id.as_str());
        let focus = if request.focus_starmap_id.is_empty() {
            automatic
        } else {
            &request.focus_starmap_id
        };
        let focus_path = find_path(&self.states, &self.root, focus).ok_or_else(|| {
            Error::Other("creation history view is not reachable at this step".into())
        })?;
        let state = self
            .states
            .get(focus)
            .cloned()
            .unwrap_or_else(|| StarMapProofState::empty(focus));
        Ok(CreationHistoryFrame {
            root_starmap_id: &self.root,
            starmap_id: focus.to_owned(),
            position,
            total_events: self.positions.len(),
            history_complete: self.complete,
            state,
            focus_path,
            event: event.and_then(|e| {
                e.replay_delta.as_ref().map(|delta| CreationStep {
                    device_id: &e.origin_device_id,
                    platform: &e.platform,
                    device_class: &e.device_class,
                    object_id: &e.object_id,
                    starmap_id: &delta.starmap_id,
                    actor: e.actor,
                    entrypoint: e.entrypoint,
                    operation: e.operation,
                    object_type: e.object_type,
                    text_input_kind: e.text_input_kind,
                })
            }),
        })
    }
}

fn apply(states: &mut States, event: &ContributionEvent) -> Result<()> {
    if let Some(delta) = &event.replay_delta {
        states
            .entry(delta.starmap_id.clone())
            .or_insert_with(|| StarMapProofState::empty(&delta.starmap_id))
            .apply_delta(delta)?;
    }
    Ok(())
}

fn reachable_maps(states: &States, root: &str) -> HashSet<String> {
    let mut seen = HashSet::from([root.to_owned()]);
    let mut pending = vec![root];
    while let Some(host) = pending.pop() {
        if let Some(state) = states.get(host) {
            for embed in &state.graph.embeds {
                if seen.insert(embed.target_starmap_id.clone()) {
                    pending.push(embed.target_starmap_id.as_str());
                }
            }
        }
    }
    seen
}

fn find_path(states: &States, root: &str, target: &str) -> Option<Vec<FocusStep>> {
    let mut visited = HashSet::from([root]);
    let mut queue = VecDeque::from([(root, Vec::new())]);
    while let Some((id, path)) = queue.pop_front() {
        if id == target {
            return Some(path);
        }
        if let Some(state) = states.get(id) {
            for embed in &state.graph.embeds {
                let child = embed.target_starmap_id.as_str();
                if visited.insert(child) {
                    let mut path = path.clone();
                    path.push(FocusStep {
                        starmap_id: child.to_owned(),
                        label: embed.label.clone().unwrap_or_default(),
                    });
                    queue.push_back((child, path));
                }
            }
        }
    }
    None
}
