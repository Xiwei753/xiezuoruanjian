#![allow(clippy::doc_lazy_continuation)]
#![allow(dead_code)] // 集成测试常量按用例裁剪后可能未用。
#![allow(clippy::unwrap_used)]

use std::{sync::mpsc, time::Duration};

use sujian_linux_qt::starmap_bridge::create_starmap_node;
use sujian_linux_qt::starmap_view::preview_cache::{
    service, PreviewContext, PreviewEvent, PreviewNodeLayout,
};
use writer_core::api::{types::StarMapGraphDto, WriterCoreApi};
use writer_core::storage::{ensure_workspace_repo, git_repo_layout::GitRepoLayout, git_runtime};

#[test]
fn ancestor_edge_projects_only_into_the_exact_matching_child_occurrence() {
    use serde_json::{json, Value};
    use sujian_linux_qt::starmap_bridge::{
        create_starmap_edge_with_paths, create_starmap_embed, project_ancestor_starmap_edges,
        starmap_cover_counts,
    };

    git_runtime::ensure_initialized().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let projects = temp.path().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    let layout = GitRepoLayout::new(temp.path().to_path_buf());
    ensure_workspace_repo(&layout).unwrap();
    let api = WriterCoreApi::new(temp.path(), &projects);
    let parent = api.create_starmap("Parent", "", None).unwrap().starmap_id;
    let child = api.create_starmap("Child", "", None).unwrap().starmap_id;
    let object_id = |raw: String, key: &str| {
        serde_json::from_str::<Value>(&raw).unwrap()["data"][key]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let first = object_id(
        create_starmap_embed(&api, &parent, &child, "First", 0.0, 0.0),
        "instanceId",
    );
    let second = object_id(
        create_starmap_embed(&api, &parent, &child, "Second", 450.0, 0.0),
        "instanceId",
    );
    let a = object_id(
        create_starmap_node(&api, &child, "First node", "note", 0.0, 50.0),
        "id",
    );
    let b = object_id(
        create_starmap_node(&api, &child, "Second node", "note", 700.0, 440.0),
        "id",
    );
    let seg = |id: &str| json!({"type":"enterEmbed", "instanceId":id});
    let path = |instance: &str, node: &str| {
        json!({
            "starmapId": parent, "segments":[seg(instance)], "target":{"type":"node", "nodeId":node}
        })
        .to_string()
    };
    let edge = object_id(
        create_starmap_edge_with_paths(
            &api,
            &parent,
            &path(&first, &a),
            &path(&first, &b),
            "relatedTo",
            "Legacy relation",
        ),
        "id",
    );
    let cross = object_id(
        create_starmap_edge_with_paths(
            &api,
            &parent,
            &path(&first, &a),
            &path(&second, &b),
            "relatedTo",
            "Cross occurrence",
        ),
        "id",
    );
    let read = |instance: &str| {
        serde_json::from_str::<Value>(&project_ancestor_starmap_edges(
            &api,
            &parent,
            &json!([seg(instance)]).to_string(),
        ))
        .unwrap()
    };

    let projected = read(&first);
    assert_eq!(projected["success"], true, "{projected}");
    assert_eq!(projected["data"]["ancestors"], json!([parent]));
    let edges = projected["data"]["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 1, "{edges:?}");
    assert_eq!(edges[0]["id"], edge);
    assert_eq!(edges[0]["from"]["starmapId"], child);
    assert_eq!(edges[0]["from"]["segments"], json!([]));
    assert_eq!(edges[0]["to"]["target"]["nodeId"], b);
    assert_eq!(read(&second)["data"]["edges"], json!([]));
    assert!(api.get_starmap_graph(&child).unwrap().edges.is_empty());
    let parent_edges = api.get_starmap_graph(&parent).unwrap().edges;
    assert_eq!(parent_edges.len(), 2);
    assert!(parent_edges.iter().any(|e| e.id == cross));

    // Cover counts follow embedded documents, not the deliberately lean root metadata.
    // Reusing one child through two entrances never doubles its stored contents.
    let cold = WriterCoreApi::new(temp.path(), &projects);
    for reader in [&api, &cold] {
        let cover: Value = serde_json::from_str(&starmap_cover_counts(reader, &parent)).unwrap();
        assert_eq!(
            cover["data"],
            json!({"nodeCount": 2, "edgeCount": 2, "linkCount": 0}),
            "{cover}"
        );
    }
}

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
