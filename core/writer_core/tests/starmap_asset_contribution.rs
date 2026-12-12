#![allow(clippy::unwrap_used, clippy::expect_used)] // 测试/基准夹具允许直接解包。
use writer_core::api::types::{
    StarMapNodeDto, StarMapNodeKindDto, StarMapNodePatchDto, StarMapPointDto,
};
use writer_core::api::WriterCoreApi;
use writer_core::writing_stats::contribution::{
    with_mutation_context, ContributionEvent, ContributionObjectSnapshot, ContributionObjectType,
    ContributionOperation, MutationContext,
};
use writer_core::writing_stats::projection::project_contribution_history;

const START: &str = "1970-01-01";
const END: &str = "2100-12-31";

#[test]
fn shared_instances_do_not_multiply_contributed_text() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let projects = temp.path().join("projects");
    std::fs::create_dir(&projects)?;
    let api = WriterCoreApi::new(temp.path(), &projects);
    let original = api.create_starmap("Original", "", None)?.starmap_id;
    let second = api.create_starmap("Second", "", None)?.starmap_id;
    let third = api.create_starmap("Third", "", None)?.starmap_id;
    let node = api.add_starmap_node(
        &original,
        StarMapNodeDto {
            id: "n_contribution_fixture".to_string(),
            asset_id: String::new(),
            title: "甲乙".to_string(),
            kind: StarMapNodeKindDto::Note,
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
    )?;
    let query = |actor: Option<&str>| {
        api.get_contribution_stats(START, END, None, actor, Some("starmap_node"), None)
    };
    let initial = query(Some("human"))?;
    assert_eq!(initial.total.inserted_chars, 2);
    assert_eq!(initial.retained_total_chars, 2);

    let reference = with_mutation_context(MutationContext::mcp(), || {
        api.add_starmap_node_reference(&second, &node.asset_id, 10.0, 0.0)
    })?;
    let other_reference = with_mutation_context(MutationContext::mcp(), || {
        api.add_starmap_node_reference(&third, &node.asset_id, 10.0, 0.0)
    })?;
    let placed = query(None)?;
    assert_eq!(placed.total.linked_objects, 2);
    assert_eq!(placed.total.inserted_chars, 2);
    assert_eq!(placed.retained_total_chars, 2);
    assert_eq!(query(Some("ai"))?.retained_total_chars, 0);

    with_mutation_context(MutationContext::mcp(), || {
        let patch: StarMapNodePatchDto = serde_json::from_value(serde_json::json!({
            "title": "甲乙丙",
            "expectedDefinitionRevision": reference.definition_revision,
        }))?;
        api.update_starmap_node(&second, &reference.id, patch)
    })?;
    let renamed = query(None)?;
    assert_eq!(renamed.total.inserted_chars, 3);
    assert_eq!(renamed.retained_total_chars, 3);
    assert_eq!(query(Some("human"))?.retained_total_chars, 2);
    assert_eq!(query(Some("ai"))?.retained_total_chars, 1);

    for (map, id) in [
        (&original, &node.id),
        (&second, &reference.id),
        (&third, &other_reference.id),
    ] {
        assert!(api.delete_starmap_node(map, id)?);
    }
    let cold = WriterCoreApi::new(temp.path(), &projects);
    let readback =
        cold.get_contribution_stats(START, END, None, None, Some("starmap_node"), None)?;
    assert_eq!(readback.total.deleted_objects, 3);
    assert_eq!(readback.total.deleted_chars, 0);
    assert_eq!(readback.retained_total_chars, 3);
    assert_eq!(
        readback
            .actors
            .iter()
            .find(|actor| actor.actor == "human")
            .map(|actor| actor.retained_chars),
        Some(2)
    );
    assert_eq!(
        readback
            .actors
            .iter()
            .find(|actor| actor.actor == "ai")
            .map(|actor| actor.retained_chars),
        Some(1)
    );
    Ok(())
}

#[test]
fn old_reference_copy_and_removal_facts_do_not_invent_text_changes() {
    let context = MutationContext::mcp();
    let mut placed = ContributionEvent::new(
        &context,
        "",
        ContributionObjectType::StarMapNode,
        "placement",
        ContributionOperation::Link,
        Some("synthetic".to_string()),
        None,
        Some(ContributionObjectSnapshot::text("1", "Shared", "已有文字")),
    );
    let mut removed = ContributionEvent::new(
        &context,
        "",
        ContributionObjectType::StarMapNode,
        "placement",
        ContributionOperation::Delete,
        Some("synthetic".to_string()),
        Some(ContributionObjectSnapshot::text("1", "Shared", "已有文字")),
        None,
    );
    // 模拟旧版实际落盘的数据；不能只修当前新事件而让历史统计继续失真。
    placed.inserted_chars = 4;
    placed.text_after = Some("已有文字".to_string());
    removed.deleted_chars = 4;
    removed.text_before = Some("已有文字".to_string());

    let mut copied = ContributionEvent::new(
        &context,
        "",
        ContributionObjectType::StarMapNode,
        "copied",
        ContributionOperation::Copy,
        Some("synthetic".to_string()),
        None,
        Some(ContributionObjectSnapshot::text("1", "Shared", "已有文字")),
    );
    copied.inserted_chars = 4;
    copied.text_after = Some("已有文字".to_string());

    let counts = project_contribution_history(&[placed, removed, copied], &[]).total;
    assert_eq!(counts.created_objects, 1);
    assert_eq!(counts.linked_objects, 1);
    assert_eq!(counts.deleted_objects, 1);
    assert_eq!(counts.inserted_chars, 0);
    assert_eq!(counts.deleted_chars, 0);
}

#[test]
fn canvas_identifies_and_removes_an_instance_whose_definition_is_absent(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let projects = temp.path().join("projects");
    std::fs::create_dir(&projects)?;
    let api = WriterCoreApi::new(temp.path(), &projects);
    let map = api.create_starmap("Synthetic canvas", "", None)?.starmap_id;
    let add = |id: &str, title: &str| {
        api.add_starmap_node(
            &map,
            StarMapNodeDto {
                id: id.to_string(),
                asset_id: String::new(),
                title: title.to_string(),
                kind: StarMapNodeKindDto::Note,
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
    };
    let broken = add("n_test_missing", "Fixture with missing definition")?;
    let intact = add("n_test_intact", "n_test_intact")?;
    use writer_core::starmap::library::{delete_node_definition, load_node_definition};
    delete_node_definition(temp.path(), &broken.asset_id)?;
    let cold = WriterCoreApi::new(temp.path(), &projects);
    let (before, missing) = cold.get_starmap_canvas_graph(&map)?;
    assert_eq!(missing.as_slice(), std::slice::from_ref(&broken.id));
    let instance = before
        .nodes
        .iter()
        .find(|node| node.id == broken.id)
        .unwrap();
    assert_eq!(instance.title, broken.asset_id);
    assert!(
        load_node_definition(temp.path(), &broken.asset_id)?.is_none(),
        "read-only view must not fabricate a definition"
    );
    assert!(cold.delete_starmap_node_expected(&map, &broken.id, Some(instance.updated_at))?);
    let reopened = WriterCoreApi::new(temp.path(), &projects);
    let (after, missing) = reopened.get_starmap_canvas_graph(&map)?;
    assert!(missing.is_empty());
    assert_eq!(after.nodes.len(), 1);
    assert_eq!(after.nodes[0].id, intact.id);
    assert!(load_node_definition(temp.path(), &broken.asset_id)?.is_none());
    Ok(())
}
