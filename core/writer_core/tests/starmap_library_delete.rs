#![allow(clippy::unwrap_used, clippy::expect_used)] // 测试/基准夹具允许直接解包。
use std::fs;
use std::path::Path;

use writer_core::api::WriterCoreApi;
use writer_core::starmap::library;
use writer_core::starmap::types::{StarMapAssetRef, StarMapLibraryEntry, StarMapLibraryIndex};

const TARGET: &str = r#"{"kind":"node","assetId":"target"}"#;
const NODE: &str = "starmaps/library/nodes/07/target.json";
const ENTRIES: &str = "starmaps/library/entries";
const FOLDERS: &str = "starmaps/library/folders";
const INDEX: &str = "starmaps/library/index.json";

fn setup(root: &Path, unrelated: usize) -> WriterCoreApi {
    let projects = root.join("projects");
    for path in [
        projects.as_path(),
        &root.join(ENTRIES),
        &root.join(FOLDERS),
        root.join(NODE).parent().unwrap(),
    ] {
        fs::create_dir_all(path).unwrap();
    }
    fs::write(root.join(NODE), "definition fixture").unwrap();
    for (entry, target) in [("first", "target"), ("second", "target")]
        .into_iter()
        .map(|(e, t)| (e.to_string(), t.to_string()))
        .chain((0..unrelated).map(|i| (format!("keep{i}"), format!("other{i}"))))
    {
        let value = serde_json::json!({
            "entryId": entry,
            "scope": { "kind": "global" },
            "target": StarMapAssetRef::node(target)
        });
        fs::write(
            root.join(ENTRIES).join(format!("{entry}.json")),
            value.to_string(),
        )
        .unwrap();
    }
    for i in 0..unrelated {
        let value = serde_json::json!({
            "folderId": format!("folder{i}"),
            "scope": { "kind": "global" },
            "name": format!("Synthetic folder {i}")
        });
        fs::write(
            root.join(FOLDERS).join(format!("folder{i}.json")),
            value.to_string(),
        )
        .unwrap();
    }
    library::save_library_index(root, &library::load_library_index(root).unwrap()).unwrap();
    WriterCoreApi::new(root, &projects)
}

#[test]
fn deletes_only_selected_asset_and_all_its_live_entries() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let unrelated = std::env::var("SUJIAN_SYNTHETIC_MATERIAL_COUNT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(24);
    let api = setup(root, unrelated);
    let folder = root.join(FOLDERS).join("folder0.json");
    let keep = root.join(ENTRIES).join("keep0.json");
    let before = (fs::read(&keep).unwrap(), fs::read(&folder).unwrap());
    let start = std::time::Instant::now();
    assert_eq!(
        api.list_starmap_asset_references_json(TARGET).unwrap(),
        "[]"
    );
    let preflight = start.elapsed();
    let start = std::time::Instant::now();
    assert!(api.delete_starmap_library_asset_json(TARGET).unwrap());
    let delete = start.elapsed();
    if std::env::var_os("SUJIAN_SYNTHETIC_MATERIAL_COUNT").is_some() {
        eprintln!("unrelated={unrelated} preflight={preflight:?} delete={delete:?}");
    }
    assert!(!root.join(NODE).exists());
    for name in ["first", "second"] {
        let content = fs::read(root.join(ENTRIES).join(format!("{name}.json"))).unwrap();
        let deleted: StarMapLibraryEntry = serde_json::from_slice(&content).unwrap();
        assert!(deleted.deleted_at.is_some(), "{name} requires a tombstone");
    }
    assert_eq!(fs::read(keep).unwrap(), before.0);
    assert_eq!(fs::read(folder).unwrap(), before.1);
    let cached: StarMapLibraryIndex =
        serde_json::from_slice(&fs::read(root.join(INDEX)).unwrap()).unwrap();
    assert_eq!(cached.entries.len(), unrelated);
    assert_eq!(cached.folders.len(), unrelated);
}

#[test]
fn failed_cache_write_rolls_back_asset_and_entries() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let api = setup(root, 2);
    let protected_paths = [
        root.join(NODE),
        root.join(ENTRIES).join("first.json"),
        root.join(ENTRIES).join("second.json"),
        root.join(ENTRIES).join("keep0.json"),
        root.join(FOLDERS).join("folder0.json"),
    ];
    let before: Vec<_> = protected_paths
        .iter()
        .map(|path| fs::read(path).unwrap())
        .collect();

    // Saving the derived cache fails only after deleting the definition and writing
    // both tombstones, so this exercises rollback of the now file-scoped snapshots.
    fs::remove_file(root.join(INDEX)).unwrap();
    fs::create_dir(root.join(INDEX)).unwrap();
    assert!(api.delete_starmap_library_asset_json(TARGET).is_err());
    assert!(root.join(INDEX).is_dir());
    for (path, expected) in protected_paths.iter().zip(before) {
        assert_eq!(fs::read(path).unwrap(), expected, "rollback of {path:?}");
    }
}

#[test]
fn empty_preflight_does_not_authorize_deleting_newly_synced_instance() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let api = setup(root, 2);
    assert_eq!(
        api.list_starmap_asset_references_json(TARGET).unwrap(),
        "[]"
    );
    let nodes = root.join("starmaps/host/nodes");
    fs::create_dir_all(&nodes).unwrap();
    let instance = serde_json::json!({
        "instanceId": "new_instance",
        "assetId": "target",
        "starmapId": "host",
        "position": { "x": 0.0, "y": 0.0 }
    });
    fs::write(nodes.join("new_instance.json"), instance.to_string()).unwrap();
    let err = api.delete_starmap_library_asset_json(TARGET).unwrap_err();
    assert!(err.to_string().contains("still referenced"));
    assert!(root.join(NODE).is_file());
    let index = library::load_library_index(root).unwrap();
    assert_eq!(index.entries.len(), 4);
}

#[test]
fn legacy_library_is_migrated_before_deleting_asset_entries() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let api = setup(root, 2);
    fs::remove_dir_all(root.join(ENTRIES)).unwrap();
    fs::remove_dir_all(root.join(FOLDERS)).unwrap();
    assert!(api.delete_starmap_library_asset_json(TARGET).unwrap());
    assert!(!root.join(NODE).exists());
    assert_eq!(library::load_library_index(root).unwrap().entries.len(), 2);
    assert!(root.join(FOLDERS).join("folder0.json").is_file());
    let tombstone: StarMapLibraryEntry =
        serde_json::from_slice(&fs::read(root.join(ENTRIES).join("first.json")).unwrap()).unwrap();
    assert!(tombstone.deleted_at.is_some());
}

fn node_file(root: &Path, asset_id: &str) -> std::path::PathBuf {
    let bucket = asset_id.as_bytes()[0] >> 4;
    root.join(format!(
        "starmaps/library/nodes/{bucket:02x}/{asset_id}.json"
    ))
}

#[test]
fn batch_deletes_unused_and_keeps_new_and_pending_references() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let api = setup(root, 4);
    for id in ["other0", "other1", "other2", "other3"] {
        let path = node_file(root, id);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "definition fixture").unwrap();
    }

    // A recorded instance awaiting persistence and a synced instance absent from
    // the cached index must both prevent deleting the shared definition.
    library::record_node_reference(root, "pending_host", None, "pending_instance", "other0")
        .unwrap();
    let nodes = root.join("starmaps/host/nodes");
    fs::create_dir_all(&nodes).unwrap();
    fs::write(
        nodes.join("synced.json"),
        r#"{"instanceId":"synced","assetId":"target","starmapId":"host","position":{"x":0,"y":0}}"#,
    )
    .unwrap();

    let ids = ["other1", "target", "other2", "other0", "other1"].map(str::to_owned);
    assert_eq!(
        api.delete_starmap_node_assets(&ids).unwrap(),
        [0, 1, 0, 1, 0]
    );
    for id in ["target", "other0", "other3"] {
        assert!(node_file(root, id).is_file(), "{id}");
    }
    for (id, entry) in [("other1", "keep1"), ("other2", "keep2")] {
        assert!(!node_file(root, id).exists(), "{id}");
        let entry: StarMapLibraryEntry = serde_json::from_slice(
            &fs::read(root.join(ENTRIES).join(format!("{entry}.json"))).unwrap(),
        )
        .unwrap();
        assert!(entry.deleted_at.is_some());
    }
}

#[test]
fn failed_definition_delete_rolls_back_entire_node_batch() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let api = setup(root, 2);
    let deleted_first = node_file(root, "other0");
    fs::create_dir_all(deleted_first.parent().unwrap()).unwrap();
    fs::write(&deleted_first, "first").unwrap();
    fs::create_dir(node_file(root, "other1")).unwrap();
    let ids = ["other0", "other1"].map(str::to_owned);
    assert!(api.delete_starmap_node_assets(&ids).is_err());
    assert_eq!(fs::read_to_string(deleted_first).unwrap(), "first");
    assert_eq!(library::load_library_index(root).unwrap().entries.len(), 4);
}

#[test]
fn detached_child_library_delete_retires_exact_map_and_all_registrations() {
    use writer_core::api::types::{StarMapPathSegmentDto, StarMapPointDto};
    use writer_core::starmap::types::StarMapAssetScope;

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let projects = root.join("projects");
    fs::create_dir(&projects).unwrap();
    let api = WriterCoreApi::new(root, &projects);
    let host = api.create_starmap("Host", "", None).unwrap().starmap_id;
    let child = api
        .create_starmap_child_embed(&host, "Same title", StarMapPointDto { x: 0.0, y: 0.0 })
        .unwrap();
    let sibling = api
        .create_starmap("Same title", "", None)
        .unwrap()
        .starmap_id;
    let target =
        serde_json::to_string(&StarMapAssetRef::starmap(&child.starmap.starmap_id)).unwrap();
    api.show_starmap_library_asset_json(&target).unwrap();
    let twin_target = serde_json::to_string(&StarMapAssetRef::starmap(&sibling)).unwrap();
    api.show_starmap_library_asset_json(&twin_target).unwrap();
    let entry =
        library::find_library_entry(root, &StarMapAssetRef::starmap(&child.starmap.starmap_id))
            .unwrap()
            .unwrap();
    let entry_path = root.join(ENTRIES).join(format!("{}.json", entry.entry_id));
    let old_registration = fs::read(&entry_path).unwrap();
    let route = vec![StarMapPathSegmentDto {
        kind: "enterEmbed".into(),
        instance_id: Some(child.embed.instance_id.clone()),
        node_id: None,
    }];
    assert!(api
        .resolve_starmap_navigation(host.clone(), route.clone())
        .is_ok());
    assert!(
        api.delete_starmap_library_asset_json(&target).is_err(),
        "live graph references must be made explicit before deleting the body"
    );
    assert!(api
        .delete_starmap_embed(&host, &child.embed.instance_id)
        .unwrap());
    assert!(api.delete_starmap_library_asset_json(&target).unwrap());

    let cold = WriterCoreApi::new(root, &projects);
    assert_eq!(
        cold.resolve_starmap_navigation(host, route)
            .unwrap_err()
            .code(),
        "STARMAP_EMBED_MISSING"
    );
    assert_eq!(
        cold.resolve_starmap_navigation(child.starmap.starmap_id.clone(), vec![])
            .unwrap_err()
            .code(),
        "STARMAP_MISSING"
    );
    assert!(cold
        .resolve_starmap_navigation(sibling.clone(), vec![])
        .is_ok());
    let tombstone: StarMapLibraryEntry =
        serde_json::from_slice(&fs::read(&entry_path).unwrap()).unwrap();
    assert!(tombstone.deleted_at.is_some());

    // Exercise the stale object-file registration synced from an old build.
    fs::write(entry_path, old_registration).unwrap();
    let scope = serde_json::to_string(&StarMapAssetScope::Global).unwrap();
    let snapshot: serde_json::Value =
        serde_json::from_str(&cold.list_starmap_library_json(&scope).unwrap()).unwrap();
    let entries = snapshot["entries"].as_array().unwrap();
    assert!(entries
        .iter()
        .all(|e| e["entry"]["target"]["assetId"] != child.starmap.starmap_id));
    assert!(entries
        .iter()
        .any(|e| e["entry"]["target"]["assetId"] == sibling));
}

fn node_fixture(id: &str, title: &str) -> writer_core::starmap::types::StarMapNode {
    writer_core::starmap::types::StarMapNode {
        id: id.to_string(),
        asset_id: id.to_string(),
        title: title.to_string(),
        kind: writer_core::starmap::types::StarMapNodeKind::Note,
        payload: None,
        content: Default::default(),
        anchors: Vec::new(),
        portal: None,
        position: Default::default(),
        style: Default::default(),
        provenance: Default::default(),
        created_at: 0,
        updated_at: 0,
        definition_revision: 0,
    }
}

fn title_patch(title: &str) -> writer_core::api::types::StarMapNodePatchDto {
    writer_core::api::types::StarMapNodePatchDto {
        title: Some(title.to_string()),
        kind: None,
        payload: None,
        content: None,
        anchors: None,
        portal: None,
        position: None,
        style: None,
        provenance: None,
        expected_definition_revision: None,
        trajectory: Vec::new(),
    }
}

#[test]
fn detach_instance_stops_shared_updates_without_moving_or_recreating_instance() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("projects")).unwrap();
    let api = WriterCoreApi::new(root, root.join("projects"));
    let map = api.create_starmap("Map", "", None).unwrap().starmap_id;
    api.add_starmap_node(&map, node_fixture("n1", "Shared").into(), 0.0, 0.0)
        .unwrap();
    let target = serde_json::to_string(&StarMapAssetRef::node("n1")).unwrap();
    api.show_starmap_library_asset_json(&target).unwrap();
    let second = api
        .add_starmap_node_reference(&map, "n1", 120.0, 80.0)
        .unwrap();
    api.update_starmap_node(&map, "n1", title_patch("Changed"))
        .unwrap();
    let graph = api.get_starmap_graph(&map).unwrap();
    assert!(graph.nodes.iter().all(|node| node.title == "Changed"));

    let independent_asset = api.detach_starmap_node_instance_json(&map, "n1").unwrap();
    assert_ne!(independent_asset, "n1");
    api.update_starmap_node(&map, "n1", title_patch("Independent"))
        .unwrap();

    let graph = api.get_starmap_graph(&map).unwrap();
    let first = graph.nodes.iter().find(|node| node.id == "n1").unwrap();
    let second = graph
        .nodes
        .iter()
        .find(|node| node.id == second.id)
        .unwrap();
    assert_eq!(first.title, "Independent");
    assert_eq!(first.position.x, 0.0);
    assert_eq!(second.title, "Changed");
    assert_ne!(first.asset_id, second.asset_id);
}

#[test]
fn release_node_asset_only_unregisters_and_keeps_shared_definition() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("projects")).unwrap();
    let api = WriterCoreApi::new(root, root.join("projects"));
    let map = api.create_starmap("Map", "", None).unwrap().starmap_id;
    api.add_starmap_node(&map, node_fixture("n1", "Shared").into(), 0.0, 0.0)
        .unwrap();
    let target = serde_json::to_string(&StarMapAssetRef::node("n1")).unwrap();
    api.show_starmap_library_asset_json(&target).unwrap();
    let entry = library::find_library_entry(root, &StarMapAssetRef::node("n1"))
        .unwrap()
        .unwrap();
    let second = api
        .add_starmap_node_reference(&map, "n1", 120.0, 80.0)
        .unwrap();

    assert!(api.release_starmap_library_asset_json(&target).unwrap());
    assert!(library::load_node_definition(root, "n1").unwrap().is_some());
    assert!(
        library::find_library_entry(root, &StarMapAssetRef::node("n1"))
            .unwrap()
            .is_none()
    );

    // 删除只撤销注册：两个画布实例仍共享同一个本体。
    let graph = api.get_starmap_graph(&map).unwrap();
    let first = graph.nodes.iter().find(|node| node.id == "n1").unwrap();
    let second = graph
        .nodes
        .iter()
        .find(|node| node.id == second.id)
        .unwrap();
    assert_eq!(first.asset_id, "n1");
    assert_eq!(second.asset_id, "n1");

    api.update_starmap_node(&map, "n1", title_patch("OnlyFirst"))
        .unwrap();
    let graph = api.get_starmap_graph(&map).unwrap();
    let first = graph.nodes.iter().find(|node| node.id == "n1").unwrap();
    let second = graph
        .nodes
        .iter()
        .find(|node| node.id == second.id)
        .unwrap();
    assert_eq!(first.title, "OnlyFirst");
    assert_eq!(second.title, "OnlyFirst");

    // 再次注册恢复同一条归属，而不是新建。
    api.show_starmap_library_asset_json(&target).unwrap();
    let restored = library::find_library_entry(root, &StarMapAssetRef::node("n1"))
        .unwrap()
        .unwrap();
    assert_eq!(restored.entry_id, entry.entry_id);
    assert_eq!(restored.scope, entry.scope);
}

#[test]
fn release_starmap_asset_only_unregisters_and_keeps_canvas() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("projects")).unwrap();
    let api = WriterCoreApi::new(root, root.join("projects"));
    let map = api.create_starmap("Kept map", "", None).unwrap().starmap_id;
    let target = serde_json::to_string(&StarMapAssetRef::starmap(&map)).unwrap();
    api.show_starmap_library_asset_json(&target).unwrap();
    let entry = library::find_library_entry(root, &StarMapAssetRef::starmap(&map))
        .unwrap()
        .unwrap();

    assert!(api.release_starmap_library_asset_json(&target).unwrap());
    assert!(api.get_starmap(&map).is_ok());
    assert!(
        library::find_library_entry(root, &StarMapAssetRef::starmap(&map))
            .unwrap()
            .is_none()
    );

    api.show_starmap_library_asset_json(&target).unwrap();
    let restored = library::find_library_entry(root, &StarMapAssetRef::starmap(&map))
        .unwrap()
        .unwrap();
    assert_eq!(restored.entry_id, entry.entry_id);
}
