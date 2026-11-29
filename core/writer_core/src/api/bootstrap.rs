//! 应用服务启动入口。
//!
//! 提供从平台初始化信息构造 `WriterAppService` 的若干变体：
//! - `open_app_service`：仅传入根目录，不注入平台服务
//! - `open_app_service_with_init`：注入 `PlatformInitDto`（含网络状态）
//! - `open_app_service_with_secure_storage`：同时注入安全存储 callback
//!
//! 这些函数是平台客户端打开 Core 的统一入口，UniFFI 通过 `#[::uniffi::export]`
//! 暴露给各平台绑定层。

use std::path::Path;
use std::sync::Arc;

use writer_platform_api::{
    get_platform_services_resolver, ConfigStore, FileConfigStore, NetworkState, PlatformInit,
    PlatformServices, SecureStorage,
};

use super::secure_storage_bridge::{wrap_secure_storage, SecureStorageProvider};
use crate::api::error::WriterError;
use crate::api::service::WriterCoreApi;
use crate::api::types::PlatformInitDto;
use crate::app_service::WriterAppService;

///   启动时恢复待处理的删除事务。
///
/// 在创建 `WriterAppService` 之前调用，确保崩溃前的删除事务被完成。
/// 恢复失败返回 Err（用 `?` 严格返回），让调用方决定。
///
/// recover 返回 `Vec<RecoveredProjectDelete>`，
/// 每个含待补 history 的 change-set。bootstrap 用 layout 调
/// `record_workspace_change_set` 写本地 history，成功后调
/// `ack_project_delete_history` 推进 journal 到 `HistoryRecorded` → `Completed`
/// 并清 journal。history 失败时 log::warn 并保留 journal，下次启动 recover 补记。
fn recover_storage_transactions(
    app_data_root: &Path,
    layout: &crate::storage::git_repo_layout::GitRepoLayout,
) -> std::result::Result<(), WriterError> {
    // 恢复项目删除事务（project_delete journal）。
    let recovered_list =
        crate::storage::journal::project_delete::recover_pending_delete_transactions(
            app_data_root,
        )?;
    for rec in &recovered_list {
        match crate::storage::workspace_git::record_workspace_change_set(
            layout,
            &rec.changes,
            "recover_project_delete",
        ) {
            Ok(result) => {
                if result.oid.is_some() {
                    log::debug!(
                        "recover_storage_transactions: history committed for {} ({} staged)",
                        rec.journal_token,
                        result.staged_count
                    );
                }
                // history 成功，ack 推进 journal。
                if let Err(e) = crate::storage::journal::project_delete::ack_project_delete_history(
                    app_data_root,
                    &rec.journal_token,
                ) {
                    log::warn!(
                        "recover_storage_transactions: ack failed for {}: {} — journal retained",
                        rec.journal_token,
                        e
                    );
                }
            }
            Err(e) => {
                log::warn!(
                    "recover_storage_transactions: record_workspace_change_set failed for {}: {} \
                     — journal retained, history will be补 on next startup",
                    rec.journal_token,
                    e
                );
            }
        }
    }

    // 恢复统一 workspace 变更事务（workspace_change journal）。
    recover_workspace_change_transactions(app_data_root, layout)?;

    // 恢复章节提交 journal。只扫描默认 projects 根；自定义 projects_root
    // （Android 外置目录）由章节读取路径的 pending 探针按需恢复。
    recover_chapter_commit_journals(app_data_root);

    // 恢复方星图子嵌入事务（child_embed journal）。
    let recovered_child_embeds =
        crate::storage::journal::starmap_child_embed::recover_pending_child_embed_transactions(
            app_data_root,
        )?;
    for rec in &recovered_child_embeds {
        match crate::storage::workspace_git::record_workspace_change_set(
            layout,
            &rec.changes,
            "recover_starmap_child_embed",
        ) {
            Ok(result) => {
                if result.oid.is_some() {
                    log::debug!(
                        "recover_storage_transactions: history committed for child embed {} \
                         ({} staged)",
                        rec.journal_token,
                        result.staged_count
                    );
                }
                // history 成功，推进 journal 到 Completed 并清理。
                if let Err(e) =
                    crate::storage::journal::starmap_child_embed::ack_child_embed_history(
                        app_data_root,
                        &rec.journal_token,
                    )
                {
                    log::warn!(
                        "recover_storage_transactions: ack failed for child embed {}: {} \
                         — journal retained",
                        rec.journal_token,
                        e
                    );
                }
            }
            Err(e) => {
                log::warn!(
                    "recover_storage_transactions: record_workspace_change_set failed for \
                     child embed {}: {} — journal retained, history will be补 on next startup",
                    rec.journal_token,
                    e
                );
            }
        }
    }

    // 恢复星图对象级删除事务（starmap_object_delete journal）。
    //   恢复失败时 log::warn 但不阻塞启动（best-effort），journal 保留供下次重试。
    if let Err(e) = recover_starmap_object_delete_transactions(app_data_root) {
        log::warn!(
            "recover_storage_transactions: starmap_object_delete recover failed: {} — \
             journals retained, will retry on next startup",
            e
        );
    }

    Ok(())
}

/// 恢复星图对象级删除事务（starmap_object_delete journal）。
///
/// 枚举 `app-meta/starmap-object-delete-journals/` 下所有 journal，按阶段处理：
/// - `Planned`：plan/facts 已 durable 但 local apply 可能未开始或部分完成。
///   必须用 journal 里固定的 trash 路径重放 rename + tombstone + GraphMeta，
///   不能只清 journal——清掉会丢 durable facts，同步会报 "known file missing
///   without tombstone"。
/// - `Tombstoned`：文件已进 trash、tombstone 已写，但 GraphMeta 没完成。
///   按 journal 里的 objects 补 GraphMeta 删除记录（移除成员 id + 补
///   deleted_since_last_sync 条目），GraphMeta 补完后清 journal。
/// - `GraphMetaWritten`：全部完成，直接清 journal。
///
/// 恢复失败时 log::warn 但不阻塞启动（best-effort），journal 保留供下次重试。
fn recover_starmap_object_delete_transactions(
    app_data_root: &Path,
) -> std::result::Result<(), WriterError> {
    use crate::storage::journal::starmap_object_delete::PlannedStarMapObjectDelete;

    let journals_dir = app_data_root.join("app-meta/starmap-object-delete-journals");
    if !journals_dir.exists() {
        return Ok(());
    }

    for entry in std::fs::read_dir(&journals_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(file_name) = path.file_name() else {
            continue;
        };
        let file_name = file_name.to_string_lossy();
        if !file_name.ends_with(".json") {
            continue;
        }
        // 从文件名提取 starmap_id（去掉 .json 后缀）。
        let starmap_id = file_name.strip_suffix(".json").unwrap_or(&file_name);

        match PlannedStarMapObjectDelete::load(app_data_root, starmap_id) {
            Ok(Some(plan)) => {
                if let Err(e) =
                    recover_single_starmap_object_delete(app_data_root, starmap_id, &plan)
                {
                    log::warn!(
                        "recover_starmap_object_delete_transactions: failed to recover \
                         journal for starmap {}: {} — journal retained",
                        starmap_id,
                        e
                    );
                }
            }
            Ok(None) => {
                // journal 不存在（可能已被其他流程清理），跳过。
            }
            Err(e) => {
                log::warn!(
                    "recover_starmap_object_delete_transactions: failed to load journal for \
                     starmap {}: {} — journal retained",
                    starmap_id,
                    e
                );
            }
        }
    }
    Ok(())
}

/// 恢复单个 starmap_object_delete journal。
///
/// 按 `plan.phase` 决定恢复动作，成功后清 journal。
fn recover_single_starmap_object_delete(
    app_data_root: &Path,
    starmap_id: &str,
    plan: &crate::storage::journal::starmap_object_delete::PlannedStarMapObjectDelete,
) -> std::result::Result<(), WriterError> {
    use crate::storage::journal::starmap_object_delete::{
        PlannedStarMapObjectDelete, StarMapObjectDeletePhase,
    };
    use crate::storage::journal::workspace_change::ensure_sync_tombstones_from_facts;

    match plan.phase {
        StarMapObjectDeletePhase::Planned => {
            // plan/facts 已 durable，local apply 可能尚未开始，也可能已部分完成。
            //   必须重放整个 local apply（rename + tombstone + GraphMeta），
            // 不能 clear——clear 会丢掉 durable facts，导致原路径没文件、
            // tombstone 也没有、durable facts 被清，同步报 "known file missing
            // without tombstone"。重放使用 journal 里固定的 trash_rel_path，
            // 不重新生成 trash token。
            log::debug!(
                "recover_single_starmap_object_delete: starmap {} phase=Planned — \
                 replaying local apply with fixed trash path from journal",
                starmap_id
            );
            recover_starmap_object_delete_replay_local_apply(app_data_root, starmap_id, plan)?;
        }
        StarMapObjectDeletePhase::Tombstoned => {
            // 文件已进 trash、tombstone 已写，但 GraphMeta 没完成。
            // 用 journal 原始 facts 将 tombstone 幂等写入其 App group，再补 GraphMeta。
            ensure_sync_tombstones_from_facts(app_data_root, &plan.sync_delete_facts)?;
            recover_starmap_object_delete_graph_meta(app_data_root, starmap_id, plan)?;
            // GraphMeta 补完，清 journal。
            PlannedStarMapObjectDelete::clear(app_data_root, starmap_id)?;
        }
        StarMapObjectDeletePhase::GraphMetaWritten => {
            // GraphMeta 已提交；仍以原始 facts 补齐新分组状态后再清 journal。
            ensure_sync_tombstones_from_facts(app_data_root, &plan.sync_delete_facts)?;
            log::debug!(
                "recover_single_starmap_object_delete: starmap {} phase=GraphMetaWritten — \
                 clearing journal",
                starmap_id
            );
            PlannedStarMapObjectDelete::clear(app_data_root, starmap_id)?;
        }
    }
    Ok(())
}

/// 重放 Planned 阶段的整个 local apply（rename + tombstone + GraphMeta）。
///
/// 在 `Planned` 阶段恢复时调用：facts 已 durable 写入 journal，但 local apply
///（rename + tombstone + GraphMeta）可能尚未开始或已部分完成。此函数幂等重放：
///
/// 1. 遍历 `plan.objects`，用 journal 里固定的 `trash_rel_path`（**不重新生成
///    trash token**）对每个对象调对应的 `package_storage::delete_*_file_to_trash`。
///    原文件不存在返回 `Ok(None)`，视为该步已完成，跳过不报错。
/// 2. 所有对象处理完后，用 journal 自带 `sync_delete_facts` 调
///    `ensure_sync_tombstones_from_facts`。
/// 3. tombstone 成功后推进 `phase=Tombstoned`。
/// 4. 再调 `recover_starmap_object_delete_graph_meta` 补 GraphMeta。
/// 5. GraphMeta 成功后推进 `phase=GraphMetaWritten`，最后清 journal。
///
/// tombstone 失败时返回 Err，不清 journal，不推进 phase（保留 Planned，下次
/// 启动重试）。GraphMeta 失败时返回 Err，不清 journal（保留 Tombstoned，
/// 下次启动走 Tombstoned 分支）。
fn recover_starmap_object_delete_replay_local_apply(
    app_data_root: &Path,
    starmap_id: &str,
    plan: &crate::storage::journal::starmap_object_delete::PlannedStarMapObjectDelete,
) -> std::result::Result<(), WriterError> {
    use crate::starmap::package_storage;
    use crate::storage::journal::starmap_object_delete::{
        PlannedStarMapObjectDelete, StarMapObjectDeletePhase, StarMapObjectKind,
    };
    use crate::storage::journal::workspace_change::ensure_sync_tombstones_from_facts;

    let trash_root = app_data_root.join(&plan.trash_rel_path);

    // 1. 重放 rename：对每个对象用 journal 里固定的 trash_rel_path 调对应的
    //    delete_*_file_to_trash。Ok(None) 表示原文件不存在（该步可能已完成），
    //    跳过不报错。
    for target in &plan.objects {
        match target.kind {
            StarMapObjectKind::Node => {
                package_storage::delete_node_file_to_trash(
                    app_data_root,
                    &plan.starmap_id,
                    &target.id,
                    &trash_root,
                    &plan.trash_rel_path,
                )?;
            }
            StarMapObjectKind::Edge => {
                package_storage::delete_edge_file_to_trash(
                    app_data_root,
                    &plan.starmap_id,
                    &target.id,
                    &trash_root,
                    &plan.trash_rel_path,
                )?;
            }
            StarMapObjectKind::Embed => {
                package_storage::delete_embed_file_to_trash(
                    app_data_root,
                    &plan.starmap_id,
                    &target.id,
                    &trash_root,
                    &plan.trash_rel_path,
                )?;
            }
            StarMapObjectKind::Link => {
                package_storage::delete_link_file_to_trash(
                    app_data_root,
                    &plan.starmap_id,
                    &target.id,
                    &trash_root,
                    &plan.trash_rel_path,
                )?;
            }
            StarMapObjectKind::Hyperlink => {
                // 外部网页/URI 绑定能力已删除，不再产生新的 hyperlink 删除事务；
                // 历史 journal 里残留的目标直接跳过。
            }
        }
    }

    // 2. 写 tombstone（用 journal 自带 sync_delete_facts）。
    //    tombstone 失败时返回 Err，不清 journal，不推进 phase。
    ensure_sync_tombstones_from_facts(app_data_root, &plan.sync_delete_facts)?;

    // 3. tombstone 成功，推进 phase=Tombstoned。
    //    若 update_phase 失败（best-effort），tombstone 已 durable，下次启动
    //    会重放 rename（幂等）+ tombstone（幂等覆盖）再推进。
    if let Err(e) = PlannedStarMapObjectDelete::update_phase(
        app_data_root,
        starmap_id,
        StarMapObjectDeletePhase::Tombstoned,
    ) {
        log::warn!(
            "recover_starmap_object_delete_replay_local_apply: update_phase to Tombstoned \
             failed for starmap {}: {} — tombstone already persisted, retry next startup",
            starmap_id,
            e
        );
    }

    // 4. 补 GraphMeta。失败时返回 Err，不清 journal（保留 Tombstoned）。
    recover_starmap_object_delete_graph_meta(app_data_root, starmap_id, plan)?;

    // 5. GraphMeta 成功，推进 phase=GraphMetaWritten，清 journal。
    if let Err(e) = PlannedStarMapObjectDelete::update_phase(
        app_data_root,
        starmap_id,
        StarMapObjectDeletePhase::GraphMetaWritten,
    ) {
        log::warn!(
            "recover_starmap_object_delete_replay_local_apply: update_phase to \
             GraphMetaWritten failed for starmap {}: {} — GraphMeta already persisted, \
             journal cleanup is best-effort",
            starmap_id,
            e
        );
    }
    PlannedStarMapObjectDelete::clear(app_data_root, starmap_id)?;

    Ok(())
}

/// 补 GraphMeta 删除记录：移除已删对象 id + 补 deleted_since_last_sync 条目。
///
/// 直接读写 `starmaps/{id}/graph.json`（与 starmap_delete.rs 中直接操作
/// index.json 的做法对称）。graph.json 不存在时视为星图已被整体删除，
/// 无需补 GraphMeta，直接返回 Ok。
fn recover_starmap_object_delete_graph_meta(
    app_data_root: &Path,
    starmap_id: &str,
    plan: &crate::storage::journal::starmap_object_delete::PlannedStarMapObjectDelete,
) -> std::result::Result<(), WriterError> {
    use crate::starmap::store::meta::GraphMeta;
    use crate::storage::journal::starmap_object_delete::StarMapObjectKind;

    let graph_json_path = app_data_root
        .join("starmaps")
        .join(starmap_id)
        .join("graph.json");
    if !graph_json_path.exists() {
        // 星图 graph.json 不存在（可能已被整体删除），无需补 GraphMeta。
        log::debug!(
            "recover_starmap_object_delete_graph_meta: starmap {} graph.json absent — \
             nothing to patch",
            starmap_id
        );
        return Ok(());
    }

    let content = std::fs::read_to_string(&graph_json_path)?;
    let mut meta: GraphMeta = serde_json::from_str(&content).map_err(|e| {
        WriterError::Other(format!(
            "recover_starmap_object_delete_graph_meta: parse {}: {e}",
            graph_json_path.display()
        ))
    })?;

    // 幂等恢复：先对每个 target 执行幂等的 retain/remove（这些本身幂等），
    // 再检查 `deleted_since_last_sync.entries` 是否已存在同一
    // `object_type + object_id` 的条目。只对不存在的 target 执行 add_entry。
    // 只有至少一个对象确实需要补记录时才增加一次 package_revision；
    // 如果没有需要补的，不涨 revision，不写文件（直接返回 Ok）。
    let next_revision = meta.package_revision.wrapping_add(1);
    let mut needs_new_entry = false;
    for target in &plan.objects {
        let type_str: &str = match target.kind {
            StarMapObjectKind::Node => "node",
            StarMapObjectKind::Edge => "edge",
            StarMapObjectKind::Embed => "embed",
            StarMapObjectKind::Link => "link",
            StarMapObjectKind::Hyperlink => continue,
        };
        // 先做幂等的 retain/remove（这些本身幂等）。
        match target.kind {
            StarMapObjectKind::Node => {
                meta.node_ids.retain(|id| id != &target.id);
                meta.node_revisions.remove(&target.id);
            }
            StarMapObjectKind::Edge => {
                meta.edge_ids.retain(|id| id != &target.id);
                meta.edge_revisions.remove(&target.id);
            }
            StarMapObjectKind::Embed => {
                meta.embed_instance_ids.retain(|id| id != &target.id);
                meta.embed_revisions.remove(&target.id);
            }
            StarMapObjectKind::Link => {
                meta.link_ids.retain(|id| id != &target.id);
                meta.link_revisions.remove(&target.id);
            }
            StarMapObjectKind::Hyperlink => {}
        }
        // 检查是否已有同 object_type + object_id 的 deletion entry。
        let already_logged = meta
            .deleted_since_last_sync
            .entries
            .iter()
            .any(|e| e.object_type == type_str && e.object_id == target.id);
        if !already_logged {
            meta.deleted_since_last_sync
                .add_entry(type_str, &target.id, next_revision);
            needs_new_entry = true;
        }
    }

    if !needs_new_entry {
        // 所有 entry 已存在，无需写盘。
        log::debug!(
            "recover_starmap_object_delete_graph_meta: starmap {} — all deletion entries \
             already logged, skip write",
            starmap_id
        );
        return Ok(());
    }

    meta.package_revision = next_revision;
    meta.updated_at = crate::starmap::now_epoch();

    let new_content = serde_json::to_string_pretty(&meta).map_err(|e| {
        WriterError::Other(format!(
            "recover_starmap_object_delete_graph_meta: serialize: {e}"
        ))
    })?;
    crate::storage::atomic_write_string(&graph_json_path, &new_content)?;
    Ok(())
}

/// 恢复统一 workspace 变更事务（workspace_change journal）。
///
/// 按阶段区分处理：
/// - `Pending`: journal 落盘但本地删除未完成。先幂等完成本地删除（目标已不存在视为已完成），
///   推进到 LocalApplied，再补 history。
/// - `LocalApplied`: 本地删除已完成，补 history，推进到 HistoryRecorded，清 journal。
/// - `HistoryRecorded`: 已在 recover_unfinished 内部清理。
///
/// 不再让 Pending 直接进入 history——必须先完成本地删除。
fn recover_workspace_change_transactions(
    app_data_root: &Path,
    layout: &crate::storage::git_repo_layout::GitRepoLayout,
) -> std::result::Result<(), WriterError> {
    let recovered_changes =
        crate::storage::journal::workspace_change::recover_unfinished(app_data_root)?;
    for rec in &recovered_changes {
        let message = recover_message_for_op_type(&rec.op_type);

        // 阶段 1：如果是 Pending，先幂等完成本地删除。
        let should_continue = recover_pending_phase(app_data_root, rec);
        if !should_continue {
            continue;
        }

        // 阶段 2：LocalApplied，补 history。
        recover_local_applied_phase(app_data_root, layout, rec, message);
    }
    Ok(())
}

/// 按 journal 顺序恢复每个作品的章节提交事务。单个作品失败只记日志，
/// 不阻断工作区启动；读取该章节时 pending 探针仍会重试。
fn recover_chapter_commit_journals(app_data_root: &Path) {
    let projects_root = app_data_root.join("projects");
    let Ok(entries) = std::fs::read_dir(&projects_root) else {
        return;
    };
    for entry in entries.flatten() {
        let project_root = entry.path();
        if !project_root.is_dir() {
            continue;
        }
        match crate::chapter::commit::recover_pending_chapter_commits(&project_root) {
            Ok(recovered) => {
                for item in recovered {
                    log::info!(
                        "chapter commit recovery: tx={} chapter={}/{}/{}, after_revision={}, superseded={}, pending_projections={}, conflict_dir={}",
                        item.transaction_id,
                        item.key.project_id,
                        item.key.volume_id,
                        item.key.chapter_id,
                        item.after.revision,
                        item.superseded,
                        item.pending_projections.len(),
                        item.conflict_dir.as_deref().unwrap_or("")
                    );
                }
            }
            Err(error) => {
                log::warn!(
                    "chapter commit recovery failed for {}: {} — journal retained",
                    project_root.display(),
                    error
                );
            }
        }
    }
}

/// 根据 op_type 返回 recover 用的 commit message。
fn recover_message_for_op_type(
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
fn recover_pending_phase(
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
fn recover_local_applied_phase(
    app_data_root: &Path,
    layout: &crate::storage::git_repo_layout::GitRepoLayout,
    rec: &crate::storage::journal::workspace_change::RecoveredWorkspaceChange,
    message: &str,
) {
    if matches!(
        rec.delete_target.as_ref(),
        Some(crate::storage::journal::workspace_change::DeleteTarget::StarMap { .. })
    ) && !rec.sync_delete_facts.is_empty()
    {
        if let Err(e) = ensure_starmap_tombstones_persisted(app_data_root, &rec.sync_delete_facts) {
            log::warn!(
                "recover_workspace_change_transactions: StarMap tombstone migration failed \
                 for {}: {} — journal retained",
                rec.journal_token,
                e
            );
            return;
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

/// 根据 sync_delete_facts 幂等补齐 app_data_root（StarMap 同步根）的 tombstone。
///
/// StarMap 在 App scope 下同步，tombstone 写到 `app_data_root` 的 SyncState。
/// `facts.is_empty()` 是不可完成的事务——返回错误，调用方保留 journal。
fn ensure_starmap_tombstones_persisted(
    app_data_root: &Path,
    facts: &[crate::storage::journal::workspace_change::SyncDeleteFact],
) -> std::result::Result<(), WriterError> {
    if facts.is_empty() {
        return Err(WriterError::Other(
            "ensure_starmap_tombstones_persisted: empty sync_delete_facts — \
             cannot complete delete transaction without durable facts; \
             journal retained for manual inspection"
                .to_string(),
        ));
    }
    crate::storage::journal::workspace_change::ensure_sync_tombstones_from_facts(
        app_data_root,
        facts,
    )
    .map_err(WriterError::from)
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
fn recover_pending_local_delete(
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
            //   SyncState.tombstones（调 ensure_sync_tombstones_from_facts）。
            // - tombstone 没补成功就不能推进 history（返回 Err 保留 journal）。
            let meta_abs = app_data_root.join(format!("starmaps/{starmap_id}.meta.json"));
            let graph_dir = app_data_root.join("starmaps").join(starmap_id);
            if !meta_abs.exists() && !graph_dir.exists() {
                log::debug!(
                    "recover_pending_local_delete: starmap {} already absent — ensuring tombstones persisted",
                    starmap_id
                );
                // graph/meta 已被移动，根据 sync_delete_facts 幂等补齐 tombstone。
                ensure_starmap_tombstones_persisted(app_data_root, &rec.sync_delete_facts)?;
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

/// 应用打开 workspace 时初始化唯一 Git repo。
///
/// 本地 Git 仓库的生命周期独立于 SyncProvider — 只要 workspace 被打开，
/// Git 历史层就存在，不依赖有没有启用远端同步。
///
/// 返回对应的 `GitRepoLayout`，供调用方注入到 `WriterCoreApi`。
fn ensure_workspace_git(
    app_data_root: &Path,
) -> std::result::Result<crate::storage::git_repo_layout::GitRepoLayout, WriterError> {
    let layout = crate::storage::git_repo_layout::GitRepoLayout::new(app_data_root.to_path_buf());
    crate::storage::workspace_git::ensure_workspace_repo(&layout)?;
    // bootstrap 初始化后实际调用 recover_workspace_crash，
    // 确保打开 workspace 时自动恢复 HEAD/index 损坏。
    match crate::storage::workspace_git::recover_workspace_crash(&layout) {
        Ok(result) => {
            if result.head_was_recovered || result.index_corrupted {
                log::info!(
                    "ensure_workspace_git: recovery performed (head={}, index={})",
                    result.head_was_recovered,
                    result.index_corrupted
                );
            }
        }
        Err(e) => {
            log::warn!(
                "ensure_workspace_git: recover_workspace_crash failed: {}",
                e
            );
        }
    }
    Ok(layout)
}

/// 统一 workspace bootstrap 入口。
///
/// 封装 `ensure_workspace_git` + `recover_storage_transactions`，返回初始化好的
/// `GitRepoLayout`。`open_app_service*` 和 Linux_Qt 的 `create_core_api` 都调用
/// 这一入口，不允许桌面端自己再拼一套初始化。
///
/// - 确保 workspace Git 仓库存在（`.git`）
/// - 恢复 HEAD/index 损坏
/// - 恢复未完成的删除事务
///
/// 返回的 layout 供调用方注入到 `WriterCoreApi` / `WriterAppService`。
pub fn bootstrap_workspace(
    app_data_root: &Path,
) -> std::result::Result<crate::storage::git_repo_layout::GitRepoLayout, WriterError> {
    // 先取得工作区写锁并统一恢复 contribution transaction。恢复只在启动/
    // 工作区打开执行一次，编辑热路径取锁不再扫描目录。
    let _workspace_write_lock =
        crate::storage::WorkspaceWriteLock::acquire_and_recover(app_data_root)?;
    let layout = ensure_workspace_git(app_data_root)?;
    recover_storage_transactions(app_data_root, &layout)?;
    // Issue #1073：实例/本体拆分迁移在旧版本里可能只落了实例，素材库本体缺失；
    // 搜索索引重建和同步都必须看到真实本体，所以先在启动期从父版本/暂存旧节点
    // 恢复，再进入任何读取路径。失败不阻断启动，但下一次启动仍会重试。
    match crate::starmap::migration::nodes::repair_missing_node_definitions(app_data_root) {
        Ok(report) if report.repaired > 0 || !report.unresolved.is_empty() => {
            log::warn!(
                "starmap node definition repair: scanned={} repaired={} unresolved={} {:?}",
                report.scanned,
                report.repaired,
                report.unresolved.len(),
                report.unresolved
            );
        }
        Ok(_) => {}
        Err(error) => {
            log::warn!("starmap node definition repair failed: {error}");
        }
    }
    Ok(layout)
}

/// 统一构造已 bootstrap 的 `WriterCoreApi`。
///
/// 供 Linux_Qt 等需要直接使用 `WriterCoreApi`（而非 `WriterAppService`）的
/// 平台端调用。内部走 `bootstrap_workspace` 确保 `.git` 存在、删除事务已恢复，
/// 并注入正确的 `GitRepoLayout`，不裸构造未 bootstrap 的 API。
pub fn bootstrap_core_api<P1: AsRef<Path>, P2: AsRef<Path>>(
    app_data_root: P1,
    projects_root: P2,
    sync_transport_factory: Option<writer_platform_api::SyncTransportFactory>,
    secure_storage: Option<std::sync::Arc<dyn writer_platform_api::SecureStorage>>,
) -> std::result::Result<WriterCoreApi, WriterError> {
    let app_data_root_path = app_data_root.as_ref();
    let layout = bootstrap_workspace(app_data_root_path)?;
    let api = WriterCoreApi::with_platform_services(
        app_data_root,
        projects_root,
        sync_transport_factory,
        secure_storage,
    );
    api.set_workspace_git_layout(layout);
    if let Err(e) = api.search_service_rebuild(None) {
        log::warn!("Failed to rebuild search index on bootstrap_core_api: {e}");
    }
    Ok(api)
}

/// 与 [`bootstrap_core_api`] 相同，但接受 `&PlatformInit` 以注入平台身份。
///
/// 在 API 已构造、Git layout 已注入后调用 `api.set_platform_identity`，
/// 确保写作统计事件分区和同步证明不退化为 `Desktop`。
pub fn bootstrap_core_api_with_init<P1: AsRef<Path>, P2: AsRef<Path>>(
    app_data_root: P1,
    projects_root: P2,
    sync_transport_factory: Option<writer_platform_api::SyncTransportFactory>,
    secure_storage: Option<std::sync::Arc<dyn writer_platform_api::SecureStorage>>,
    init: &writer_platform_api::PlatformInit,
) -> std::result::Result<WriterCoreApi, WriterError> {
    let app_data_root_path = app_data_root.as_ref();
    let layout = bootstrap_workspace(app_data_root_path)?;
    let api = WriterCoreApi::with_platform_services(
        app_data_root,
        projects_root,
        sync_transport_factory,
        secure_storage,
    );
    api.set_workspace_git_layout(layout);
    api.set_platform_identity(&init.device_id, init.platform);
    if let Err(e) = api.search_service_rebuild(None) {
        log::warn!("Failed to rebuild search index on bootstrap_core_api_with_init: {e}");
    }
    Ok(api)
}

/// 用已 bootstrap 的 layout 构造 `WriterCoreApi`，不执行 bootstrap。
///
/// 供平台端普通 getter 使用：用打开 workspace 时保存的 layout 快照构造 API，
/// 不再每次调用都 ensure .git + recover_storage_transactions。
/// 与 [`bootstrap_core_api`] 的区别：本函数不调用 [`bootstrap_workspace`]，
/// 调用方必须传入已 bootstrap 的 layout。
pub fn with_layout_core_api<P1: AsRef<Path>, P2: AsRef<Path>>(
    app_data_root: P1,
    projects_root: P2,
    layout: &crate::storage::git_repo_layout::GitRepoLayout,
    sync_transport_factory: Option<writer_platform_api::SyncTransportFactory>,
    secure_storage: Option<std::sync::Arc<dyn writer_platform_api::SecureStorage>>,
) -> WriterCoreApi {
    let api = WriterCoreApi::with_platform_services(
        app_data_root,
        projects_root,
        sync_transport_factory,
        secure_storage,
    );
    api.set_workspace_git_layout(layout.clone());
    api
}

/// 与 [`with_layout_core_api`] 相同，但接受 `&PlatformInit` 以注入平台身份。
///
/// 使用 `set_platform_identity_memory`（纯内存注入），不执行磁盘 I/O 或
/// 证明迁移。完整的持久化身份纠正只在 `bootstrap_core_api_with_init`
/// 或 `with_layout_core_api_with_init_persistent` 真正打开工作区时执行一次。
pub fn with_layout_core_api_with_init<P1: AsRef<Path>, P2: AsRef<Path>>(
    app_data_root: P1,
    projects_root: P2,
    layout: &crate::storage::git_repo_layout::GitRepoLayout,
    sync_transport_factory: Option<writer_platform_api::SyncTransportFactory>,
    secure_storage: Option<std::sync::Arc<dyn writer_platform_api::SecureStorage>>,
    init: &writer_platform_api::PlatformInit,
) -> WriterCoreApi {
    let api = WriterCoreApi::with_platform_services(
        app_data_root,
        projects_root,
        sync_transport_factory,
        secure_storage,
    );
    api.set_workspace_git_layout(layout.clone());
    api.set_platform_identity_memory(&init.device_id, init.platform);
    api
}

/// 与 [`with_layout_core_api_with_init`] 相同，但执行完整的持久化身份纠正
///（`set_platform_identity`，含 `reconcile_platform_identity` 和旧同步证明
/// 记录的一次性迁移）。
///
/// 只在打开/切换工作区时调用一次。热路径请用
/// [`with_layout_core_api_with_init`]（纯内存注入）。
pub fn with_layout_core_api_with_init_persistent<P1: AsRef<Path>, P2: AsRef<Path>>(
    app_data_root: P1,
    projects_root: P2,
    layout: &crate::storage::git_repo_layout::GitRepoLayout,
    sync_transport_factory: Option<writer_platform_api::SyncTransportFactory>,
    secure_storage: Option<std::sync::Arc<dyn writer_platform_api::SecureStorage>>,
    init: &writer_platform_api::PlatformInit,
) -> WriterCoreApi {
    let api = WriterCoreApi::with_platform_services(
        app_data_root,
        projects_root,
        sync_transport_factory,
        secure_storage,
    );
    api.set_workspace_git_layout(layout.clone());
    api.set_platform_identity(&init.device_id, init.platform);
    api
}

/// 仅凭根目录打开服务，不注入平台能力。
pub fn open_app_service(
    app_data_root: String,
    projects_root: String,
) -> std::result::Result<Arc<WriterAppService>, WriterError> {
    crate::storage::git_runtime::ensure_initialized()?;
    // 统一 workspace bootstrap：确保 .git 存在、恢复未完成删除事务。
    let layout = bootstrap_workspace(Path::new(&app_data_root))?;
    let service = Arc::new(WriterAppService::new(app_data_root, projects_root));
    // 注入 bootstrap 计算的 layout 到 API 层。
    service.set_workspace_git_layout(layout);
    if let Err(e) = service.rebuild_search_index(None) {
        log::warn!("Failed to rebuild search index on open_app_service: {e}");
    }
    Ok(service)
}

/// 注入平台初始化信息打开服务。
pub fn open_app_service_with_init(
    app_data_root: String,
    projects_root: String,
    init: PlatformInitDto,
) -> std::result::Result<Arc<WriterAppService>, WriterError> {
    let platform_init: PlatformInit = init.clone().into();
    crate::storage::git_runtime::ensure_initialized()?;
    crate::storage::git_runtime::set_platform_tls_trust(
        platform_init.tls_ca_bundle.clone(),
        platform_init.tls_ca_dir.clone(),
        platform_init.tls_ca_required,
    );
    // 统一 workspace bootstrap：确保 .git 存在、恢复未完成删除事务。
    let layout = bootstrap_workspace(Path::new(&app_data_root))?;
    let network_state: NetworkState = init.into();

    let services = if let Some(resolver) = get_platform_services_resolver() {
        resolver.resolve(&platform_init, &network_state)
    } else {
        let config_dir = platform_init.app_data_dir.join("config");
        let config_store: Option<Box<dyn ConfigStore>> =
            Some(Box::new(FileConfigStore::new(config_dir)));

        PlatformServices {
            init: platform_init,
            config_store,
            secure_storage: None,
            network_state: Some(network_state),
            sync_transport_factory: None,
        }
    };

    let service = Arc::new(WriterAppService::with_platform_services(
        app_data_root,
        projects_root,
        services,
    ));
    // 注入 bootstrap 计算的 layout 到 API 层。
    service.set_workspace_git_layout(layout);
    if let Err(e) = service.rebuild_search_index(None) {
        log::warn!("Failed to rebuild search index on open_app_service_with_init: {e}");
    }
    Ok(service)
}

/// 注入完整 `PlatformServices` 打开服务。
///
/// 供 Harmony 等需要直接注入已组装 `PlatformServices`（含 `SyncTransportFactory`）
/// 的平台端调用。内部走 `bootstrap_workspace` 确保 `.git` 存在、删除事务已恢复，
/// 并注入正确的 `GitRepoLayout`，不裸构造未 bootstrap 的服务。
pub fn open_app_service_with_services(
    app_data_root: String,
    projects_root: String,
    services: PlatformServices,
) -> std::result::Result<Arc<WriterAppService>, WriterError> {
    crate::storage::git_runtime::ensure_initialized()?;
    crate::storage::git_runtime::set_platform_tls_trust(
        services.init.tls_ca_bundle.clone(),
        services.init.tls_ca_dir.clone(),
        services.init.tls_ca_required,
    );
    let layout = bootstrap_workspace(Path::new(&app_data_root))?;
    let service = Arc::new(WriterAppService::with_platform_services(
        app_data_root,
        projects_root,
        services,
    ));
    service.set_workspace_git_layout(layout);
    if let Err(e) = service.rebuild_search_index(None) {
        log::warn!("Failed to rebuild search index on open_app_service_with_services: {e}");
    }
    Ok(service)
}

/// 注入平台初始化信息与安全存储 callback 打开服务。
#[::uniffi::export]
pub fn open_app_service_with_secure_storage(
    app_data_root: String,
    projects_root: String,
    init: PlatformInitDto,
    secure_storage: Option<Box<dyn SecureStorageProvider>>,
) -> std::result::Result<Arc<WriterAppService>, WriterError> {
    let platform_init: PlatformInit = init.clone().into();
    crate::storage::git_runtime::ensure_initialized()?;
    crate::storage::git_runtime::set_platform_tls_trust(
        platform_init.tls_ca_bundle.clone(),
        platform_init.tls_ca_dir.clone(),
        platform_init.tls_ca_required,
    );
    // 统一 workspace bootstrap：确保 .git 存在、恢复未完成删除事务。
    let layout = bootstrap_workspace(Path::new(&app_data_root))?;
    let network_state: NetworkState = init.into();

    let secure_storage_impl: Option<Box<dyn SecureStorage>> =
        secure_storage.map(wrap_secure_storage);

    let config_dir = platform_init.app_data_dir.join("config");
    let config_store: Option<Box<dyn ConfigStore>> =
        Some(Box::new(FileConfigStore::new(config_dir)));

    let services = if let Some(resolver) = get_platform_services_resolver() {
        let mut resolved = resolver.resolve(&platform_init, &network_state);
        if secure_storage_impl.is_some() {
            resolved.secure_storage = secure_storage_impl;
        }
        resolved
    } else {
        PlatformServices {
            init: platform_init,
            config_store,
            secure_storage: secure_storage_impl,
            network_state: Some(network_state),
            sync_transport_factory: None,
        }
    };

    let service = Arc::new(WriterAppService::with_platform_services(
        app_data_root,
        projects_root,
        services,
    ));
    // 注入 bootstrap 计算的 layout 到 API 层。
    service.set_workspace_git_layout(layout);
    if let Err(e) = service.rebuild_search_index(None) {
        log::warn!("Failed to rebuild search index on open_app_service_with_secure_storage: {e}");
    }
    Ok(service)
}
