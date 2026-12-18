use super::{EdgeRender, SceneCache, SceneMoveOverride};
use serde_json::json;
use writer_core::api::types::StarMapGraphDto;
use writer_core::starmap::semantic::StarMapTargetDetail;
use writer_core::starmap::types::reference::{StarMapPathSegment, StarMapTargetPath};
use writer_core::starmap::types::{StarMapEdge, StarMapEdgeKind, StarMapGraph};
fn path(instance: &str, node: &str) -> StarMapTargetPath {
    StarMapTargetPath {
        starmap_id: "parent".into(),
        segments: vec![StarMapPathSegment::EnterEmbed {
            instance_id: instance.into(),
        }],
        target: StarMapTargetDetail::Node {
            node_id: node.into(),
        },
    }
}
fn edge(id: &str, from: StarMapTargetPath, to: StarMapTargetPath) -> StarMapEdge {
    StarMapEdge {
        id: id.into(),
        from,
        to,
        kind: StarMapEdgeKind::RelatedTo,
        label: Some(id.into()),
        payload: None,
        created_at: 0,
        updated_at: 0,
    }
}
fn scene(edges: Vec<StarMapEdge>, readonly: &[&str], obstacle: bool) -> SceneCache {
    let mut graph = serde_json::to_value(StarMapGraphDto::from(StarMapGraph {
        starmap_id: "parent".into(),
        edges,
        ..Default::default()
    }))
    .unwrap();
    graph["display"] =
        json!({"readOnlyEdgeIds":readonly,"labelMetrics":{"e1":[48.,16.],"e2":[48.,16.]}});
    let nodes = if obstacle {
        r#"[{"id":"obstacle","x":190,"y":-40,"width":100,"height":100}]"#
    } else {
        "[]"
    };
    let mut cache = SceneCache::default();
    cache
        .sync(
            &graph.to_string(),
            nodes,
            r#"[{"instanceId":"a","x":0,"y":0,"height":60,"width":60},
             {"instanceId":"b","x":410,"y":0,"height":60,"width":60}]"#,
        )
        .unwrap();
    cache
}
fn coords(edge: &EdgeRender) -> Vec<(f64, f64)> {
    edge.points.iter().map(|p| (p.x, p.y)).collect()
}
#[test]
fn projected_cross_child_parallel_reverse_and_obstacle_survive_drag() {
    let edges = vec![
        edge("e1", path("a", "a1"), path("b", "b1")),
        edge("e2", path("a", "a2"), path("b", "b2")),
        edge("e3", path("b", "b3"), path("a", "a3")),
    ];
    let mut map = scene(edges, &[], true);
    let layout = map.edge_renders(None);
    assert_eq!(layout.len(), 3);
    assert_ne!(coords(&layout[0]), coords(&layout[1]));
    assert_ne!(coords(&layout[1]), coords(&layout[2]));
    let loc = layout[0].label_x.abs();
    assert!(loc.is_finite());
    let moved = map.edge_renders(Some(&SceneMoveOverride::Node {
        id: "obstacle".into(),
        x: 190.,
        y: -300.,
    }));
    assert!(
        layout
            .iter()
            .zip(moved.iter())
            .any(|(a, b)| coords(a) != coords(b)),
        "unrelated obstacle should still invalidate intersecting routes"
    );
    let restored = map.edge_renders(None);
    assert_eq!(
        restored.iter().map(coords).collect::<Vec<_>>(),
        layout.iter().map(coords).collect::<Vec<_>>()
    );
}
#[test]
fn scene_cache_preview_and_formal_add_agree_for_reserved_id() {
    let base = vec![edge("e1", path("a", "a1"), path("b", "b1"))];
    let old = scene(base.clone(), &[], false);
    let from = path("a", "a2");
    let to = path("b", "b2");
    let preview = old
        .prospective_edge_render(
            r#"{"starmapId":"parent","segments":[{"type":"enterEmbed","instanceId":"a"}],"target":{"type":"node","nodeId":"a2"}}"#,
            r#"{"starmapId":"parent","segments":[{"type":"enterEmbed","instanceId":"b"}],"target":{"type":"node","nodeId":"b2"}}"#,
            "e2",
        )
        .unwrap()
        .unwrap();
    assert_eq!(preview.candidate.edge_id, "e2");
    assert_eq!(preview.existing.len(), 1);
    let mut added = base;
    let mut fresh = edge("e2", from, to);
    fresh.label = None;
    added.push(fresh);
    let mut added = scene(added, &[], false);
    let actual = added.edge_renders(None);
    assert_eq!(
        coords(&preview.candidate),
        coords(actual.iter().find(|edge| edge.edge_id == "e2").unwrap())
    );
    assert_eq!(
        coords(&preview.existing[0]),
        coords(actual.iter().find(|edge| edge.edge_id == "e1").unwrap())
    );
}
#[test]
fn readonly_route_cannot_mask_editable_hit_in_scene_cache() {
    let paths = vec![
        edge("e1", path("a", "a1"), path("b", "b1")),
        edge("e2", path("a", "a2"), path("b", "b2")),
    ];
    let mut all = scene(paths.clone(), &[], false);
    let routes = all.edge_renders(None);
    let ro = routes.iter().find(|edge| edge.edge_id == "e1").unwrap();
    let hit = ro.points[ro.points.len() / 2];
    assert_eq!(
        all.hit_edge_screen(hit.x, hit.y, 1., 0., 0., 80.)
            .as_deref(),
        Some("e1")
    );
    let mut filtered = scene(paths, &["e1"], false);
    let _ = filtered.edge_renders(None);
    assert_eq!(
        filtered
            .hit_edge_screen(hit.x, hit.y, 1., 0., 0., 80.)
            .as_deref(),
        Some("e2")
    );
}

#[test]
fn saved_move_on_owned_snapshot_keeps_original_scene_until_receipt() {
    let mut original = scene(
        vec![edge("e1", path("a", "a1"), path("b", "b1"))],
        &["e1"],
        true,
    );
    original.generation = 42;
    let before = original.edge_renders(None);
    let mut snapshot = original.routing_snapshot();
    assert_eq!(snapshot.generation, 42);
    assert!(snapshot.edge_renders.is_empty());
    let movement = SceneMoveOverride::Embed {
        id: "a".into(),
        x: 32.,
        y: 80.,
    };
    snapshot.apply_saved_move(movement.clone());
    let committed = snapshot.edge_renders(None);
    assert_ne!(coords(&before[0]), coords(&committed[0]));
    assert_eq!(coords(&original.edge_renders(None)[0]), coords(&before[0]));
    assert_eq!(
        coords(&original.edge_renders(Some(&movement))[0]),
        coords(&committed[0])
    );
    assert_eq!(snapshot.editable_edges().count(), 0);
}
