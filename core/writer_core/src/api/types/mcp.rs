//! Scoped DTOs exposed to the local MCP adapter.
//!
//! These types intentionally contain no chapter-body write capability: MCP
//! clients can list and page through body text, but may only mutate starmap,
//! tag and anchor metadata through the normal business methods.

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McpChapterListItemDto {
    pub project_id: String,
    pub project_title: String,
    pub volume_id: String,
    pub volume_title: String,
    pub chapter_id: String,
    pub title: String,
    pub order: i32,
    pub word_count: u32,
    pub hash: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McpChapterReadDto {
    pub project_id: String,
    pub volume_id: String,
    pub chapter_id: String,
    pub title: String,
    pub hash: String,
    pub word_count: u32,
    pub total_chars: usize,
    pub offset_chars: usize,
    pub end_chars: usize,
    pub next_offset_chars: Option<usize>,
    pub content: String,
}

/// Trusted scope from the session launcher, never from tool parameters.
pub struct McpStarmapMaterialScope<'a> {
    pub project_id: Option<&'a str>,
    pub root_starmap_id: Option<&'a str>,
    pub segments: Vec<super::StarMapPathSegmentDto>,
}

/// One existing shared node material, witnessed by a node on an authorized
/// canvas. Revisions separately track the shared definition and library entry.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpGlobalStarmapMaterialDto {
    pub starmap_id: String,
    pub node_id: String,
    pub asset_id: String,
    pub title: String,
    pub folder_id: Option<String>,
    pub registered: bool,
    pub definition_revision: u64,
    pub library_revision: u64,
}

/// A visible placement of the shared material, not a copy of its definition.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStarmapMaterialPlacementDto {
    pub starmap_id: String,
    pub node_id: String,
    pub asset_id: String,
    pub revision: u64,
}

/// An authorized reverse-reference address. Does not expose the global
/// reference index or metadata for other projects.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStarmapMaterialReferenceDto {
    pub starmap_id: String,
    pub node_id: String,
    pub asset_id: String,
}

/// Identity and version observed in a material listing.
pub struct McpStarmapMaterialSelection<'a> {
    pub starmap_id: &'a str,
    pub node_id: &'a str,
    pub expected_asset_id: &'a str,
    pub expected_definition_revision: u64,
}


/// Public MCP representation of a newly created material folder.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStarmapMaterialFolderDto {
    pub folder_id: String,
    pub name: String,
    pub revision: u64,
}

/// The material library selected by a scoped MCP session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum McpNodeMaterialLibrary {
    Global,
    Project,
}

/// An independently editable node definition, not an instance on a canvas.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpNodeMaterialDto {
    pub asset_id: String,
    pub library: McpNodeMaterialLibrary,
    pub title: String,
    pub kind: super::StarMapNodeKindDto,
    pub summary: Option<String>,
    pub body: Option<String>,
    /// Optimistic concurrency token of the definition, never the instance.
    pub revision: u64,
}

/// Only inline material text is editable here; no chapter content is writable.
pub struct McpNodeMaterialPatch {
    pub title: Option<String>,
    pub summary: Option<String>,
    pub body: Option<String>,
}
