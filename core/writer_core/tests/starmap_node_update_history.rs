#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use writer_core::api::WriterCoreApi;
use writer_core::api::types::{StarMapNodeDto, StarMapNodeKindDto, StarMapPointDto};
use writer_core::storage::git_repo_layout::{GitRepoLayout, open_repo};
use writer_core::storage::{ensure_workspace_repo, git_runtime};

#[test]
fn node_move_and_shared_rename_each_leave_one_complete_history_entry() {
    git_runtime::ensure_initialized().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let projects = root.join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    let layout = GitRepoLayout::new(root.to_path_buf());
    ensure_workspace_repo(&layout).unwrap();
    let api = WriterCoreApi::new(root, &projects);
    let host = api.create_starmap("图 A", "", None).unwrap().starmap_id;
    let other = api.create_starmap("图 B", "", None).unwrap().starmap_id;
    let node = api
        .add_starmap_node(
            &host,
            StarMapNodeDto {
                id: "n_history".into(),
                asset_id: "n_history".into(),
                title: "起始标题".into(),
                kind: StarMapNodeKindDto::Note,
                payload: None,
                content: Default::default(),
                anchors: vec![],
                portal: None,
                position: StarMapPointDto { x: 0.0, y: 0.0 },
                style: Default::default(),
                provenance: Default::default(),
                created_at: 0,
                updated_at: 0,
                definition_revision: 0,
            },
            0.0,
            0.0,
        )
        .unwrap();
    let reference = api
        .add_starmap_node_reference(&other, &node.asset_id, 5.0, 6.0)
        .unwrap();
    let repo = open_repo(&layout).unwrap();
    let head = || repo.head().unwrap().peel_to_commit().unwrap();
    let check_history = |before: git2::Oid, directory: &Path, file: &str| {
        let after = head();
        assert_eq!(after.parent_id(0).unwrap(), before);
        assert_eq!(after.message().unwrap().trim(), "update_starmap_node");
        let old_tree = repo.find_commit(before).unwrap().tree().unwrap();
        let updated_tree = after.tree().unwrap();
        let diff = repo
            .diff_tree_to_tree(Some(&old_tree), Some(&updated_tree), None)
            .unwrap();
        assert!(
            diff.deltas().any(|delta| {
                delta.new_file().path().is_some_and(|path| {
                    path.starts_with(directory) && path.file_name().is_some_and(|name| name == file)
                })
            }),
            "missing committed change to {file}"
        );
    };

    let before_move = head().id();
    let moved = api
        .update_starmap_node_expected(
            &host,
            &node.id,
            serde_json::from_value(serde_json::json!({"position": {"x": 12.0, "y": 21.0}}))
                .unwrap(),
            Some(node.updated_at),
        )
        .unwrap();
    check_history(
        before_move,
        Path::new(&format!("starmaps/{host}/nodes")),
        &format!("{}.json", node.id),
    );
    let before_rename = head().id();
    api.update_starmap_node_expected(
        &host,
        &node.id,
        serde_json::from_value(serde_json::json!({"title": "共享新标题"})).unwrap(),
        Some(moved.updated_at),
    )
    .unwrap();
    check_history(
        before_rename,
        Path::new("starmaps/library/nodes"),
        &format!("{}.json", node.asset_id),
    );

    let before_conflict = head().id();
    let conflict = api.update_starmap_node_expected(
        &host,
        &node.id,
        serde_json::from_value(serde_json::json!({"position": {"x": 99.0, "y": 99.0}})).unwrap(),
        Some(0),
    );
    assert!(matches!(
        conflict,
        Err(writer_core::api::WriterError::Conflict(_))
    ));
    assert_eq!(head().id(), before_conflict);

    let reopen = WriterCoreApi::new(root, &projects);
    let host_graph = reopen.get_starmap_graph(&host).unwrap();
    let stored = host_graph.nodes.iter().find(|n| n.id == node.id).unwrap();
    assert_eq!(stored.position, StarMapPointDto { x: 12.0, y: 21.0 });
    assert_eq!(stored.title, "共享新标题");
    let other_graph = reopen.get_starmap_graph(&other).unwrap();
    let stored_reference = other_graph
        .nodes
        .iter()
        .find(|n| n.id == reference.id)
        .unwrap();
    assert_eq!(
        stored_reference.position,
        StarMapPointDto { x: 5.0, y: 6.0 }
    );
    assert_eq!(stored_reference.title, "共享新标题");
}
