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
        fs::write(root.join(ENTRIES).join(format!("{entry}.json")), value.to_string()).unwrap();
    }
    for i in 0..unrelated {
        let value = serde_json::json!({
            "folderId": format!("folder{i}"),
            "scope": { "kind": "global" },
            "name": format!("Synthetic folder {i}")
        });
        fs::write(root.join(FOLDERS).join(format!("folder{i}.json")), value.to_string()).unwrap();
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
    assert_eq!(api.list_starmap_asset_references_json(TARGET).unwrap(), "[]");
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
    let cached: StarMapLibraryIndex = serde_json::from_slice(&fs::read(root.join(INDEX)).unwrap()).unwrap();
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
    let before: Vec<_> = protected_paths.iter().map(|path| fs::read(path).unwrap()).collect();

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
    assert_eq!(api.list_starmap_asset_references_json(TARGET).unwrap(), "[]");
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
