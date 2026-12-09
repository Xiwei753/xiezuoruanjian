//! Scoped access to workspace-global node materials from the local MCP.

use super::{invalid, ApiResult, WriterCoreApi};
use crate::api::types::{
    McpGlobalStarmapMaterialDto, McpStarmapMaterialFolderDto, McpStarmapMaterialPlacementDto,
    McpStarmapMaterialReferenceDto, McpStarmapMaterialScope, McpStarmapMaterialSelection,
    StarMapNodeDto, StarMapPointDto,
};
use crate::starmap::library;
use crate::starmap::types::{
    StarMapAssetKind, StarMapAssetRef, StarMapAssetScope, StarMapLibraryEntry, StarMapLibraryFolder,
};
use crate::storage::WorkspaceWriteLock;

const GLOBAL_SCOPE_JSON: &str = r#"{"kind":"global"}"#;

pub(super) fn require_canvas(ids: &[String], starmap_id: &str) -> ApiResult<()> {
    if ids.iter().any(|id| id == starmap_id) {
        Ok(())
    } else {
        Err(invalid(
            "canvas is outside the authorized MCP starmap scope",
        ))
    }
}

fn material(
    starmap_id: &str,
    node: &StarMapNodeDto,
    entry: &StarMapLibraryEntry,
) -> McpGlobalStarmapMaterialDto {
    McpGlobalStarmapMaterialDto {
        starmap_id: starmap_id.to_string(),
        node_id: node.id.clone(),
        asset_id: node.asset_id.clone(),
        title: node.title.clone(),
        folder_id: entry.parent_folder_id.clone(),
        registered: !entry.automatically_added,
        definition_revision: node.definition_revision,
        library_revision: entry.updated_at,
    }
}

impl WriterCoreApi {
    pub(super) fn mcp_material_canvas_ids(
        &self,
        scope: McpStarmapMaterialScope<'_>,
    ) -> ApiResult<Vec<String>> {
        let ids = self.mcp_authorized_starmap_ids(scope.project_id, scope.root_starmap_id)?;
        if let Some(root) = scope.root_starmap_id {
            let resolved = self.resolve_starmap_navigation(root.to_string(), scope.segments)?;
            require_canvas(&ids, &resolved.current_starmap_id)?;
        }
        Ok(ids)
    }

    fn mcp_global_material_node(
        &self,
        starmap_id: &str,
        node_id: &str,
    ) -> ApiResult<(StarMapNodeDto, StarMapLibraryEntry)> {
        let node = self
            .get_starmap_graph(starmap_id)?
            .nodes
            .into_iter()
            .find(|node| node.id == node_id)
            .ok_or_else(|| invalid("material source node does not exist on that canvas"))?;
        let target = StarMapAssetRef::node(node.asset_id.as_str());
        let entry = library::find_library_entry(&self.app_data_root, &target)?
            .filter(|entry| entry.scope == StarMapAssetScope::Global)
            .ok_or_else(|| invalid("source node is not backed by a workspace-global material"))?;
        Ok((node, entry))
    }

    fn mcp_selected_global_material(
        &self,
        source: McpStarmapMaterialSelection<'_>,
    ) -> ApiResult<(StarMapNodeDto, StarMapLibraryEntry)> {
        let (node, entry) = self.mcp_global_material_node(source.starmap_id, source.node_id)?;
        if node.asset_id != source.expected_asset_id
            || node.definition_revision != source.expected_definition_revision
        {
            return Err(invalid("source material changed; list materials again"));
        }
        Ok((node, entry))
    }

    /// Returns one row per shared global asset present on this authorized canvas.
    /// Other entries, folder names and manuscripts are not read into the response.
    pub fn mcp_list_global_starmap_materials(
        &self,
        scope: McpStarmapMaterialScope<'_>,
        starmap_id: &str,
    ) -> ApiResult<Vec<McpGlobalStarmapMaterialDto>> {
        let ids = self.mcp_material_canvas_ids(scope)?;
        require_canvas(&ids, starmap_id)?;
        let graph = self.get_starmap_graph(starmap_id)?;
        let index = library::load_library_index(&self.app_data_root)?;
        let global: std::collections::HashMap<_, _> = index
            .entries
            .iter()
            .filter(|entry| {
                entry.scope == StarMapAssetScope::Global
                    && entry.target.kind == StarMapAssetKind::Node
            })
            .map(|entry| (entry.target.asset_id.as_str(), entry))
            .collect();
        let mut seen = std::collections::HashSet::new();
        Ok(graph
            .nodes
            .iter()
            .filter_map(|node| {
                let entry = global.get(node.asset_id.as_str())?;
                seen.insert(node.asset_id.as_str())
                    .then(|| material(starmap_id, node, entry))
            })
            .collect())
    }

    /// Reverse references are restricted to the same authorized graph set.
    pub fn mcp_list_global_starmap_material_references(
        &self,
        scope: McpStarmapMaterialScope<'_>,
        starmap_id: &str,
        node_id: &str,
    ) -> ApiResult<Vec<McpStarmapMaterialReferenceDto>> {
        let ids = self.mcp_material_canvas_ids(scope)?;
        require_canvas(&ids, starmap_id)?;
        let (_, entry) = self.mcp_global_material_node(starmap_id, node_id)?;
        let refs = library::instances_for_asset(&self.app_data_root, &entry.target.asset_id)?;
        Ok(refs
            .into_iter()
            .filter(|item| ids.contains(&item.starmap_id))
            .map(|item| McpStarmapMaterialReferenceDto {
                starmap_id: item.starmap_id,
                node_id: item.instance_id,
                asset_id: item.asset_id,
            })
            .collect())
    }

    /// Creates a new top-level folder. Does not enumerate any other folders.
    pub fn mcp_create_global_starmap_material_folder(
        &self,
        scope: McpStarmapMaterialScope<'_>,
        starmap_id: &str,
        name: &str,
    ) -> ApiResult<McpStarmapMaterialFolderDto> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 120 || name.chars().any(char::is_control) {
            return Err(invalid(
                "folder name must be 1–120 characters without control characters",
            ));
        }
        let _lock = WorkspaceWriteLock::acquire(&self.app_data_root)?;
        require_canvas(&self.mcp_material_canvas_ids(scope)?, starmap_id)?;
        let folder: StarMapLibraryFolder = serde_json::from_str(
            &self.create_starmap_library_folder_json(GLOBAL_SCOPE_JSON, None, name)?,
        )?;
        Ok(McpStarmapMaterialFolderDto {
            folder_id: folder.folder_id,
            name: folder.name,
            revision: folder.updated_at,
        })
    }

    /// Publish an existing global definition in the reuse directory; optionally
    /// categorize its one backing entry. Never promotes a project-owned entry.
    pub fn mcp_register_global_starmap_material(
        &self,
        scope: McpStarmapMaterialScope<'_>,
        source: McpStarmapMaterialSelection<'_>,
        expected_library_revision: u64,
        folder_id: Option<String>,
    ) -> ApiResult<McpGlobalStarmapMaterialDto> {
        let _lock = WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let starmap_id = source.starmap_id;
        require_canvas(&self.mcp_material_canvas_ids(scope)?, starmap_id)?;
        let (node, entry) = self.mcp_selected_global_material(source)?;
        if entry.updated_at != expected_library_revision {
            return Err(invalid("library entry changed; list materials again"));
        }
        let destination = folder_id.or_else(|| entry.parent_folder_id.clone());
        let entry = if entry.automatically_added || destination != entry.parent_folder_id {
            serde_json::from_str(&self.move_starmap_library_entry_json(
                &entry.entry_id,
                GLOBAL_SCOPE_JSON,
                destination,
            )?)?
        } else {
            entry
        };
        Ok(material(starmap_id, &node, &entry))
    }

    /// Add a fresh instance of the registered definition, while checking the
    /// existing source and destination under one workspace write lock.
    pub fn mcp_insert_global_starmap_material_reference(
        &self,
        scope: McpStarmapMaterialScope<'_>,
        source: McpStarmapMaterialSelection<'_>,
        target_starmap_id: &str,
        position: StarMapPointDto,
    ) -> ApiResult<McpStarmapMaterialPlacementDto> {
        if !position.x.is_finite() || !position.y.is_finite() {
            return Err(invalid("material position must be finite"));
        }
        let _lock = WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let ids = self.mcp_material_canvas_ids(scope)?;
        require_canvas(&ids, source.starmap_id)?;
        require_canvas(&ids, target_starmap_id)?;
        let (node, entry) = self.mcp_selected_global_material(source)?;
        if entry.automatically_added {
            return Err(invalid(
                "register material before inserting a shared reference",
            ));
        }
        let inserted = self.add_starmap_node_reference(
            target_starmap_id,
            &node.asset_id,
            position.x,
            position.y,
        )?;
        Ok(McpStarmapMaterialPlacementDto {
            starmap_id: target_starmap_id.to_string(),
            node_id: inserted.id,
            asset_id: inserted.asset_id,
            revision: inserted.updated_at,
        })
    }
}
