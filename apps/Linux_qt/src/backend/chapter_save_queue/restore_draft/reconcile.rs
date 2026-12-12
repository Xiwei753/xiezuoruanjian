//! 单章 Core ack 对账结论。
//!
//! 从 `restore_draft.rs` 按职责拆分：对账必须在 replay 之前完成，结论决定
//! 本章能否继续重放，失败时草稿与 Core journal 都保留。

use writer_core::api::WriterCoreApi;

use super::super::kept_draft::RestoreCounters;

/// 单章 Core ack 对账的结论。
pub(super) enum ChapterReconcile {
    /// 对账成功（含延后的 ack），可以继续 replay。
    Ok,
    /// 本章有按章失败：草稿与 Core journal 都保留，本轮不 replay。
    Blocked,
    /// 项目级 journal 对账失败（没有按章明细）：本轮所有章节都不 replay。
    GlobalFailed,
}

/// 按 Core journal 对账单章草稿 ack。
///
/// Issue #1062 评论 #7214283385 第 1 项：materialize 回来的活动稿必须先用
/// 同一章节的 Core 记录对账，再走 restore_plan_strict/replay；对账失败时
/// 保留草稿与 journal，把该章标成 Deferred 而不是重放旧事实。
pub(super) fn reconcile_chapter_acks(
    api: &WriterCoreApi,
    projects_root: &str,
    project_id: &str,
    chapter_id: &str,
    blocked_chapters: &mut std::collections::BTreeSet<String>,
    counters: &mut RestoreCounters,
) -> ChapterReconcile {
    match super::super::core_ack::reconcile_core_acks(
        api,
        projects_root,
        project_id,
        Some(chapter_id),
    ) {
        Ok(outcome) => {
            for skipped in outcome.skipped {
                counters.note(
                    &skipped.chapter_id,
                    format!("core_draft_ack_deferred: {}", skipped.reason),
                );
            }
            ChapterReconcile::Ok
        }
        Err(error) => {
            if error.failures().is_empty() {
                counters
                    .messages
                    .push(format!("core_draft_ack_reconcile_failed: {error}"));
                ChapterReconcile::GlobalFailed
            } else {
                for failure in error.failures() {
                    blocked_chapters.insert(failure.chapter_id.clone());
                    counters.block(&failure.chapter_id);
                    counters.note(
                        &failure.chapter_id,
                        format!(
                            "core_draft_ack_reconcile_failed kept (retryable): {}",
                            failure.reason
                        ),
                    );
                }
                ChapterReconcile::Blocked
            }
        }
    }
}
