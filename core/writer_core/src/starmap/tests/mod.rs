mod meta;
mod types;

#[test]
fn whole_map_reference_scan_skips_terminal_objects_but_checks_canvas_traversal() {
    use super::graph::resolve::GraphResolverContext;
    use super::semantic::StarMapTargetDetail;
    use super::target_path_references_starmap;
    use super::types::reference::{StarMapPathSegment, StarMapTargetPath};
    use super::types::{StarMapEmbed, StarMapGraph};

    let temp = tempfile::tempdir().unwrap();
    let mut context = GraphResolverContext::new_disk_only(temp.path());
    context.overlays.insert(
        "host".into(),
        StarMapGraph {
            starmap_id: "host".into(),
            embeds: vec![StarMapEmbed {
                instance_id: "entry".into(),
                target_starmap_id: "child".into(),
                label: None,
                position: Default::default(),
                host_path: StarMapTargetPath::default(),
                provenance: Default::default(),
                created_at: 0,
                updated_at: 0,
            }],
            ..Default::default()
        },
    );
    context
        .overlays
        .insert("child".into(), StarMapGraph::default());
    let mut path = StarMapTargetPath {
        starmap_id: "host".into(),
        segments: vec![StarMapPathSegment::EnterEmbed {
            instance_id: "entry".into(),
        }],
        target: StarMapTargetDetail::Anchor {
            node_id: "absent_node".into(),
            anchor_id: "absent_anchor".into(),
        },
    };
    assert!(target_path_references_starmap(&context, &path, "child").unwrap());
    assert!(!target_path_references_starmap(&context, &path, "other").unwrap());

    path.segments[0] = StarMapPathSegment::EnterEmbed {
        instance_id: "bad_entry".into(),
    };
    assert!(target_path_references_starmap(&context, &path, "other").is_err());
    assert!(target_path_references_starmap(&context, &path, "host").unwrap());
    path.segments.clear();
    assert!(!target_path_references_starmap(&context, &path, "other").unwrap());
}
