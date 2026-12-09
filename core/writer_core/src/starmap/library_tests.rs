use super::*;

fn temp_root() -> PathBuf {
    std::env::temp_dir().join(format!("starmap-library-test-{}", uuid::Uuid::new_v4()))
}

fn entry(entry_id: &str, asset_id: &str) -> StarMapLibraryEntry {
    StarMapLibraryEntry {
        entry_id: entry_id.into(),
        automatically_added: false,
        parent_folder_id: None,
        scope: StarMapAssetScope::Global,
        target: StarMapAssetRef::node(asset_id),
        created_at: 1,
        updated_at: 2,
        deleted_at: None,
    }
}

fn folder(folder_id: &str) -> StarMapLibraryFolder {
    StarMapLibraryFolder {
        folder_id: folder_id.into(),
        parent_folder_id: None,
        scope: StarMapAssetScope::Global,
        name: "folder".into(),
        created_at: 1,
        updated_at: 2,
        deleted_at: None,
    }
}

#[test]
fn entry_files_are_fact_source_and_tombstones_are_hidden() {
    let root = temp_root();
    let mut dead = folder("lf_dead");
    dead.deleted_at = Some(5);
    save_library_folder(&root, &dead).unwrap();
    let mut first = entry("le_1", "n1");
    first.parent_folder_id = Some("lf_dead".into());
    save_library_entry(&root, &first).unwrap();
    save_library_entry(&root, &entry("le_2", "n2")).unwrap();
    let moved = move_entry(
        &root,
        "le_1",
        &StarMapAssetScope::Project {
            project_id: "p1".into(),
        },
        None,
    )
    .unwrap();
    let loaded = load_library_index(&root).unwrap();
    assert!(loaded.folders.is_empty());
    assert_eq!(loaded.entries.len(), 2);
    assert_eq!(loaded.entries[0].parent_folder_id, None);
    assert_eq!(loaded.entries[0].scope.project_id(), Some("p1"));

    remove_entries_for_asset(&root, &StarMapAssetRef::node("n1")).unwrap();
    assert_eq!(load_library_index(&root).unwrap().entries.len(), 1);
    let raw: StarMapLibraryEntry = serde_json::from_str(
        &std::fs::read_to_string(library_entry_abs_path(&root, "le_1")).unwrap(),
    )
    .unwrap();
    let deleted_at = raw.deleted_at.expect("removed entry must have a tombstone");
    assert_eq!(raw.updated_at, deleted_at.max(moved.updated_at + 1));
    let cached: StarMapLibraryIndex =
        serde_json::from_str(&std::fs::read_to_string(library_index_abs_path(&root)).unwrap())
            .unwrap();
    assert_eq!(cached.entries.len(), 1);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn empty_reference_cache_cannot_authorize_deleting_committed_node_asset() {
    let root = temp_root();
    save_reference_index(
        &root,
        &StarMapReferenceIndex {
            reconciled: true,
            ..Default::default()
        },
    )
    .unwrap();
    // 模拟同步已提交实例，但还未更新本地派生投影。
    crate::starmap::package_storage::save_node_instance(
        &root,
        "sm_sync",
        &StarMapNodeInstance {
            instance_id: "n_sync".into(),
            asset_id: "shared_asset".into(),
            position: StarMapPoint::default(),
            starmap_id: "sm_sync".into(),
            project_id: None,
            created_at: 1,
            updated_at: 2,
        },
    )
    .unwrap();

    let error = confirm_unreferenced_node_asset(&root, "shared_asset").unwrap_err();
    assert!(error.to_string().contains("asset is still referenced by 1"));
    assert_eq!(instances_for_asset(&root, "shared_asset").unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn legacy_index_migrates_to_independent_files_once() {
    let root = temp_root();
    let legacy_dir = root.join("starmaps/library");
    std::fs::create_dir_all(&legacy_dir).unwrap();
    let legacy = StarMapLibraryIndex {
        schema_version: CURRENT_LIBRARY_SCHEMA_VERSION,
        entries: vec![entry("le_legacy", "n_legacy")],
        folders: vec![folder("lf_legacy")],
        updated_at: 3,
    };
    std::fs::write(
        legacy_dir.join("index.json"),
        serde_json::to_string_pretty(&legacy).unwrap(),
    )
    .unwrap();

    assert_eq!(load_library_index(&root).unwrap().entries[0].created_at, 1);
    assert!(library_entry_abs_path(&root, "le_legacy").is_file());
    assert!(library_folder_abs_path(&root, "lf_legacy").is_file());
    assert_eq!(load_library_index(&root).unwrap().entries.len(), 1);
    assert_eq!(
        std::fs::read_dir(library_entries_dir(&root))
            .unwrap()
            .count(),
        1
    );
    let _ = std::fs::remove_dir_all(&root);
}
