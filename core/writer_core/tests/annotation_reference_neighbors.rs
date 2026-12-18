#![allow(clippy::unwrap_used)]

use writer_core::api::{
    types::{
        AnnotationObjectKindDto, AnnotationObjectRefDto, AnnotationTargetDto, StarMapNodeDto,
        StarMapNodeKindDto, StarMapPointDto,
    },
    WriterCoreApi,
};
use writer_core::storage::git_repo_layout::GitRepoLayout;
use writer_core::storage::{ensure_workspace_repo, git_runtime};

#[test]
fn reference_neighbors_merge_outgoing_and_incoming_links() {
    git_runtime::ensure_initialized().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let projects = root.join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    ensure_workspace_repo(&GitRepoLayout::new(root.to_path_buf())).unwrap();
    let api = WriterCoreApi::new(root, &projects);
    let project = api.create_project("Synthetic reference neighbors").unwrap().id;
    let volume = api.create_volume(&project, "Synthetic volume").unwrap().id;
    let create_chapter = |title| api.create_chapter(&project, &volume, title).unwrap().id;
    let chapter_ref = |object_id: String| AnnotationObjectRefDto {
        kind: AnnotationObjectKindDto::Chapter,
        project_id: Some(project.clone()),
        starmap_id: None,
        object_id,
        anchor_id: None,
    };

    let source = chapter_ref(create_chapter("Reference source"));
    let target_object = chapter_ref(create_chapter("Reference target"));
    let target = AnnotationTargetDto {
        object_ref: Some(target_object.clone()),
        canvas_route: None,
    };
    let link = api
        .mcp_create_object_link(source.clone(), target)
        .unwrap();

    let cold = WriterCoreApi::new(root, &projects);
    let outgoing = cold
        .list_reference_neighbors(vec![source.clone(), source.clone()])
        .unwrap();
    assert_eq!(outgoing.len(), 1);
    assert_eq!(outgoing[0].reference, target_object);
    assert!(outgoing[0].outgoing);
    assert!(!outgoing[0].incoming);
    assert_eq!(outgoing[0].link_ids, vec![link.link_id.clone()]);
    assert!(outgoing[0].title.is_some());

    let incoming = cold
        .list_reference_neighbors(vec![target_object.clone()])
        .unwrap();
    assert_eq!(incoming.len(), 1);
    assert_eq!(incoming[0].reference, source);
    assert!(!incoming[0].outgoing);
    assert!(incoming[0].incoming);
    assert_eq!(incoming[0].link_ids, vec![link.link_id]);

    let both = cold
        .list_reference_neighbors(vec![source, target_object])
        .unwrap();
    assert_eq!(both.len(), 2);
    assert!(both.iter().any(|row| row.outgoing && !row.incoming));
    assert!(both.iter().any(|row| row.incoming && !row.outgoing));
}

#[test]
fn reference_neighbors_collect_instance_and_asset_backlinks_across_stores() {
    git_runtime::ensure_initialized().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let projects = root.join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    ensure_workspace_repo(&GitRepoLayout::new(root.to_path_buf())).unwrap();
    let api = WriterCoreApi::new(root, &projects);
    let project = api.create_project("Synthetic project").unwrap().id;
    let volume = api.create_volume(&project, "Synthetic volume").unwrap().id;
    let map = api.create_starmap("Synthetic canvas", "", None).unwrap();
    let node = api
        .add_starmap_node(
            &map.starmap_id,
            StarMapNodeDto {
                id: "n_reference_fixture".into(),
                asset_id: String::new(),
                title: "Synthetic node".into(),
                kind: StarMapNodeKindDto::Character,
                payload: None,
                content: Default::default(),
                anchors: Vec::new(),
                portal: None,
                position: StarMapPointDto { x: 0.0, y: 0.0 },
                style: Default::default(),
                provenance: Default::default(),
                created_at: 0,
                updated_at: 0,
                definition_revision: 0,
            },
            0.0,
            0.0,
        )
        .unwrap();
    let reference = |kind, object_id, project_id, starmap_id| AnnotationObjectRefDto {
        kind,
        object_id,
        project_id,
        starmap_id,
        anchor_id: None,
    };
    let instance = reference(
        AnnotationObjectKindDto::NodeInstance,
        node.id,
        None,
        Some(map.starmap_id.clone()),
    );
    let asset = reference(AnnotationObjectKindDto::NodeAsset, node.asset_id, None, None);
    let chapter = reference(
        AnnotationObjectKindDto::Chapter,
        api.create_chapter(&project, &volume, "Synthetic chapter")
            .unwrap()
            .id,
        Some(project.clone()),
        None,
    );
    let canvas = reference(AnnotationObjectKindDto::StarMap, map.starmap_id, None, None);
    let create_link = |source: &AnnotationObjectRefDto, target: &AnnotationObjectRefDto| {
        api.create_link(
            source.clone(),
            AnnotationTargetDto {
                object_ref: Some(target.clone()),
                canvas_route: None,
            },
        )
        .unwrap()
        .link_id
    };
    let mut chapter_links = vec![
        create_link(&chapter, &instance),
        create_link(&chapter, &asset),
    ];
    chapter_links.sort();
    let canvas_link = create_link(&canvas, &asset);
    let deleted = create_link(&canvas, &instance);
    assert!(api.delete_link(project, deleted).unwrap());

    let cold = WriterCoreApi::new(root, &projects);
    let rows = cold
        .list_reference_neighbors(vec![instance.clone(), asset, instance])
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row.incoming && !row.outgoing));
    assert_eq!(
        rows.iter()
            .find(|row| row.reference == chapter)
            .unwrap()
            .link_ids,
        chapter_links
    );
    assert_eq!(
        rows.iter()
            .find(|row| row.reference == canvas)
            .unwrap()
            .link_ids,
        vec![canvas_link]
    );
}
