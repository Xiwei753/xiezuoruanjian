//! 归档事务候选的消费与活动槽位结算。
//!
//! 从 `restore_draft.rs` 按职责拆分：进入项目时逐条搬回归档事务，活动槽位
//! 被同章内容占着时先按既有真实结算规则处理；单份草稿的恢复决议在
//! `decision.rs`。

use std::path::Path;

use writer_core::api::WriterCoreApi;

use super::super::super::chapter_draft;
use super::super::kept_draft::RestoreCounters;
use super::super::restore_coordinator::{materialize_candidate, MaterializeOutcome};
use super::decision::{keep_unreconciled_draft, restore_draft_decision};
use super::reconcile::{reconcile_chapter_acks, ChapterReconcile};
use super::{ActiveDraft, ChapterRestoreCommand};

/// 消费一条归档事务候选：搬回活动槽位后立刻处理这一份事务。
///
/// Issue #1067 复审第 7 项：
/// - 活动槽位被同章另一份活动稿（或待对账 ack）占着时，先按发现链相同的
///   真实结算规则处理活动槽位，再回头搬回这条冻结的归档副本；
/// - 单个候选失败只保留它自己（归档原件不动），循环继续处理后续候选；
/// - 这里不再枚举归档队列，每条候选只消费一次。
pub(super) fn consume_retry_candidate(
    api: &WriterCoreApi,
    projects_root: &Path,
    command: &ChapterRestoreCommand,
    candidate: &chapter_draft::RetryCandidate,
    blocked_chapters: &mut std::collections::BTreeSet<String>,
    reconcile_failed_all: &mut bool,
    counters: &mut RestoreCounters,
) {
    let chapter_id = candidate.marker.chapter_id.clone();
    // 项目级对账已判定本章失败：这张归档事务不搬回，原件留到下一次入口。
    if blocked_chapters.contains(&chapter_id)
        || counters.blocked_chapters.iter().any(|id| id == &chapter_id)
    {
        counters.note(
            &chapter_id,
            format!(
                "retry candidate deferred by blocked chapter (archived copy kept): {}",
                candidate.marker.archived_path
            ),
        );
        return;
    }
    let mut outcome =
        materialize_candidate(projects_root, &command.project_id, candidate, counters);
    if matches!(
        outcome,
        MaterializeOutcome::ActiveDraftOccupies | MaterializeOutcome::PendingAckOccupies
    ) {
        // 活动槽位不是本轮可以直接搬走的状态：先按现有真实结算规则处理
        // 完它，再消费该章冻结的归档队列。处理失败只保留当前这条候选。
        let active_draft = outcome == MaterializeOutcome::ActiveDraftOccupies;
        if !settle_occupied_slot(
            api,
            projects_root,
            command,
            &chapter_id,
            &candidate.marker.volume_id,
            active_draft,
            blocked_chapters,
            reconcile_failed_all,
            counters,
        ) {
            counters.note(
                &chapter_id,
                format!(
                    "retry transaction kept behind active slot (archived copy kept): {}",
                    candidate.marker.archived_path
                ),
            );
            return;
        }
        outcome = materialize_candidate(projects_root, &command.project_id, candidate, counters);
    }
    if outcome != MaterializeOutcome::Moved {
        if matches!(
            outcome,
            MaterializeOutcome::ActiveDraftOccupies | MaterializeOutcome::PendingAckOccupies
        ) {
            // 活动槽位结算后仍有内容占着：这条归档事务原样保留，等下一次
            // 入口再试；后续不同候选不受影响。
            counters.note(
                &chapter_id,
                format!(
                    "retry transaction kept behind active slot (archived copy kept): {}",
                    candidate.marker.archived_path
                ),
            );
        }
        return;
    }
    // Issue #1062 评论 #7214283385 第 1 项：Core durable ack 对账必须在
    // materialize 之后按事务推进。进入作品前的那次全局对账只能覆盖
    // “已无本地草稿”的 ack；被归档区的 retry 事务会在那一轮被 skipped，
    // 搬回活动槽位后必须立刻用同一章节的 Core 记录重新对账，再走
    // restore_plan_strict/replay，否则已提交事实会被当成未提交重放。
    // 对账失败时保留草稿与 Core journal，并把本章标为 Deferred，不 replay。
    if !*reconcile_failed_all {
        match reconcile_chapter_acks(
            api,
            command.context.projects_root(),
            &command.project_id,
            &chapter_id,
            blocked_chapters,
            counters,
        ) {
            ChapterReconcile::Ok => {}
            ChapterReconcile::Blocked => return,
            ChapterReconcile::GlobalFailed => *reconcile_failed_all = true,
        }
    }
    let draft = ActiveDraft::from_slot(
        projects_root,
        &command.project_id,
        &chapter_id,
        &candidate.marker.volume_id,
    );
    if *reconcile_failed_all {
        keep_unreconciled_draft(projects_root, &command.project_id, &draft, counters);
        return;
    }
    restore_draft_decision(api, projects_root, command, &draft, counters);
}

/// 处理占住活动槽位的同章内容，为搬回冻结的归档事务腾出槽位。
///
/// `active_draft` 为 true 表示槽位是真实活动草稿，按发现链相同的结算规则
/// 处理；false 表示槽位只剩待对账 ack，只让 Core journal 对账消费 ack，
/// 不把 ack 材料当草稿归档。
///
/// 返回 true 表示活动槽位已腾出，可以继续搬回这条归档事务；false 表示本章
/// 被阻断或项目级对账失败，调用方只保留当前候选，后续候选照常处理。
fn settle_occupied_slot(
    api: &WriterCoreApi,
    projects_root: &Path,
    command: &ChapterRestoreCommand,
    chapter_id: &str,
    fallback_volume_id: &str,
    active_draft: bool,
    blocked_chapters: &mut std::collections::BTreeSet<String>,
    reconcile_failed_all: &mut bool,
    counters: &mut RestoreCounters,
) -> bool {
    // 活动槽位同样必须在 replay/搬回之前按章对账；对账失败时本章进入
    // blocked，活动槽位与归档副本都留到下一次入口。
    if !*reconcile_failed_all {
        match reconcile_chapter_acks(
            api,
            command.context.projects_root(),
            &command.project_id,
            chapter_id,
            blocked_chapters,
            counters,
        ) {
            ChapterReconcile::Ok => {}
            ChapterReconcile::Blocked => return false,
            ChapterReconcile::GlobalFailed => *reconcile_failed_all = true,
        }
    }
    if !active_draft {
        // 只剩 ack 的槽位不是草稿事务：对账后若仍被 ack 占着，后面的
        // materialize 会再次报告占位，候选自己留到下一次入口。
        return !*reconcile_failed_all;
    }
    let draft = ActiveDraft::from_slot(
        projects_root,
        &command.project_id,
        chapter_id,
        fallback_volume_id,
    );
    if *reconcile_failed_all {
        keep_unreconciled_draft(projects_root, &command.project_id, &draft, counters);
        return false;
    }
    restore_draft_decision(api, projects_root, command, &draft, counters);
    // 结算成功会删除（settle）或归档（keep）活动目录；失败分支若把原目录
    // 留在槽位，调用方再次 materialize 会重新判定占位，只保留该候选。
    true
}
