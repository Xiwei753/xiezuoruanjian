//! Scoped CRUD for node definitions. An instance is never the object being deleted.

use std::collections::HashSet;

use super::{invalid, ApiResult, WriterCoreApi};
use crate::annotations::{AnnotationStore, ObjectRef};
use crate::api::types::{
    McpNodeMaterialDto, McpNodeMaterialLibrary, McpNodeMaterialPatch,
    McpStarmapMaterialPlacementDto, McpStarmapMaterialScope, StarMapNodeContentDto,
    StarMapNodeKindDto, StarMapNodePatchDto, StarMapPointDto,
};
use crate::starmap::library;
use crate::starmap::semantic::{StarMapNodeContent, StarMapProvenance, StarMapSourceKind};
use crate::starmap::types::{
    StarMapAssetKind, StarMapAssetRef, StarMapAssetScope, StarMapLibraryEntry,
    StarMapNodeDefinition, StarMapNodeReference,
};
use crate::storage::{workspace_git::WorkspaceChangeSet, WorkspaceWriteLock};
use crate::writing_stats::ContributionOperation;

fn title(value: String) -> ApiResult<String> {
    let value = value.trim();
    if value.is_empty() || value.chars().any(char::is_control) {
        return Err(invalid(
            "material title must be non-empty text without control characters",
        ));
    }
    Ok(value.to_string())
}

fn dto(definition: &StarMapNodeDefinition, library: McpNodeMaterialLibrary) -> McpNodeMaterialDto {
    let (summary, body) = match &definition.content {
        StarMapNodeContent::Inline { summary, body } => (summary.clone(), body.clone()),
        _ => (None, None),
    };
    McpNodeMaterialDto {
        asset_id: definition.asset_id.clone(),
        library,
        title: definition.title.clone(),
        kind: definition.kind.clone().into(),
        summary,
        body,
        revision: definition.revision(),
    }
}

fn apply_patch(
    definition: &mut StarMapNodeDefinition,
    patch: McpNodeMaterialPatch,
) -> ApiResult<bool> {
    let mut changed = false;
    if let Some(value) = patch.title {
        let value = title(value)?;
        changed = definition.title != value;
        definition.title = value;
    }
    if patch.body.is_some() || patch.summary.is_some() {
        let (old_summary, old_body) = match &definition.content {
            StarMapNodeContent::Empty => (None, None),
            StarMapNodeContent::Inline { summary, body } => (summary.clone(), body.clone()),
            _ => {
                return Err(invalid(
                    "material has linked content; only its title can be changed here",
                ))
            }
        };
        let summary = patch.summary.map_or_else(
            || old_summary.clone(),
            |value| (!value.is_empty()).then_some(value),
        );
        let body = patch.body.map_or_else(
            || old_body.clone(),
            |value| (!value.is_empty()).then_some(value),
        );
        if summary != old_summary || body != old_body {
            changed = true;
            definition.content = StarMapNodeContent::Inline { summary, body };
        }
    }
    Ok(changed)
}

fn references_node_asset(reference: &ObjectRef, asset_id: &str) -> bool {
    matches!(reference, ObjectRef::NodeAsset { object_id, .. } if object_id == asset_id)
}

fn store_references_node_asset(store: &AnnotationStore, asset_id: &str) -> ApiResult<bool> {
    if store
        .list_bindings()?
        .iter()
        .any(|binding| references_node_asset(&binding.target, asset_id))
    {
        return Ok(true);
    }
    Ok(store.list_links()?.iter().any(|link| {
        references_node_asset(&link.source, asset_id)
            || link
                .target
                .object_ref()
                .is_some_and(|target| references_node_asset(target, asset_id))
    }))
}

impl WriterCoreApi {
    fn mcp_node_library_scope(
        scope: &McpStarmapMaterialScope<'_>,
        library: McpNodeMaterialLibrary,
    ) -> ApiResult<StarMapAssetScope> {
        match library {
            McpNodeMaterialLibrary::Global => Ok(StarMapAssetScope::Global),
            McpNodeMaterialLibrary::Project => scope
                .project_id
                .map(|project_id| StarMapAssetScope::Project {
                    project_id: project_id.to_string(),
                })
                .ok_or_else(|| invalid("this MCP session has no authorized project library")),
        }
    }

    /// List only the explicitly authorized project library or materials witnessed on
    /// the specified canvas, plus assets previously observed by this MCP session.
    pub fn mcp_list_node_library_materials(
        &self,
        scope: McpStarmapMaterialScope<'_>,
        selected_library: McpNodeMaterialLibrary,
        starmap_id: Option<&str>,
        previously_observed: &HashSet<String>,
    ) -> ApiResult<Vec<McpNodeMaterialDto>> {
        let _lock = WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let library_scope = Self::mcp_node_library_scope(&scope, selected_library)?;
        let can_list_project = selected_library == McpNodeMaterialLibrary::Project
            && scope.root_starmap_id.is_none()
            && starmap_id.is_none();
        let ids = self.mcp_material_canvas_ids(scope)?;
        let witnessed = if let Some(starmap_id) = starmap_id {
            super::materials::require_canvas(&ids, starmap_id)?;
            self.get_starmap_graph(starmap_id)?
                .nodes
                .into_iter()
                .map(|node| node.asset_id)
                .collect()
        } else {
            HashSet::new()
        };
        let index = library::load_library_index(&self.app_data_root)?;
        let mut result = Vec::new();
        for entry in index.entries {
            if entry.scope != library_scope || entry.target.kind != StarMapAssetKind::Node {
                continue;
            }
            let id = &entry.target.asset_id;
            if !(can_list_project && !entry.automatically_added)
                && !witnessed.contains(id)
                && !previously_observed.contains(id)
            {
                continue;
            }
            let definition = library::load_node_definition(&self.app_data_root, id)?
                .ok_or_else(|| invalid("a listed material has no readable definition"))?;
            result.push(dto(&definition, selected_library));
        }
        Ok(result)
    }

    /// Create a registered reusable definition without placing a node on any canvas.
    pub fn mcp_create_node_library_material(
        &self,
        scope: McpStarmapMaterialScope<'_>,
        selected_library: McpNodeMaterialLibrary,
        name: String,
        kind: StarMapNodeKindDto,
        summary: Option<String>,
        body: Option<String>,
    ) -> ApiResult<McpNodeMaterialDto> {
        let _lock = WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let library_scope = Self::mcp_node_library_scope(&scope, selected_library)?;
        let _ = self.mcp_material_canvas_ids(scope)?;
        let timestamp = crate::starmap::now_epoch();
        let asset_id = format!("n_{}", uuid::Uuid::new_v4());
        let definition = StarMapNodeDefinition {
            asset_id: asset_id.clone(),
            title: title(name)?,
            kind: kind.into(),
            content: StarMapNodeContent::Inline { summary, body },
            payload: None,
            anchors: Vec::new(),
            portal: None,
            style: Default::default(),
            provenance: StarMapProvenance {
                source: StarMapSourceKind::Ai,
                generated_by: Some("sujian_mcp".to_string()),
                ..StarMapProvenance::default()
            },
            created_at: timestamp,
            updated_at: timestamp,
        };
        let def_path = library::node_definition_rel_path(&asset_id);
        let mut transaction = self.begin_starmaps_contribution_transaction()?;
        self.prepare_library_paths(&mut transaction)?;
        transaction.prepare_paths(&[self.app_data_root.join(&def_path)])?;
        let mut batch = self.begin_contribution_batch();
        library::save_node_definition(&self.app_data_root, &definition)?;
        let entry = library::ensure_library_entry_persisted(
            &self.app_data_root,
            &library_scope,
            StarMapAssetRef::node(&asset_id),
            None,
            timestamp,
        )?;
        self.record_starmap_node_asset(
            library_scope.project_id(),
            &asset_id,
            ContributionOperation::Create,
            None,
            Some(&definition),
        )?;
        self.commit_contribution_batch(&mut batch)?;
        let changes = WorkspaceChangeSet::new()
            .add_upsert(def_path)
            .add_upsert(library::library_entry_rel_path(&entry.entry_id))
            .add_upsert(library::library_index_rel_path());
        self.commit_library_transaction(
            &mut transaction,
            &changes,
            "mcp_create_node_library_material",
        )?;
        Ok(dto(&definition, selected_library))
    }

    // The MCP context must match this ID to a material returned in this session
    // before invoking a write. Core independently rechecks its current ownership.
    fn mcp_read_observed_node_material(
        &self,
        scope: &McpStarmapMaterialScope<'_>,
        selected_library: McpNodeMaterialLibrary,
        asset_id: &str,
        expected_revision: u64,
    ) -> ApiResult<(StarMapLibraryEntry, StarMapNodeDefinition)> {
        let expected_scope = Self::mcp_node_library_scope(scope, selected_library)?;
        let target = StarMapAssetRef::node(asset_id);
        let entry = library::find_library_entry(&self.app_data_root, &target)?
            .filter(|entry| entry.scope == expected_scope)
            .ok_or_else(|| {
                invalid("material not found in the authorized library; list materials again")
            })?;
        let definition = library::load_node_definition(&self.app_data_root, asset_id)?
            .ok_or_else(|| invalid("material definition no longer exists"))?;
        if definition.revision() != expected_revision {
            return Err(invalid(
                "material revision changed; list materials again before retrying",
            ));
        }
        Ok((entry, definition))
    }

    fn mcp_node_material_refs(&self, asset_id: &str) -> ApiResult<Vec<StarMapNodeReference>> {
        // A populated cached entry is insufficient: a sync can create another
        // instance without refreshing the derived inverse index.
        let all = library::load_reference_index_when(&self.app_data_root, |_| false).map_err(
            |error| {
                log::warn!("MCP material canvas reference scan failed: {error}");
                invalid("could not verify canvas references; no material was changed")
            },
        )?;
        Ok(all
            .nodes
            .into_iter()
            .filter(|reference| reference.asset_id == asset_id)
            .collect())
    }

    /// Update shared properties. Existing placements keep their IDs and positions.
    pub fn mcp_update_node_library_material(
        &self,
        scope: McpStarmapMaterialScope<'_>,
        selected_library: McpNodeMaterialLibrary,
        asset_id: &str,
        expected_revision: u64,
        patch: McpNodeMaterialPatch,
    ) -> ApiResult<McpNodeMaterialDto> {
        let _lock = WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let (entry, before) = self.mcp_read_observed_node_material(
            &scope,
            selected_library,
            asset_id,
            expected_revision,
        )?;
        let ids = self.mcp_material_canvas_ids(scope)?;
        let refs = self.mcp_node_material_refs(asset_id)?;
        if refs
            .iter()
            .any(|reference| !ids.contains(&reference.starmap_id))
        {
            return Err(invalid("material is used outside this session's canvas scope; open an authorized library view to change it"));
        }
        let mut definition = before.clone();
        if !apply_patch(&mut definition, patch)? {
            return Ok(dto(&before, selected_library));
        }
        if let Some(reference) = refs.first() {
            let content = StarMapNodeContentDto::from(definition.content);
            let old_content = StarMapNodeContentDto::from(before.content.clone());
            let patch = StarMapNodePatchDto {
                title: (definition.title != before.title).then_some(definition.title),
                content: (content != old_content).then_some(content),
                kind: None,
                payload: None,
                anchors: None,
                portal: None,
                position: None,
                style: None,
                provenance: None,
                expected_definition_revision: Some(expected_revision),
                trajectory: Vec::new(),
            };
            self.update_starmap_node_expected_with_material(
                &reference.starmap_id,
                &reference.instance_id,
                patch,
                None,
                Some((&entry.scope, &before)),
            )?;
            let definition = library::load_node_definition(&self.app_data_root, asset_id)?
                .ok_or_else(|| invalid("updated material definition is missing"))?;
            return Ok(dto(&definition, selected_library));
        }
        definition.updated_at =
            crate::starmap::now_epoch().max(before.revision().saturating_add(1));
        let def_path = library::node_definition_rel_path(asset_id);
        let mut transaction = self.begin_starmaps_contribution_transaction()?;
        transaction.prepare_paths(&[self.app_data_root.join(&def_path)])?;
        let mut batch = self.begin_contribution_batch();
        library::save_node_definition(&self.app_data_root, &definition)?;
        self.record_starmap_node_asset(
            entry.scope.project_id(),
            asset_id,
            ContributionOperation::Update,
            Some(&before),
            Some(&definition),
        )?;
        self.commit_contribution_batch(&mut batch)?;
        self.commit_library_transaction(
            &mut transaction,
            &WorkspaceChangeSet::new().add_upsert(def_path),
            "mcp_update_node_library_material",
        )?;
        Ok(dto(&definition, selected_library))
    }

    /// Delete only an unreferenced definition. Annotations are checked by stable ID,
    /// including those that may retain a previous library namespace.
    pub fn mcp_delete_node_library_material(
        &self,
        scope: McpStarmapMaterialScope<'_>,
        selected_library: McpNodeMaterialLibrary,
        asset_id: &str,
        expected_revision: u64,
    ) -> ApiResult<bool> {
        let _lock = WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let (entry, definition) = self.mcp_read_observed_node_material(
            &scope,
            selected_library,
            asset_id,
            expected_revision,
        )?;
        self.mcp_material_canvas_ids(scope)?;
        if !self.mcp_node_material_refs(asset_id)?.is_empty() {
            return Err(invalid("material is still placed on a canvas; remove its instances before deleting the definition"));
        }
        let check_annotations = || -> ApiResult<bool> {
            if store_references_node_asset(&self.global_annotation_store(), asset_id)? {
                return Ok(true);
            }
            for project in self.list_projects()? {
                if store_references_node_asset(&self.annotation_store(&project.id)?, asset_id)? {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        if check_annotations().map_err(|error| {
            log::warn!("MCP material annotation reference scan failed: {error}");
            invalid("could not verify tag and link references; no material was deleted")
        })? {
            return Err(invalid("material is still referenced by a link or tag; remove those references before deleting the definition"));
        }
        let def_path = library::node_definition_rel_path(asset_id);
        let mut transaction = self.begin_starmaps_contribution_transaction()?;
        self.prepare_library_paths(&mut transaction)?;
        transaction.prepare_paths(&[self.app_data_root.join(&def_path)])?;
        let mut batch = self.begin_contribution_batch();
        self.core_write()
            .delete_starmap_library_asset(&entry.target)?;
        self.record_starmap_node_asset(
            entry.scope.project_id(),
            asset_id,
            ContributionOperation::Delete,
            Some(&definition),
            None,
        )?;
        self.commit_contribution_batch(&mut batch)?;
        let changes = WorkspaceChangeSet::new()
            .add_delete(def_path)
            .add_upsert(library::library_entry_rel_path(&entry.entry_id))
            .add_upsert(library::library_index_rel_path());
        self.commit_library_transaction(
            &mut transaction,
            &changes,
            "mcp_delete_node_library_material",
        )?;
        Ok(true)
    }

    /// Put a new instance of an observed definition on an authorized canvas.
    pub fn mcp_place_node_library_material(
        &self,
        scope: McpStarmapMaterialScope<'_>,
        selected_library: McpNodeMaterialLibrary,
        asset_id: &str,
        expected_revision: u64,
        target: &str,
        position: StarMapPointDto,
    ) -> ApiResult<McpStarmapMaterialPlacementDto> {
        if !position.x.is_finite() || !position.y.is_finite() {
            return Err(invalid("material position must be finite"));
        }
        let _lock = WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let (entry, _) = self.mcp_read_observed_node_material(
            &scope,
            selected_library,
            asset_id,
            expected_revision,
        )?;
        super::materials::require_canvas(&self.mcp_material_canvas_ids(scope)?, target)?;
        if entry.automatically_added {
            return Err(invalid(
                "register the material before placing a shared reference",
            ));
        }
        if let Some(project_id) = entry.scope.project_id() {
            if self.get_starmap(target)?.project_id.as_deref() != Some(project_id) {
                return Err(invalid(
                    "a project material can only be placed on a canvas in that project",
                ));
            }
        }
        let node = self.add_starmap_node_reference(target, asset_id, position.x, position.y)?;
        Ok(McpStarmapMaterialPlacementDto {
            starmap_id: target.to_string(),
            node_id: node.id,
            asset_id: node.asset_id,
            revision: node.updated_at,
        })
    }
}
