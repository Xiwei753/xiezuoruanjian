//! API 子嵌入只使用来源事务。Git 投影失败保留同一清单，启动后自动补记。

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use tempfile::TempDir;
use writer_core::api::bootstrap::bootstrap_workspace;
use writer_core::api::types::{
    CreateStarMapChildEmbedResultDto, StarMapEmbedPatchDto, StarMapPointDto,
};
use writer_core::api::WriterCoreApi;
use writer_core::storage::git_repo_layout::GitRepoLayout;
use writer_core::storage::{
    ensure_workspace_repo, git_runtime, list_workspace_history, open_workspace_repo,
};

// ---------------------------------------------------------------------------
// 辅助函数
// ---------------------------------------------------------------------------

/// 构造测试用 `WriterCoreApi` 实例，但**不**初始化 workspace git 仓库。
///
/// 没有 `.git` 目录时 `record_workspace_change_set_history` 返回 Err，
/// `create_starmap_child_embed` 应返回 `pending: true` 且 journal 保留在磁盘。
fn make_api_without_git() -> (TempDir, WriterCoreApi) {
    git_runtime::ensure_initialized().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let app_data_root = tmp.path().to_path_buf();
    let projects_root = app_data_root.join("projects");
    std::fs::create_dir_all(&projects_root).unwrap();
    // 故意不调 ensure_workspace_repo，app_data_root 下没有 .git 目录。
    let api = WriterCoreApi::new(&app_data_root, &projects_root);
    (tmp, api)
}

/// 构造测试用 `WriterCoreApi` 实例，并在 `app_data_root` 下初始化 workspace git 仓库。
fn make_api_with_git() -> (TempDir, WriterCoreApi) {
    git_runtime::ensure_initialized().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let app_data_root = tmp.path().to_path_buf();
    let projects_root = app_data_root.join("projects");
    std::fs::create_dir_all(&projects_root).unwrap();
    let layout = GitRepoLayout::new(app_data_root.clone());
    ensure_workspace_repo(&layout).unwrap();
    let api = WriterCoreApi::new(&app_data_root, &projects_root);
    (tmp, api)
}

/// 构造一个有效的星图节点位置。
fn sample_position() -> StarMapPointDto {
    StarMapPointDto { x: 100.0, y: 60.0 }
}

fn child_embed_manifests(root: &std::path::Path) -> Vec<PathBuf> {
    let dir = root.join("app-meta/transactions/contributions");
    if !dir.exists() {
        return Vec::new();
    }
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path().join("manifest.json"))
        .filter(|path| {
            let content = std::fs::read_to_string(path).unwrap();
            let manifest: serde_json::Value = serde_json::from_str(&content).unwrap();
            !manifest["child_embed_history"].is_null()
        })
        .collect()
}

fn assert_no_legacy_child_journal(root: &std::path::Path) {
    assert!(!root.join("app-meta/child-embed-journals").exists());
}

/// 在 `starmaps/{host}/embeds/` 下定位指定 embed 实例的真实文件，
/// 返回相对 workspace 根目录的路径（用于校验补记 commit 的 tree）。
fn find_embed_file_rel(
    app_data_root: &std::path::Path,
    host_starmap_id: &str,
    embed_instance_id: &str,
) -> PathBuf {
    let file_name = format!("{}.json", embed_instance_id);
    let embeds_dir = app_data_root
        .join("starmaps")
        .join(host_starmap_id)
        .join("embeds");
    let mut stack = vec![embeds_dir.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path
                .file_name()
                .map(|n| n == file_name.as_str())
                .unwrap_or(false)
            {
                return path
                    .strip_prefix(app_data_root)
                    .map(std::path::Path::to_path_buf)
                    .unwrap_or(path);
            }
        }
    }
    panic!(
        "未找到 embed 文件 {}/{}（create 成功后应已 flush 到磁盘）",
        embeds_dir.display(),
        file_name,
    );
}

#[test]
fn successful_history_leaves_no_pending_manifest() {
    let (tmp, api) = make_api_with_git();
    let host = api.create_starmap("宿主星图", "", None).unwrap();
    let result = api
        .create_starmap_child_embed(&host.starmap_id, "子星图", sample_position())
        .unwrap();

    assert!(!result.pending);
    assert_no_legacy_child_journal(tmp.path());
    assert!(child_embed_manifests(tmp.path()).is_empty());
}
#[test]
fn bootstrap_workspace_recovers_pending_child_embed_into_real_history() {
    let (tmp, api) = make_api_without_git();
    let app_data_root = tmp.path();

    // 先创建宿主星图，再在无 Git 环境创建 child：pending=true，journal 留盘。
    let host = api
        .create_starmap("宿主星图", "bootstrap 闭环宿主", None)
        .unwrap();
    let result: CreateStarMapChildEmbedResultDto = api
        .create_starmap_child_embed(&host.starmap_id, "子星图", sample_position())
        .unwrap();
    assert!(
        result.pending,
        "无 Git 环境创建 child 应返回 pending=true (embed_instance_id={})",
        result.embed.instance_id,
    );
    assert_no_legacy_child_journal(app_data_root);
    let manifests = child_embed_manifests(app_data_root);
    assert_eq!(manifests.len(), 1);
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&manifests[0]).unwrap()).unwrap();
    assert_eq!(manifest["phase"], "committed");
    let embed_path =
        find_embed_file_rel(app_data_root, &host.starmap_id, &result.embed.instance_id);
    let expected_paths = [
        PathBuf::from("starmaps/index.json"),
        PathBuf::from("starmaps").join(format!("{}.meta.json", result.starmap.starmap_id)),
        PathBuf::from("starmaps")
            .join(&host.starmap_id)
            .join("graph.json"),
        embed_path.clone(),
    ];
    let mutations = manifest["mutations"].as_array().unwrap();
    for rel in &expected_paths {
        let rel = rel.to_string_lossy().replace('\\', "/");
        assert_eq!(
            mutations
                .iter()
                .filter(|fact| fact["path"] == rel && fact["op"] == "upsert")
                .count(),
            1,
            "子嵌入应只记录一条 {rel} 的同步变更事实",
        );
    }
    let library_entry_path = mutations
        .iter()
        .filter_map(|fact| fact["path"].as_str())
        .find(|path| path.starts_with("starmaps/library/entries/"))
        .map(PathBuf::from)
        .unwrap();

    let edited_label = "Git 恢复前已编辑的标签";
    api.update_starmap_embed(
        &host.starmap_id,
        &result.embed.instance_id,
        StarMapEmbedPatchDto {
            label: Some(Some(edited_label.to_string())),
            position: None,
            host_path: None,
            trajectory: Vec::new(),
        },
    )
    .unwrap();

    let layout = bootstrap_workspace(app_data_root).unwrap();
    assert_no_legacy_child_journal(app_data_root);
    assert!(child_embed_manifests(app_data_root).is_empty());

    let repo = open_workspace_repo(&layout).unwrap();
    let restored_head = repo.head().unwrap().target().unwrap();
    bootstrap_workspace(app_data_root).unwrap();
    assert_eq!(repo.head().unwrap().target(), Some(restored_head));

    // 本地 Git history 真的记下了 recovery commit。
    let history = list_workspace_history(&layout, 10).unwrap();
    assert!(
        history
            .iter()
            .any(|commit| commit.message == "recover_starmap_child_embed"),
        "history 应包含子嵌入补记 commit，实际 {:?}",
        history
            .iter()
            .map(|commit| commit.message.as_str())
            .collect::<Vec<_>>(),
    );

    // change-set 中的真实文件路径真的进入 commit tree。
    let head_tree = repo.head().unwrap().peel_to_tree().unwrap();
    for rel in expected_paths
        .iter()
        .chain(std::iter::once(&library_entry_path))
    {
        assert!(
            head_tree.get_path(rel).is_ok(),
            "补记 commit tree 应包含 {}",
            rel.display(),
        );
    }
    let embed_blob = repo
        .find_blob(head_tree.get_path(&embed_path).unwrap().id())
        .unwrap();
    let embed_json: serde_json::Value = serde_json::from_slice(embed_blob.content()).unwrap();
    assert_eq!(embed_json["label"], edited_label);
}
