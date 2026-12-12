// =============================================================================
// chapter_save_queue/restore_draft.rs — 项目进入时的草稿恢复
// =============================================================================
//
// Issue #1062 评论 7191076411 第 4 项：恢复必须在任何 replay 之前比较草稿
// 原始 base 与磁盘版本；外部同步改过正文时用草稿记录的原始基线重放出
// incoming，向 Core 传原始 base（生成正确的 base.md/local.md/incoming.md），
// 绝不拿外部新正文冒充历史基线。
//
// Issue #1062 评论 7214283385 第 3 项：扫描完整性是显式决议；对账、归档
// 消费与单篇决议按职责分在同目录子模块，入口、基线判定与活动草稿身份仍在
// 本文件。

use std::path::{Path, PathBuf};

use writer_core::api::types::ChapterVersionDto;

use super::draft_jobs::{draft_restore_state, ChapterDraftRestoreStatus};
use super::kept_draft::{KeptDisposition, RestoreCounters};
use super::{ChapterRestoreCommand, ChapterSaveWorkerState};

mod decision;
mod reconcile;
mod retry_consume;

use self::decision::{keep_unreconciled_draft, restore_draft_decision};
use self::reconcile::{reconcile_chapter_acks, ChapterReconcile};
use self::retry_consume::consume_retry_candidate;

pub(crate) fn version_display(version: &ChapterVersionDto) -> String {
    format!(
        "{}@{} sha={}",
        version.object_generation, version.revision, version.content_sha256
    )
}

/// 恢复提交使用的 proof snapshot revision：有事实时是事件终态 revision，
/// 否则是草稿正文 revision。
///
/// Issue #1062 复审：replay 成功后的正文是事件终态，继续传 text.txt 的旧
/// revision 会让 Core 判成 `new_revision > snapshot_revision`。
pub(crate) fn restore_commit_revision(
    plan: &super::super::chapter_draft::ChapterDraftRestorePlan,
) -> u64 {
    if plan.fact_count > 0 {
        plan.event_end_revision
    } else {
        plan.text_revision
    }
}

/// 事件链中 revision <= 上限的投影 JSON 数组；为空返回空串。
pub(crate) fn batch_json_through_revision(
    plan: &super::super::chapter_draft::ChapterDraftRestorePlan,
    through: u64,
) -> Result<String, String> {
    let mut values = Vec::new();
    for fact in plan.facts.iter().filter(|fact| fact.revision <= through) {
        let value: serde_json::Value = serde_json::from_str(&fact.projection_json)
            .map_err(|error| format!("decode draft fact revision={}: {error}", fact.revision))?;
        values.push(value);
    }
    if values.is_empty() {
        return Ok(String::new());
    }
    serde_json::to_string(&values).map_err(|error| format!("encode draft prefix batch: {error}"))
}

/// 草稿记录的 base 是否就是刚读到的磁盘版本（generation/revision/sha 全一致）。
///
/// Issue #1062 评论 7191076411 第 4 项：恢复决议必须以草稿记录**原始 base**
/// 为准，不能用刚读到的磁盘正文冒充基线。base 为空（generation 空且 revision
/// 为 0）视为不可校验，返回 false。
pub(crate) fn base_matches_plan(
    plan: &super::super::chapter_draft::ChapterDraftRestorePlan,
    version: &ChapterVersionDto,
) -> bool {
    let base_known = !plan.base_generation.is_empty() || plan.base_revision > 0;
    base_known
        && plan.base_generation == version.object_generation
        && plan.base_revision == version.revision
        && plan.base_sha256 == version.content_sha256
}

/// 从一条草稿事实的原始投影 JSON 取回事件链起点的正文基线。
///
/// `ChapterProofProjection` 以 camelCase 序列化，`baselineText` 是编辑器会话
/// 第一条事实随带的旧正文；缺失、null 或空串（老客户端只上报计数）返回
/// None，JSON 损坏也返回 None，由调用方按“基线不可恢复”保留草稿。
pub(crate) fn baseline_text_from_projection(json: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    // Issue #1062 评论 7192111899 第 3 项：空章基线是合法的 `""`；只有字段
    // 完全缺失（或非字符串）才表示“没有基线”。
    value.get("baselineText")?.as_str().map(str::to_string)
}

/// 事实链第一条事件记录的“编辑前正文摘要”。
///
/// Issue #1069：用它判断草稿事实是否接在当前已提交正文之后——同机保存回执
/// 已推进磁盘版本、QML 尚未应用回执时，草稿 meta 的 base 会显得过旧。
pub(crate) fn proof_before_text_sha256(json: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    value
        .pointer("/event/proof/beforeTextSha256")?
        .as_str()
        .map(str::to_string)
}

/// 草稿事件链第一条事实携带的原始基线正文，用于外部变更后的冲突材料。
///
/// 不能用 `opened.content`：外部同步/MCP 改过正文后它就是外部新版本，把它
/// 当作 replay baseline 或 Core 的 `base_content` 都会丢失旧基线。
pub(crate) fn original_base_text(
    plan: &super::super::chapter_draft::ChapterDraftRestorePlan,
) -> Option<String> {
    baseline_text_from_projection(&plan.facts.first()?.projection_json)
}

/// 无事实草稿是否仍是本次文档加载基线（编辑器坐标未变、摘要一致）。
pub(crate) fn unchanged_baseline(
    plan: &super::super::chapter_draft::ChapterDraftRestorePlan,
) -> bool {
    plan.text.is_some()
        && plan.text_revision == plan.editor_base_revision
        && !plan.editor_base_sha256.is_empty()
        && plan.text_sha256 == plan.editor_base_sha256
}

/// 项目进入时按同一批次协议重放未完成草稿。
///
/// 决议顺序（都在任何 replay 之前用草稿原始 base 判定）：
/// - 混合会话：不 replay 不保存，直接保留；
/// - base 为空不可校验：直接保留，不调用保存；
/// - base 与磁盘不一致（外部同步/MCP 改过、generation 变了）：用第一条事实
///   随带的原始基线 replay 出草稿终态，再以草稿 base 为 expected、原始基线
///   为 `base_content` 调一次保存让 Core 落冲突材料，然后保留草稿；
/// - base 一致：用草稿事实 replay（或草稿正文）作为内容提交，成功才删草稿；
/// - 无事实且无正文：直接删除。
///
/// Issue #1067 复审第 7 项：本轮队列以真实归档事务（chapter_id +
/// `marker.archived_path`）为单位，`list_retries` 只取一次并按列表顺序消费；
/// 每条候选搬回活动槽位后立刻处理该事务，成功/失败都只消费一次，失败只记
/// counters 并保留归档原件。同章已有活动稿占位时，先按既有真实结算规则处理
/// 活动稿，再消费该章冻结的归档队列；单个候选失败不会顺延其余候选。候选
/// 消费完后再做一次活动草稿发现，用于处理活动槽位与本轮的 unreadable/
/// scan_errors；发现结果不回填队列。
pub(super) fn handle_restore_project(
    state: &mut ChapterSaveWorkerState,
    command: ChapterRestoreCommand,
) {
    let projects_root = PathBuf::from(&command.context.projects_root);
    let mut counters = RestoreCounters::default();
    if let Ok(mut states) = draft_restore_state().lock() {
        states.insert(
            command.project_id.clone(),
            ChapterDraftRestoreStatus {
                running: true,
                pending: true,
                ..ChapterDraftRestoreStatus::default()
            },
        );
    }
    // Issue #1062 评论 7195690539 第 1 项：可自动重试的事务平时停在不可写归档
    // 区，进入项目时先搬回活动槽位；活动槽位已有新会话草稿时绝不覆盖，保留
    // 归档。
    //
    // Issue #1062 评论 #7210163429 第 1/2 项：重试账本按归档事务记账，同章可
    // 以同时挂起多份旧草稿；这里逐份 materialize，一次只把一份放进活动槽位，
    // 其余继续等下一次入口。清理只针对被搬走/归档丢失的那一条标记。
    // Issue #1062 评论 #7209683560 第 3 项：有标记文件但解析失败的章节保留
    // 历史归档、显式报告，本轮不能冒充活动草稿。
    for chapter_id in
        super::super::chapter_draft::unreadable_retry_chapters(&projects_root, &command.project_id)
    {
        counters.failed += 1;
        counters.note(&chapter_id, "retry marker unreadable kept");
    }
    // Issue #1062 评论 7191076411 第 1 项（平台侧）：Core durable journal 是
    // 草稿 ack 的唯一事实源；进入项目时按 Core 记录对账。
    // Issue #1062 评论 #7209683560 第 1 项：对账必须在 retry 副本搬回活动
    // 槽位之后执行，否则 Core ack 会在空槽位伪造 pending-ack。
    // Issue #1062 评论 7192111899 第 2 项：对账失败必须阻止对应章节的旧事实
    // replay/提交；Core journal 仍保留原始证明事件，下一次入口重新对账。
    let mut blocked_chapters: std::collections::BTreeSet<String> =
        std::collections::BTreeSet::new();
    let mut reconcile_failed_all = false;
    {
        let api = state.api_for(&command.context);
        match super::core_ack::reconcile_core_acks(
            api,
            command.context.projects_root(),
            &command.project_id,
            None,
        ) {
            Ok(outcome) => {
                // 延后的 ack 只记录，不阻塞当前编辑；Core journal 原样保留。
                for skipped in outcome.skipped {
                    counters.note(
                        &skipped.chapter_id,
                        format!("core_draft_ack_deferred: {}", skipped.reason),
                    );
                }
            }
            Err(error) => {
                if error.failures().is_empty() {
                    reconcile_failed_all = true;
                } else {
                    for failure in error.failures() {
                        blocked_chapters.insert(failure.chapter_id.clone());
                    }
                }
                counters
                    .messages
                    .push(format!("core_draft_ack_reconcile_failed: {error}"));
            }
        }
    }
    let api = state.api_for(&command.context);
    // Issue #1067 复审第 7 项：归档事务队列只枚举一次，按 `list_retries` 的
    // 顺序逐条消费。消费单位是候选自带的归档事务（`marker.archived_path`），
    // 同章多个不同事务各自处理一次；不因为本章/本会话已经处理过就跳过其余
    // 候选，也不因为本轮新增 kept/retry 目录而重新枚举。
    let candidates = super::super::chapter_draft::list_retries(&projects_root, &command.project_id);
    // 每条归档事务只消费一次：身份取自候选自身的归档路径（marker 内容），
    // 不是 (volume, session, generation) 会话坐标，因此同章同会话的多个不同
    // 归档事务不会被当成重复。
    let mut consumed_transactions: std::collections::BTreeSet<String> =
        std::collections::BTreeSet::new();
    for candidate in candidates {
        if !consumed_transactions.insert(candidate.marker.archived_path.clone()) {
            counters.note(
                &candidate.marker.chapter_id,
                format!(
                    "retry transaction already consumed this round (skipped): {}",
                    candidate.marker.archived_path
                ),
            );
            continue;
        }
        consume_retry_candidate(
            api,
            &projects_root,
            &command,
            &candidate,
            &mut blocked_chapters,
            &mut reconcile_failed_all,
            &mut counters,
        );
    }
    // Issue #1067 复审第 7 项：候选消费完后只做一次活动草稿发现，处理活动
    // 槽位与 unreadable/scan_errors；这是本轮唯一的剩余枚举，不是循环推进。
    match super::super::chapter_draft::discover_project_drafts(&projects_root, &command.project_id)
    {
        Ok(discovery) => {
            for error in &discovery.scan_errors {
                counters.failed = counters.failed.saturating_add(1);
                counters.note("", format!("draft discovery: {error}"));
            }
            // 活动草稿同样必须在 replay 之前按章对账；对账失败的章节进入
            // blocked 集合，本轮不 replay，原目录保留等下一次入口。
            if !reconcile_failed_all {
                for draft in &discovery.drafts {
                    let chapter_id = draft.chapter_id.as_str();
                    if blocked_chapters.contains(chapter_id)
                        || counters.blocked_chapters.iter().any(|id| id == chapter_id)
                    {
                        continue;
                    }
                    if let ChapterReconcile::GlobalFailed = reconcile_chapter_acks(
                        api,
                        command.context.projects_root(),
                        &command.project_id,
                        chapter_id,
                        &mut blocked_chapters,
                        &mut counters,
                    ) {
                        reconcile_failed_all = true;
                    }
                }
            }
            for unreadable in &discovery.unreadable {
                counters.note(
                    &unreadable.chapter_id,
                    format!(
                        "draft unreadable: {} path={}",
                        unreadable.error, unreadable.path
                    ),
                );
                // 读不出来也只是“未决”，不是阻断：先把它搬出可写槽位；只有
                // 隔离失败（原目录仍可能被新会话覆写）才阻断该章。
                counters.keep(
                    &projects_root,
                    &command.project_id,
                    &unreadable.chapter_id,
                    KeptDisposition::Archive,
                );
            }
            for draft in &discovery.drafts {
                let chapter_id = draft.chapter_id.as_str();
                // 归档失败/对账失败导致原目录仍在可写槽位的章节，本轮不再
                // 处理：QML 打开该章前会拒绝写入，等下一次入口重试。
                if blocked_chapters.contains(chapter_id)
                    || counters.blocked_chapters.iter().any(|id| id == chapter_id)
                {
                    continue;
                }
                let draft = ActiveDraft::from_summary(draft);
                if reconcile_failed_all {
                    keep_unreconciled_draft(
                        &projects_root,
                        &command.project_id,
                        &draft,
                        &mut counters,
                    );
                    continue;
                }
                restore_draft_decision(api, &projects_root, &command, &draft, &mut counters);
            }
        }
        Err(error) => {
            counters.failed = counters.failed.saturating_add(1);
            counters.note("", format!("draft discovery failed (kept): {error}"));
        }
    }
    // Issue #1062 评论 #7210163429 第 1/2 项：重试标记按归档事务记账，这里
    // 不再按 chapter_id 收敛“同章过期标记”——那会把别的事务的恢复指针一起
    // 删除。每条标记只会被自己的 materialize/归档丢失路径精确清理。
    // Issue #1062 评论 #7214283385 第 3 项：扫描完整性是显式决议。不完整
    // 扫描中的“没发现”不能当成“没有草稿”：项目级 remaining 计入扫描错误，
    // 状态保持 pending，QML 只有拿到一次完整发现才允许进入编辑。
    let (remaining, deferred, scan_incomplete, scan_errors) =
        match super::super::chapter_draft::discover_project_drafts(
            &projects_root,
            &command.project_id,
        ) {
            Ok(discovery) => (
                discovery.drafts.len() + discovery.unreadable.len() + discovery.scan_errors.len(),
                super::super::chapter_draft::retry_chapters(&projects_root, &command.project_id)
                    .len(),
                !discovery.is_complete(),
                discovery.scan_errors,
            ),
            Err(error) => {
                counters
                    .messages
                    .push(format!("draft discovery failed after restore: {error}"));
                (
                    1,
                    super::super::chapter_draft::retry_chapters(
                        &projects_root,
                        &command.project_id,
                    )
                    .len(),
                    true,
                    vec![error],
                )
            }
        };
    for error in &scan_errors {
        counters
            .messages
            .push(format!("draft discovery incomplete: {error}"));
    }
    if scan_incomplete {
        counters
            .messages
            .push("draft discovery incomplete (project recovery unresolved)".to_string());
    }
    if let Ok(mut states) = draft_restore_state().lock() {
        states.insert(
            command.project_id,
            counters.status_with(remaining, deferred, scan_incomplete),
        );
    }
}

/// 一份待恢复活动草稿的身份：恢复决议只依赖这些字段。
///
/// 归档事务队列与活动槽位发现两条入口都收敛成这个结构，避免把整份发现
/// 摘要（base/正文/fact 计数）带进只读一篇草稿的决议里。
struct ActiveDraft {
    chapter_id: String,
    volume_id: String,
    session_id: u64,
    generation: String,
    /// meta/事实索引读取失败的诊断（只有发现扫描会给出）。
    draft_error: Option<String>,
}

impl ActiveDraft {
    fn from_summary(draft: &super::super::chapter_draft::ChapterDraft) -> Self {
        Self {
            chapter_id: draft.chapter_id.clone(),
            volume_id: draft.volume_id.clone(),
            session_id: draft.session_id,
            generation: draft.generation.clone(),
            draft_error: draft.draft_error.clone(),
        }
    }

    /// 从活动槽位读取这一章草稿的身份：归档候选搬回后与恢复入口发现的
    /// 活动稿都走这里，只读这一章，不再为一条候选枚举整个项目。
    fn from_slot(
        projects_root: &Path,
        project_id: &str,
        chapter_id: &str,
        fallback_volume_id: &str,
    ) -> Self {
        match super::super::chapter_draft::snapshot(projects_root, project_id, chapter_id) {
            Some(snapshot) => Self {
                chapter_id: chapter_id.to_string(),
                volume_id: if snapshot.volume_id.is_empty() {
                    fallback_volume_id.to_string()
                } else {
                    snapshot.volume_id
                },
                session_id: snapshot.session_id,
                generation: snapshot.generation,
                draft_error: None,
            },
            // 摘要读不出来时不在这里编诊断：决议里 restore_plan_strict 的
            // 失败分支会按原语义保留原件并把错误原文写进 counters。
            None => Self {
                chapter_id: chapter_id.to_string(),
                volume_id: fallback_volume_id.to_string(),
                session_id: 0,
                generation: String::new(),
                draft_error: None,
            },
        }
    }
}

/// 已成功读取的草稿清单显示“无 pending、无事实、无正文”时才允许删除。
///
/// 调用方只能传入 `restore_plan_strict` 成功返回的 plan；读取失败/未知
/// 状态必须在调用前就作为 kept 报告，不能落到这个判断里。
pub(crate) fn draft_dir_is_empty(pending_inputs: usize, fact_count: usize, has_text: bool) -> bool {
    pending_inputs == 0 && fact_count == 0 && !has_text
}
