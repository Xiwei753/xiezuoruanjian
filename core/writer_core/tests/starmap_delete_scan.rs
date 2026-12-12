#![allow(clippy::unwrap_used)] // 集成测试在准备夹具时允许直接 unwrap。
use std::fs;
use std::path::Path;

use writer_core::api::WriterCoreApi;
use writer_core::starmap::library::{save_node_definition, save_reference_index};
use writer_core::starmap::semantic::{StarMapNodeContent, StarMapProvenance};
use writer_core::starmap::store::StarMapStore;
use writer_core::starmap::types::{
    StarMapAssetRef, StarMapNodeDefinition, StarMapNodeKind, StarMapNodeReference, StarMapPoint,
    StarMapReferenceIndex,
};
use writer_core::starmap::{create_starmap, find_starmap_references};

fn seed(root: &Path, maps: usize, nodes_per_map: usize, include_embed: bool) -> (String, String) {
    let target = create_starmap(root, "Target", "", None).unwrap().starmap_id;
    let mut host = String::new();
    let mut references = StarMapReferenceIndex {
        reconciled: true,
        ..Default::default()
    };
    for map in 0..maps {
        let id = create_starmap(root, "Host", "", None).unwrap().starmap_id;
        let mut store = StarMapStore::new(root, &id);
        for index in 0..nodes_per_map {
            let instance_id = format!("n_{index:04}");
            let asset_id = format!("asset_{map}_{index}");
            let definition = StarMapNodeDefinition {
                asset_id: asset_id.clone(),
                title: "Synthetic node".to_string(),
                kind: StarMapNodeKind::Character,
                payload: None,
                content: StarMapNodeContent::Empty,
                anchors: Vec::new(),
                portal: None,
                style: Default::default(),
                provenance: StarMapProvenance::default(),
                created_at: 1,
                updated_at: 1,
            };
            save_node_definition(root, &definition).unwrap();
            store.set_node_asset(&instance_id, &asset_id);
            store.upsert_node(definition.instantiate(&instance_id, StarMapPoint::default()));
            references.nodes.push(StarMapNodeReference {
                asset_id,
                instance_id,
                starmap_id: id.clone(),
                project_id: None,
            });
        }
        store.flush().unwrap();
        host = id;
    }
    save_reference_index(root, &references).unwrap();
    if include_embed {
        let api = WriterCoreApi::new(root, root.join("projects"));
        api.add_starmap_reference(&host, &target, 0.0, 0.0).unwrap();
    }
    (target, host)
}

#[test]
fn whole_map_delete_preflight_and_commit() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("projects")).unwrap();
    let maps = std::env::var("SUJIAN_SYNTHETIC_MAP_COUNT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(3);
    let nodes = if maps > 3 { 100 } else { 3 };
    let (target, host) = seed(root, maps, nodes, false);
    let api = WriterCoreApi::new(root, root.join("projects"));
    let asset = serde_json::to_string(&StarMapAssetRef::starmap(&target)).unwrap();
    let start = std::time::Instant::now();
    assert_eq!(
        api.list_starmap_asset_references_json(&asset).unwrap(),
        "[]"
    );
    let preflight = start.elapsed();
    let start = std::time::Instant::now();
    assert!(api.delete_starmap_library_asset_json(&asset).unwrap());
    let delete = start.elapsed();
    if std::env::var_os("SUJIAN_SYNTHETIC_MAP_COUNT").is_some() {
        eprintln!("maps={maps} nodes={nodes} preflight={preflight:?} delete={delete:?}");
    }
    assert!(api.get_starmap(&target).is_err());
    assert!(api.get_starmap(&host).is_ok());
}

#[test]
fn whole_map_reference_scan_validates_hosts_beyond_the_first() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("projects")).unwrap();
    let (target, host) = seed(root, 3, 3, true);
    let refs = find_starmap_references(root, &target).unwrap();
    assert!(refs
        .iter()
        .any(|r| r.ref_type == "embed" && r.host_starmap_id == host));
    let api = WriterCoreApi::new(root, root.join("projects"));
    assert!(api.delete_starmap(&target).is_err());
    assert!(api.get_starmap(&target).is_ok());

    let host_node = root
        .join("starmaps")
        .join(&host)
        .join("nodes/06/n_0000.json");
    fs::write(host_node, "{").unwrap();
    assert!(find_starmap_references(root, &target).is_err());
    assert!(api.delete_starmap(&target).is_err());
}
