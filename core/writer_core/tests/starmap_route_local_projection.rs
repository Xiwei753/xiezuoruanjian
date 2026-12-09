#![allow(clippy::unwrap_used)]

use writer_core::api::types::{
    StarMapEdgeDto, StarMapEdgeKindDto, StarMapEmbedDto, StarMapNavigationRouteDto, StarMapNodeDto,
    StarMapNodeKindDto, StarMapPathSegmentDto, StarMapPointDto, StarMapTargetDetailDto,
    StarMapTargetPathDto,
};
use writer_core::api::WriterCoreApi;

fn point() -> StarMapPointDto {
    StarMapPointDto { x: 0.0, y: 0.0 }
}

fn node(id: &str) -> StarMapNodeDto {
    StarMapNodeDto {
        id: id.to_owned(),
        asset_id: id.to_owned(),
        title: id.to_owned(),
        kind: StarMapNodeKindDto::Note,
        payload: None,
        content: Default::default(),
        anchors: Vec::new(),
        portal: None,
        position: point(),
        style: Default::default(),
        provenance: Default::default(),
        created_at: 0,
        updated_at: 0,
        definition_revision: 0,
    }
}

#[test]
fn labeled_projection_reads_only_the_selected_occurrence_and_ancestors() {
    let temp = tempfile::tempdir().unwrap();
    let projects = temp.path().join("projects");
    std::fs::create_dir(&projects).unwrap();
    let api = WriterCoreApi::new(temp.path(), &projects);
    let root = api.create_starmap("Root", "", None).unwrap().starmap_id;
    let child = api
        .create_starmap_child_embed(&root, "Child", point())
        .unwrap();
    let grandchild = api
        .create_starmap_child_embed(&child.starmap.starmap_id, "Grandchild", point())
        .unwrap();
    let reused = api
        .add_starmap_embed(
            &root,
            StarMapEmbedDto {
                instance_id: "alternate_entry".to_owned(),
                target_starmap_id: child.starmap.starmap_id.clone(),
                label: Some("Same child, different entrance".to_owned()),
                ..child.embed.clone()
            },
        )
        .unwrap();
    let other = api
        .create_starmap("Unrelated", "", None)
        .unwrap()
        .starmap_id;
    let a = api
        .add_starmap_node(&grandchild.starmap.starmap_id, node("a"), 0.0, 0.0)
        .unwrap();
    let b = api
        .add_starmap_node(&grandchild.starmap.starmap_id, node("b"), 100.0, 0.0)
        .unwrap();
    let step = |id: &str| StarMapPathSegmentDto {
        kind: "enterEmbed".to_owned(),
        instance_id: Some(id.to_owned()),
        node_id: None,
    };
    let route = |first: &str| StarMapNavigationRouteDto {
        root_starmap_id: root.clone(),
        segments: vec![step(first), step(&grandchild.embed.instance_id)],
    };
    let correct = route(&child.embed.instance_id);
    let target = |node_id: String| StarMapTargetPathDto {
        starmap_id: root.clone(),
        segments: correct.segments.clone(),
        target: StarMapTargetDetailDto {
            kind: "node".to_owned(),
            node_id: Some(node_id),
            ..Default::default()
        },
    };
    let edge = api
        .add_starmap_edge(
            &root,
            StarMapEdgeDto {
                id: "deep_edge".to_owned(),
                from: target(a.id),
                to: target(b.id),
                kind: StarMapEdgeKindDto::RelatedTo,
                label: Some("Cross-two label".to_owned()),
                payload: None,
                created_at: 0,
                updated_at: 0,
            },
        )
        .unwrap();

    // The renderer must not rebuild an index over the unrelated packages.
    let other_dir = temp.path().join("starmaps").join(&other);
    std::fs::create_dir_all(&other_dir).unwrap();
    std::fs::write(other_dir.join("graph.json"), "{").unwrap();
    let cold = WriterCoreApi::new(temp.path(), &projects);
    for reader in [&api, &cold] {
        let (ancestors, projected) = reader
            .project_ancestor_starmap_edges(correct.clone())
            .unwrap();
        assert_eq!(
            ancestors,
            vec![root.clone(), child.starmap.starmap_id.clone()]
        );
        assert_eq!(projected.len(), 1);
        assert_eq!(projected[0].id, edge.id);
        assert_eq!(projected[0].label, edge.label);
        assert!(projected[0].from.segments.is_empty());
        assert!(projected[0].to.segments.is_empty());
        assert_eq!(projected[0].from.starmap_id, grandchild.starmap.starmap_id);
        assert_eq!(projected[0].to.starmap_id, grandchild.starmap.starmap_id);
        let (_, different_occurrence) = reader
            .project_ancestor_starmap_edges(route(&reused.instance_id))
            .unwrap();
        assert!(different_occurrence.is_empty());
    }
    let exited = cold.exit_starmap_canvas(correct).unwrap();
    assert_eq!(
        cold.resolve_starmap_navigation(exited.root_starmap_id, exited.segments)
            .unwrap()
            .current_starmap_id,
        child.starmap.starmap_id,
    );
    // The complete in-memory Store is authoritative; the cold resolver still reads disk.
    api.get_starmap_graph(&root).unwrap();
    let filename = format!("{}.json", child.embed.instance_id);
    let embeds_dir = temp.path().join("starmaps").join(&root).join("embeds");
    let file = std::fs::read_dir(embeds_dir)
        .unwrap()
        .map(|dir| dir.unwrap().path().join(&filename))
        .find(|path| path.is_file())
        .unwrap();
    std::fs::remove_file(file).unwrap();
    let correct = route(&child.embed.instance_id);
    let hot = api
        .resolve_starmap_navigation(root.clone(), correct.segments.clone())
        .unwrap();
    assert_eq!(hot.current_starmap_id, grandchild.starmap.starmap_id);
    assert!(cold
        .resolve_starmap_navigation(root.clone(), correct.segments)
        .is_err());
}
