//! 本地删除落地与目标迁移的事务恢复。
//!
//! 从 [`super`]（bootstrap 门面）拆出：把 journal 中的删除决议落到 volume /
//! chapter / 星图目标，回写 tombstone 与 history，并在旧格式 journal 上先升级再重放。

use super::*;

/// 源目录还在时重放 Volume 删除：有 `planned_delete` 直接 apply，无则先升级 journal 再 apply。
///
/// 旧格式 journal（无 `planned_delete`）走"重新 plan + 回写 durable Pending + 统一 apply"，
/// 不再调旧 `delete_volume`，确保 trash path / tombstone 落盘顺序符合 durable 协议。
fn apply_volume_delete_or_upgrade(
    app_data_root: &Path,
    rec: &crate::storage::journal::workspace_change::RecoveredWorkspaceChange,
    project_root: &Path,
    volume_id: &str,
    volume_dir: &Path,
) -> std::result::Result<(), WriterError> {
    if let Some(planned) = &rec.planned_delete {
        crate::volume::apply_planned_delete_volume(project_root, volume_id, app_data_root, planned)
            .map_err(WriterError::from)
    } else {
        log::debug!(
            "recover_pending_local_delete: old-format journal, upgrading plan for {}",
            volume_dir.display()
        );
        let (_new_change_set, planned) = crate::volume::plan_delete_volume(
            project_root,
            volume_id,
            app_data_root,
            &rec.device_id,
        )
        .map_err(WriterError::from)?;
        crate::storage::journal::workspace_change::upgrade_pending_plan(
            app_data_root,
            rec,
            planned.clone(),
        )
        .map_err(WriterError::from)?;
        crate::volume::apply_planned_delete_volume(project_root, volume_id, app_data_root, &planned)
            .map_err(WriterError::from)
    }
}

/// 源目录还在时重放 Chapter 删除：有 `planned_delete` 直接 apply，无则先升级 journal 再 apply。
///
/// 旧格式 journal（无 `planned_delete`）走"重新 plan + 回写 durable Pending + 统一 apply"，
/// 不再调旧 `delete_chapter`，确保 trash path / tombstone 落盘顺序符合 durable 协议。
fn apply_chapter_delete_or_upgrade(
    app_data_root: &Path,
    rec: &crate::storage::journal::workspace_change::RecoveredWorkspaceChange,
    project_root: &Path,
    volume_id: &str,
    chapter_id: &str,
    chapter_dir: &Path,
) -> std::result::Result<(), WriterError> {
    if let Some(planned) = &rec.planned_delete {
        crate::chapter::apply_planned_delete_chapter(
            project_root,
            volume_id,
            chapter_id,
            app_data_root,
            planned,
        )
        .map_err(WriterError::from)
    } else {
        log::debug!(
            "recover_pending_local_delete: old-format journal, upgrading plan for {}",
            chapter_dir.display()
        );
        let (_new_change_set, planned) = crate::chapter::plan_delete_chapter(
            project_root,
            volume_id,
            chapter_id,
            app_data_root,
            app_data_root, // workspace_root == app_data_root
            &rec.device_id,
        )
        .map_err(WriterError::from)?;
        crate::storage::journal::workspace_change::upgrade_pending_plan(
            app_data_root,
            rec,
            planned.clone(),
        )
        .map_err(WriterError::from)?;
        crate::chapter::apply_planned_delete_chapter(
            project_root,
            volume_id,
            chapter_id,
            app_data_root,
            &planned,
        )
        .map_err(WriterError::from)
    }
}

/// 源文件还在时重放 StarMap 删除：有 `planned_delete` 直接 apply，无则先升级 journal 再 apply。
///
/// 新格式 journal（有 `planned_delete`）直接调 `apply_planned_delete_starmap`。
/// 旧格式 journal（无 `planned_delete`）走"重新 plan + 回写 durable Pending + 统一 apply"。
fn apply_starmap_delete_or_upgrade(
    app_data_root: &Path,
    rec: &crate::storage::journal::workspace_change::RecoveredWorkspaceChange,
    starmap_id: &str,
) -> std::result::Result<(), WriterError> {
    if let Some(planned_workspace) = &rec.planned_delete {
        // 从 PlannedWorkspaceDelete 构造 PlannedStarmapDelete 供 apply。
        let planned_starmap = crate::storage::journal::starmap_delete::PlannedStarmapDelete {
            starmap_id: starmap_id.to_string(),
            trash_rel_path: planned_workspace.trash_rel_path.clone(),
            sync_delete_facts: planned_workspace.sync_delete_facts.clone(),
        };
        crate::storage::journal::starmap_delete::apply_planned_delete_starmap(
            app_data_root,
            starmap_id,
            &planned_starmap,
        )
        .map_err(WriterError::from)
    } else {
        log::debug!(
            "recover_pending_local_delete: old-format journal, upgrading plan for starmap {}",
            starmap_id
        );
        let (_new_change_set, planned) =
            crate::storage::journal::starmap_delete::plan_delete_starmap(
                app_data_root,
                starmap_id,
                &rec.device_id,
            )
            .map_err(WriterError::from)?;
        let planned_workspace = planned.to_workspace_planned();
        crate::storage::journal::workspace_change::upgrade_pending_plan(
            app_data_root,
            rec,
            planned_workspace.clone(),
        )
        .map_err(WriterError::from)?;
        crate::storage::journal::starmap_delete::apply_planned_delete_starmap(
            app_data_root,
            starmap_id,
            &planned,
        )
        .map_err(WriterError::from)
    }
}

/// 幂等完成 Pending 阶段的本地删除。
///
/// 重放同一个 planned delete：
/// - 源目录还在：按 journal 固定的 trash path 完成 rename，再写 facts。
/// - 源目录已经不在：仍然必须根据 journal facts 补齐 project tombstone，
///   成功后才能推进 `LocalApplied`。
///
/// 对新格式 `DeleteVolume/DeleteChapter`（`planned_delete` 非空）：
/// - `sync_delete_facts.is_empty()` 是不可完成的事务——保留 journal 并返回恢复错误，
///   绝不能继续写 history/清 journal。
///
/// 对旧格式 journal（`planned_delete` 为空，向后兼容）：
/// - 如果源目录仍存在，先原地升级 journal（重新 plan + 回写 durable Pending），
///   再走统一 `apply_planned_delete_*`，不再调旧 `delete_volume`/`delete_chapter`。
/// - 如果源目录已经消失又没有任何 durable facts，就不要凭空伪造远端 delete——
///   返回恢复错误，保留 journal。
pub(super) fn recover_pending_local_delete(
    app_data_root: &Path,
    rec: &crate::storage::journal::workspace_change::RecoveredWorkspaceChange,
) -> std::result::Result<(), WriterError> {
    use crate::storage::journal::workspace_change::DeleteTarget;
    let projects_root = app_data_root.join("projects");
    match &rec.delete_target {
        Some(DeleteTarget::Volume {
            project_id,
            volume_id,
        }) => {
            let project_root = projects_root.join(project_id);
            let volume_dir = project_root.join("volumes").join(volume_id);
            if !volume_dir.exists() {
                log::debug!(
                    "recover_pending_local_delete: volume {} already absent — ensuring tombstones persisted",
                    volume_dir.display()
                );
                // 目录已不存在，但 tombstone 可能没落盘。根据 sync_delete_facts 幂等补齐。
                ensure_tombstones_persisted(&project_root, &rec.sync_delete_facts)?;
                return Ok(());
            }
            // 源目录还在：重放 planned delete（或旧格式升级后 apply）。
            apply_volume_delete_or_upgrade(
                app_data_root,
                rec,
                &project_root,
                volume_id,
                &volume_dir,
            )
        }
        Some(DeleteTarget::Chapter {
            project_id,
            volume_id,
            chapter_id,
        }) => {
            let project_root = projects_root.join(project_id);
            let chapter_dir = project_root
                .join("volumes")
                .join(volume_id)
                .join("chapters")
                .join(chapter_id);
            if !chapter_dir.exists() {
                log::debug!(
                    "recover_pending_local_delete: chapter {} already absent — ensuring tombstones persisted",
                    chapter_dir.display()
                );
                // 目录已不存在，但 tombstone 可能没落盘。根据 sync_delete_facts 幂等补齐。
                ensure_tombstones_persisted(&project_root, &rec.sync_delete_facts)?;
                return Ok(());
            }
            // 源目录还在：重放 planned delete（或旧格式升级后 apply）。
            apply_chapter_delete_or_upgrade(
                app_data_root,
                rec,
                &project_root,
                volume_id,
                chapter_id,
                &chapter_dir,
            )
        }
        Some(DeleteTarget::Project { project_id }) => {
            // 作品删除有独立的多阶段事务（project_delete.rs），不在此处理。
            // Pending 阶段的 DeleteProject 不应出现在 workspace_change journal 里。
            // fail-closed：返回错误，保留 journal，不能继续写 history。
            Err(WriterError::Other(format!(
                "recover_pending_local_delete: DeleteProject target {} in generic workspace_change \
                 journal {} — should use project_delete journal; journal retained",
                project_id, rec.journal_token
            )))
        }
        Some(DeleteTarget::StarMap { starmap_id }) => {
            // StarMap 删除恢复。
            // - 源文件还在（meta 或 graph dir 存在）：调 apply_planned_delete_starmap 重放。
            // - graph/meta 已经被移动：根据 journal 里的 sync_delete_facts 幂等补
            //   SyncState.tombstones。
            // - tombstone 没补成功就不能推进 history（返回 Err 保留 journal）。
            let meta_abs = app_data_root.join(format!("starmaps/{starmap_id}.meta.json"));
            let graph_dir = app_data_root.join("starmaps").join(starmap_id);
            if !meta_abs.exists() && !graph_dir.exists() {
                log::debug!(
                    "recover_pending_local_delete: starmap {} already absent — ensuring tombstones persisted",
                    starmap_id
                );
                // graph/meta 已被移动，根据 sync_delete_facts 幂等补齐 tombstone。
                ensure_starmap_tombstones_persisted(
                    app_data_root,
                    starmap_id,
                    &rec.sync_delete_facts,
                )?;
                return Ok(());
            }
            // 源文件还在：重放 planned delete。
            apply_starmap_delete_or_upgrade(app_data_root, rec, starmap_id)
        }
        None => {
            // 旧 journal 无 delete_target，尝试从 change_set 无歧义迁移。
            // 如果无法无歧义地确定 delete_target，返回错误保留 journal。
            recover_pending_local_delete_no_target(app_data_root, rec)
        }
    }
}

/// 处理旧格式 journal（无 delete_target）的 Pending 阶段恢复。
///
/// 尝试从 change_set 无歧义地迁移 delete_target：
/// - `DeleteVolume`：从 `DeleteTree(projects/{pid}/volumes/{vid})` 提取。
/// - `DeleteChapter`：从 `Delete(projects/{pid}/volumes/{vid}/chapters/{cid}/chapter.*)` 提取。
/// - `DeleteProject`：不应出现在 generic journal 中，返回错误。
///
/// 迁移成功后，源目录仍存在时先原地升级 journal（重新 plan + 回写 durable Pending），
/// 再走统一 `apply_planned_delete_*`，不再调旧 `delete_volume`/`delete_chapter`；
/// 源目录已消失时返回错误（旧格式没有 `sync_delete_facts`，无法补齐 tombstone）。
fn recover_pending_local_delete_no_target(
    app_data_root: &Path,
    rec: &crate::storage::journal::workspace_change::RecoveredWorkspaceChange,
) -> std::result::Result<(), WriterError> {
    use crate::storage::journal::workspace_change::WorkspaceChangeOpType;
    let projects_root = app_data_root.join("projects");
    match &rec.op_type {
        WorkspaceChangeOpType::DeleteVolume => {
            let (project_id, volume_id) = migrate_volume_target_from_change_set(&rec.changes)
                .ok_or_else(|| {
                    WriterError::Other(format!(
                        "recover_pending_local_delete: cannot unambiguously migrate \
                         delete_target from change_set for journal {} — journal retained",
                        rec.journal_token
                    ))
                })?;
            let project_root = projects_root.join(&project_id);
            let volume_dir = project_root.join("volumes").join(&volume_id);
            if !volume_dir.exists() {
                return Err(WriterError::Other(format!(
                    "recover_pending_local_delete: old-format journal {} — volume {} \
                     already absent but no sync_delete_facts to ensure tombstones; \
                     journal retained",
                    rec.journal_token,
                    volume_dir.display()
                )));
            }
            log::debug!(
                "recover_pending_local_delete: migrated delete_target from change_set for {}",
                volume_dir.display()
            );
            apply_volume_delete_or_upgrade(
                app_data_root,
                rec,
                &project_root,
                &volume_id,
                &volume_dir,
            )
        }
        WorkspaceChangeOpType::DeleteChapter => {
            let (project_id, volume_id, chapter_id) =
                migrate_chapter_target_from_change_set(&rec.changes).ok_or_else(|| {
                    WriterError::Other(format!(
                        "recover_pending_local_delete: cannot unambiguously migrate \
                         delete_target from change_set for journal {} — journal retained",
                        rec.journal_token
                    ))
                })?;
            let project_root = projects_root.join(&project_id);
            let chapter_dir = project_root
                .join("volumes")
                .join(&volume_id)
                .join("chapters")
                .join(&chapter_id);
            if !chapter_dir.exists() {
                return Err(WriterError::Other(format!(
                    "recover_pending_local_delete: old-format journal {} — chapter {} \
                     already absent but no sync_delete_facts to ensure tombstones; \
                     journal retained",
                    rec.journal_token,
                    chapter_dir.display()
                )));
            }
            log::debug!(
                "recover_pending_local_delete: migrated delete_target from change_set for {}",
                chapter_dir.display()
            );
            apply_chapter_delete_or_upgrade(
                app_data_root,
                rec,
                &project_root,
                &volume_id,
                &chapter_id,
                &chapter_dir,
            )
        }
        WorkspaceChangeOpType::DeleteProject => Err(WriterError::Other(format!(
            "recover_pending_local_delete: DeleteProject op_type in generic journal {} \
             — should use project_delete journal; journal retained",
            rec.journal_token
        ))),
        WorkspaceChangeOpType::DeleteStarMap => recover_starmap_no_target(app_data_root, rec),
        WorkspaceChangeOpType::CreateStarMap
        | WorkspaceChangeOpType::RenameStarMap
        | WorkspaceChangeOpType::BindStarMap
        | WorkspaceChangeOpType::UnbindStarMap
        | WorkspaceChangeOpType::SetMainStarMap
        | WorkspaceChangeOpType::MoveChapter => Err(WriterError::Other(format!(
            "recover_pending_local_delete: non-delete op_type {:?} must not reach local delete \
             recovery for journal {}",
            rec.op_type, rec.journal_token
        ))),
    }
}

/// 处理旧格式 journal（无 delete_target）的 StarMap Pending 阶段恢复。
///
/// 从 change_set 提取 `starmap_id`（`Delete(starmaps/{id}.meta.json)`），
/// 源文件还在时调 `apply_starmap_delete_or_upgrade`，已消失时返回错误。
fn recover_starmap_no_target(
    app_data_root: &Path,
    rec: &crate::storage::journal::workspace_change::RecoveredWorkspaceChange,
) -> std::result::Result<(), WriterError> {
    let starmap_id = migrate_starmap_target_from_change_set(&rec.changes).ok_or_else(|| {
        WriterError::Other(format!(
            "recover_pending_local_delete: cannot unambiguously migrate \
             delete_target from change_set for journal {} — journal retained",
            rec.journal_token
        ))
    })?;
    let meta_abs = app_data_root.join(format!("starmaps/{starmap_id}.meta.json"));
    let graph_dir = app_data_root.join("starmaps").join(&starmap_id);
    if !meta_abs.exists() && !graph_dir.exists() {
        return Err(WriterError::Other(format!(
            "recover_pending_local_delete: old-format journal {} — starmap {} \
             already absent but no sync_delete_facts to ensure tombstones; \
             journal retained",
            rec.journal_token, starmap_id
        )));
    }
    log::debug!(
        "recover_pending_local_delete: migrated delete_target from change_set for starmap {}",
        starmap_id
    );
    apply_starmap_delete_or_upgrade(app_data_root, rec, &starmap_id)
}

/// 从旧格式 change_set 中无歧义地提取 StarMap delete target。
///
/// 要求 change_set 中存在 `Delete(starmaps/{id}.meta.json)`，提取 `id`。
/// 否则返回 `None`（无法无歧义迁移）。
///
///   路径 `starmaps/{id}.meta.json` 用 `/` split 只有两段：
/// `["starmaps", "{id}.meta.json"]`。之前误用 `parts.len() == 3` 解析，
/// 永远匹配不到。改为从第二段去掉 `.meta.json` 后缀提取 id。
fn migrate_starmap_target_from_change_set(
    change_set: &crate::storage::workspace_git::WorkspaceChangeSet,
) -> Option<String> {
    use crate::storage::workspace_git::WorkspaceHistoryChange;

    for change in &change_set.changes {
        if let WorkspaceHistoryChange::Delete(path) = change {
            let path_str = path.to_string_lossy();
            let parts: Vec<&str> = path_str.split('/').collect();
            // 路径格式：starmaps/{id}.meta.json → split('/') 得 ["starmaps", "{id}.meta.json"]
            if parts.len() == 2 && parts[0] == "starmaps" && parts[1].ends_with(".meta.json") {
                let id = parts[1].strip_suffix(".meta.json").unwrap_or(parts[1]);
                return Some(id.to_string());
            }
        }
    }
    None
}

/// 从旧格式 change_set 中无歧义地提取 Volume delete target。
///
/// 要求 change_set 中所有变更都是 `DeleteTree` 类型，且路径格式为
/// `projects/{pid}/volumes/{vid}`，所有 DeleteTree 指向同一个 `(pid, vid)`。
/// 否则返回 `None`（无法无歧义迁移）。
fn migrate_volume_target_from_change_set(
    change_set: &crate::storage::workspace_git::WorkspaceChangeSet,
) -> Option<(String, String)> {
    use crate::storage::workspace_git::WorkspaceHistoryChange;

    let mut result: Option<(String, String)> = None;
    for change in &change_set.changes {
        let WorkspaceHistoryChange::DeleteTree(path) = change else {
            return None;
        };
        let path_str = path.to_string_lossy();
        let parts: Vec<&str> = path_str.split('/').collect();
        // 路径格式：projects/{pid}/volumes/{vid}
        if parts.len() != 4 || parts[0] != "projects" || parts[2] != "volumes" {
            return None;
        }
        let pid = parts[1].to_string();
        let vid = parts[3].to_string();
        match &result {
            Some((existing_pid, existing_vid)) if existing_pid == &pid && existing_vid == &vid => {}
            Some(_) => return None,
            None => result = Some((pid, vid)),
        }
    }
    result
}

/// 从旧格式 change_set 中无歧义地提取 Chapter delete target。
///
/// 要求 change_set 中所有变更都是 `Delete` 类型，且路径格式为
/// `projects/{pid}/volumes/{vid}/chapters/{cid}/chapter.{meta.json|md}`，
/// 所有 Delete 指向同一个 `(pid, vid, cid)`。
/// 否则返回 `None`（无法无歧义迁移）。
fn migrate_chapter_target_from_change_set(
    change_set: &crate::storage::workspace_git::WorkspaceChangeSet,
) -> Option<(String, String, String)> {
    use crate::storage::workspace_git::WorkspaceHistoryChange;

    let mut result: Option<(String, String, String)> = None;
    for change in &change_set.changes {
        let WorkspaceHistoryChange::Delete(path) = change else {
            return None;
        };
        let path_str = path.to_string_lossy();
        let parts: Vec<&str> = path_str.split('/').collect();
        // 路径格式：projects/{pid}/volumes/{vid}/chapters/{cid}/chapter.{meta.json|md}
        if parts.len() != 7
            || parts[0] != "projects"
            || parts[2] != "volumes"
            || parts[4] != "chapters"
        {
            return None;
        }
        let pid = parts[1].to_string();
        let vid = parts[3].to_string();
        let cid = parts[5].to_string();
        match &result {
            Some((existing_pid, existing_vid, existing_cid))
                if existing_pid == &pid && existing_vid == &vid && existing_cid == &cid => {}
            Some(_) => return None,
            None => result = Some((pid, vid, cid)),
        }
    }
    result
}

/// 根据 sync_delete_facts 幂等补齐 project_root 的 tombstone。
///
/// 恢复 Pending 阶段时，即使源目录已在崩溃前被 move 掉，也要根据 journal 里保存的
/// sync_delete_facts 幂等补齐项目自己的 tombstone，再允许推进到 LocalApplied。
/// 已存在的 tombstone（按 original_path + trash_path 匹配）跳过，保证幂等。
///
/// 对新格式 `DeleteVolume/DeleteChapter`，`facts.is_empty()` 是不可完成的事务——
/// 返回错误，调用方保留 journal，绝不能继续推进 LocalApplied。
fn ensure_tombstones_persisted(
    project_root: &Path,
    facts: &[crate::storage::journal::workspace_change::SyncDeleteFact],
) -> std::result::Result<(), WriterError> {
    if facts.is_empty() {
        // 空 facts 意味着 journal 没有持久化删除事实——这是不可完成的事务。
        // 返回错误，保留 journal，绝不能继续写 history/清 journal。
        return Err(WriterError::Other(
            "ensure_tombstones_persisted: empty sync_delete_facts — \
             cannot complete delete transaction without durable facts; \
             journal retained for manual inspection"
                .to_string(),
        ));
    }
    crate::volume::ensure_tombstones_from_facts(project_root, facts).map_err(WriterError::from)
}
