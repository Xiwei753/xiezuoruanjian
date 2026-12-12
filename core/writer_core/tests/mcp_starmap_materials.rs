#![allow(clippy::unwrap_used, clippy::expect_used)] // 测试/基准夹具允许直接解包。
use writer_core::api::types::{
    McpGlobalStarmapMaterialDto, McpStarmapMaterialScope, McpStarmapMaterialSelection,
    StarMapNodeDto, StarMapNodeKindDto, StarMapPointDto,
};
use writer_core::api::WriterCoreApi;

fn candidate<'a>(
    owner: &'a str,
    row: &'a McpGlobalStarmapMaterialDto,
) -> McpStarmapMaterialSelection<'a> {
    McpStarmapMaterialSelection {
        starmap_id: owner,
        node_id: &row.node_id,
        expected_asset_id: &row.asset_id,
        expected_definition_revision: row.definition_revision,
    }
}

#[test]
fn global_material_writes_require_authorized_witnesses_and_reuse_the_definition(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let projects = temp.path().join("projects");
    std::fs::create_dir(&projects)?;
    let api = WriterCoreApi::new(temp.path(), &projects);
    let root = api.create_starmap("Authorized root", "", None)?.starmap_id;
    let point = || StarMapPointDto { x: 0.0, y: 0.0 };
    let child = api
        .create_starmap_child_embed(&root, "Child", point())?
        .starmap
        .starmap_id;
    let foreign = api.create_starmap("Unrelated map", "", None)?.starmap_id;
    let scope = || McpStarmapMaterialScope {
        project_id: None,
        root_starmap_id: Some(&root),
        segments: Vec::new(),
    };
    let source = api.add_starmap_node(
        &root,
        StarMapNodeDto {
            id: "n_mcp_material_fixture".to_string(),
            asset_id: String::new(),
            title: "Synthetic source material".to_string(),
            kind: StarMapNodeKindDto::Character,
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
        },
        0.0,
        0.0,
    )?;
    let view = api.mcp_list_global_starmap_materials(scope(), &root)?;
    assert_eq!(view.len(), 1);
    let row = &view[0];

    let unbound = McpStarmapMaterialScope {
        project_id: None,
        root_starmap_id: None,
        segments: Vec::new(),
    };
    assert!(api
        .mcp_list_global_starmap_materials(unbound, &root)
        .is_err());
    assert!(api
        .mcp_list_global_starmap_materials(scope(), &foreign)
        .is_err());
    assert!(api
        .mcp_create_global_starmap_material_folder(scope(), &foreign, "Denied")
        .is_err());
    let folder =
        api.mcp_create_global_starmap_material_folder(scope(), &root, "Synthetic folder")?;
    assert!(api
        .mcp_register_global_starmap_material(
            scope(),
            candidate(&root, row),
            row.library_revision.saturating_add(1),
            Some(folder.folder_id.clone()),
        )
        .is_err());
    let registered = api.mcp_register_global_starmap_material(
        scope(),
        candidate(&root, row),
        row.library_revision,
        Some(folder.folder_id.clone()),
    )?;
    assert!(registered.registered);
    assert_eq!(
        registered.folder_id.as_deref(),
        Some(folder.folder_id.as_str())
    );
    assert!(api
        .mcp_insert_global_starmap_material_reference(
            scope(),
            candidate(&foreign, row),
            &child,
            point(),
        )
        .is_err());
    assert!(api
        .mcp_insert_global_starmap_material_reference(
            scope(),
            candidate(&root, row),
            &foreign,
            point(),
        )
        .is_err());
    let placed = api.mcp_insert_global_starmap_material_reference(
        scope(),
        candidate(&root, row),
        &child,
        point(),
    )?;
    assert_ne!(source.id, placed.node_id);
    assert_eq!(source.asset_id, placed.asset_id);

    // The unrestricted native API can add a reference elsewhere; the MCP
    // reverse lookup must not disclose either that canvas or its instance.
    api.add_starmap_node_reference(&foreign, &source.asset_id, 0.0, 0.0)?;
    let references = api.mcp_list_global_starmap_material_references(scope(), &root, &source.id)?;
    assert_eq!(references.len(), 2);
    assert!(references.iter().any(|item| item.node_id == placed.node_id));
    assert!(references.iter().all(|item| item.starmap_id != foreign));
    Ok(())
}

use std::collections::HashSet;
use writer_core::api::types::{
    AnnotationObjectKindDto, AnnotationObjectRefDto, AnnotationTargetDto, McpNodeMaterialLibrary,
    McpNodeMaterialPatch,
};

#[test]
fn node_material_body_crud_preserves_instances_and_rejects_stale_or_referenced_deletion(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let projects = temp.path().join("projects");
    std::fs::create_dir(&projects)?;
    let api = WriterCoreApi::new(temp.path(), &projects);
    let root = api.create_starmap("Synthetic root", "", None)?.starmap_id;
    let child = api
        .create_starmap_child_embed(&root, "Synthetic child", StarMapPointDto { x: 0.0, y: 0.0 })?
        .starmap
        .starmap_id;
    let outside = api.create_starmap("Other root", "", None)?.starmap_id;
    let scope = || McpStarmapMaterialScope {
        project_id: None,
        root_starmap_id: Some(&root),
        segments: Vec::new(),
    };
    let library = McpNodeMaterialLibrary::Global;
    let created = api.mcp_create_node_library_material(
        scope(),
        library,
        "Test definition".into(),
        StarMapNodeKindDto::Character,
        Some("Test summary".into()),
        Some("Synthetic material text".into()),
    )?;
    let id = created.asset_id.as_str();
    assert!(api.get_starmap_graph(&root)?.nodes.is_empty());
    assert!(api
        .mcp_list_node_library_materials(scope(), library, Some(&root), &HashSet::new())?
        .is_empty());
    let observed = HashSet::from([id.to_string()]);
    let before_placement = api.mcp_update_node_library_material(
        scope(),
        library,
        id,
        created.revision,
        McpNodeMaterialPatch {
            title: None,
            body: Some("Replaced".into()),
            summary: Some(String::new()),
        },
    )?;
    assert_eq!(before_placement.body.as_deref(), Some("Replaced"));
    assert_eq!(before_placement.summary, None);
    assert!(api
        .mcp_delete_node_library_material(scope(), library, id, created.revision)
        .is_err());
    let placed = api.mcp_place_node_library_material(
        scope(),
        library,
        id,
        before_placement.revision,
        &child,
        StarMapPointDto { x: 5.0, y: 8.0 },
    )?;
    let second = api.mcp_place_node_library_material(
        scope(),
        library,
        id,
        before_placement.revision,
        &root,
        StarMapPointDto { x: 10.0, y: 11.0 },
    )?;
    assert_ne!(placed.node_id, second.node_id);
    assert_eq!(placed.asset_id, second.asset_id);
    let view =
        api.mcp_list_node_library_materials(scope(), library, Some(&root), &HashSet::new())?;
    assert_eq!(view.len(), 1);
    assert_eq!(view[0].asset_id, id);
    let edited = api.mcp_update_node_library_material(
        scope(),
        library,
        id,
        before_placement.revision,
        McpNodeMaterialPatch {
            title: Some("Reused material".into()),
            body: None,
            summary: None,
        },
    )?;
    assert!(edited.revision > before_placement.revision);
    let actual = api.get_starmap_graph(&child)?.nodes.remove(0);
    assert_eq!(actual.title, edited.title);
    assert_eq!((actual.position.x, actual.position.y), (5.0, 8.0));
    assert_eq!(actual.updated_at, placed.revision);
    assert!(api
        .mcp_delete_node_library_material(scope(), library, id, edited.revision)
        .is_err());
    let unrelated = api.add_starmap_node_reference(&outside, id, 0.0, 0.0)?;
    assert!(api
        .mcp_update_node_library_material(
            scope(),
            library,
            id,
            edited.revision,
            McpNodeMaterialPatch {
                title: Some("Denied".into()),
                summary: None,
                body: None
            },
        )
        .is_err());
    for (map, instance) in [
        (&root, &second.node_id),
        (&child, &placed.node_id),
        (&outside, &unrelated.id),
    ] {
        api.delete_starmap_node(map, instance)?;
    }

    // A workspace-global annotation link cannot be orphaned by deleting
    // the last remaining library definition, even with zero canvas instances.
    let protected = AnnotationObjectRefDto {
        kind: AnnotationObjectKindDto::NodeAsset,
        project_id: None,
        starmap_id: None,
        object_id: id.to_string(),
        anchor_id: None,
    };
    let link = api.create_link(
        AnnotationObjectRefDto {
            kind: AnnotationObjectKindDto::StarMap,
            project_id: None,
            starmap_id: None,
            object_id: root.clone(),
            anchor_id: None,
        },
        AnnotationTargetDto {
            object_ref: Some(protected),
            canvas_route: None,
        },
    )?;
    assert!(api
        .mcp_delete_node_library_material(scope(), library, id, edited.revision)
        .is_err());
    let editor_scope = api.create_project("Synthetic link editor")?.id;
    api.delete_link(editor_scope, link.link_id)?;
    assert_eq!(
        api.mcp_list_node_library_materials(scope(), library, None, &observed)?
            .len(),
        1
    );
    assert!(api.mcp_delete_node_library_material(scope(), library, id, edited.revision)?);
    assert!(api
        .mcp_list_node_library_materials(scope(), library, None, &observed)?
        .is_empty());
    Ok(())
}

#[test]
fn only_full_project_scope_can_enumerate_unplaced_project_definitions(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let projects = temp.path().join("projects");
    std::fs::create_dir(&projects)?;
    let api = WriterCoreApi::new(temp.path(), &projects);
    let project = api.create_project("Synthetic project")?.id;
    let other = api.create_project("Other project")?.id;
    let root = api.create_starmap("Project root", "", None)?.starmap_id;
    api.bind_starmap_to_project(&root, &project)?;
    let scope = |project_id, root_starmap_id| McpStarmapMaterialScope {
        project_id: Some(project_id),
        root_starmap_id,
        segments: Vec::new(),
    };
    let library = McpNodeMaterialLibrary::Project;
    let material = api.mcp_create_node_library_material(
        scope(&project, None),
        library,
        "Unplaced material".into(),
        StarMapNodeKindDto::Note,
        None,
        None,
    )?;
    let seen = HashSet::new();
    assert_eq!(
        api.mcp_list_node_library_materials(scope(&project, None), library, None, &seen)?
            .len(),
        1
    );
    assert!(api
        .mcp_list_node_library_materials(scope(&project, Some(&root)), library, None, &seen)?
        .is_empty());
    assert!(api
        .mcp_list_node_library_materials(scope(&other, None), library, None, &seen)?
        .is_empty());
    assert!(api
        .mcp_delete_node_library_material(
            scope(&other, None),
            library,
            &material.asset_id,
            material.revision
        )
        .is_err());
    assert!(api.mcp_delete_node_library_material(
        scope(&project, None),
        library,
        &material.asset_id,
        material.revision
    )?);
    Ok(())
}
