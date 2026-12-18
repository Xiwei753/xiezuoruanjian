#![allow(clippy::unwrap_used)]

use writer_core::api::{
    types::{AnnotationObjectKindDto, AnnotationObjectRefDto, AnnotationTargetDto},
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
