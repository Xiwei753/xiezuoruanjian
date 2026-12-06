#![allow(clippy::unwrap_used)]

use writer_core::api::{
    types::{AnnotationObjectKindDto, AnnotationObjectRefDto, AnnotationTargetDto},
    WriterCoreApi,
};
use writer_core::storage::git_repo_layout::GitRepoLayout;
use writer_core::storage::{ensure_workspace_repo, git_runtime};

#[test]
fn mcp_links_reject_missing_targets_without_changes() {
    git_runtime::ensure_initialized().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let projects = root.join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    ensure_workspace_repo(&GitRepoLayout::new(root.to_path_buf())).unwrap();
    let api = WriterCoreApi::new(root, &projects);
    let project = api.create_project("Synthetic MCP link project").unwrap().id;
    let volume = api.create_volume(&project, "Synthetic volume").unwrap().id;
    let create_chapter = |title| api.create_chapter(&project, &volume, title).unwrap().id;
    let chapter_ref = |object_id: String| AnnotationObjectRefDto {
        kind: AnnotationObjectKindDto::Chapter,
        project_id: Some(project.clone()),
        starmap_id: None,
        object_id,
        anchor_id: None,
    };
    let target = |object_id| AnnotationTargetDto {
        object_ref: Some(chapter_ref(object_id)),
        canvas_route: None,
    };

    let source = chapter_ref(create_chapter("Empty source"));
    let good = target(create_chapter("Empty target"));
    let missing = target("missing-fixture-chapter".into());
    assert!(api
        .mcp_create_object_link(source.clone(), missing.clone())
        .is_err());
    assert!(api
        .list_links_for_source(source.clone())
        .unwrap()
        .is_empty());

    let link = api
        .mcp_create_object_link(source.clone(), good.clone())
        .unwrap();
    assert!(api
        .mcp_update_object_link(
            project.clone(),
            link.link_id.clone(),
            source.clone(),
            missing.clone(),
        )
        .is_err());

    let cold = WriterCoreApi::new(root, &projects);
    assert_eq!(
        cold.list_links_for_source(source).unwrap(),
        vec![link.clone()]
    );
    assert_eq!(cold.find_backlinks(good).unwrap(), vec![link]);
    assert!(cold.find_backlinks(missing).unwrap().is_empty());
}
