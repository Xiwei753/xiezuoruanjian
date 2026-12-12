//! 星图手写证明回放。
//!
//! 回放以 `starmapId + deviceId + position` 为坐标：一台设备就是一个独立来源
//! 分支；远端同步只搬运事件，不重写原始设备与操作者。回放帧只返回 Core
//! 拥有的图业务状态和当前事件元数据，节点文字、边、嵌入、相机与动画由各端
//! 自行渲染。回放绝不修改真实工作区里的星图。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::starmap::types::{StarMapEdge, StarMapEmbed, StarMapGraph, StarMapLink, StarMapNode};
use crate::starmap::StarMapMeta;
use crate::writing_stats::contribution::{
    ContributionEvent, ContributionObjectType, ContributionOperation, ContributionTextInputKind,
    MutationActor, MutationEntrypoint,
};
use crate::writing_stats::contribution_store::ContributionStore;
use crate::writing_stats::starmap_checkpoint::{
    list_checkpoint_headers, load_checkpoint_at, StarMapCheckpointHeader, StarMapProofCheckpoint,
    STARMAP_CHECKPOINT_INTERVAL,
};
use crate::writing_stats::starmap_commitment::StateCommitment;
use crate::writing_stats::starmap_proof::{
    compute_legacy_replay_event_hash, compute_replay_event_hash, compute_v2_replay_event_hash,
    compute_v4_replay_event_hash, proof_object_sha256, state_object_for_delta, state_sha256,
    ReplayEventIdentity, StarMapProofObject, StarMapProofState, StarMapProofTrajectorySample,
    LEGACY_STARMAP_PROOF_FORMAT_VERSION, LEGACY_V2_STARMAP_PROOF_FORMAT_VERSION,
    LEGACY_V3_STARMAP_PROOF_FORMAT_VERSION, STARMAP_PROOF_FORMAT_VERSION,
};

/// 回放查询。位置 `target_position` 表示「已应用多少个事件」，0 是空白/基线。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarMapReplayRequest {
    pub starmap_id: String,
    /// 为空时选择事件最多的来源分支，并在返回帧中给出真实分支。
    #[serde(default)]
    pub device_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_position: Option<u64>,
    /// 兼容按事件下标跳转；等价于 `target_position = target_index + 1`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_time_ms: Option<i64>,
    /// 是否在帧中带回拖动轨迹关键点。
    #[serde(default)]
    pub include_trajectory: bool,
}

impl StarMapReplayRequest {
    pub fn for_position(starmap_id: &str, device_id: &str, position: u64) -> Self {
        Self {
            starmap_id: starmap_id.to_string(),
            device_id: device_id.to_string(),
            target_position: Some(position),
            include_trajectory: true,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarMapReplayBranch {
    pub device_id: String,
    pub event_count: u64,
    pub first_position: u64,
    pub last_position: u64,
    pub first_timestamp_ms: i64,
    pub last_timestamp_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarMapReplayEventInfo {
    pub event_id: String,
    pub transaction_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replay_order: Option<u32>,
    pub timestamp_ms: i64,
    pub actor: MutationActor,
    pub entrypoint: MutationEntrypoint,
    pub operation: ContributionOperation,
    pub object_type: ContributionObjectType,
    pub object_id: String,
    /// 整段保存时 UI 必须说明“非逐字输入”，不能冒充手写轨迹。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_input_kind: Option<ContributionTextInputKind>,
}

/// 一帧历史星图状态。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarMapReplayFrame {
    pub starmap_id: String,
    pub device_id: String,
    /// 本分支实际使用的证明格式；包含旧事件时为 v1，并标记历史不完整。
    pub proof_format_version: u32,
    pub legacy_event_count: u64,
    pub position: u64,
    pub total_events: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<StarMapReplayEventInfo>,
    pub state: StarMapProofState,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trajectory: Vec<StarMapProofTrajectorySample>,
    pub branches: Vec<StarMapReplayBranch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_timestamp_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_timestamp_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_timestamp_ms: Option<i64>,
    pub checkpoint_position: u64,
    pub history_complete: bool,
    pub valid: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<String>,
}

/// 导出的星图证明包。包含历史图结构，UI 必须先提示用户。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarMapProofExportPackage {
    pub format_version: u32,
    pub exported_at_ms: i64,
    pub starmap_id: String,
    pub device_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<StarMapProofCheckpoint>,
    pub checkpoints: Vec<StarMapProofCheckpoint>,
    pub events: Vec<ContributionEvent>,
    pub final_position: u64,
    pub final_state: StarMapProofState,
    pub final_state_sha256: String,
    pub contains_historical_graph: bool,
    pub history_complete: bool,
    /// 导出时整条事件链/检查点校验错误；无效链不会生成包。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub validation_errors: Vec<String>,
}

pub(crate) fn is_starmap_event(event: &ContributionEvent, starmap_id: &str) -> bool {
    if event.replay_delta.is_none() {
        return false;
    }
    let meta_event =
        event.object_type == ContributionObjectType::StarMap && event.object_id == starmap_id;
    let object_event = event.container_id.as_deref() == Some(starmap_id);
    (meta_event || object_event)
        && event
            .replay_delta
            .as_ref()
            .is_some_and(|delta| delta.starmap_id == starmap_id)
}

fn event_sort_key(event: &ContributionEvent) -> (u8, u64, i64, &str, u32, &str) {
    if let Some(position) = event.replay_position {
        (1, position, 0, "", 0, event.event_id.as_str())
    } else {
        (
            0,
            0,
            event.occurred_at_ms,
            event.transaction_id.as_str(),
            event.replay_order.unwrap_or(u32::MAX),
            event.event_id.as_str(),
        )
    }
}

pub(crate) fn sort_events(events: &mut [ContributionEvent]) {
    events.sort_by(|left, right| event_sort_key(left).cmp(&event_sort_key(right)));
}

fn branches_for(events: &[ContributionEvent]) -> Vec<StarMapReplayBranch> {
    let mut grouped: BTreeMap<String, Vec<&ContributionEvent>> = BTreeMap::new();
    for event in events {
        grouped
            .entry(event.origin_device_id.clone())
            .or_default()
            .push(event);
    }
    let mut branches = Vec::new();
    for (device_id, events) in grouped {
        let first_timestamp_ms = events.iter().map(|event| event.occurred_at_ms).min();
        let last_timestamp_ms = events.iter().map(|event| event.occurred_at_ms).max();
        branches.push(StarMapReplayBranch {
            device_id,
            event_count: events.len() as u64,
            first_position: 0,
            last_position: events.len() as u64,
            first_timestamp_ms: first_timestamp_ms.unwrap_or_default(),
            last_timestamp_ms: last_timestamp_ms.unwrap_or_default(),
        });
    }
    branches.sort_by(|left, right| {
        right
            .event_count
            .cmp(&left.event_count)
            .then_with(|| left.device_id.cmp(&right.device_id))
    });
    branches
}

/// 检查点必须锚定到本分支同一位置的事件链头，不能只信状态字节摘要。
fn expected_event_hash(events: &[ContributionEvent], index: usize, head: &str) -> String {
    let Some(event) = events.get(index) else {
        return String::new();
    };
    let Some(delta) = event.replay_delta.as_ref() else {
        return String::new();
    };
    if delta.format_version == LEGACY_STARMAP_PROOF_FORMAT_VERSION {
        return compute_legacy_replay_event_hash(
            head,
            &event.event_id,
            event.replay_position.unwrap_or(index as u64),
            delta,
        );
    }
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
    if delta.format_version == LEGACY_V2_STARMAP_PROOF_FORMAT_VERSION {
        compute_v2_replay_event_hash(head, &identity, delta)
    } else if delta.format_version == LEGACY_V3_STARMAP_PROOF_FORMAT_VERSION {
        compute_replay_event_hash(head, &identity, delta)
    } else {
        compute_v4_replay_event_hash(head, &identity, delta)
    }
}

/// 整条分支的一次性前缀校验结果：哈希链 + 真实对象状态转换。
///
/// 这里只做顺序的轻量校验；完整图状态摘要只在真正恢复/导出某个检查点
/// 时按需重建，避免打开回放时对全部历史检查点重复整图哈希。
struct PrefixValidation {
    /// 0..=N 每个位置是否可以安全跳转。
    valid: Vec<bool>,
    /// 顺序验证过程中在检查点位置记录的可信状态承诺根。
    state_roots: HashMap<u64, String>,
    /// 第一个失败位置；无失败时为 `u64::MAX`。
    first_invalid_position: u64,
}

/// 校验器使用的索引式图状态。
///
/// 回放验证不再对完整 `StarMapProofState` 做 Vec 线性查找，也不在每次
/// apply 后序列化整张图。对象按 ID 索引，保留创建顺序；只有真实检查点
/// 位置才按原始 Vec 顺序还原并计算 `state_sha256`。
struct IndexedProofState {
    schema_version: u32,
    starmap_id: String,
    meta: Option<StarMapMeta>,
    nodes: HashMap<String, (u64, StarMapNode)>,
    edges: HashMap<String, (u64, StarMapEdge)>,
    embeds: HashMap<String, (u64, StarMapEmbed)>,
    links: HashMap<String, (u64, StarMapLink)>,
    root_starmap_ids: Vec<String>,
    next_order: u64,
}

impl IndexedProofState {
    fn from_state(state: &StarMapProofState) -> Self {
        let mut indexed = Self {
            schema_version: state.graph.schema_version,
            starmap_id: state.graph.starmap_id.clone(),
            meta: state.meta.clone(),
            nodes: HashMap::new(),
            edges: HashMap::new(),
            embeds: HashMap::new(),
            links: HashMap::new(),
            root_starmap_ids: state.root_starmap_ids.clone(),
            next_order: 0,
        };
        for node in &state.graph.nodes {
            indexed.insert_node(node.clone());
        }
        for edge in &state.graph.edges {
            indexed.insert_edge(edge.clone());
        }
        for embed in &state.graph.embeds {
            indexed.insert_embed(embed.clone());
        }
        for link in &state.graph.links {
            indexed.insert_link(link.clone());
        }
        indexed
    }

    fn take_order(&mut self) -> u64 {
        let order = self.next_order;
        self.next_order = self.next_order.saturating_add(1);
        order
    }

    fn insert_node(&mut self, node: StarMapNode) {
        let order = self
            .nodes
            .get(&node.id)
            .map(|(order, _)| *order)
            .unwrap_or_else(|| self.take_order());
        self.nodes.insert(node.id.clone(), (order, node));
    }

    fn insert_edge(&mut self, edge: StarMapEdge) {
        let order = self
            .edges
            .get(&edge.id)
            .map(|(order, _)| *order)
            .unwrap_or_else(|| self.take_order());
        self.edges.insert(edge.id.clone(), (order, edge));
    }

    fn insert_embed(&mut self, embed: StarMapEmbed) {
        let order = self
            .embeds
            .get(&embed.instance_id)
            .map(|(order, _)| *order)
            .unwrap_or_else(|| self.take_order());
        self.embeds
            .insert(embed.instance_id.clone(), (order, embed));
    }

    fn insert_link(&mut self, link: StarMapLink) {
        let order = self
            .links
            .get(&link.link_id)
            .map(|(order, _)| *order)
            .unwrap_or_else(|| self.take_order());
        self.links.insert(link.link_id.clone(), (order, link));
    }

    #[allow(dead_code)]
    fn object_for_delta(
        &self,
        delta: &crate::writing_stats::starmap_proof::StarMapProofDelta,
    ) -> Option<StarMapProofObject> {
        match delta.object_type {
            ContributionObjectType::StarMap => self
                .meta
                .clone()
                .map(|meta| StarMapProofObject::Meta { meta }),
            ContributionObjectType::StarMapNode => self
                .nodes
                .get(&delta.object_id)
                .map(|(_, node)| StarMapProofObject::Node { node: node.clone() }),
            ContributionObjectType::StarMapEdge => self
                .edges
                .get(&delta.object_id)
                .map(|(_, edge)| StarMapProofObject::Edge { edge: edge.clone() }),
            ContributionObjectType::StarMapEmbed => {
                self.embeds
                    .get(&delta.object_id)
                    .map(|(_, embed)| StarMapProofObject::Embed {
                        embed: embed.clone(),
                    })
            }
            ContributionObjectType::StarMapLink => self
                .links
                .get(&delta.object_id)
                .map(|(_, link)| StarMapProofObject::Link { link: link.clone() }),
            _ => None,
        }
    }

    fn apply_delta(
        &mut self,
        delta: &crate::writing_stats::starmap_proof::StarMapProofDelta,
    ) -> Result<()> {
        if !delta.is_valid() {
            return Err(Error::Other(format!(
                "unsupported starmap proof delta format: {}",
                delta.format_version
            )));
        }
        if !self.starmap_id.is_empty()
            && !delta.starmap_id.is_empty()
            && self.starmap_id != delta.starmap_id
        {
            return Err(Error::Other(format!(
                "starmap proof delta belongs to {} but state is {}",
                delta.starmap_id, self.starmap_id
            )));
        }
        if self.starmap_id.is_empty() {
            self.starmap_id = delta.starmap_id.clone();
        }
        if let Some(roots) = &delta.roots_after {
            self.root_starmap_ids = roots.clone();
        }
        match &delta.after {
            Some(StarMapProofObject::Meta { meta }) => {
                self.meta = Some(meta.clone());
                self.starmap_id = meta.starmap_id.clone();
            }
            Some(StarMapProofObject::Node { node }) => self.insert_node(node.clone()),
            Some(StarMapProofObject::Edge { edge }) => self.insert_edge(edge.clone()),
            Some(StarMapProofObject::Embed { embed }) => self.insert_embed(embed.clone()),
            Some(StarMapProofObject::Link { link }) => self.insert_link(link.clone()),
            None => match delta.object_type {
                ContributionObjectType::StarMap => {
                    self.meta = None;
                    self.root_starmap_ids.clear();
                }
                ContributionObjectType::StarMapNode => {
                    self.nodes.remove(&delta.object_id);
                }
                ContributionObjectType::StarMapEdge => {
                    self.edges.remove(&delta.object_id);
                }
                ContributionObjectType::StarMapEmbed => {
                    self.embeds.remove(&delta.object_id);
                }
                ContributionObjectType::StarMapLink => {
                    self.links.remove(&delta.object_id);
                }
                _ => {}
            },
        }
        Ok(())
    }

    fn to_state(&self) -> StarMapProofState {
        let mut nodes: Vec<(u64, StarMapNode)> = self.nodes.values().cloned().collect();
        let mut edges: Vec<(u64, StarMapEdge)> = self.edges.values().cloned().collect();
        let mut embeds: Vec<(u64, StarMapEmbed)> = self.embeds.values().cloned().collect();
        let mut links: Vec<(u64, StarMapLink)> = self.links.values().cloned().collect();
        nodes.sort_by_key(|(order, _)| *order);
        edges.sort_by_key(|(order, _)| *order);
        embeds.sort_by_key(|(order, _)| *order);
        links.sort_by_key(|(order, _)| *order);
        StarMapProofState {
            meta: self.meta.clone(),
            graph: StarMapGraph {
                schema_version: self.schema_version,
                starmap_id: self.starmap_id.clone(),
                nodes: nodes.into_iter().map(|(_, node)| node).collect(),
                edges: edges.into_iter().map(|(_, edge)| edge).collect(),
                embeds: embeds.into_iter().map(|(_, embed)| embed).collect(),
                links: links.into_iter().map(|(_, link)| link).collect(),
            },
            root_starmap_ids: self.root_starmap_ids.clone(),
        }
    }
}

/// 顺序校验整条分支的事件哈希链与对象级 before/after 连续性。
///
/// 该函数不计算任何完整图摘要，打开回放的成本只与事件数量线性相关；
/// 检查点的整图状态匹配在 `validate_checkpoint_at` 中按需进行。
fn validate_event_chain(
    events: &[ContributionEvent],
    baseline: &StarMapProofState,
    root_positions: &HashSet<u64>,
) -> PrefixValidation {
    let mut valid = Vec::with_capacity(events.len() + 1);
    valid.push(true);
    let mut state = StateCommitment::from_state(baseline);
    let mut state_roots = HashMap::new();
    if root_positions.contains(&0) {
        state_roots.insert(0, state.root_hex());
    }
    let mut head = String::new();
    let mut first_invalid_position = u64::MAX;
    for (index, event) in events.iter().enumerate() {
        let mut ok;
        let delta = event.replay_delta.as_ref();
        let stored = delta.and_then(|delta| delta.event_hash.as_deref());
        if let Some(delta) = delta {
            if let Some(stored_hash) = stored {
                ok = stored_hash == expected_event_hash(events, index, &head);
                let prev_ok = match delta.prev_event_hash.as_deref() {
                    Some(prev) => prev == head,
                    None => head.is_empty(),
                };
                ok = ok && prev_ok;
            } else {
                ok = false;
            }
            if delta.format_version == STARMAP_PROOF_FORMAT_VERSION {
                ok = ok && delta.branch_position == Some(index as u64);
            }
            let current_before = state.object_for_delta(delta);
            if let Some(expected) = delta.before_state_hash.as_deref() {
                ok = ok && proof_object_sha256(current_before.as_ref()) == expected;
            }
            if state.apply_delta(delta).is_err() {
                ok = false;
            } else {
                let current_after = state.object_for_delta(delta);
                if let Some(expected) = delta.after_state_hash.as_deref() {
                    ok = ok && proof_object_sha256(current_after.as_ref()) == expected;
                }
                if delta.format_version == STARMAP_PROOF_FORMAT_VERSION {
                    let root = state.root_hex();
                    ok = ok && delta.state_root_after.as_deref() == Some(root.as_str());
                }
            }
        } else {
            ok = false;
        }
        let previous = *valid.last().unwrap_or(&true);
        let cumulative = previous && ok;
        valid.push(cumulative);
        let position = index as u64 + 1;
        if root_positions.contains(&position) {
            state_roots.insert(position, state.root_hex());
        }
        if !cumulative && first_invalid_position == u64::MAX {
            first_invalid_position = position;
        }
        head = stored.unwrap_or_default().to_string();
    }
    PrefixValidation {
        valid,
        state_roots,
        first_invalid_position,
    }
}

/// 按提交位置维护前缀最大时间：位置 N 可还原当且仅当该前缀里所有事件
/// `occurred_at_ms` 都不晚于目标时间。时间戳倒序不能打乱提交因果序。
fn build_time_index(events: &[ContributionEvent]) -> Vec<i64> {
    let mut prefix_max = Vec::with_capacity(events.len() + 1);
    prefix_max.push(i64::MIN);
    let mut max_timestamp = i64::MIN;
    for event in events {
        max_timestamp = max_timestamp.max(event.occurred_at_ms);
        prefix_max.push(max_timestamp);
    }
    prefix_max
}

/// 轻量检查点头是否锚定到真实事件前缀；不读取整图快照。
fn checkpoint_header_anchors(
    events: &[ContributionEvent],
    validation: &PrefixValidation,
    position: u64,
    event_chain_head: &str,
) -> bool {
    if position == 0 {
        return true;
    }
    let Ok(position) = usize::try_from(position) else {
        return false;
    };
    if !validation.valid.get(position).copied().unwrap_or(false) {
        return false;
    }
    !event_chain_head.is_empty()
        && events
            .get(position - 1)
            .and_then(|event| event.replay_delta.as_ref())
            .and_then(|delta| delta.event_hash.as_deref())
            .is_some_and(|hash| hash == event_chain_head)
}

/// 一次回放会话。向前播放时复用当前状态，只在目标位置回退时从最近检查点重建。
pub struct StarMapReplaySession {
    request: StarMapReplayRequest,
    device_id: String,
    events: Vec<ContributionEvent>,
    branches: Vec<StarMapReplayBranch>,
    checkpoint_headers: Vec<StarMapCheckpointHeader>,
    /// 只有真正恢复某帧时才载入完整快照；命中后用 `Arc` 共享，避免每帧深拷贝。
    checkpoint_cache: HashMap<u64, Arc<StarMapProofCheckpoint>>,
    /// 检查点整图状态是否与真实重放状态一致；按位置缓存结论。
    checkpoint_validation: HashMap<u64, bool>,
    /// 检查点位置集合，连续播放时每帧只做常数时间判断。
    checkpoint_positions: HashSet<u64>,
    /// 完整重放（导出）时在各检查点位置记录的真实状态摘要。
    checkpoint_replay_hashes: HashMap<u64, String>,
    /// 只有完整重放才收集检查点状态摘要。
    collect_checkpoint_hashes: bool,
    /// 位置 0 基线无法被首条已签名事件独立证明时的持久错误。
    baseline_error: Option<String>,
    history_complete: bool,
    cursor_position: usize,
    cursor_state: StarMapProofState,
    cursor_checkpoint_position: u64,
    baseline_state: StarMapProofState,
    chain_head: String,
    legacy_event_count: u64,
    prefix_validation: PrefixValidation,
    time_index: Vec<i64>,
    errors: Vec<String>,
    root: std::path::PathBuf,
}

impl StarMapReplaySession {
    pub fn open(store: &ContributionStore, request: &StarMapReplayRequest) -> Result<Self> {
        if request.starmap_id.trim().is_empty() {
            return Err(Error::Other(
                "starmap replay requires starmap_id".to_string(),
            ));
        }
        let mut all_events: Vec<ContributionEvent> = store
            .load_all_events()?
            .into_iter()
            .filter(|event| is_starmap_event(event, &request.starmap_id))
            .collect();

        let branches = branches_for(&all_events);
        let device_id = if !request.device_id.is_empty() {
            request.device_id.clone()
        } else {
            branches
                .first()
                .map(|branch| branch.device_id.clone())
                .unwrap_or_default()
        };

        let mut events: Vec<ContributionEvent> = all_events
            .drain(..)
            .filter(|event| event.origin_device_id == device_id)
            .collect();
        sort_events(&mut events);

        // 普通打开只读轻量位置索引；整图快照在真正跳到某个位置时才载入。
        let checkpoint_headers = if device_id.is_empty() {
            Vec::new()
        } else {
            list_checkpoint_headers(store.app_data_root(), &device_id, &request.starmap_id)?
        };
        let legacy_event_count = events
            .iter()
            .filter(|event| {
                event.replay_delta.as_ref().is_some_and(|delta| {
                    delta.format_version == LEGACY_STARMAP_PROOF_FORMAT_VERSION
                })
            })
            .count() as u64;

        let mut session = Self {
            request: request.clone(),
            device_id,
            events,
            branches,
            checkpoint_headers,
            checkpoint_cache: HashMap::new(),
            checkpoint_validation: HashMap::new(),
            checkpoint_positions: HashSet::new(),
            checkpoint_replay_hashes: HashMap::new(),
            collect_checkpoint_hashes: false,
            baseline_error: None,
            history_complete: true,
            cursor_position: 0,
            cursor_state: StarMapProofState::empty(&request.starmap_id),
            cursor_checkpoint_position: 0,
            baseline_state: StarMapProofState::empty(&request.starmap_id),
            chain_head: String::new(),
            legacy_event_count,
            prefix_validation: PrefixValidation {
                valid: Vec::new(),
                state_roots: HashMap::new(),
                first_invalid_position: u64::MAX,
            },
            time_index: Vec::new(),
            errors: Vec::new(),
            root: store.app_data_root().to_path_buf(),
        };
        session.initialize_baseline();
        // 打开时只做一次线性事件链校验；检查点整图状态留到实际跳转/导出
        // 时再按需重建，避免历史累积后每次打开都重复哈希全部旧图。
        let root_positions: HashSet<u64> = session
            .checkpoint_headers
            .iter()
            .map(|header| header.position)
            .collect();
        session.prefix_validation =
            validate_event_chain(&session.events, &session.baseline_state, &root_positions);
        session.verify_baseline_checkpoint();
        session.time_index = build_time_index(&session.events);
        session.checkpoint_headers.retain(|header| {
            checkpoint_header_anchors(
                &session.events,
                &session.prefix_validation,
                header.position,
                &header.event_chain_head,
            )
        });
        session.checkpoint_positions = session
            .checkpoint_headers
            .iter()
            .map(|header| header.position)
            .collect();
        if session.legacy_event_count > 0 {
            session.history_complete = false;
        }
        Ok(session)
    }
}

mod engine;

/// 一次性回放目标帧（不保留会话缓存）。
pub fn replay_starmap_proof(
    store: &ContributionStore,
    request: &StarMapReplayRequest,
) -> Result<StarMapReplayFrame> {
    let mut session = StarMapReplaySession::open(store, request)?;
    Ok(session.frame_at(request))
}

/// 导出某设备分支的完整星图证明包。
pub fn export_starmap_proof(
    store: &ContributionStore,
    starmap_id: &str,
    device_id: &str,
) -> Result<StarMapProofExportPackage> {
    let request = StarMapReplayRequest {
        starmap_id: starmap_id.to_string(),
        device_id: device_id.to_string(),
        include_trajectory: true,
        ..StarMapReplayRequest::default()
    };
    let mut session = StarMapReplaySession::open(store, &request)?;
    // 导出从真实基线完整重放整条事件链，保留已验证的库头供导出枚举；
    // 完整重放时顺便记录各检查点位置的真实状态摘要，供随后核对快照。
    session.collect_checkpoint_hashes = true;
    session.reset_to_baseline();
    let target = session.total_events();
    let frame = session.frame_at(&StarMapReplayRequest {
        target_position: Some(target),
        ..request.clone()
    });
    if !frame.valid {
        return Err(Error::Other(format!(
            "cannot export invalid starmap proof for {starmap_id}: {}",
            frame.errors.join("; ")
        )));
    }
    let mut events: Vec<ContributionEvent> = store
        .load_all_events()?
        .into_iter()
        .filter(|event| is_starmap_event(event, starmap_id))
        .filter(|event| event.origin_device_id == frame.device_id)
        .collect();
    sort_events(&mut events);
    let checkpoints = session.validated_checkpoints();
    let baseline = checkpoints
        .iter()
        .find(|checkpoint| checkpoint.position == 0)
        .cloned();
    let baseline_from_event = events
        .first()
        .and_then(|event| event.replay_delta.as_ref())
        .and_then(|delta| delta.baseline.as_ref())
        .cloned();
    let contains_historical_graph = baseline.is_some() || baseline_from_event.is_some();
    let final_state_sha256 = state_sha256(&frame.state);
    Ok(StarMapProofExportPackage {
        format_version: STARMAP_PROOF_FORMAT_VERSION,
        exported_at_ms: chrono::Utc::now().timestamp_millis(),
        starmap_id: starmap_id.to_string(),
        device_id: frame.device_id.clone(),
        baseline,
        checkpoints,
        events,
        final_position: frame.position,
        final_state: frame.state,
        final_state_sha256,
        contains_historical_graph,
        history_complete: frame.history_complete,
        validation_errors: frame.errors,
    })
}

/// 让会话能从检查点文件读取基线（仅测试/显式构造使用）。
impl StarMapReplaySession {
    pub fn root(&self) -> &std::path::Path {
        &self.root
    }

    /// 只返回哈希链和对象状态转换都通过、且与真实前缀状态摘要一致的检查点。
    ///
    /// 该函数只在导出证明时调用；普通回放打开不会读取全部整图快照。
    pub fn validated_checkpoints(&mut self) -> Vec<StarMapProofCheckpoint> {
        let mut positions: Vec<u64> = self
            .checkpoint_headers
            .iter()
            .map(|header| header.position)
            .collect();
        positions.sort_unstable();
        positions.dedup();
        let mut checkpoints = Vec::new();
        for position in positions {
            if !self.validate_checkpoint_at(position) {
                continue;
            }
            if let Some(checkpoint) = self.load_checkpoint(position) {
                checkpoints.push((*checkpoint).clone());
            }
        }
        checkpoints
    }
}
