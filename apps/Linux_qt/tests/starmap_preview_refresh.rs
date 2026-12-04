#![allow(clippy::unwrap_used)]

use std::{sync::mpsc, time::Duration};

use sujian_linux_qt::starmap_bridge::create_starmap_node;
use sujian_linux_qt::starmap_view::preview_cache::{
    service, PreviewContext, PreviewEvent, PreviewNodeLayout,
};
use writer_core::api::{types::StarMapGraphDto, WriterCoreApi};
use writer_core::storage::{ensure_workspace_repo, git_repo_layout::GitRepoLayout, git_runtime};

#[test]
fn invalidation_reloads_a_graph_changed_by_another_core_instance() {
    git_runtime::ensure_initialized().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let projects = temp.path().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    let layout = GitRepoLayout::new(temp.path().to_path_buf());
    ensure_workspace_repo(&layout).unwrap();

    let context = PreviewContext::new(
        temp.path().to_str().unwrap(),
        projects.to_str().unwrap(),
        &layout,
    );
    let editor = WriterCoreApi::new(temp.path(), &projects);
    let id = editor
        .create_starmap("Preview", "", None)
        .unwrap()
        .starmap_id;
    let created = create_starmap_node(&editor, &id, "Node", "Note", 120.0, 260.0);
    let node_id = serde_json::from_str::<serde_json::Value>(&created).unwrap()["data"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let fetch = |request_id| {
        let (tx, rx) = mpsc::channel();
        service().request_graph(
            request_id,
            context.clone(),
            id.clone(),
            Box::new(move |event| tx.send(event).unwrap()),
        );
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            PreviewEvent::GraphReady {
                graph_json,
                graph_revision,
                ..
            } => (
                serde_json::from_str::<StarMapGraphDto>(&graph_json).unwrap(),
                graph_revision,
            ),
            _ => panic!("expected geometry input for a new snapshot"),
        }
    };

    let (before, before_revision) = fetch(1);
    assert_eq!(before.nodes[0].position.x, 120.0);
    editor
        .update_starmap_node(
            &id,
            &node_id,
            serde_json::from_value(serde_json::json!({
                "position": {"x": 1450.0, "y": 322.0}
            }))
            .unwrap(),
        )
        .unwrap();
    assert!(service().invalidate(&context, &id, 0, "test-graph-move"));

    let (after, after_revision) = fetch(2);
    assert_ne!(after_revision, before_revision);
    assert!(after.package_revision > before.package_revision);
    assert_eq!(after.nodes[0].position.x, 1450.0);

    let snapshot_json =
        |rx: mpsc::Receiver<PreviewEvent>| match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            PreviewEvent::Ready { snapshot_json, .. } => snapshot_json,
            _ => panic!("expected a ready preview snapshot"),
        };
    let finish = |width| {
        let (tx, rx) = mpsc::channel();
        service().finalize(
            2,
            context.clone(),
            id.clone(),
            after_revision.clone(),
            vec![PreviewNodeLayout {
                id: node_id.clone(),
                width,
                height: 64.0,
            }],
            Box::new(move |event| tx.send(event).unwrap()),
        );
        snapshot_json(rx)
    };
    assert_ne!(finish(220.0), finish(260.0));
    let (tx, rx) = mpsc::channel();
    service().request_graph(
        3,
        context,
        id,
        Box::new(move |event| tx.send(event).unwrap()),
    );
    let snapshot: serde_json::Value = serde_json::from_str(&snapshot_json(rx)).unwrap();
    let node = &snapshot["nodes"][0];
    assert_eq!(node["x"].as_f64(), Some(1450.0));
    assert_eq!(node["width"].as_f64(), Some(260.0));
    assert!(node.get("title").is_none() && node.get("body").is_none());
}
