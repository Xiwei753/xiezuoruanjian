//! 基于固定远端基线差异的增量目标选择。
//!
//! 仓库身份一致且有上次成功同步保存的 checkpoint 时，Provider 从 checkpoint
//! 的 `remote_revision` 到本轮固定 HEAD 给出完整变化路径；即使上一次尝试失败，
//! 已应用的部分本地结果由状态与 mutation 账本重放覆盖。远端变化路径映射到
//! 目标前缀；本机有尚未同步的改动但远端没变的目标由本地 mutation 账本、
//! 待删除墓碑、待采用远端状态、未解决冲突和当前统计分区的实际文件识别。
//! 其余目标不再逐目标读取远端清单。
//!
//! 不能给出可信差异时调用方保留完整目标集：首次同步、强制同步、基线缺失、
//! 历史分叉或树差异取不到完整路径、对比被截断。

use std::collections::BTreeSet;

use crate::sync::full_sync::{FullSyncPlan, PlannedTarget};
use crate::sync::local_mutations::{pending_records_in, LocalMutationRecord};
use crate::sync::types::{AppDataGroup, PlannedTargetKind, SyncScope, SyncState};
use crate::sync::SyncService;

fn normalize_changed_path(path: &str) -> String {
    path.replace('\\', "/").trim_matches('/').to_string()
}

/// `projects/<id>` 的变化路径能带出远端作品 id，用于在没有完整目录发现时
/// 把新出现/被修改的远端作品纳入本轮计划。
pub(crate) fn remote_project_ids_from_changed_paths(paths: &[String]) -> Vec<String> {
    let mut ids = BTreeSet::new();
    for path in paths {
        let path = normalize_changed_path(path);
        let Some(rest) = path.strip_prefix("projects/") else {
            continue;
        };
        let project_id = rest.split('/').next().unwrap_or("");
        if crate::sync::full_sync::discovery::is_remote_project_id(project_id) {
            ids.insert(project_id.to_string());
        }
    }
    ids.into_iter().collect()
}

fn path_is_under_prefix(path: &str, prefix: &str) -> bool {
    let prefix = prefix.trim_matches('/');
    if prefix.is_empty() {
        return false;
    }
    path == prefix
        || path
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn state_has_local_work(state: &SyncState, group: Option<&AppDataGroup>) -> bool {
    let owned = |path: &str| group.is_none_or(|group| group.owns_path(path));
    state
        .tombstones
        .iter()
        .any(|tombstone| owned(&tombstone.original_path))
        || state.pending_take_remote.iter().any(|path| owned(path))
        || state.conflicted_files.iter().any(|path| owned(path))
}

fn load_state_for_target(
    planned: &PlannedTarget,
    group: Option<&AppDataGroup>,
) -> crate::Result<SyncState> {
    match group {
        Some(group) => SyncService::load_sync_state_read_only_for_group(
            &planned.target_live_root,
            group,
            None,
        ),
        None => SyncService::load_sync_state_read_only(&planned.target_live_root, None),
    }
}

fn state_file_exists(planned: &PlannedTarget, group: Option<&AppDataGroup>) -> bool {
    let relative = group
        .map(AppDataGroup::local_state_path)
        .unwrap_or_else(|| "app-meta/sync/state.local.json".to_string());
    planned.target_live_root.join(relative).exists()
}

/// 目标是否有本机尚未同步的改动，且不发起任何远端请求。
fn target_has_local_work(
    planned: &PlannedTarget,
    app_ledger: &std::collections::HashMap<String, LocalMutationRecord>,
    current_device_id: Option<&str>,
) -> crate::Result<bool> {
    match planned.target_kind {
        PlannedTargetKind::DeleteRemoteProject => return Ok(true),
        PlannedTargetKind::RestoreProject => {
            return Ok(!planned.target_live_root.exists());
        }
        PlannedTargetKind::App | PlannedTargetKind::LiveProject => {}
    }

    let group = planned.target.app_group.as_ref();
    if let Some(AppDataGroup::StatsDevice(device_id)) = group {
        if current_device_id.is_none() || current_device_id == Some(device_id.as_str()) {
            // 统计追加/日归档直接持久化，不经普通 mutation 账本；本机分区
            // 必须参与每轮比较。设备信息尚未初始化时无法区分来源，保守纳入
            // 所有统计分区而不是漏掉本机分区。
            return Ok(true);
        }
    }

    if !state_file_exists(planned, group) {
        // 首次建立本机索引（或本地状态被清理）必须扫一次。
        return Ok(true);
    }

    let state = load_state_for_target(planned, group)?;
    if state_has_local_work(&state, group) {
        return Ok(true);
    }

    let project_ledger;
    let ledger = if planned.target.scope == SyncScope::Project {
        project_ledger =
            crate::sync::local_mutations::latest_ledger(&planned.target_live_root)?;
        &project_ledger
    } else {
        app_ledger
    };
    let pending = pending_records_in(
        ledger,
        &state.confirmed_mutation_seq,
        planned.target.scope,
        group,
    )?;
    Ok(!pending.is_empty())
}

fn is_starmap_group(planned: &PlannedTarget) -> bool {
    matches!(planned.target.app_group.as_ref(), Some(AppDataGroup::Starmap(_)))
}

/// 按远端变化路径和本地待同步事实过滤目标集。
///
/// 调用方只在有完整差异路径时调用；返回 `Err` 表示本地状态/账本读取失败，
/// 调用方应保留完整计划交给原流程报告真实错误，不能把目标静默丢弃。
pub(crate) fn filter_targets_for_changed_paths(
    plan: &FullSyncPlan,
    changed_paths: &[String],
) -> crate::Result<Vec<PlannedTarget>> {
    let paths: Vec<String> = changed_paths
        .iter()
        .map(|path| normalize_changed_path(path))
        .filter(|path| !path.is_empty())
        .collect();

    let mut keep = BTreeSet::new();
    for (index, planned) in plan.targets.iter().enumerate() {
        let prefix = planned.target.remote_prefix.as_str();
        if paths
            .iter()
            .any(|path| path_is_under_prefix(path, prefix))
        {
            keep.insert(index);
        }
    }

    // 变化落在同步管理的路径命名空间（app/ 或 projects/）却对不上本轮
    // 计划里的任何目标前缀：可能是旧布局、远端新组或迁移来源。不能只同步
    // 一部分就推进 checkpoint；保守保留完整计划，让原流程处理。
    let unmatched_managed_path = paths.iter().any(|path| {
        let managed = path == "app"
            || path.starts_with("app/")
            || path == "projects"
            || path.starts_with("projects/");
        managed
            && !plan.targets.iter().any(|planned| {
                path_is_under_prefix(path, planned.target.remote_prefix.as_str())
            })
    });
    if unmatched_managed_path {
        return Ok(plan.targets.clone());
    }

    let app_ledger = crate::sync::local_mutations::latest_ledger(&plan.app_data_root)?;
    let current_device_id = crate::settings::load_device_info(&plan.app_data_root)
        .map_err(crate::Error::from)?
        .device_id;
    let current_device_id = if current_device_id.is_empty() {
        None
    } else {
        Some(current_device_id)
    };

    let mut local_affected = BTreeSet::new();
    for (index, planned) in plan.targets.iter().enumerate() {
        if keep.contains(&index) {
            continue;
        }
        if target_has_local_work(planned, &app_ledger, current_device_id.as_deref())? {
            local_affected.insert(index);
        }
    }
    keep.extend(local_affected);

    // StarmapIndex 是星图组发布/清理的依赖组；有一张星图参与时让它也在本轮
    // 参与，沿用原有 transfer guard 的等待顺序。
    let has_affected_starmap = keep.iter().any(|index| is_starmap_group(&plan.targets[*index]));
    if has_affected_starmap {
        for (index, planned) in plan.targets.iter().enumerate() {
            if matches!(planned.target.app_group, Some(AppDataGroup::StarmapIndex)) {
                keep.insert(index);
            }
        }
    }

    Ok(plan
        .targets
        .iter()
        .enumerate()
        .filter(|(index, _)| keep.contains(index))
        .map(|(_, planned)| planned.clone())
        .collect())
}

