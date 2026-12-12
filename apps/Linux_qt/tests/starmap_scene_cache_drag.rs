#![allow(clippy::doc_lazy_continuation)]
#![allow(dead_code)] // 集成测试常量按用例裁剪后可能未用。
#![allow(clippy::unwrap_used)]

use serde_json::{json, Value};
use sujian_linux_qt::starmap_bridge::{create_starmap_edge, create_starmap_node};
use sujian_linux_qt::starmap_view::scene_cache::{SceneCache, SceneMoveOverride};
use writer_core::api::WriterCoreApi;
use writer_core::storage::{ensure_workspace_repo, git_repo_layout::GitRepoLayout, git_runtime};

#[test]
fn cancelling_a_drag_restores_the_canonical_edges_and_hit_geometry() {
    git_runtime::ensure_initialized().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let projects = temp.path().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    ensure_workspace_repo(&GitRepoLayout::new(temp.path().to_path_buf())).unwrap();
    let api = WriterCoreApi::new(temp.path(), &projects);
    let map = api.create_starmap("Drag", "", None).unwrap().starmap_id;
    let node = |title, x| {
        let res = create_starmap_node(&api, &map, title, "Note", x, 0.0);
        serde_json::from_str::<Value>(&res).unwrap()["data"]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let from = node("From", 0.0);
    let to = node("To", 300.0);
    let res = create_starmap_edge(&api, &map, &from, &to, "RelatedTo", "");
    let edge_id = serde_json::from_str::<Value>(&res).unwrap()["data"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let layout = json!([
        {"id":from,"x":0,"y":0,"width":100,"height":60},
        {"id":to,"x":300,"y":0,"width":100,"height":60}
    ]);
    let mut cache = SceneCache::default();
    cache
        .sync(
            &serde_json::to_string(&api.get_starmap_graph(&map).unwrap()).unwrap(),
            &layout.to_string(),
            "[]",
        )
        .unwrap();
    let before = cache.edge_renders(None);
    assert_eq!(
        cache.hit_edge(200.0, 30.0, 2.0).as_deref(),
        Some(edge_id.as_str())
    );
    for y in [40.0, 120.0] {
        let moved = cache.edge_renders(Some(&SceneMoveOverride::Node {
            id: from.clone(),
            x: 0.0,
            y,
        }));
        assert_eq!(moved[0].from_cy, 30.0 + f64::from(y));
        assert_eq!(moved[0].to_cy, 30.0);
    }
    assert_eq!(cache.hit_edge(200.0, 30.0, 2.0), None);

    let after = cache.edge_renders(None);
    assert_eq!(
        serde_json::to_value(after).unwrap(),
        serde_json::to_value(before).unwrap()
    );
    assert_eq!(
        cache.hit_edge(200.0, 30.0, 2.0).as_deref(),
        Some(edge_id.as_str())
    );
}
