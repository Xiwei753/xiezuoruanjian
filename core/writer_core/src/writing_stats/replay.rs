//! 手写证明回放：按章节、设备和事件位置重建任意时刻正文。
//!
//! Core 负责验证事件链、应用实际变更和给出回放状态；平台只渲染正文、
//! 光标与进度，不自行推演编辑规则。回放优先从最近的完整正文 checkpoint
//! 开始，再局部应用后续事件。
//!
//! 设备内 `seq` 是全局递增的，章节之间会交错；播放器的时间轴使用
//! 章节分支内的事件位置 `position`（0..=total_events），全局 `seq` 只用于
//! 数据链校验。连续向前播放时复用内存会话，只应用下一条事件。

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::editor::kernel::ContentDigest;
use crate::editor::transaction::{EditorChange, EditorTransactionCause};
use crate::writing_stats::checkpoint::{self, ProofCheckpoint};
use crate::writing_stats::proof::{
    apply_changes, chain_content_hash, compute_event_hash, content_hash_of_text,
    text_digest_matches, text_sha256, ProofContinuityGap,
};
use crate::writing_stats::store::StatsStore;
use crate::writing_stats::{EventSource, Platform, WritingActivitySegment, WritingInputEvent};

mod timeline;
pub(crate) use timeline::ChapterReplay;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProofReplayRequest {
    pub chapter_id: String,
    /// 为空时打开章节时间线；明确指定设备仅用于验证单独的证明链。
    #[serde(default)]
    pub device_id: String,
    /// 目标设备内全局序号；与 `target_index` 同时给出时以位置为准。
    #[serde(default)]
    pub target_seq: Option<u64>,
    /// 目标发生时间（Unix 毫秒）；与 target_seq 同时给出时两者都作为上界。
    #[serde(default)]
    pub target_time_ms: Option<i64>,
    /// 当前回放内的位置：0 表示第一条之前，N 表示第 N 步。
    #[serde(default)]
    pub target_index: Option<usize>,
    /// 没有 checkpoint 时使用的正文基线（旧会话/新章节）。
    #[serde(default)]
    pub baseline_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProofReplayFrame {
    pub chapter_id: String,
    pub device_id: String,
    /// 本步来源；空值表示起始正文或同步来源未知。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub event_device_id: String,
    /// 本步从独立的已记录版本开始，不是上一格文字上的连续编辑。
    #[serde(default)]
    pub timeline_discontinuity: bool,
    /// Visual interpolation hint for an actual, single typing/deletion edit.
    /// The frame remains authoritative; this never changes the event log.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ink_edit: Option<ProofInkEdit>,
    /// 当前帧对应事件的设备全局序号；position=0 时为检查点/基线序号。
    pub seq: u64,
    pub event_id: String,
    pub timestamp_ms: i64,
    pub text: String,
    pub selection_anchor: u32,
    pub selection_head: u32,
    pub source: EventSource,
    /// 时间线（或显式单设备校验）的位置，范围是 0..=total_events。
    pub position: usize,
    pub total_events: usize,
    pub first_seq: u64,
    pub last_seq: u64,
    pub first_timestamp_ms: i64,
    pub last_timestamp_ms: i64,
    /// 下一条事件的发生时间；播放器据此和倍速计算等待时长。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_timestamp_ms: Option<i64>,
    pub checkpoint_seq: u64,
    /// 是否存在正式记录的证明连续性缺口；false 表示此前的历史不能声称完整。
    #[serde(default = "default_history_complete")]
    pub history_complete: bool,
    /// 正式记录的不可恢复证明区间；不是编辑事件，也不冒充任何输入来源。
    #[serde(default)]
    pub continuity_gaps: Vec<ProofContinuityGap>,
    /// 来源设备元数据；各设备的独立证明链不因时间线而改写。
    #[serde(default)]
    pub branches: Vec<ProofDeviceBranch>,
    /// 链校验是否全程通过。false 时附带 errors，平台必须明确提示。
    pub valid: bool,
    pub errors: Vec<String>,
}

/// A single recorded edit that can be animated from an adjacent proof frame.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProofInkEdit {
    /// True for an erasure, false for new ink.
    pub erase: bool,
    /// Offset of the affected run in the text containing it, in UTF-8 bytes.
    pub byte_offset: usize,
    /// Same offset in UTF-16 code units for the platform text controller.
    pub utf16_offset: usize,
    /// The actual inserted or removed text, not synthesized from a diff.
    ///
    /// 超过 `MAX_INK_REPLAY_CHARS` 的运行仍保留整段原文：这是一整块步骤，
    /// 平台按整段原文核对相邻帧后只对开头一段字形播放笔迹，其余字符静态显示。
    pub text: String,
}

/// 各平台单步墨迹上限里较小的一个：鸿蒙 `getHandwritingRanges` 只绘制前 8 个
/// 字形，Qt `start_replay` 绘制前 32 个字形。长编辑因此只动画开头一段，其余
/// 字符留在重新排版的正文里静态显示；`ink_edit` 仍把整段原文作为一整块步骤
/// 记录，并用这个保守值作为长编辑提示的落点校验宽度，不再按长度静默丢弃。
const MAX_INK_REPLAY_CHARS: usize = 8;

/// 从一条已校验的输入事件生成单步墨迹提示。
///
/// 只有单个变更、来源是人工键入/删除的编辑适合回放画墨迹；这类编辑超过
/// 平台单次动画上限时仍返回提示，作为一整块步骤交给平台，由平台只对开头
/// 一段字形播放笔迹。
fn ink_edit(event: &WritingInputEvent, after: &str) -> Option<ProofInkEdit> {
    if !matches!(event.source, EventSource::HumanTyped | EventSource::Deleted) {
        return None;
    }
    let proof = event.proof.as_ref()?;
    let [change] = proof.changes.as_slice() else {
        return None;
    };
    let erase = match (change, &proof.cause) {
        (
            EditorChange::Insert { .. },
            EditorTransactionCause::Typing | EditorTransactionCause::TypingCommit,
        ) => false,
        (
            EditorChange::Delete { .. },
            EditorTransactionCause::Delete
            | EditorTransactionCause::Typing
            | EditorTransactionCause::TypingCommit,
        ) => true,
        _ => return None,
    };
    let text = change.text();
    let byte_offset = change.index().value();
    // One edit changes nothing before its offset, including for deletions.
    let utf16_offset = after.get(..byte_offset)?.encode_utf16().count();
    if text.is_empty() || text.contains(['\n', '\r']) {
        // 回放只画单行墨迹；带换行的编辑仍作为普通正文步骤出现，只是不提供
        // 笔迹提示。
        return None;
    }
    // 落点校验：短编辑的锚点就是全文；长编辑只核对开头
    // `MAX_INK_REPLAY_CHARS` 个字符（各平台都会绘制的保守前缀）。整段原文与
    // 相邻帧的一致性由平台播放前自己核对（Qt 和鸿蒙都要求提示文本等于整段
    // 变更），Core 这里只需确认提示起点确实落在正文的这个位置。
    let anchor_bytes = text
        .char_indices()
        .nth(MAX_INK_REPLAY_CHARS)
        .map_or(text.len(), |(byte, _)| byte);
    if !erase && !after.get(byte_offset..)?.starts_with(&text[..anchor_bytes]) {
        return None;
    }
    Some(ProofInkEdit {
        erase,
        byte_offset,
        utf16_offset,
        text: text.to_owned(),
    })
}

/// 一台设备上的证明分支摘要。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProofDeviceBranch {
    pub device_id: String,
    /// Read-only presentation metadata from the branch's latest known source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<Platform>,
    /// Recorded device class; absence means the source record did not provide it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_class: Option<String>,
    pub event_count: usize,
    pub first_seq: u64,
    pub last_seq: u64,
    pub first_timestamp_ms: i64,
    pub last_timestamp_ms: i64,
}

fn branch_device_metadata(events: &[WritingInputEvent]) -> (Option<Platform>, Option<String>) {
    // A download receipt describes synchronization, not a fresh observation
    // of where a chapter edit was made. Legacy receipts can also carry a
    // platform default. Prefer metadata recorded on original edits.
    let by_relevance = || {
        events
            .iter()
            .rev()
            .filter(|event| event.source != EventSource::SyncRemote)
            .chain(
                events
                    .iter()
                    .rev()
                    .filter(|event| event.source == EventSource::SyncRemote),
            )
    };
    let platform = by_relevance()
        .find_map(|event| (event.platform != Platform::Unknown).then_some(event.platform));
    let device_class = by_relevance()
        .find_map(|event| (!event.device_class.is_empty()).then(|| event.device_class.clone()));
    (platform, device_class)
}

/// Core 侧可离线校验的证明包。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProofExportPackage {
    pub format_version: u32,
    pub exported_at_ms: i64,
    pub chapter_id: String,
    pub device_id: String,
    pub baseline: Option<ProofCheckpoint>,
    pub checkpoints: Vec<ProofCheckpoint>,
    pub events: Vec<WritingInputEvent>,
    pub activity_segments: Vec<WritingActivitySegment>,
    pub final_text_sha256: String,
    pub final_seq: u64,
    /// 导出包包含历史正文，UI 必须提示用户。
    pub contains_historical_text: bool,
    /// 缺口之后的链可以继续校验，但此前历史不能声称完整。
    #[serde(default = "default_history_complete")]
    pub history_complete: bool,
    #[serde(default)]
    pub continuity_gaps: Vec<ProofContinuityGap>,
}

#[derive(Debug)]
struct ReplayState {
    position: usize,
    seq: u64,
    event_id: String,
    timestamp_ms: i64,
    text: String,
    digest: ContentDigest,
    expected_content_hash: String,
    previous_event_hash: String,
    selection_anchor: u32,
    selection_head: u32,
    source: EventSource,
    checkpoint_seq: u64,
    errors: Vec<String>,
}

/// 打开后的章节回放会话。事件索引与检查点只解析一次，向前播放增量应用。
pub struct ProofReplaySession {
    pub chapter_id: String,
    pub device_id: String,
    events: Vec<WritingInputEvent>,
    seek_checkpoints: Vec<(usize, ProofCheckpoint)>,
    gaps: Vec<ProofContinuityGap>,
    gap_baselines: BTreeMap<u64, ProofCheckpoint>,
    baseline_text: String,
    branches: Vec<ProofDeviceBranch>,
    chain_errors: Vec<String>,
    state: Mutex<ReplayState>,
}

/// 旧帧/旧导出包没有缺口字段时按“历史完整”读取，保持兼容。
fn default_history_complete() -> bool {
    true
}

fn load_chapter_events(
    store: &StatsStore,
    chapter_id: &str,
) -> crate::Result<BTreeMap<String, Vec<WritingInputEvent>>> {
    let all_events = store.load_all_events()?;
    let mut by_device: BTreeMap<String, Vec<WritingInputEvent>> = BTreeMap::new();
    for event in all_events {
        if event.chapter_id != chapter_id || event.proof.is_none() {
            continue;
        }
        by_device
            .entry(event.device_id.clone())
            .or_default()
            .push(event);
    }
    for events in by_device.values_mut() {
        events.sort_by_key(|event| event.proof.as_ref().map_or(0, |proof| proof.seq));
    }
    Ok(by_device)
}

mod state;
use state::*;

impl ProofReplaySession {
    pub fn open(store: &StatsStore, request: &ProofReplayRequest) -> crate::Result<Self> {
        let by_device = load_chapter_events(store, &request.chapter_id)?;
        Self::open_grouped(store, request, &by_device)
    }

    fn open_grouped(
        store: &StatsStore,
        request: &ProofReplayRequest,
        by_device: &BTreeMap<String, Vec<WritingInputEvent>>,
    ) -> crate::Result<Self> {
        let branches: Vec<ProofDeviceBranch> = by_device
            .iter()
            .map(|(device_id, events)| {
                let first_seq = events
                    .iter()
                    .filter_map(|event| event.proof.as_ref().map(|proof| proof.seq))
                    .min()
                    .unwrap_or(0);
                let last_seq = events
                    .iter()
                    .filter_map(|event| event.proof.as_ref().map(|proof| proof.seq))
                    .max()
                    .unwrap_or(0);
                let (platform, device_class) = branch_device_metadata(events);
                ProofDeviceBranch {
                    device_id: device_id.clone(),
                    platform,
                    device_class,
                    event_count: events.len(),
                    first_seq,
                    last_seq,
                    first_timestamp_ms: events.first().map_or(0, |event| event.timestamp_ms),
                    last_timestamp_ms: events.last().map_or(0, |event| event.timestamp_ms),
                }
            })
            .collect();

        let requested_device = if request.device_id.is_empty() {
            None
        } else {
            Some(request.device_id.clone())
        };
        let mut candidates: Vec<String> = Vec::new();
        let mut has_saved_checkpoint_or_gap = false;
        if let Some(device) = requested_device.as_ref() {
            candidates.push(device.clone());
        } else {
            for device in by_device.keys() {
                if !candidates.iter().any(|value| value == device) {
                    candidates.push(device.clone());
                }
            }
            for device in
                checkpoint::list_proof_devices(store.app_data_root(), &request.chapter_id)?
            {
                has_saved_checkpoint_or_gap = true;
                if !candidates.iter().any(|value| value == &device) {
                    candidates.push(device);
                }
            }
        }
        let mut selected = None;
        for device_id in candidates {
            let events = by_device.get(&device_id).cloned().unwrap_or_default();
            let checkpoints = checkpoint::load_checkpoints(
                store.app_data_root(),
                &device_id,
                &request.chapter_id,
            )?;
            let gaps = checkpoint::load_continuity_gaps(
                store.app_data_root(),
                &device_id,
                &request.chapter_id,
            )?;
            if events.is_empty() && checkpoints.is_empty() && gaps.is_empty() {
                continue;
            }
            selected = Some((device_id, events, checkpoints, gaps));
            break;
        }
        let Some((device_id, events, checkpoints, gaps)) = selected else {
            // A known on-disk artifact with no readable evidence is not absence.
            if requested_device.is_none() && by_device.is_empty() && !has_saved_checkpoint_or_gap {
                return Err(crate::Error::ProofReplayUnavailable {
                    chapter_id: request.chapter_id.clone(),
                });
            }
            return Err(crate::Error::Other(format!(
                "章节 {} 没有逐字编辑证明",
                request.chapter_id
            )));
        };
        let gap_baselines: BTreeMap<u64, ProofCheckpoint> = gaps
            .iter()
            .map(|gap| {
                let checkpoint = ProofCheckpoint {
                    format_version: gap.format_version,
                    chapter_id: gap.chapter_id.clone(),
                    device_id: gap.device_id.clone(),
                    seq: gap.baseline_seq,
                    session_id: format!("gap:{}", gap.event_id),
                    timestamp_ms: gap.recovered_at_ms,
                    text: gap.baseline_text.clone(),
                    text_sha256: gap.baseline_text_sha256.clone(),
                    content_hash: gap.baseline_content_hash.clone(),
                    event_hash: String::new(),
                    created_at_ms: gap.recovered_at_ms,
                    reason: "continuity_gap".to_string(),
                    source_device_id: String::new(),
                };
                (gap.baseline_seq, checkpoint)
            })
            .collect();
        let baseline_text = request.baseline_text.clone().unwrap_or_default();
        let mut chain_errors =
            validate_full_chain(&events, &checkpoints, &gap_baselines, &baseline_text);
        for gap in &gaps {
            if text_sha256(&gap.baseline_text) != gap.baseline_text_sha256
                || content_hash_of_text(&gap.baseline_text) != gap.baseline_content_hash
            {
                chain_errors.push(format!("连续性缺口 {} 的基线正文摘要不一致", gap.event_id));
            }
        }
        let seek_checkpoints = checkpoints
            .into_iter()
            .filter(|checkpoint| checkpoint.reason != "continuity_gap")
            .filter_map(|checkpoint| {
                validated_checkpoint_position(&checkpoint, &events)
                    .map(|position| (position, checkpoint))
            })
            .collect::<Vec<_>>();
        let state = initial_state(
            &events,
            &seek_checkpoints,
            &gap_baselines,
            None,
            &baseline_text,
            0,
        );

        Ok(Self {
            chapter_id: request.chapter_id.clone(),
            device_id,
            events,
            seek_checkpoints,
            gaps,
            gap_baselines,
            baseline_text,
            branches,
            chain_errors,
            state: Mutex::new(state),
        })
    }

    pub fn frame_at(&self, request: &ProofReplayRequest) -> ProofReplayFrame {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let target = target_position(
            &self.events,
            request.target_index,
            request.target_seq,
            request.target_time_ms,
        );
        let latest_request = request.target_index.is_none()
            && request.target_seq.is_none()
            && request.target_time_ms.is_none();
        if !latest_request {
            let gap_target = request_gap_baseline(request, &self.gap_baselines);
            *state = initial_state(
                &self.events,
                &self.seek_checkpoints,
                &self.gap_baselines,
                gap_target,
                &self.baseline_text,
                target,
            );
        } else {
            advance_state(&mut state, &self.events, &self.gap_baselines, target);
            apply_trailing_gap_baseline(&mut state, target, self.events.len(), &self.gap_baselines);
        }

        let mut errors = state.errors.clone();
        errors.extend(self.chain_errors.iter().cloned());
        let next_timestamp_ms = self
            .events
            .get(state.position)
            .map(|event| event.timestamp_ms);
        let first_timestamp_ms = self.events.first().map_or(0, |event| event.timestamp_ms);
        let last_timestamp_ms = self.events.last().map_or(0, |event| event.timestamp_ms);
        let current_event = state
            .position
            .checked_sub(1)
            .and_then(|position| self.events.get(position))
            .filter(|event| event.event_id == state.event_id);
        ProofReplayFrame {
            ink_edit: if errors.is_empty() {
                current_event.and_then(|event| ink_edit(event, &state.text))
            } else {
                None
            },
            chapter_id: self.chapter_id.clone(),
            device_id: self.device_id.clone(),
            event_device_id: state
                .position
                .checked_sub(1)
                .and_then(|position| self.events.get(position))
                .filter(|event| event.event_id == state.event_id)
                .map(|event| {
                    if event.source == EventSource::SyncRemote {
                        event
                            .proof
                            .as_ref()
                            .map(|proof| proof.sync_source_device_id.clone())
                            .unwrap_or_default()
                    } else {
                        event.device_id.clone()
                    }
                })
                .unwrap_or_default(),
            timeline_discontinuity: false,
            seq: state.seq,
            event_id: state.event_id.clone(),
            timestamp_ms: state.timestamp_ms,
            text: state.text.clone(),
            selection_anchor: state.selection_anchor,
            selection_head: state.selection_head,
            source: state.source.clone(),
            position: state.position,
            total_events: self.events.len(),
            first_seq: self
                .events
                .first()
                .and_then(|event| event.proof.as_ref().map(|proof| proof.seq))
                .unwrap_or(0),
            last_seq: self
                .events
                .last()
                .and_then(|event| event.proof.as_ref().map(|proof| proof.seq))
                .unwrap_or(0),
            first_timestamp_ms,
            last_timestamp_ms,
            next_timestamp_ms,
            checkpoint_seq: state.checkpoint_seq,
            history_complete: self.gaps.is_empty(),
            continuity_gaps: self.gaps.clone(),
            branches: self.branches.clone(),
            valid: errors.is_empty(),
            errors,
        }
    }
}

/// 首次载入时顺序校验整条章节事件链，避免近端 checkpoint 掩盖更早的篡改。
pub fn replay_chapter(
    store: &StatsStore,
    request: &ProofReplayRequest,
) -> crate::Result<ProofReplayFrame> {
    let session = ProofReplaySession::open(store, request)?;
    Ok(session.frame_at(request))
}

/// 生成按章节的离线证明包。包内包含历史正文，调用方必须先向用户提示。
pub fn export_chapter_proof(
    store: &StatsStore,
    chapter_id: &str,
    device_id: &str,
) -> crate::Result<ProofExportPackage> {
    let request = ProofReplayRequest {
        chapter_id: chapter_id.to_string(),
        device_id: device_id.to_string(),
        target_seq: None,
        target_time_ms: None,
        target_index: None,
        baseline_text: None,
    };
    let frame = replay_chapter(store, &request)?;
    if !frame.valid {
        return Err(crate::Error::Other(format!(
            "章节 {chapter_id} 的证明链校验失败，拒绝导出: {}",
            frame.errors.join("; ")
        )));
    }
    let device_id = frame.device_id.clone();

    let mut events: Vec<WritingInputEvent> = store
        .load_all_events()?
        .into_iter()
        .filter(|event| {
            event.chapter_id == chapter_id && event.device_id == device_id && event.proof.is_some()
        })
        .collect();
    events.sort_by_key(|event| event.proof.as_ref().map_or(0, |proof| proof.seq));
    let checkpoints = checkpoint::load_checkpoints(store.app_data_root(), &device_id, chapter_id)?;
    let continuity_gaps =
        checkpoint::load_continuity_gaps(store.app_data_root(), &device_id, chapter_id)?;
    let baseline = checkpoints
        .iter()
        .find(|checkpoint| checkpoint.seq == 0)
        .cloned();
    let activity_segments: Vec<WritingActivitySegment> = store
        .load_all_segments()?
        .into_iter()
        .filter(|segment| segment.chapter_id == chapter_id && segment.device_id == device_id)
        .collect();

    Ok(ProofExportPackage {
        format_version: crate::writing_stats::proof::PROOF_FORMAT_VERSION,
        exported_at_ms: chrono::Utc::now().timestamp_millis(),
        chapter_id: chapter_id.to_string(),
        device_id,
        baseline,
        checkpoints,
        events,
        activity_segments,
        final_text_sha256: text_sha256(&frame.text),
        final_seq: frame.seq,
        contains_historical_text: true,
        history_complete: continuity_gaps.is_empty(),
        continuity_gaps,
    })
}

#[cfg(test)]
mod device_metadata_tests {
    use super::*;

    fn input(platform: Platform, device_class: &str) -> WritingInputEvent {
        WritingInputEvent::new(
            "device",
            platform,
            device_class,
            "work",
            "volume",
            "chapter",
            EventSource::HumanTyped,
            1,
            0,
            0,
            0,
            0,
            "session",
        )
    }

    #[test]
    fn playback_branch_uses_recorded_device_metadata_without_guessing_legacy_identity() {
        assert_eq!(
            branch_device_metadata(&[input(Platform::Unknown, "")]),
            (None, None)
        );
        assert_eq!(
            branch_device_metadata(&[
                input(Platform::Harmony, "phone"),
                input(Platform::Unknown, ""),
            ]),
            (Some(Platform::Harmony), Some("phone".into())),
        );
        assert_eq!(
            branch_device_metadata(&[
                input(Platform::Desktop, "desktop"),
                input(Platform::Windows, "desktop"),
            ]),
            (Some(Platform::Windows), Some("desktop".into())),
        );
    }

    #[test]
    fn sync_receipts_do_not_mask_original_device_metadata() {
        let mut mirrored = input(Platform::Desktop, "desktop");
        mirrored.source = EventSource::SyncRemote;
        assert_eq!(
            branch_device_metadata(&[input(Platform::Harmony, "phone"), mirrored.clone()]),
            (Some(Platform::Harmony), Some("phone".into())),
        );
        assert_eq!(
            branch_device_metadata(&[mirrored]),
            (Some(Platform::Desktop), Some("desktop".into())),
        );
    }
}

#[cfg(test)]
mod ink_edit_tests {
    use super::*;
    use crate::editor::strong_types::Utf8ByteOffset;
    use crate::editor::transaction::EditorSelection;
    use crate::writing_stats::proof::ProofEditPayload;

    fn event(
        cause: EditorTransactionCause,
        source: EventSource,
        changes: Vec<EditorChange>,
    ) -> WritingInputEvent {
        let mut event = WritingInputEvent::with_identity(
            "ink".into(),
            1,
            "desktop",
            Platform::Desktop,
            "desktop",
            "project",
            "volume",
            "chapter",
            source,
            0,
            0,
            0,
            0,
            0,
            "session",
        );
        event.proof = Some(ProofEditPayload {
            format_version: 1,
            seq: 1,
            session_id: "session".into(),
            baseline_id: String::new(),
            starts_new_chain: false,
            base_revision: 0,
            new_revision: 1,
            cause,
            changes,
            old_selection: EditorSelection::collapsed("", 0),
            new_selection: EditorSelection::collapsed("", 0),
            before_content_hash: String::new(),
            after_content_hash: String::new(),
            before_text_sha256: String::new(),
            after_text_sha256: String::new(),
            prev_event_hash: String::new(),
            event_hash: String::new(),
            sync_source_device_id: String::new(),
            parent_event_id: String::new(),
        });
        event
    }

    #[test]
    fn exact_insert_and_erase_use_the_same_shaped_offset() {
        let prefix = "中𠀀";
        let index = Utf8ByteOffset::try_new(prefix, prefix.len()).unwrap();
        let insertion = event(
            EditorTransactionCause::TypingCommit,
            EventSource::HumanTyped,
            vec![EditorChange::Insert {
                index,
                text: "0".into(),
            }],
        );
        let deletion = event(
            EditorTransactionCause::Delete,
            EventSource::Deleted,
            vec![EditorChange::Delete {
                index,
                text: "0".into(),
            }],
        );
        let i = ink_edit(&insertion, "中𠀀0末").unwrap();
        let d = ink_edit(&deletion, "中𠀀末").unwrap();
        assert!(!i.erase && d.erase);
        assert_eq!((i.byte_offset, i.utf16_offset), (7, 3));
        assert_eq!((d.byte_offset, d.utf16_offset), (7, 3));
        assert_eq!((i.text.as_str(), d.text.as_str()), ("0", "0"));
        assert!(ink_edit(&insertion, "中𠀀1末").is_none());
    }

    #[test]
    fn paste_and_multiple_changes_are_not_presented_as_pen_motion() {
        let insert = EditorChange::Insert {
            index: Utf8ByteOffset::try_new("", 0).unwrap(),
            text: "0".into(),
        };
        let paste = event(
            EditorTransactionCause::Paste,
            EventSource::Pasted,
            vec![insert.clone()],
        );
        let multiple = event(
            EditorTransactionCause::TypingCommit,
            EventSource::HumanTyped,
            vec![insert.clone(), insert],
        );
        assert!(ink_edit(&paste, "0").is_none());
        assert!(ink_edit(&multiple, "00").is_none());
    }

    /// 超过平台单次墨迹上限的长编辑也要记录成一整块步骤，不能静默丢弃，
    /// 否则回放里看不到这一段历史。
    #[test]
    fn long_single_edits_are_recorded_as_one_block_step() {
        // 12 个字符，明显超过 MAX_INK_REPLAY_CHARS。
        let long = "一二三四五六七八九十甲乙";
        let insertion = event(
            EditorTransactionCause::TypingCommit,
            EventSource::HumanTyped,
            vec![EditorChange::Insert {
                index: Utf8ByteOffset::try_new("", 0).unwrap(),
                text: long.into(),
            }],
        );
        let i = ink_edit(&insertion, long).expect("长插入仍要记录为整块步骤");
        assert!(!i.erase);
        assert_eq!((i.byte_offset, i.utf16_offset), (0, 0));
        assert_eq!(i.text, long);

        let deletion = event(
            EditorTransactionCause::Delete,
            EventSource::Deleted,
            vec![EditorChange::Delete {
                index: Utf8ByteOffset::try_new("", 0).unwrap(),
                text: long.into(),
            }],
        );
        let d = ink_edit(&deletion, "末").expect("长删除仍要记录为整块步骤");
        assert!(d.erase);
        assert_eq!((d.byte_offset, d.utf16_offset), (0, 0));
        assert_eq!(d.text, long);
    }

    /// 回放只画单行墨迹，带换行的编辑仍不提供笔迹提示。
    #[test]
    fn multiline_edits_are_not_ink_steps() {
        let text = "第一行\n第二行";
        let insertion = event(
            EditorTransactionCause::TypingCommit,
            EventSource::HumanTyped,
            vec![EditorChange::Insert {
                index: Utf8ByteOffset::try_new("", 0).unwrap(),
                text: text.into(),
            }],
        );
        assert!(ink_edit(&insertion, text).is_none());
    }
}
