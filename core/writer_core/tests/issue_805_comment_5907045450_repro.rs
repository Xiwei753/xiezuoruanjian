//! Issue #805 评论 5907045450 — 删除星图后 LWW SyncState.tombstones 缺失导致
//! `snapshot_local_records_read_only` 拒绝伪造 delete 并打成 recoverable_error。
//!
//! ## 修复验证（原复现测试已转为回归守卫）
//!
//! 本测试原断言 **bug 存在**（tombstone 缺失 + 同步 Err）。修复后转为断言
//! **bug 已修复**（tombstone 补齐 + 同步 Ok），作为回归守卫。
//!
//! 修复方案（评论 5907045450 第 6/7/9 部分）：
//! - 新建 `core/writer_core/src/storage/journal/starmap_delete.rs`，把 StarMap
//!   删除做成 durable transaction（plan/apply）。
//! - 提取共用 `ensure_sync_tombstones_from_facts` 到 `workspace_change.rs`。
//! - `delete_starmap` / `delete_starmap_with_changes` 改走 plan/apply，在物理
//!   删除后写 `SyncState.tombstones`。
//!
//! 验证路径：
//! 1. 创建一个星图（含 node 等对象文件）
//! 2. 模拟同步完成：把星图文件路径加入 `SyncState.known_files`
//! 3. 删除该星图（走 `delete_starmap` / `delete_starmap_with_changes`）
//! 4. 断言 `SyncState.tombstones` 包含对应星图对象文件的记录（修复证据）
//! 5. 触发同步（`build_sync_plan` → `snapshot_local_records_read_only`），
//!    断言返回 Ok（不再因 "known file missing + no tombstone" 返回 Err）

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use tempfile::TempDir;
use writer_core::starmap;
use writer_core::starmap::semantic::{StarMapNodeContent, StarMapProvenance};
use writer_core::starmap::store::StarMapStore;
use writer_core::starmap::types::{StarMapNode, StarMapNodeDefinition, StarMapNodeKind};
use writer_core::sync::types::{AppDataGroup, SyncTarget};
use writer_core::sync::{SyncService, SyncState};

// ---------------------------------------------------------------------------
// 辅助
// ---------------------------------------------------------------------------

/// 实例文件必须对应可加载的共享素材本体（Issue #1060：本体/实例分离）。
fn persist_node_definition(dir: &TempDir, node: &StarMapNode) {
    let asset_id = node.resolved_asset_id().to_string();
    let definition = StarMapNodeDefinition::from_node(asset_id.clone(), node);
    writer_core::starmap::library::create_node_asset(dir.path(), None, &asset_id, &definition)
        .unwrap();
}

/// 汇总所有同步状态文件里的 tombstone 路径。
///
/// App scope 的星图删除按数据分组写 tombstone（`app-meta/sync/...`），
/// 不再只写扁平 `state.json`；断言时取全部分组的并集。
fn collect_tombstone_paths(root: &Path) -> Vec<String> {
    let mut paths = Vec::new();
    let mut stack = vec![root.join("app-meta/sync")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&content) else {
                continue;
            };
            if let Some(tombstones) = value.get("tombstones").and_then(|v| v.as_array()) {
                paths.extend(
                    tombstones
                        .iter()
                        .filter_map(|tombstone| {
                            tombstone
                                .get("original_path")
                                .and_then(|v| v.as_str())
                                .map(str::to_string)
                        })
                        .collect::<Vec<_>>(),
                );
            }
        }
    }
    paths
}

/// 构造一个最小可用的 StarMapNode（与 starmap/store/tests/mod.rs::make_test_node 同构）。
fn make_node(id: &str, title: &str) -> StarMapNode {
    StarMapNode {
        id: id.to_string(),
        asset_id: id.to_string(),
        title: title.to_string(),
        kind: StarMapNodeKind::Concept,
        payload: None,
        content: StarMapNodeContent::Empty,
        anchors: vec![],
        portal: None,
        position: Default::default(),
        style: Default::default(),
        provenance: StarMapProvenance::default(),
        created_at: 0,
        updated_at: 0,
        definition_revision: 0,
    }
}

/// 递归收集 `dir` 下所有文件相对于 `base` 的 POSIX 相对路径。
fn walk_dir(dir: &Path, base: &Path, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_dir() {
            walk_dir(&path, base, out);
        } else {
            let rel = path.strip_prefix(base).unwrap();
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// 收集星图相关的所有同步可见文件相对于 `app_data_root` 的路径：
/// - `starmaps/{id}.meta.json`
/// - `starmaps/{id}/` 目录下所有对象文件（nodes/edges/embeds/...）
fn collect_starmap_sync_files(app_data_root: &Path, starmap_id: &str) -> Vec<String> {
    let mut files = Vec::new();
    let meta_rel = format!("starmaps/{}.meta.json", starmap_id);
    files.push(meta_rel);
    let pkg_dir = app_data_root.join("starmaps").join(starmap_id);
    if pkg_dir.exists() {
        walk_dir(&pkg_dir, app_data_root, &mut files);
    }
    let group = AppDataGroup::Starmap(starmap_id.to_string());
    files.retain(|path| SyncService::is_whitelisted_app_group_path(path, &group));
    files
}

// ---------------------------------------------------------------------------
// 验证 Issue #805 评论 5907045450 修复
// ---------------------------------------------------------------------------

/// 删除星图后 LWW SyncState.tombstones 已补齐，`snapshot_local_records_read_only`
/// 不再拒绝，`build_sync_plan` 返回 Ok。
///
/// 步骤：
/// 1. 创建星图 + node 对象文件；
/// 2. 模拟同步完成：把星图文件路径加入 `SyncState.known_files` 并保存；
/// 3. `delete_starmap` 删除星图（文件移到 trash，tombstone 补齐）；
/// 4. 断言 `SyncState.tombstones` 包含所有星图文件记录（修复证据）；
/// 5. `SyncService::build_sync_plan(App scope)` → Ok。
#[test]
fn verify_issue_805_delete_starmap_tombstone_present_sync_ok() {
    let tmp = TempDir::new().unwrap();
    let app_data_root = tmp.path().to_path_buf();
    std::fs::create_dir_all(app_data_root.join("projects")).unwrap();

    // ── 1. 创建星图（含 node 对象文件） ──
    let meta = starmap::create_starmap(&app_data_root, "测试星图", "验证 #805 修复", None).unwrap();
    let starmap_id = meta.starmap_id.clone();

    let mut store = StarMapStore::new(&app_data_root, &starmap_id);
    let node = make_node("n1", "节点1");
    persist_node_definition(&tmp, &node);
    store.upsert_node(node);
    store.flush().unwrap();
    let graph_rel = format!("starmaps/{starmap_id}/graph.json");
    assert!(app_data_root.join(&graph_rel).is_file());
    let target = SyncTarget::app_data_group(AppDataGroup::Starmap(starmap_id.clone()));

    // 收集星图相关文件相对路径（meta + 对象文件）。
    let starmap_files = collect_starmap_sync_files(&app_data_root, &starmap_id);
    assert!(!starmap_files.is_empty(), "前置：应至少有 meta 文件");
    // 确认对象文件确实落盘（含 node）。
    let has_node_file = starmap_files.iter().any(|p| p.contains("/nodes/"));
    assert!(
        has_node_file,
        "前置：应存在 node 对象文件，实际文件: {:?}",
        starmap_files
    );

    // ── 2. 模拟同步完成：把星图文件路径加入 SyncState.known_files ──
    //    known_files 记录上次同步后的共识哈希；这是同步成功的正常基线状态。
    let mut state = SyncState {
        device_id: "test-device-805".to_string(),
        ..Default::default()
    };
    for rel in &starmap_files {
        state
            .known_files
            .insert(rel.clone(), "dummyhash000000000000000000000000".to_string());
        state.known_files_updated_at.insert(rel.clone(), 1000);
    }
    SyncService::save_sync_state_for_target(&app_data_root, &target, &state).unwrap();

    // ── 3. 删除星图（走 WriterCoreApi::delete_starmap 完整事务） ──
    //   starmap_delete 的 plan/apply 已收窄为 pub(crate)，外部通过
    // WriterCoreApi::delete_starmap 走完整 durable journal 事务
    //（plan + save_pending + apply + tombstone + history）。
    // 先确保 workspace git repo 存在，使 history 能成功记录。
    let layout = writer_core::storage::git_repo_layout::GitRepoLayout::new(app_data_root.clone());
    writer_core::storage::workspace_git::ensure_workspace_repo(&layout).unwrap();
    let projects_root = app_data_root.join("projects");
    let api = writer_core::api::WriterCoreApi::new(&app_data_root, &projects_root);
    api.delete_starmap(&starmap_id).unwrap();
    assert!(!app_data_root.join(&graph_rel).exists());

    // 确认星图文件已从磁盘删除（移到 trash，原路径不存在）。
    for rel in &starmap_files {
        let full = app_data_root.join(rel);
        assert!(
            !full.exists(),
            "前置：删除星图后 {} 应不存在（已移到 trash）",
            rel
        );
    }

    // ── 4. 断言 SyncState.tombstones 包含所有星图文件记录（修复证据） ──
    //    修复前这里缺失（bug 根因）。修复后 plan/apply 事务补齐 tombstone。
    let tombstone_paths = collect_tombstone_paths(&app_data_root);
    assert!(!tombstone_paths.contains(&graph_rel));
    let missing_tombstones: Vec<_> = starmap_files
        .iter()
        .filter(|rel| !tombstone_paths.iter().any(|path| path == *rel))
        .collect();
    assert!(
        missing_tombstones.is_empty(),
        "验证 #805 修复：删除星图后 SyncState.tombstones 应包含所有星图文件记录，\
         但仍缺失: {:?}\n\
         starmap_files: {:?}\n\
         tombstones: {:?}",
        missing_tombstones,
        starmap_files,
        tombstone_paths
    );

    // ── 5. 触发同步（build_sync_plan → snapshot_local_records_read_only） ──
    //    星图在 App scope 下同步（is_app_whitelisted_path 包含 starmaps/）。
    //    修复前：因 "known file missing + no SyncState tombstone" 返回 Err。
    //    修复后：tombstone 已补齐，返回 Ok。
    let plan = SyncService::build_sync_plan_for_target(&app_data_root, &target).unwrap();
    assert!(starmap_files
        .iter()
        .all(|path| plan.files_to_delete_remote.contains(path)));
    assert!(!plan.files_to_delete_remote.contains(&graph_rel));

    // 保留 tmp 防止提前清理。
    drop(tmp);
}

/// 单独验证：`delete_starmap_with_changes` 路径同样补齐 tombstone 且同步 Ok
/// （issue 描述提到 delete_starmap / delete_starmap_with_changes 两条路径都受影响）。
#[test]
fn verify_issue_805_delete_starmap_with_changes_tombstone_present_sync_ok() {
    let tmp = TempDir::new().unwrap();
    let app_data_root = tmp.path().to_path_buf();
    std::fs::create_dir_all(app_data_root.join("projects")).unwrap();

    let meta = starmap::create_starmap(&app_data_root, "测试星图2", "验证 #805 with_changes", None)
        .unwrap();
    let starmap_id = meta.starmap_id.clone();

    let mut store = StarMapStore::new(&app_data_root, &starmap_id);
    let node = make_node("n2", "节点2");
    persist_node_definition(&tmp, &node);
    store.upsert_node(node);
    store.flush().unwrap();
    let target = SyncTarget::app_data_group(AppDataGroup::Starmap(starmap_id.clone()));

    let starmap_files = collect_starmap_sync_files(&app_data_root, &starmap_id);
    assert!(!starmap_files.is_empty());

    // 模拟同步基线。
    let mut state = SyncState {
        device_id: "test-device-805b".to_string(),
        ..Default::default()
    };
    for rel in &starmap_files {
        state
            .known_files
            .insert(rel.clone(), "dummyhash000000000000000000000000".to_string());
        state.known_files_updated_at.insert(rel.clone(), 1000);
    }
    SyncService::save_sync_state_for_target(&app_data_root, &target, &state).unwrap();

    // 走 WriterCoreApi::delete_starmap 路径（完整 durable journal 事务）。
    //   starmap::delete_starmap_with_changes 已收窄为 pub(crate)，
    // starmap_delete 的 plan/apply 已收窄为 pub(crate)，外部统一通过
    // WriterCoreApi::delete_starmap 走完整事务。
    // 先确保 workspace git repo 存在，使 history 能成功记录。
    let layout = writer_core::storage::git_repo_layout::GitRepoLayout::new(app_data_root.clone());
    writer_core::storage::workspace_git::ensure_workspace_repo(&layout).unwrap();
    let projects_root = app_data_root.join("projects");
    let api = writer_core::api::WriterCoreApi::new(&app_data_root, &projects_root);
    api.delete_starmap(&starmap_id).unwrap();

    // tombstone 应全部补齐。
    let tombstone_paths = collect_tombstone_paths(&app_data_root);
    let missing: Vec<_> = starmap_files
        .iter()
        .filter(|rel| !tombstone_paths.iter().any(|path| path == *rel))
        .collect();
    assert!(
        missing.is_empty(),
        "验证 #805 修复（with_changes）：tombstone 应全部补齐，仍缺失: {:?}\n\
         tombstones: {:?}",
        missing,
        tombstone_paths
    );

    // 同步应成功。
    let plan_result = SyncService::build_sync_plan_for_target(&app_data_root, &target);
    assert!(
        plan_result.is_ok(),
        "验证 #805 修复（with_changes）：build_sync_plan 应返回 Ok，\
         实际 Err: {:?}",
        plan_result.err()
    );

    drop(tmp);
}
