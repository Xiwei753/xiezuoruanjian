use super::*;

#[test]
fn scope_round_trips_through_json() {
    let global = serde_json::to_string(&StarMapAssetScope::Global).unwrap();
    assert_eq!(global, "{\"kind\":\"global\"}");
    let project = StarMapAssetScope::Project {
        project_id: "p1".to_string(),
    };
    let value: StarMapAssetScope =
        serde_json::from_str("{\"kind\":\"project\",\"projectId\":\"p1\"}").unwrap();
    assert_eq!(value, project);
}

#[test]
fn entry_keeps_asset_id_when_scope_moves() {
    let entry = StarMapLibraryEntry {
        entry_id: "le_1".to_string(),
        automatically_added: false,
        parent_folder_id: None,
        scope: StarMapAssetScope::Global,
        target: StarMapAssetRef::node("n1"),
        created_at: 1,
        updated_at: 1,
        deleted_at: None,
    };
    let mut moved = entry.clone();
    moved.scope = StarMapAssetScope::Project {
        project_id: "p1".to_string(),
    };
    assert_eq!(moved.target.asset_id, entry.target.asset_id);
}

#[test]
fn tombstone_flag_round_trips_and_is_omitted_when_none() {
    let entry = StarMapLibraryEntry {
        entry_id: "le_1".to_string(),
        automatically_added: false,
        parent_folder_id: None,
        scope: StarMapAssetScope::Global,
        target: StarMapAssetRef::node("n1"),
        created_at: 1,
        updated_at: 2,
        deleted_at: None,
    };
    let alive = serde_json::to_string(&entry).unwrap();
    assert!(!alive.contains("deletedAt"));
    assert!(!alive.contains("automaticallyAdded"));
    assert!(
        !serde_json::from_str::<StarMapLibraryEntry>(&alive)
            .unwrap()
            .automatically_added
    );

    let mut tombstoned = entry;
    tombstoned.deleted_at = Some(7);
    tombstoned.automatically_added = true;
    let json = serde_json::to_string(&tombstoned).unwrap();
    assert!(json.contains("\"deletedAt\":7"));
    let parsed: StarMapLibraryEntry = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed.deleted_at, Some(7));
    assert!(parsed.automatically_added);
}

#[test]
fn applying_shared_definition_preserves_instance_creation_time() {
    use crate::starmap::semantic::{StarMapNodeContent, StarMapProvenance};
    use crate::starmap::types::{StarMapNode, StarMapNodeKind, StarMapNodeStyle, StarMapPoint};

    let source = StarMapNode {
        id: "n1".to_string(),
        asset_id: String::new(),
        title: "旧标题".to_string(),
        kind: StarMapNodeKind::Note,
        payload: None,
        content: StarMapNodeContent::Empty,
        anchors: vec![],
        portal: None,
        position: StarMapPoint::default(),
        style: StarMapNodeStyle::default(),
        provenance: StarMapProvenance::default(),
        created_at: 1,
        updated_at: 10,
        definition_revision: 0,
    };
    let definition = StarMapNodeDefinition::from_node("asset_1", &source);
    let mut instance = definition.instantiate("n_instance", StarMapPoint { x: 3.0, y: 4.0 });
    instance.created_at = 8;
    instance.updated_at = 5;

    definition.apply_to_node(&mut instance);

    assert_eq!(instance.id, "n_instance");
    assert_eq!(instance.asset_id, "asset_1");
    assert_eq!(instance.position, StarMapPoint { x: 3.0, y: 4.0 });
    assert_eq!(instance.created_at, 8, "共享传播不得改写实例创建时间");
    assert_eq!(
        instance.updated_at, 5,
        "实例 revision 不被本体 revision 覆盖"
    );
    assert_eq!(
        instance.definition_revision, 10,
        "本体 revision 单独记录，不与实例合并"
    );
}
