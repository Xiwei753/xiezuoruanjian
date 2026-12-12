#![allow(clippy::unwrap_used, clippy::expect_used)] // 测试/基准夹具允许直接解包。
use tempfile::tempdir;
use writer_core::api::{
    types::{
        AnnotationLinkResolutionStateDto::{Exists, Missing},
        AnnotationTargetDto, StarMapPathSegmentDto, StarMapPointDto, StarMapTargetDetailDto,
        StarMapTargetPathDto,
    },
    WriterCoreApi,
};

#[test]
fn canvas_link_distinguishes_reachable_and_removed_nested_targets() {
    let tmp = tempdir().unwrap();
    let projects = tmp.path().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    let api = WriterCoreApi::new(tmp.path(), &projects);
    let root = api
        .create_starmap("Synthetic root", "", None)
        .unwrap()
        .starmap_id;
    let embedded = api
        .create_starmap_child_embed(&root, "Synthetic child", StarMapPointDto { x: 0.0, y: 0.0 })
        .unwrap();
    let embed_id = embedded.embed.instance_id;
    let target = |segments, detail| AnnotationTargetDto {
        object_ref: None,
        canvas_route: Some(StarMapTargetPathDto {
            starmap_id: root.clone(),
            segments,
            target: detail,
        }),
    };
    let root_target = target(
        vec![],
        StarMapTargetDetailDto {
            kind: "starmap".into(),
            ..Default::default()
        },
    );
    let segments = vec![StarMapPathSegmentDto {
        kind: "enterEmbed".into(),
        instance_id: Some(embed_id.clone()),
        node_id: None,
    }];
    let nested = target(
        segments.clone(),
        StarMapTargetDetailDto {
            kind: "starmap".into(),
            ..Default::default()
        },
    );
    assert_eq!(api.resolve_link(root_target.clone()).unwrap().state, Exists);
    assert_eq!(api.resolve_link(nested.clone()).unwrap().state, Exists);
    let nonexistent_node = target(
        segments,
        StarMapTargetDetailDto {
            kind: "node".into(),
            node_id: Some("missing-fixture-node".into()),
            ..Default::default()
        },
    );
    assert_eq!(
        api.resolve_link(nonexistent_node.clone()).unwrap().state,
        Missing
    );
    assert!(api.delete_starmap_embed(&root, &embed_id).unwrap());
    drop(api);
    let cold = WriterCoreApi::new(tmp.path(), &projects);
    assert_eq!(cold.resolve_link(root_target).unwrap().state, Exists);
    assert_eq!(cold.resolve_link(nested).unwrap().state, Missing);
    assert_eq!(cold.resolve_link(nonexistent_node).unwrap().state, Missing);
}
