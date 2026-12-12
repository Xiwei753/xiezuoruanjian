//! 统一 workspace 变更事务的阶段恢复。
//!
//! 从 [`super`]（bootstrap 门面）拆出：按 journal 阶段（Pending / LocalApplied /
//! HistoryRecorded）推进跨卷移动与删除事务，失败只告警并保留 journal 供下次启动重试。

use super::*;

/// 根据 op_type 返回 recover 用的 commit message。
pub(super) fn recover_message_for_op_type(
    op_type: &crate::storage::journal::workspace_change::WorkspaceChangeOpType,
) -> &'static str {
    use crate::storage::journal::workspace_change::WorkspaceChangeOpType;
    match op_type {
        WorkspaceChangeOpType::DeleteProject => "recover_delete_project",
        WorkspaceChangeOpType::DeleteVolume => "recover_delete_volume",
        WorkspaceChangeOpType::DeleteChapter => "recover_delete_chapter",
        WorkspaceChangeOpType::DeleteStarMap => "recover_delete_starmap",
        WorkspaceChangeOpType::CreateStarMap => "recover_create_starmap",
        WorkspaceChangeOpType::RenameStarMap => "recover_rename_starmap",
        WorkspaceChangeOpType::BindStarMap => "recover_bind_starmap_to_project",
        WorkspaceChangeOpType::UnbindStarMap => "recover_unbind_starmap_from_project",
        WorkspaceChangeOpType::SetMainStarMap => "recover_set_main_starmap_for_project",
        WorkspaceChangeOpType::MoveChapter => "recover_move_chapter_to_volume",
    }
}

/// 处理 Pending 阶段：幂等完成本地删除并推进 journal 到 LocalApplied。
///
/// 返回 `true` 表示可以继续补 history（已推进到 LocalApplied 或本来就是 LocalApplied）。
/// 返回 `false` 表示应跳过本次循环（本地删除失败或阶段非 LocalApplied）。
pub(super) fn recover_pending_phase(
    app_data_root: &Path,
    rec: &crate::storage::journal::workspace_change::RecoveredWorkspaceChange,
) -> bool {
    use crate::storage::journal::workspace_change::WorkspaceChangePhase;

    if rec.phase != WorkspaceChangePhase::Pending {
        // 非 Pending 阶段，直接检查是否 LocalApplied。
        return rec.phase == WorkspaceChangePhase::LocalApplied;
    }

    // 非删除类星图操作没有可重放的本地物理删除。bootstrap 在取得工作区锁后
    // 已先恢复 contribution transaction：
    // - 来源事务 Prepared 时回滚对象并删除本 journal；
    // - 来源事务 ObjectApplied/Committed 时对象已经 durable。
    // 因而这里的 Pending 只表示来源提交后尚未推进阶段，直接进入 history。
    if rec.op_type == crate::storage::journal::workspace_change::WorkspaceChangeOpType::MoveChapter
    {
        return recover_pending_move_phase(app_data_root, rec);
    }

    if !rec.op_type.is_delete() {
        let journal = crate::storage::journal::workspace_change::WorkspaceChangeJournal {
            token: rec.journal_token.clone(),
            change_set: rec.changes.clone(),
            device_id: rec.device_id.clone(),
            op_type: rec.op_type.clone(),
            created_at: rec.created_at,
            phase: WorkspaceChangePhase::Pending,
            delete_target: rec.delete_target.clone(),
            sync_delete_facts: rec.sync_delete_facts.clone(),
            planned_delete: rec.planned_delete.clone(),
            planned_move: rec.planned_move.clone(),
            transaction_id: rec.transaction_id.clone(),
            history_recorded_at: None,
        };
        if let Err(e) = journal.mark_local_applied(app_data_root) {
            log::warn!(
                "recover_workspace_change_transactions: mark_local_applied failed \
                 for non-delete journal {}: {} — journal retained",
                rec.journal_token,
                e
            );
            return false;
        }
        return true;
    }

    // Pending 阶段：先幂等完成本地删除。
    match recover_pending_local_delete(app_data_root, rec) {
        Ok(()) => {
            // 本地删除完成，推进 journal 到 LocalApplied。
            //   ：保留原 journal 的 device_id/created_at/sync_delete_facts/planned_delete，
            // 不用空 device_id、created_at=0 覆盖原事务元数据。
            let journal = crate::storage::journal::workspace_change::WorkspaceChangeJournal {
                token: rec.journal_token.clone(),
                change_set: rec.changes.clone(),
                device_id: rec.device_id.clone(),
                op_type: rec.op_type.clone(),
                created_at: rec.created_at,
                phase: WorkspaceChangePhase::Pending,
                delete_target: rec.delete_target.clone(),
                sync_delete_facts: rec.sync_delete_facts.clone(),
                planned_delete: rec.planned_delete.clone(),
                planned_move: rec.planned_move.clone(),
                transaction_id: rec.transaction_id.clone(),
                history_recorded_at: None,
            };
            if let Err(e) = journal.mark_local_applied(app_data_root) {
                log::warn!(
                    "recover_workspace_change_transactions: mark_local_applied failed \
                     for {}: {} — journal retained",
                    rec.journal_token,
                    e
                );
            }
            true
        }
        Err(e) => {
            log::warn!(
                "recover_workspace_change_transactions: pending local delete failed for \
                 {}: {} — journal retained, will retry on next startup",
                rec.journal_token,
                e
            );
            false
        }
    }
}

/// 处理 Pending 阶段的章节跨卷移动。
///
/// 顺序固定：
/// 1. 先用 journal 里的 `transaction_id` 只重放本次移动关联的
///    `SaveTransaction`（移动事务在 Prepared/FilesCommitted 阶段崩溃时，
///    文件可能只写了一半）；只有该事务还有条目重放失败才保留
///    manifest/journal。旧 journal 没有 `transaction_id` 时仍扫描项目事务
///    保持既有重放，但不把无关事务的错误当作本次移动失败；
/// 2. 用 journal 的完整 `change_set` 核验最终磁盘状态（`Upsert` 目标存在、
///    `Delete` 目标消失、`DeleteTree` 子树里不再有文件）与两卷 order，
///    不再只看源/目标 `chapter.meta.json` 是否存在：
///    - 文件与两卷 order 已完整 → 清理残留的空源章节目录，推进
///      `LocalApplied` 后进入 history；
///    - 未完整且源卷章节 meta 仍在 → 用 journal 的 `planned_move` 重新执行
///      同一个移动，再核验；
///    - 未完整且源卷 meta 已消失 → 无法重放，保留 journal 并告警，不能清日志。
///
/// 返回 `true` 表示已推进到 `LocalApplied`，可以继续补 history。
fn recover_pending_move_phase(
    app_data_root: &Path,
    rec: &crate::storage::journal::workspace_change::RecoveredWorkspaceChange,
) -> bool {
    let Some(planned) = rec.planned_move.as_ref() else {
        log::warn!(
            "recover_workspace_change_transactions: MoveChapter journal {} has no planned_move \
             — journal retained for manual inspection",
            rec.journal_token
        );
        return false;
    };

    let project_root = app_data_root.join("projects").join(&planned.project_id);
    if !project_root.exists() {
        log::warn!(
            "recover_workspace_change_transactions: MoveChapter journal {} project root {} \
             missing — journal retained",
            rec.journal_token,
            project_root.display()
        );
        return false;
    }

    // 只把与本次移动关联的事务（journal 持久化的 transaction_id）当作阻断
    // 条件：同项目其它事务的缺项走它们各自的恢复路径，不能因为
    // scan_pending_transactions 看到无关 Prepared 目录就拒绝本次已完整落盘
    // 的移动。旧 journal 没有 transaction_id 时无法按 ID 关联，仍扫描一遍
    // 项目事务（保持既有重放行为），但完成与否只由 change_set 与磁盘事实
    // 判定；未完成时保留 journal 与 manifest。
    let mut replay_errors = Vec::new();
    let mut incomplete_transactions = Vec::new();
    match rec.transaction_id.as_deref() {
        Some(transaction_id) => {
            let scan = crate::storage::transaction::scan_pending_transaction(
                &project_root,
                transaction_id,
            );
            for error in &scan.errors {
                replay_errors.push(error.message.clone());
            }
            for transaction in &scan.transactions {
                if !transaction.missing_files.is_empty() {
                    incomplete_transactions.push(format!(
                        "{} (missing {:?})",
                        transaction.transaction_id, transaction.missing_files
                    ));
                }
            }
        }
        None => {
            let scan = crate::storage::transaction::scan_pending_transactions(&project_root);
            for error in &scan.errors {
                log::warn!(
                    "recover_workspace_change_transactions: MoveChapter journal {} has no \
                     transaction_id; unrelated transaction {} diagnostic: {}",
                    rec.journal_token,
                    error.transaction_id.as_deref().unwrap_or("<unknown>"),
                    error.message
                );
            }
        }
    }
    if !replay_errors.is_empty() || !incomplete_transactions.is_empty() {
        log::warn!(
            "recover_workspace_change_transactions: MoveChapter journal {} replay incomplete \
             (errors={:?}, incomplete={:?}) — journal and manifest retained",
            rec.journal_token,
            replay_errors,
            incomplete_transactions
        );
        return false;
    }

    // 逐条核对 journal 的完整 change_set（Upsert 存在、Delete 目标消失、
    // DeleteTree 子树不再有文件）与两卷 order；不能只看两个 meta 是否存在。
    if crate::chapter::move_change_set_complete(app_data_root, &rec.changes, planned) {
        prune_recovered_move_source_dir(&project_root, planned, &rec.journal_token);
        return mark_move_local_applied(app_data_root, rec);
    }

    let source_meta = project_root
        .join("volumes")
        .join(&planned.source_volume_id)
        .join("chapters")
        .join(&planned.chapter_id)
        .join("chapter.meta.json");
    if source_meta.exists() {
        if let Err(e) = crate::chapter::apply_planned_move_chapter(&project_root, planned) {
            log::warn!(
                "recover_workspace_change_transactions: MoveChapter journal {} replay failed: \
                 {} — journal retained, will retry on next startup",
                rec.journal_token,
                e
            );
            return false;
        }
        if crate::chapter::move_change_set_complete(app_data_root, &rec.changes, planned) {
            prune_recovered_move_source_dir(&project_root, planned, &rec.journal_token);
            return mark_move_local_applied(app_data_root, rec);
        }
        log::warn!(
            "recover_workspace_change_transactions: MoveChapter journal {} replay finished \
             but the change set is still incomplete — journal retained",
            rec.journal_token
        );
        return false;
    }

    log::warn!(
        "recover_workspace_change_transactions: MoveChapter journal {} does not match the \
         persisted change set (source_meta_exists=false, replay unavailable) — journal retained",
        rec.journal_token
    );
    false
}

/// 文件事务与两卷 order 已完整后，清理残留的空源章节目录。
///
/// 只删空目录；意外残留的文件保留并告警，不阻断已完成移动的 history 补齐。
fn prune_recovered_move_source_dir(
    project_root: &Path,
    planned: &crate::storage::journal::workspace_change::PlannedChapterMove,
    journal_token: &str,
) {
    if let Err(error) = crate::chapter::prune_planned_move_source_dir(project_root, planned) {
        log::warn!(
            "recover_workspace_change_transactions: MoveChapter journal {} change set is \
             complete but the old chapter dir still has contents: {}",
            journal_token,
            error
        );
    }
}

/// 把 MoveChapter journal 推进到 `LocalApplied`；失败时保留 Pending 并返回 false。
fn mark_move_local_applied(
    app_data_root: &Path,
    rec: &crate::storage::journal::workspace_change::RecoveredWorkspaceChange,
) -> bool {
    let journal = crate::storage::journal::workspace_change::WorkspaceChangeJournal {
        token: rec.journal_token.clone(),
        change_set: rec.changes.clone(),
        device_id: rec.device_id.clone(),
        op_type: rec.op_type.clone(),
        created_at: rec.created_at,
        phase: crate::storage::journal::workspace_change::WorkspaceChangePhase::Pending,
        delete_target: rec.delete_target.clone(),
        sync_delete_facts: rec.sync_delete_facts.clone(),
        planned_delete: rec.planned_delete.clone(),
        planned_move: rec.planned_move.clone(),
        transaction_id: rec.transaction_id.clone(),
        history_recorded_at: None,
    };
    if let Err(e) = journal.mark_local_applied(app_data_root) {
        log::warn!(
            "recover_workspace_change_transactions: mark_local_applied failed for MoveChapter \
             journal {}: {} — journal retained",
            rec.journal_token,
            e
        );
        return false;
    }
    true
}

/// 处理 LocalApplied 阶段：补 history，推进到 HistoryRecorded，清 journal。
pub(super) fn recover_local_applied_phase(
    app_data_root: &Path,
    layout: &crate::storage::git_repo_layout::GitRepoLayout,
    rec: &crate::storage::journal::workspace_change::RecoveredWorkspaceChange,
    message: &str,
) {
    if let Some(crate::storage::journal::workspace_change::DeleteTarget::StarMap { starmap_id }) =
        rec.delete_target.as_ref()
    {
        if !rec.sync_delete_facts.is_empty() {
            if let Err(e) = ensure_starmap_tombstones_persisted(
                app_data_root,
                starmap_id,
                &rec.sync_delete_facts,
            ) {
                log::warn!(
                    "recover_workspace_change_transactions: StarMap tombstone migration failed \
                     for {}: {} — journal retained",
                    rec.journal_token,
                    e
                );
                return;
            }
        }
    }

    match crate::storage::workspace_git::record_workspace_change_set(layout, &rec.changes, message)
    {
        Ok(result) => {
            if result.oid.is_some() {
                log::debug!(
                    "recover_workspace_change_transactions: history committed for {} \
                     ({} staged)",
                    rec.journal_token,
                    result.staged_count
                );
            }
            // history 成功，推进 journal 到 HistoryRecorded 并清理。
            //   ：保留原 journal 的 device_id/created_at/sync_delete_facts/planned_delete，
            // 不用空 device_id、created_at=0 覆盖原事务元数据。
            let journal = crate::storage::journal::workspace_change::WorkspaceChangeJournal {
                token: rec.journal_token.clone(),
                change_set: rec.changes.clone(),
                device_id: rec.device_id.clone(),
                op_type: rec.op_type.clone(),
                created_at: rec.created_at,
                phase:
                    crate::storage::journal::workspace_change::WorkspaceChangePhase::LocalApplied,
                delete_target: rec.delete_target.clone(),
                sync_delete_facts: rec.sync_delete_facts.clone(),
                planned_delete: rec.planned_delete.clone(),
                planned_move: rec.planned_move.clone(),
                transaction_id: rec.transaction_id.clone(),
                history_recorded_at: None,
            };
            // journal 重放只补 history，这里的写入事实还没进同步账本：标一次
            // 显式恢复，下一次同步按磁盘与已确认基线重建，不会漏同步（复审 #1）。
            crate::sync::local_mutations::mark_recovery_pending(
                app_data_root,
                "workspace_change_journal_replay",
            );
            if let Err(e) = journal.mark_history_recorded(app_data_root) {
                log::warn!(
                    "recover_workspace_change_transactions: mark_history_recorded failed \
                     for {}: {} — journal retained",
                    rec.journal_token,
                    e
                );
            } else if let Err(e) = journal.clear_journal(app_data_root) {
                log::warn!(
                    "recover_workspace_change_transactions: clear_journal failed for {}: {}",
                    rec.journal_token,
                    e
                );
            }
        }
        Err(e) => {
            log::warn!(
                "recover_workspace_change_transactions: history failed for {}: {} \
                 — journal retained, history will be补 on next startup",
                rec.journal_token,
                e
            );
        }
    }
}
