#![allow(clippy::unwrap_used)]

use writer_core::api::types::{AnnotationObjectKindDto, AnnotationObjectRefDto, StarMapPointDto};
use writer_core::api::WriterCoreApi;
use writer_core::storage::git_repo_layout::GitRepoLayout;
use writer_core::storage::{ensure_workspace_repo, git_runtime};

#[test]
fn reference_titles_follow_exact_entrances_without_migrating_graphs() {
    git_runtime::ensure_initialized().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let projects = root.join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    ensure_workspace_repo(&GitRepoLayout::new(root.to_path_buf())).unwrap();
    let api = WriterCoreApi::new(root, &projects);
    let host = api.create_starmap("Host", "", None).unwrap().starmap_id;
    let child = api.create_starmap("Child", "", None).unwrap().starmap_id;
    let first = api
        .embed_existing_starmap(&host, &child, StarMapPointDto { x: 0.0, y: 0.0 })
        .unwrap();
    api.update_starmap_embed(
        &host,
        &first.instance_id,
        serde_json::from_value(serde_json::json!({"label": "Named entrance"})).unwrap(),
    )
    .unwrap();
    let mut mirror = first.clone();
    mirror.instance_id = "em_title_mirror".into();
    mirror.label = None;
    mirror.position = StarMapPointDto { x: 50.0, y: 100.0 };
    let second = api.add_starmap_embed(&host, mirror).unwrap();
    let embed_ref = |object_id: &str| {
        Some(AnnotationObjectRefDto {
            kind: AnnotationObjectKindDto::EmbedInstance,
            project_id: None,
            starmap_id: Some(host.clone()),
            object_id: object_id.to_owned(),
            anchor_id: None,
        })
    };
    let labels = || {
        api.annotation_reference_titles(vec![
            embed_ref(&first.instance_id),
            embed_ref(&second.instance_id),
            embed_ref("em_missing"),
            embed_ref(&first.instance_id),
        ])
        .unwrap()
    };
    assert_eq!(
        labels(),
        vec![
            Some("Named entrance".into()),
            Some("Child".into()),
            None,
            Some("Named entrance".into())
        ]
    );
    api.rename_starmap(&child, "New child title").unwrap();
    assert_eq!(labels()[1].as_deref(), Some("New child title"));
    assert_eq!(labels()[0].as_deref(), Some("Named entrance"));

    let path = root.join("starmaps").join(&host).join("graph.json");
    let mut legacy: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    legacy["schemaVersion"] = "3".into();
    let original = serde_json::to_vec(&legacy).unwrap();
    std::fs::write(&path, &original).unwrap();
    assert_eq!(labels(), vec![None, None, None, None]);
    assert_eq!(std::fs::read(&path).unwrap(), original);
}
