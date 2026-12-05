use writer_core::api::types::{
    McpGlobalStarmapMaterialDto, McpStarmapMaterialScope, McpStarmapMaterialSelection, StarMapNodeDto, StarMapNodeKindDto,
    StarMapPointDto,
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
fn global_material_writes_require_authorized_witnesses_and_reuse_the_definition()
    -> Result<(), Box<dyn std::error::Error>>
{
    let temp = tempfile::tempdir()?;
    let projects = temp.path().join("projects");
    std::fs::create_dir(&projects)?;
    let api = WriterCoreApi::new(temp.path(), &projects);
    let root = api.create_starmap("Authorized root", "", None)?.starmap_id;
    let point = || StarMapPointDto { x: 0.0, y: 0.0 };
    let child = api.create_starmap_child_embed(&root, "Child", point())?.starmap.starmap_id;
    let foreign = api.create_starmap("Unrelated map", "", None)?.starmap_id;
    let scope = || McpStarmapMaterialScope {
        project_id: None,
        root_starmap_id: Some(&root),
        segments: Vec::new(),
    };
    let source = api.add_starmap_node(&root, StarMapNodeDto {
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
    }, 0.0, 0.0)?;
    let view = api.mcp_list_global_starmap_materials(scope(), &root)?;
    assert_eq!(view.len(), 1);
    let row = &view[0];

    let unbound = McpStarmapMaterialScope { project_id: None, root_starmap_id: None, segments: Vec::new() };
    assert!(api.mcp_list_global_starmap_materials(unbound, &root).is_err());
    assert!(api.mcp_list_global_starmap_materials(scope(), &foreign).is_err());
    assert!(api.mcp_create_global_starmap_material_folder(scope(), &foreign, "Denied").is_err());
    let folder = api.mcp_create_global_starmap_material_folder(scope(), &root, "Synthetic folder")?;
    assert!(api.mcp_register_global_starmap_material(
        scope(), candidate(&root, row), row.library_revision.saturating_add(1), Some(folder.folder_id.clone()),
    ).is_err());
    let registered = api.mcp_register_global_starmap_material(
        scope(), candidate(&root, row), row.library_revision, Some(folder.folder_id.clone()),
    )?;
    assert!(registered.registered);
    assert_eq!(registered.folder_id.as_deref(), Some(folder.folder_id.as_str()));
    assert!(api.mcp_insert_global_starmap_material_reference(
        scope(), candidate(&foreign, row), &child, point(),
    ).is_err());
    assert!(api.mcp_insert_global_starmap_material_reference(
        scope(), candidate(&root, row), &foreign, point(),
    ).is_err());
    let placed = api.mcp_insert_global_starmap_material_reference(
        scope(), candidate(&root, row), &child, point(),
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
