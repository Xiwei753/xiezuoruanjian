//! Canvas instance title projection, without transferring a graph DTO.
use super::{AnnotationObjectKindDto, AnnotationObjectRefDto, WriterCoreApi};
use crate::api::types::StarMapPointDto;
use crate::starmap::semantic::StarMapNodeContent;
use crate::starmap::types::{StarMapNode, StarMapNodeKind, StarMapPoint};
use crate::storage::{ensure_workspace_repo, git_repo_layout::GitRepoLayout, git_runtime};

#[test]
fn canvas_instance_title_batch_preserves_order_and_missing_instances() {
    git_runtime::ensure_initialized().unwrap();
    let root = tempfile::tempdir().unwrap();
    let projects = root.path().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    ensure_workspace_repo(&GitRepoLayout::new(root.path().to_path_buf())).unwrap();
    let api = WriterCoreApi::new(root.path(), &projects);
    let host = api.create_starmap("宿主", "", None).unwrap().starmap_id;
    let node = StarMapNode {
        id: "fixture-node".into(),
        asset_id: "fixture-node".into(),
        title: "节点标题".into(),
        kind: StarMapNodeKind::Concept,
        payload: None,
        content: StarMapNodeContent::Empty,
        anchors: vec![],
        portal: None,
        position: StarMapPoint { x: 0.0, y: 0.0 },
        style: Default::default(),
        provenance: Default::default(),
        created_at: 0,
        updated_at: 0,
        definition_revision: 0,
    };
    let node = api
        .add_starmap_node(&host, node.into(), 0.0, 0.0)
        .unwrap();
    let child = api
        .create_starmap_child_embed(&host, "子图", StarMapPointDto { x: 300.0, y: 0.0 })
        .unwrap();
    let reference = |kind, id: &str| AnnotationObjectRefDto {
        kind,
        project_id: None,
        starmap_id: Some(host.clone()),
        object_id: id.to_string(),
        anchor_id: None,
    };
    let n = reference(AnnotationObjectKindDto::NodeInstance, &node.id);
    let e = reference(
        AnnotationObjectKindDto::EmbedInstance,
        &child.embed.instance_id,
    );
    let missing = reference(AnnotationObjectKindDto::NodeInstance, "missing");
    assert_eq!(
        api.starmap_instance_titles(&host, vec![e, n.clone(), missing, n.clone()])
            .unwrap(),
        vec![
            child.embed.label.unwrap_or_default(),
            node.title.clone(),
            String::new(),
            node.title
        ]
    );
    assert!(api
        .starmap_instance_titles("another-map", vec![n.clone()])
        .is_err());
    api.delete_starmap_node(&host, &node.id).unwrap();
    assert_eq!(
        api.starmap_instance_titles(&host, vec![n]).unwrap(),
        vec![String::new()]
    );
}
