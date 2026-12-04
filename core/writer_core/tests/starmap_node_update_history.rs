#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use writer_core::api::WriterCoreApi;
use writer_core::api::types::{StarMapNodeDto, StarMapNodeKindDto, StarMapPointDto};
use writer_core::storage::git_repo_layout::{GitRepoLayout, open_repo};
use writer_core::storage::{ensure_workspace_repo, git_runtime};

#[test]
fn root_and_embed_renames_request_a_directory_refresh() {
    git_runtime::ensure_initialized().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let projects = root.join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    ensure_workspace_repo(&GitRepoLayout::new(root.to_path_buf())).unwrap();
    let api = WriterCoreApi::new(root, &projects);
    let host = api.create_starmap("Root", "", None).unwrap().starmap_id;
    let child = api.create_starmap("Child", "", None).unwrap().starmap_id;
    let embed = api
        .embed_existing_starmap(&host, &child, StarMapPointDto { x: 0.0, y: 0.0 })
        .unwrap();
    let offset = api.workspace_changes_since(0).unwrap().next_offset;

    api.rename_starmap(&host, "New root").unwrap();
    api.update_starmap_embed(
        &host,
        &embed.instance_id,
        serde_json::from_value(serde_json::json!({"label": "New entry"})).unwrap(),
    )
    .unwrap();

    let events = api.workspace_changes_since(offset).unwrap().events;
    let directory_events: Vec<_> = events
        .into_iter()
        .filter(|event| event.kind == "starmapStructure")
        .map(|event| (event.starmap_id, event.object_id))
        .collect();
    assert_eq!(
        directory_events,
        vec![(host.clone(), host.clone()), (host, embed.instance_id)]
    );
}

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

    let event_offset = || api.workspace_changes_since(0).unwrap().next_offset;
    let directory_events = |offset| {
        api.workspace_changes_since(offset)
            .unwrap()
            .events
            .into_iter()
            .filter(|event| event.kind == "starmapStructure")
            .collect::<Vec<_>>()
    };
    let before_move = head().id();
    let offset = event_offset();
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
    assert!(directory_events(offset).is_empty());
    let before_rename = head().id();
    let offset = event_offset();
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
    let events = directory_events(offset);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].starmap_id, host);
    assert_eq!(events[0].object_id, node.id);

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
