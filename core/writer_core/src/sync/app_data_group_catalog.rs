//! Versioned App data-group catalog.
//!
//! The catalog is deliberately separate from `targets.sync.json`: that file tracks
//! project lifecycle, while this one selects the active App-data layout. When it is
//! absent, the old flat `app/` manifest remains the sole source of truth. Once
//! present, its group records select the legacy flat prefix (`None`), an
//! immutable grouped generation (`Some(generation)`), or the stable grouped
//! tree (`tree_snapshot = true`).

use serde::{Deserialize, Serialize};

use crate::sync::provider::model::{
    BatchMutation, DeletePrecondition, RemoteVersion, WritePrecondition,
};
use crate::sync::provider::SyncProvider;
use crate::sync::types::{
    is_agent_conversation_path, AppDataGroup, ManifestFileRecord, SyncManifest, SyncTarget,
};

/// Root catalog path, relative to the remote repository root.
pub const APP_DATA_GROUP_CATALOG_REMOTE_PATH: &str = "app/app-meta/sync/app_groups.sync.json";

/// Legacy flat App manifest path, relative to the remote repository root.
pub const LEGACY_APP_MANIFEST_REMOTE_PATH: &str = "app/app-meta/sync/manifest.sync.json";

/// Current catalog wire version.
pub const APP_DATA_GROUP_CATALOG_SCHEMA_VERSION: u32 = 3;

/// Transitional layout marker written by the intermediate schema-2 build
/// (commit `56a2252`).  It is read-only migration input: the stable groups it
/// lists must be merged with their legacy generation and folded into the
/// schema-3 catalog, after which the sidecar is deleted from the new tree.
pub const TRANSITIONAL_APP_DATA_GROUP_LAYOUT_REMOTE_PATH: &str =
    "app/app-meta/sync/app_groups_layout.sync.json";

const TRANSITIONAL_APP_DATA_GROUP_LAYOUT_SCHEMA_VERSION: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
struct TransitionalAppDataGroupLayout {
    schema_version: u32,
    #[serde(default)]
    stable_groups: Vec<String>,
}

/// One App group and the generation selected as its current remote snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppDataGroupRecord {
    pub group_id: String,
    /// Legacy generation pointer. `None` with `tree_snapshot = false` means the
    /// group still reads from the legacy flat `app/` layout.
    #[serde(default)]
    pub active_generation: Option<String>,
    /// New layout: the group is published as a stable, complete tree under
    /// `app/__groups__/<storage_key>/`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub tree_snapshot: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// The active App layout. Each group has one deterministic source at a time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppDataGroupCatalog {
    pub schema_version: u32,
    pub groups: Vec<AppDataGroupRecord>,
}

/// Remote catalog plus the provider version used for its next CAS update.
#[derive(Debug, Clone)]
pub struct RemoteAppDataGroupCatalogSnapshot {
    pub catalog: AppDataGroupCatalog,
    pub version: RemoteVersion,
    pub catalog_present: bool,
    /// Groups marked stable by the transitional sidecar.  They are folded into
    /// the schema-3 catalog in a later sync step, not exposed as a second
    /// persistent layout.
    transitional_stable_groups: std::collections::BTreeSet<String>,
    /// Version of the transitional sidecar, used to delete it once every group
    /// has a schema-3 stable-tree record.
    pub(crate) transitional_layout_version: Option<RemoteVersion>,
}

impl RemoteAppDataGroupCatalogSnapshot {
    /// Whether this group was published as a stable tree by the intermediate
    /// schema-2 build and still needs a one-time merge with its generation.
    pub fn is_transitional_stable(&self, group: &AppDataGroup) -> bool {
        self.transitional_stable_groups.contains(&group.id())
    }
}

impl Default for AppDataGroupCatalog {
    fn default() -> Self {
        Self {
            schema_version: APP_DATA_GROUP_CATALOG_SCHEMA_VERSION,
            groups: Vec::new(),
        }
    }
}

impl AppDataGroupCatalog {
    /// Validate schema, stable ids, and duplicate entries before using remote state.
    pub fn validate(&self) -> crate::Result<()> {
        if !matches!(
            self.schema_version,
            2 | APP_DATA_GROUP_CATALOG_SCHEMA_VERSION
        ) {
            return Err(crate::Error::Other(format!(
                "unsupported app data group catalog schema_version {}",
                self.schema_version
            )));
        }
        let mut seen = std::collections::HashSet::new();
        for record in &self.groups {
            AppDataGroup::from_id(&record.group_id)?;
            if !seen.insert(record.group_id.as_str()) {
                return Err(crate::Error::Other(format!(
                    "duplicate app data group id in catalog: {}",
                    record.group_id
                )));
            }
            if record.tree_snapshot && record.active_generation.is_some() {
                return Err(crate::Error::Other(format!(
                    "app data group catalog record cannot select both a generation and a stable tree: {}",
                    record.group_id
                )));
            }
            if let Some(generation) = &record.active_generation {
                if generation.is_empty()
                    || generation == "."
                    || generation == ".."
                    || generation.contains('/')
                    || generation.contains('\\')
                {
                    return Err(crate::Error::Other(format!(
                        "invalid generation id in app data group catalog: {generation:?}"
                    )));
                }
            }
        }
        Ok(())
    }

    pub fn record(&self, group: &AppDataGroup) -> Option<&AppDataGroupRecord> {
        let group_id = group.id();
        self.groups
            .iter()
            .find(|record| record.group_id == group_id)
            .or_else(|| {
                // 旧目录把素材库登记为 starmap:library；只读 fallback 让新
                // StarmapIndex 仍能解析到旧组的真实 source prefix。
                if matches!(group, AppDataGroup::StarmapIndex) {
                    self.groups
                        .iter()
                        .find(|record| record.group_id == "starmap:library")
                } else {
                    None
                }
            })
    }

    pub fn upsert(&mut self, group: &AppDataGroup, active_generation: Option<String>) {
        let group_id = group.id();
        if let Some(record) = self
            .groups
            .iter_mut()
            .find(|record| record.group_id == group_id)
        {
            record.active_generation = active_generation;
            record.tree_snapshot = false;
        } else {
            self.groups.push(AppDataGroupRecord {
                group_id,
                active_generation,
                tree_snapshot: false,
            });
            self.groups.sort_by(|a, b| a.group_id.cmp(&b.group_id));
        }
    }

    /// Select the stable grouped tree as the group's remote snapshot.
    /// 标记该组已迁移到稳定树布局，返回 catalog 是否真的发生变化。
    ///
    /// 已经是稳定树的记录不再改写：无变化的 catalog 不应该再发布一次，
    /// 否则每个空闲轮次都会制造一次 catalog 提交。
    pub fn upsert_tree(&mut self, group: &AppDataGroup) -> bool {
        let group_id = group.id();
        let schema_changed = self.schema_version != APP_DATA_GROUP_CATALOG_SCHEMA_VERSION;
        self.schema_version = APP_DATA_GROUP_CATALOG_SCHEMA_VERSION;
        if let Some(record) = self
            .groups
            .iter_mut()
            .find(|record| record.group_id == group_id)
        {
            let changed = record.active_generation.is_some() || !record.tree_snapshot;
            record.active_generation = None;
            record.tree_snapshot = true;
            changed || schema_changed
        } else {
            self.groups.push(AppDataGroupRecord {
                group_id,
                active_generation: None,
                tree_snapshot: true,
            });
            self.groups.sort_by(|a, b| a.group_id.cmp(&b.group_id));
            true
        }
    }
}

/// Read the transitional stable-tree marker left by the intermediate schema-2
/// build.  This is migration input only; the marker is never written again.
fn read_transitional_layout(
    provider: &dyn SyncProvider,
) -> crate::Result<(std::collections::BTreeSet<String>, Option<RemoteVersion>)> {
    let Some(object) = provider
        .read(TRANSITIONAL_APP_DATA_GROUP_LAYOUT_REMOTE_PATH)
        .map_err(crate::Error::from)?
    else {
        return Ok((std::collections::BTreeSet::new(), None));
    };
    let layout: TransitionalAppDataGroupLayout =
        serde_json::from_slice(&object.content).map_err(|e| {
            crate::Error::Other(format!(
                "parse transitional app data group layout {}: {e}",
                TRANSITIONAL_APP_DATA_GROUP_LAYOUT_REMOTE_PATH
            ))
        })?;
    if layout.schema_version != TRANSITIONAL_APP_DATA_GROUP_LAYOUT_SCHEMA_VERSION {
        return Err(crate::Error::Other(format!(
            "unsupported transitional app data group layout schema_version {}",
            layout.schema_version
        )));
    }
    let mut stable_groups = std::collections::BTreeSet::new();
    for group_id in layout.stable_groups {
        AppDataGroup::from_id(&group_id)?;
        if !stable_groups.insert(group_id.clone()) {
            return Err(crate::Error::Other(format!(
                "duplicate app data group id in transitional layout: {group_id}"
            )));
        }
    }
    Ok((stable_groups, Some(object.version)))
}

fn catalog_is_fully_stable(catalog: &AppDataGroupCatalog) -> bool {
    catalog.schema_version == APP_DATA_GROUP_CATALOG_SCHEMA_VERSION
        && catalog.groups.iter().all(|record| record.tree_snapshot)
}

/// Load the group catalog. Before a persisted catalog exists, seed it with legacy group ids that
/// remain mapped to the old flat `app/` source until each group is published.
///
/// This is a one-way client upgrade boundary: once the first schema-3 catalog is
/// published, every active client must understand the stable-tree marker. Older
/// clients reject schema 3 instead of silently reading a stable group as the
/// legacy flat `app/` layout. Keep old clients paused until upgraded; legacy
/// objects stay available as migration input and recovery data.
pub fn load_remote_app_data_group_catalog(
    provider: &dyn SyncProvider,
) -> crate::Result<RemoteAppDataGroupCatalogSnapshot> {
    let (transitional_stable_groups, transitional_layout_version) =
        read_transitional_layout(provider)?;
    if let Some(object) = provider
        .read(APP_DATA_GROUP_CATALOG_REMOTE_PATH)
        .map_err(crate::Error::from)?
    {
        let catalog: AppDataGroupCatalog =
            serde_json::from_slice(&object.content).map_err(|e| {
                crate::Error::Other(format!(
                    "parse app data group catalog {}: {e}",
                    APP_DATA_GROUP_CATALOG_REMOTE_PATH
                ))
            })?;
        catalog.validate()?;
        return Ok(RemoteAppDataGroupCatalogSnapshot {
            catalog,
            version: object.version,
            catalog_present: true,
            transitional_stable_groups,
            transitional_layout_version,
        });
    }

    let legacy_groups = discover_remote_app_data_groups(provider)?;
    let mut catalog = AppDataGroupCatalog::default();
    for group in legacy_groups {
        catalog.upsert(&group, None);
    }
    Ok(RemoteAppDataGroupCatalogSnapshot {
        catalog,
        version: RemoteVersion::new("__nonexistent__"),
        catalog_present: false,
        transitional_stable_groups,
        transitional_layout_version,
    })
}

/// CAS-write one complete group catalog snapshot.
pub fn write_remote_app_data_group_catalog_once(
    provider: &dyn SyncProvider,
    snapshot: &RemoteAppDataGroupCatalogSnapshot,
) -> crate::Result<RemoteAppDataGroupCatalogSnapshot> {
    snapshot.catalog.validate()?;
    let content = serde_json::to_vec(&snapshot.catalog).map_err(|e| {
        crate::Error::Io(std::io::Error::other(format!(
            "serialize app data group catalog: {e}"
        )))
    })?;
    let precondition = if snapshot.version.as_str() == "__nonexistent__" {
        WritePrecondition::CreateNew
    } else {
        WritePrecondition::IfMatch(snapshot.version.clone())
    };
    let version = provider
        .write(APP_DATA_GROUP_CATALOG_REMOTE_PATH, &content, precondition)
        .map_err(crate::Error::from)?;

    // Once every catalog record selects the stable tree, the transitional
    // sidecar has been folded into schema 3.  Delete it in the same round so
    // the final Git tree contains only the single authoritative catalog.
    let fully_stable = catalog_is_fully_stable(&snapshot.catalog);
    if fully_stable {
        if let Some(layout_version) = &snapshot.transitional_layout_version {
            provider
                .delete(
                    TRANSITIONAL_APP_DATA_GROUP_LAYOUT_REMOTE_PATH,
                    DeletePrecondition::IfMatch(layout_version.clone()),
                )
                .map_err(crate::Error::from)?;
        }
    }

    Ok(RemoteAppDataGroupCatalogSnapshot {
        catalog: snapshot.catalog.clone(),
        version,
        catalog_present: true,
        transitional_stable_groups: if fully_stable {
            std::collections::BTreeSet::new()
        } else {
            snapshot.transitional_stable_groups.clone()
        },
        transitional_layout_version: if fully_stable {
            None
        } else {
            snapshot.transitional_layout_version.clone()
        },
    })
}

/// Read and validate the remote App group catalog, or derive group ids from the
/// legacy App manifest when no catalog exists. This helper is read-only.
pub fn discover_remote_app_data_groups(
    provider: &dyn SyncProvider,
) -> crate::Result<Vec<AppDataGroup>> {
    let catalog_object = provider
        .read(APP_DATA_GROUP_CATALOG_REMOTE_PATH)
        .map_err(crate::Error::from)?;
    if let Some(object) = catalog_object {
        let catalog: AppDataGroupCatalog =
            serde_json::from_slice(&object.content).map_err(|e| {
                crate::Error::Other(format!(
                    "parse app data group catalog {}: {e}",
                    APP_DATA_GROUP_CATALOG_REMOTE_PATH
                ))
            })?;
        catalog.validate()?;
        let mut groups: std::collections::BTreeMap<String, AppDataGroup> = catalog
            .groups
            .iter()
            .map(|record| AppDataGroup::from_id(&record.group_id).map(|group| (group.id(), group)))
            .collect::<crate::Result<_>>()?;
        let index_group = AppDataGroup::StarmapIndex;
        if let Some(record) = catalog.record(&index_group) {
            let source_prefix = group_source_prefix(record, &index_group);
            let index_path = format!("{source_prefix}/starmaps/index.json");
            if let Some(object) = provider.read(&index_path).map_err(crate::Error::from)? {
                groups.insert(index_group.id(), index_group);
                for group in groups_from_index_bytes(&object.content)? {
                    groups.insert(group.id(), group);
                }
            }
        }
        return Ok(groups.into_values().collect());
    }

    let manifest_object = provider
        .read(LEGACY_APP_MANIFEST_REMOTE_PATH)
        .map_err(crate::Error::from)?;
    let mut groups: std::collections::BTreeMap<String, AppDataGroup> =
        if let Some(object) = manifest_object {
            let manifest: SyncManifest = serde_json::from_slice(&object.content).map_err(|e| {
                crate::Error::Other(format!(
                    "parse legacy App manifest {}: {e}",
                    LEGACY_APP_MANIFEST_REMOTE_PATH
                ))
            })?;
            groups_from_manifest_records(&manifest.files)
                .into_iter()
                .map(|group| (group.id(), group))
                .collect()
        } else {
            std::collections::BTreeMap::new()
        };
    if let Some(object) = provider
        .read("app/starmaps/index.json")
        .map_err(crate::Error::from)?
    {
        groups.insert(AppDataGroup::StarmapIndex.id(), AppDataGroup::StarmapIndex);
        for group in groups_from_index_bytes(&object.content)? {
            groups.insert(group.id(), group);
        }
    }
    Ok(groups.into_values().collect())
}

/// Enumerate groups represented by local App data. The remote group list is unioned
/// by the planner so remote-only/deleted groups remain reachable.
pub fn discover_local_app_data_groups(root: &std::path::Path) -> crate::Result<Vec<AppDataGroup>> {
    let mut groups = std::collections::BTreeMap::<String, AppDataGroup>::new();
    for group in [AppDataGroup::Global] {
        groups.insert(group.id(), group);
    }

    // Keep a group planned when its data directory disappeared but its local
    // manifest/state still records paths. The merge then reports unresolved
    // missing files instead of silently forgetting the group.
    let group_state_root = root.join("app-meta/sync/groups");
    if group_state_root.is_dir() {
        let entries = std::fs::read_dir(&group_state_root).map_err(|e| {
            crate::Error::Io(std::io::Error::other(format!(
                "discover_local_app_data_groups: read {}: {e}",
                group_state_root.display()
            )))
        })?;
        for entry in entries {
            let entry = entry.map_err(|e| {
                crate::Error::Io(std::io::Error::other(format!(
                    "discover_local_app_data_groups: enumerate {}: {e}",
                    group_state_root.display()
                )))
            })?;
            if !entry
                .file_type()
                .map_err(|e| {
                    crate::Error::Io(std::io::Error::other(format!(
                        "discover_local_app_data_groups: metadata {}: {e}",
                        entry.path().display()
                    )))
                })?
                .is_dir()
            {
                continue;
            }
            let group_dir = entry.path();
            let has_manifest = group_dir.join("manifest.sync.json").is_file()
                || group_dir.join("manifest/root.json").is_file()
                || group_dir.join("manifest-shards").is_dir();
            if !group_dir.join("state.local.json").is_file() && !has_manifest {
                continue;
            }
            let group_key = entry.file_name().to_string_lossy().into_owned();
            if let Some(group) = group_from_storage_key(&group_key) {
                groups.insert(group.id(), group);
            }
        }
    }

    // v1 App manifests are read-only migration input. They may be the only
    // surviving record of a map whose whole local starmaps/<id> directory is gone.
    // 聚合清单：v2 root 优先；root 不存在时才读 v1 单文件（只读迁移输入）。
    let legacy_manifest_path = root.join("app-meta/sync/manifest.sync.json");
    let aggregate_manifest = {
        let store =
            crate::sync::lww::ManifestStore::new(root, crate::sync::lww::SYNC_MANIFEST_PATH);
        match store.load_all() {
            Ok(Some(manifest)) => Some(manifest),
            Ok(None) if legacy_manifest_path.is_file() => {
                let bytes = std::fs::read(&legacy_manifest_path).map_err(|e| {
                    crate::Error::Io(std::io::Error::other(format!(
                        "discover_local_app_data_groups: read {}: {e}",
                        legacy_manifest_path.display()
                    )))
                })?;
                Some(serde_json::from_slice::<SyncManifest>(&bytes).map_err(|e| {
                    crate::Error::Other(format!(
                        "discover_local_app_data_groups: parse {}: {e}",
                        legacy_manifest_path.display()
                    ))
                })?)
            }
            Ok(None) => None,
            Err(e) => {
                return Err(crate::Error::Other(format!(
                    "discover_local_app_data_groups: load aggregate manifest: {e}"
                )))
            }
        }
    };
    if let Some(manifest) = aggregate_manifest {
        for group in groups_from_manifest_records(&manifest.files) {
            groups.insert(group.id(), group);
        }
    }

    // `index.json` is a single aggregate record containing membership for every
    // map. Keep it as a dependent group, not as a peer of the map groups.
    if root.join("starmaps/index.json").is_file() {
        let group = AppDataGroup::StarmapIndex;
        groups.insert(group.id(), group);
        let bytes = std::fs::read(root.join("starmaps/index.json")).map_err(|e| {
            crate::Error::Io(std::io::Error::other(format!(
                "discover_local_app_data_groups: read starmaps/index.json: {e}"
            )))
        })?;
        for group in groups_from_index_bytes(&bytes)? {
            groups.insert(group.id(), group);
        }
    }

    let starmaps_root = root.join("starmaps");
    if starmaps_root.exists() {
        let entries = std::fs::read_dir(&starmaps_root).map_err(|e| {
            crate::Error::Io(std::io::Error::other(format!(
                "discover_local_app_data_groups: read {}: {e}",
                starmaps_root.display()
            )))
        })?;
        for entry in entries {
            let entry = entry.map_err(|e| {
                crate::Error::Io(std::io::Error::other(format!(
                    "discover_local_app_data_groups: enumerate {}: {e}",
                    starmaps_root.display()
                )))
            })?;
            let file_type = entry.file_type().map_err(|e| {
                crate::Error::Io(std::io::Error::other(format!(
                    "discover_local_app_data_groups: metadata {}: {e}",
                    entry.path().display()
                )))
            })?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let id = if file_type.is_dir() {
                Some(name)
            } else if file_type.is_file() {
                name.strip_suffix(".meta.json").map(str::to_string)
            } else {
                None
            };
            let Some(id) = id else {
                continue;
            };
            if id == "index" || id.is_empty() {
                continue;
            }
            let group = AppDataGroup::from_id(&format!("starmap:{id}"))?;
            groups.insert(group.id(), group);
        }
    }

    // Each local stats event partition (`stats/events/<device_id>/`) is an
    // independent group; invalid directory names are not treated as groups.
    let stats_events_root = root.join("stats/events");
    if stats_events_root.is_dir() {
        let entries = std::fs::read_dir(&stats_events_root).map_err(|e| {
            crate::Error::Io(std::io::Error::other(format!(
                "discover_local_app_data_groups: read {}: {e}",
                stats_events_root.display()
            )))
        })?;
        for entry in entries {
            let entry = entry.map_err(|e| {
                crate::Error::Io(std::io::Error::other(format!(
                    "discover_local_app_data_groups: enumerate {}: {e}",
                    stats_events_root.display()
                )))
            })?;
            if !entry
                .file_type()
                .map_err(|e| {
                    crate::Error::Io(std::io::Error::other(format!(
                        "discover_local_app_data_groups: metadata {}: {e}",
                        entry.path().display()
                    )))
                })?
                .is_dir()
            {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Ok(group) = AppDataGroup::from_id(&format!("stats_device:{name}")) {
                groups.insert(group.id(), group);
            }
        }
    }

    // 旧版单机统计库（#955）：升级后若自动同步先于统计页发生，
    // 也必须把真实本机设备纳入 StatsDevice 枚举，旧历史才能进入增量上传计划。
    // 这里只枚举目标：不迁移、不写盘（迁移由统计页或本组同步入口完成）。
    if crate::writing_stats::migration::legacy_events_present(root) {
        if let Ok(info) = crate::settings::load_device_info(root) {
            if let Ok(group) = AppDataGroup::from_id(&format!("stats_device:{}", info.device_id)) {
                groups.insert(group.id(), group);
            }
        }
    }

    // The aggregate index is a dependent publication target even when its local
    // file is missing; transfer must attempt recovery or report the damaged path.
    if groups
        .values()
        .any(|group| matches!(group, AppDataGroup::Starmap(_)))
    {
        let group = AppDataGroup::StarmapIndex;
        groups.insert(group.id(), group);
    }

    Ok(groups.into_values().collect())
}

fn group_from_storage_key(key: &str) -> Option<AppDataGroup> {
    match key {
        "global" => return Some(AppDataGroup::Global),
        "starmap-index" => return Some(AppDataGroup::StarmapIndex),
        _ => {}
    }
    if let Some(encoded) = key.strip_prefix("starmap-") {
        let id = decode_hex_segment(encoded)?;
        return AppDataGroup::from_id(&format!("starmap:{id}")).ok();
    }
    if let Some(encoded) = key.strip_prefix("stats-device-") {
        let id = decode_hex_segment(encoded)?;
        return AppDataGroup::from_id(&format!("stats_device:{id}")).ok();
    }
    None
}

fn decode_hex_segment(encoded: &str) -> Option<String> {
    let encoded = encoded.as_bytes();
    if encoded.is_empty() || !encoded.len().is_multiple_of(2) {
        return None;
    }
    let bytes: Option<Vec<u8>> = encoded
        .chunks_exact(2)
        .map(|pair| Some((hex_nibble(pair[0])? << 4) | hex_nibble(pair[1])?))
        .collect();
    String::from_utf8(bytes?).ok()
}

fn hex_nibble(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}

fn groups_from_index_bytes(bytes: &[u8]) -> crate::Result<Vec<AppDataGroup>> {
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| {
        crate::Error::Other(format!(
            "parse starmaps/index.json while discovering groups: {e}"
        ))
    })?;
    let mut ids = Vec::new();
    if let Some(current_ids) = value
        .get("starmapIds")
        .or_else(|| value.get("starmap_ids"))
        .and_then(serde_json::Value::as_array)
    {
        for id in current_ids {
            let id = id.as_str().ok_or_else(|| {
                crate::Error::Other("starmaps/index.json contains a non-string map id".into())
            })?;
            ids.push(id.to_string());
        }
    } else if let Some(legacy_maps) = value.get("starmaps").and_then(serde_json::Value::as_array) {
        for map in legacy_maps {
            let id = map
                .get("starmapId")
                .or_else(|| map.get("starmap_id"))
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| {
                    crate::Error::Other(
                        "legacy starmaps/index.json entry is missing starmapId".into(),
                    )
                })?;
            ids.push(id.to_string());
        }
    }

    let mut groups = std::collections::BTreeMap::new();
    for id in ids {
        let group = AppDataGroup::from_id(&format!("starmap:{id}"))?;
        groups.insert(group.id(), group);
    }
    Ok(groups.into_values().collect())
}

/// Derive stable group identities from known legacy App paths. Unknown paths are
/// ignored here and remain subject to the normal whitelist validation.
pub fn groups_from_manifest_records(records: &[ManifestFileRecord]) -> Vec<AppDataGroup> {
    let mut groups = std::collections::BTreeMap::<String, AppDataGroup>::new();
    for record in records {
        if let Some(group) = group_for_path(&record.path.replace('\\', "/")) {
            groups.insert(group.id(), group);
        }
    }
    groups.into_values().collect()
}

/// 由一个 App 相对路径解析其唯一数据组；组归属只在这一处决定。
fn group_for_path(path: &str) -> Option<AppDataGroup> {
    if path == "settings.sync.json"
        || is_agent_conversation_path(path)
        || crate::sync::SyncService::is_annotation_record_path(path)
    {
        return Some(AppDataGroup::Global);
    }
    if path == "starmaps/index.json" {
        return Some(AppDataGroup::StarmapIndex);
    }
    if let Some(rest) = path.strip_prefix("starmaps/library/") {
        // references.json 是派生索引，不属于任何同步组。
        if rest == "references.json" {
            return None;
        }
        return Some(AppDataGroup::StarmapIndex);
    }
    if let Some(device_id) = super::types::stats_device_id_for_event_path(path) {
        return Some(AppDataGroup::StatsDevice(device_id.to_string()));
    }
    starmap_id_for_path(path).map(AppDataGroup::Starmap)
}

fn starmap_id_for_path(path: &str) -> Option<String> {
    let suffix = path.strip_prefix("starmaps/")?;
    let id = if let Some(directory_id) = suffix.split('/').next() {
        if suffix.contains('/') {
            directory_id
        } else if let Some(meta_id) = suffix.strip_suffix(".meta.json") {
            meta_id
        } else {
            return None;
        }
    } else {
        return None;
    };
    if id.is_empty() || id == "index.json" || id == "." || id == ".." {
        return None;
    }
    Some(id.to_string())
}

/// 旧素材库组目录：`starmap:library` 的十六进制 storage key。
const LEGACY_LIBRARY_GROUP_PREFIX: &str = "app/__groups__/starmap-6c696272617279";

/// 把旧 `starmap:library` 的冗余路径与 catalog 记录加入本轮 StarmapIndex 的
/// 最终远端发布批次；由调用方在对象和清单之后、`round.flush` 之前执行。
pub(crate) fn stage_legacy_library_cleanup(
    round: &crate::sync::provider::round::RoundProvider<'_>,
    provider: &dyn SyncProvider,
    target: &SyncTarget,
    final_manifest: &SyncManifest,
    sources: &std::collections::BTreeMap<String, LegacyLibrarySource>,
) -> crate::Result<()> {
    if !matches!(target.app_group.as_ref(), Some(AppDataGroup::StarmapIndex)) {
        return Ok(());
    }
    let snapshot = load_remote_app_data_group_catalog(provider)?;
    let old_prefix = snapshot
        .catalog
        .groups
        .iter()
        .find(|record| record.group_id == "starmap:library")
        .map(|record| group_source_prefix(record, &AppDataGroup::StarmapIndex))
        .unwrap_or_else(|| LEGACY_LIBRARY_GROUP_PREFIX.to_string());
    let old_prefix = old_prefix.trim_end_matches('/');
    if old_prefix == "app" {
        return Ok(());
    }
    let new_prefix = target.remote_prefix.trim_end_matches('/');
    let final_by_path: std::collections::BTreeMap<&str, &ManifestFileRecord> = final_manifest
        .files
        .iter()
        .map(|record| (record.path.as_str(), record))
        .collect();
    let entries = provider.list(old_prefix).map_err(crate::Error::from)?;
    let mut mutations = Vec::new();
    let mut all_migrated = true;
    for entry in &entries {
        let relative = entry.path.trim_start_matches('/').to_string();
        if relative.starts_with("app-meta/sync/")
            || crate::sync::content_class::classify_content_path(&relative)
                == crate::sync::content_class::ContentClass::LocalOnly
        {
            continue;
        }
        if !final_by_path.contains_key(relative.as_str()) {
            all_migrated = false;
            continue;
        }
        round
            .delete(
                &format!("{old_prefix}/{}", entry.path),
                DeletePrecondition::Unconditional,
            )
            .map_err(crate::Error::from)?;
    }
    for (path, source) in sources {
        let Some(final_record) = final_by_path.get(path.as_str()) else {
            continue;
        };
        if final_record.op != "upsert"
            || final_record.content_hash != source.content_hash
            || source.version.is_empty()
        {
            continue;
        }
        mutations.push(crate::sync::provider::BatchMutation::ReuseVersion {
            path: format!("{new_prefix}/{path}"),
            version: RemoteVersion::new(source.version.clone()),
        });
    }
    if !mutations.is_empty() {
        round
            .commit_batch(&mutations, "sujian: migrate legacy starmap library group")
            .map_err(crate::Error::from)?;
    }
    if !all_migrated {
        return Ok(());
    }
    for entry in &entries {
        if entry.path.starts_with("app-meta/sync/")
            || entry.path.ends_with("/references.json")
        {
            round
                .delete(
                    &format!("{old_prefix}/{}", entry.path),
                    DeletePrecondition::Unconditional,
                )
                .map_err(crate::Error::from)?;
        }
    }
    let mut snapshot = snapshot;
    snapshot
        .catalog
        .groups
        .retain(|record| record.group_id != "starmap:library");
    snapshot.catalog.upsert_tree(&AppDataGroup::StarmapIndex);
    write_remote_app_data_group_catalog_once(round, &snapshot)?;
    Ok(())
}

/// 旧组迁移结果：合并清单 + 旧源胜出的记录源前缀。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct LegacyLibrarySource {
    pub prefix: String,
    pub version: String,
    pub content_hash: String,
}

pub(crate) struct LegacyLibraryMigration {
    pub manifest: SyncManifest,
    pub sources: std::collections::BTreeMap<String, LegacyLibrarySource>,
}

/// 读取 staging 中迁移源映射；没有迁移时返回空。
pub(crate) fn load_legacy_sources(
    staging_root: &std::path::Path,
) -> crate::Result<std::collections::BTreeMap<String, LegacyLibrarySource>> {
    let path = staging_root.join(".legacy-library-sources.json");
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|error| crate::Error::Other(format!("legacy source map unreadable: {error}"))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Err(error) => Err(error.into()),
    }
}

/// 合并旧 `starmap:library` 与新 `starmap-index` 的 library 清单。
///
/// 迁移输入是两边 manifest 的并集：同内容直接去重；旧组独有且没有删除事实
/// 的 upsert 迁入；版本不同时按 manifest 的真实修改/删除时间选择，新组已有
/// 更新版本时不会被旧组覆盖。选中的旧 blob 用 `ReuseVersion` 复制到新组，
/// 随后删除旧组冗余路径/清单/catalog；返回合并后的新组清单供本轮下载。
pub(crate) fn migrate_legacy_library_group(
    provider: &dyn SyncProvider,
    target: &SyncTarget,
) -> crate::Result<Option<LegacyLibraryMigration>> {
    if !matches!(target.app_group.as_ref(), Some(AppDataGroup::StarmapIndex)) {
        return Ok(None);
    }
    let new_prefix = target.remote_prefix.trim_end_matches('/');
    let catalog_snapshot = load_remote_app_data_group_catalog(provider)?;
    let old_prefix = catalog_snapshot
        .catalog
        .groups
        .iter()
        .find(|record| record.group_id == "starmap:library")
        .map(|record| group_source_prefix(record, &AppDataGroup::StarmapIndex))
        .unwrap_or_else(|| LEGACY_LIBRARY_GROUP_PREFIX.to_string());
    let old_prefix = old_prefix.trim_end_matches('/');
    if old_prefix == "app" {
        return Ok(None);
    }
    let new_manifest = crate::sync::lww::fetch_remote_manifest_at(provider, &target.remote_prefix)?;
    let old_entries = provider.list(old_prefix).map_err(crate::Error::from)?;
    if old_entries.is_empty() {
        return Ok(None);
    }
    let old_manifest = match crate::sync::lww::fetch_remote_manifest_at(provider, old_prefix)? {
        Some(manifest) => manifest,
        None => {
            // 旧组没有清单时，复用 download 的实际树读取入口。
            let mut files = Vec::new();
            crate::sync::staging::download::read_remote_tree(
                provider,
                old_prefix,
                Some(&AppDataGroup::StarmapIndex),
                |record, _| {
                    files.push(record);
                    Ok(())
                },
            )?;
            SyncManifest { files }
        }
    };
    let mut merged: std::collections::BTreeMap<String, ManifestFileRecord> =
        std::collections::BTreeMap::new();
    let mut sources: std::collections::BTreeMap<String, LegacyLibrarySource> =
        std::collections::BTreeMap::new();
    let old_versions: std::collections::BTreeMap<String, RemoteVersion> = old_entries
        .iter()
        .map(|entry| (entry.path.clone(), entry.version.clone()))
        .collect();
    if let Some(new_manifest) = &new_manifest {
        for record in &new_manifest.files {
            if AppDataGroup::StarmapIndex.owns_path(&record.path) {
                merged.insert(record.path.clone(), record.clone());
            }
        }
    } else {
        // 新组没有清单时复用同一实际树读取入口。
        crate::sync::staging::download::read_remote_tree(
            provider,
            new_prefix,
            Some(&AppDataGroup::StarmapIndex),
            |record, _| {
                merged.insert(record.path.clone(), record);
                Ok(())
            },
        )?;
    }
    for record in &old_manifest.files {
        if !AppDataGroup::StarmapIndex.owns_path(&record.path) {
            continue;
        }
        let path = record.path.clone();
        match merged.get(&path).cloned() {
            None => {
                if record.op == "upsert" {
                    sources.insert(
                        path.clone(),
                        LegacyLibrarySource {
                            prefix: old_prefix.to_string(),
                            version: old_versions
                                .get(&path)
                                .map(|version| version.0.clone())
                                .unwrap_or_default(),
                            content_hash: record.content_hash.clone(),
                        },
                    );
                    merged.insert(path.clone(), record.clone());
                }
            }
            Some(new_record) => {
                let old_time = record.deleted_at_ms.unwrap_or(record.updated_at_ms);
                let new_time = new_record.deleted_at_ms.unwrap_or(new_record.updated_at_ms);
                let same_upsert = record.op == "upsert"
                    && new_record.op == "upsert"
                    && record.content_hash == new_record.content_hash;
                // 旧组墓碑是错误分组产生的逻辑删除，不能覆盖新组有效 upsert。
                let old_tombstone = record.op == "delete" && new_record.op == "upsert";
                if !same_upsert && !old_tombstone && old_time > new_time {
                    if record.op == "delete" {
                        merged.insert(path.clone(), record.clone());
                    } else {
                        sources.insert(
                            path.clone(),
                            LegacyLibrarySource {
                                prefix: old_prefix.to_string(),
                                version: old_versions
                                    .get(&path)
                                    .map(|version| version.0.clone())
                                    .unwrap_or_default(),
                                content_hash: record.content_hash.clone(),
                            },
                        );
                        merged.insert(path.clone(), record.clone());
                    }
                }
            }
        }
    }

    Ok(Some(LegacyLibraryMigration {
        manifest: SyncManifest {
            files: merged.into_values().collect(),
        },
        sources,
    }))
}

/// Resolve the source prefix selected for one group by the catalog.
pub fn resolve_group_source_prefix(
    catalog: Option<&AppDataGroupCatalog>,
    group: &AppDataGroup,
) -> crate::Result<String> {
    let Some(catalog) = catalog else {
        return Ok("app".to_string());
    };
    catalog.validate()?;
    let Some(record) = catalog.record(group) else {
        // A group not yet listed in a persisted catalog is not visible remotely.
        return Ok(String::new());
    };
    Ok(group_source_prefix(record, group))
}

fn group_source_prefix(record: &AppDataGroupRecord, group: &AppDataGroup) -> String {
    // 目录名必须来自 catalog 的原始 group id，不能直接用新枚举的
    // storage_key；旧组是 starmap-6c696272617279，新组是 starmap-index。
    let storage_key = AppDataGroup::storage_key_for_id(&record.group_id)
        .unwrap_or_else(|| group.storage_key());
    if record.tree_snapshot {
        return format!("app/__groups__/{storage_key}");
    }
    match &record.active_generation {
        Some(generation) => format!("app/__groups__/{storage_key}/__generations__/{generation}"),
        None => "app".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats_record(path: &str, device_id: &str) -> ManifestFileRecord {
        ManifestFileRecord {
            path: path.to_string(),
            content_hash: "hash".to_string(),
            updated_at_ms: 0,
            deleted_at_ms: None,
            device_id: device_id.to_string(),
            op: "upsert".to_string(),
            schema_version: 2,
        }
    }

    #[test]
    fn test_stats_device_group_round_trip() {
        let group = AppDataGroup::StatsDevice("device-abc".to_string());
        assert_eq!(group.id(), "stats_device:device-abc");
        assert_eq!(group.storage_key(), "stats-device-6465766963652d616263");
        assert_eq!(AppDataGroup::from_id(&group.id()).unwrap(), group);
        assert!(group.owns_path("stats/events/device-abc/2024-05-01.events.jsonl"));
        assert!(group.owns_path("stats/events/device-abc/2024-05-01.ai.jsonl"));
        assert!(!group.owns_path("stats/events/device-other/2024-05-01.events.jsonl"));
        assert!(!group.owns_path("stats/events/device-abc"));
    }

    #[test]
    fn test_group_from_stats_device_storage_key() {
        let key = AppDataGroup::StatsDevice("device-abc".to_string()).storage_key();
        assert_eq!(
            group_from_storage_key(&key),
            Some(AppDataGroup::StatsDevice("device-abc".to_string()))
        );
    }

    #[test]
    fn test_stats_event_path_maps_to_stats_device_group() {
        let Some(device_id) = crate::sync::types::stats_device_id_for_event_path(
            "stats/events/device-abc/2024-05-01.events.jsonl",
        ) else {
            panic!("valid stats event path must map to a device id");
        };
        assert_eq!(device_id, "device-abc");
        // 连续性缺口原子记录随来源设备统计组同步。
        let gap_path = format!(
            "stats/events/device-abc/proof/chapter-1.gaps/{}.json",
            "a".repeat(64)
        );
        assert_eq!(
            crate::sync::types::stats_device_id_for_event_path(&gap_path),
            Some("device-abc".to_string())
        );
        // 目录名、非法日期、非事件文件与不完整的缺口路径都不属于统计设备组。
        assert!(crate::sync::types::stats_device_id_for_event_path(
            "stats/events/device-abc/readme.txt"
        )
        .is_none());
        assert!(crate::sync::types::stats_device_id_for_event_path(
            "stats/events/device-abc/2024-13-01.events.jsonl"
        )
        .is_none());
        assert!(crate::sync::types::stats_device_id_for_event_path(
            "stats/events/device-abc/proof/chapter-1.gaps/not-a-record.json"
        )
        .is_none());
        assert!(crate::sync::types::stats_device_id_for_event_path(
            "stats/events/device-abc/proof/chapter-1.gaps/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/extra.json"
        )
        .is_none());

        let records = [stats_record(
            "stats/events/device-abc/2024-05-01.events.jsonl",
            "device-abc",
        )];
        assert_eq!(
            groups_from_manifest_records(&records),
            vec![AppDataGroup::StatsDevice("device-abc".to_string())]
        );
    }

    #[test]
    fn test_discover_local_app_data_groups_includes_stats_devices() {
        let temp = tempfile::tempdir().unwrap();
        let partition = temp.path().join("stats/events/device-abc");
        std::fs::create_dir_all(&partition).unwrap();
        std::fs::write(partition.join("2024-05-01.events.jsonl"), "").unwrap();

        let groups = discover_local_app_data_groups(temp.path()).unwrap();
        assert!(groups.contains(&AppDataGroup::StatsDevice("device-abc".to_string())));
    }

    #[test]
    fn test_discover_local_app_data_groups_enumerates_legacy_stats_device() {
        let temp = tempfile::tempdir().unwrap();
        // 旧版单机事件库存在时，即使还没有 stats/events 分区，
        // 也必须枚举出本机统计设备组，旧历史才能进入增量上传计划。
        let legacy_dir = temp.path().join("app-meta/stats/events.local");
        std::fs::create_dir_all(&legacy_dir).unwrap();
        std::fs::write(legacy_dir.join("2024-05-01.events.jsonl"), "").unwrap();
        crate::settings::ensure_device_info(temp.path(), "", "", Some("device_1")).unwrap();

        let groups = discover_local_app_data_groups(temp.path()).unwrap();
        assert!(groups.contains(&AppDataGroup::StatsDevice("device_1".to_string())));
        // 只枚举目标，不触发迁移：不产生新的 stats/events 分区目录。
        assert!(!temp.path().join("stats/events").exists());
    }

    #[test]
    fn test_resolve_group_source_prefix_uses_stats_device_storage_key() {
        let group = AppDataGroup::StatsDevice("device-abc".to_string());
        let catalog = AppDataGroupCatalog {
            schema_version: APP_DATA_GROUP_CATALOG_SCHEMA_VERSION,
            groups: vec![AppDataGroupRecord {
                group_id: group.id(),
                active_generation: Some("a".repeat(40)),
                tree_snapshot: false,
            }],
        };
        let prefix = resolve_group_source_prefix(Some(&catalog), &group).unwrap();
        assert_eq!(
            prefix,
            format!(
                "app/__groups__/{}/__generations__/{}",
                group.storage_key(),
                "a".repeat(40)
            )
        );
    }

    use crate::sync::provider::memory::MemoryProvider;
    use crate::sync::provider::SyncProvider;

    fn legacy_stats_catalog(group: &AppDataGroup, generation: &str) -> AppDataGroupCatalog {
        AppDataGroupCatalog {
            schema_version: 2,
            groups: vec![AppDataGroupRecord {
                group_id: group.id(),
                active_generation: Some(generation.to_string()),
                tree_snapshot: false,
            }],
        }
    }

    #[test]
    fn test_legacy_generation_updates_are_read_before_migration() {
        let provider = MemoryProvider::new();
        let group = AppDataGroup::StatsDevice("device-abc".to_string());
        let first_generation = "a".repeat(40);
        let second_generation = "b".repeat(40);
        let mut catalog = legacy_stats_catalog(&group, &first_generation);
        provider
            .write(
                APP_DATA_GROUP_CATALOG_REMOTE_PATH,
                &serde_json::to_vec(&catalog).unwrap(),
                WritePrecondition::Unconditional,
            )
            .unwrap();

        let loaded = load_remote_app_data_group_catalog(&provider).unwrap();
        assert_eq!(
            resolve_group_source_prefix(Some(&loaded.catalog), &group).unwrap(),
            format!(
                "app/__groups__/{}/__generations__/{}",
                group.storage_key(),
                first_generation
            )
        );

        // A schema-2 client publishes a newer generation and updates the
        // catalog. The upgraded client must read that generation before it
        // migrates the group to the stable tree.
        catalog.groups[0].active_generation = Some(second_generation.clone());
        provider
            .write(
                APP_DATA_GROUP_CATALOG_REMOTE_PATH,
                &serde_json::to_vec(&catalog).unwrap(),
                WritePrecondition::Unconditional,
            )
            .unwrap();

        let loaded = load_remote_app_data_group_catalog(&provider).unwrap();
        assert_eq!(
            resolve_group_source_prefix(Some(&loaded.catalog), &group).unwrap(),
            format!(
                "app/__groups__/{}/__generations__/{}",
                group.storage_key(),
                second_generation
            )
        );
    }

    #[test]
    fn test_migration_writes_schema_three_stable_tree_catalog() {
        let provider = MemoryProvider::new();
        let group = AppDataGroup::StatsDevice("device-abc".to_string());
        let catalog = legacy_stats_catalog(&group, &"a".repeat(40));
        provider
            .write(
                APP_DATA_GROUP_CATALOG_REMOTE_PATH,
                &serde_json::to_vec(&catalog).unwrap(),
                WritePrecondition::Unconditional,
            )
            .unwrap();

        let mut loaded = load_remote_app_data_group_catalog(&provider).unwrap();
        loaded.catalog.upsert_tree(&group);
        let written = write_remote_app_data_group_catalog_once(&provider, &loaded).unwrap();
        assert_eq!(written.catalog.schema_version, 3);

        let bytes = provider
            .read(APP_DATA_GROUP_CATALOG_REMOTE_PATH)
            .unwrap()
            .unwrap()
            .content;
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["schema_version"].as_u64(), Some(3));
        assert_eq!(json["groups"][0]["tree_snapshot"].as_bool(), Some(true));
        assert!(json["groups"][0]["active_generation"].is_null());

        let reloaded = load_remote_app_data_group_catalog(&provider).unwrap();
        assert_eq!(
            resolve_group_source_prefix(Some(&reloaded.catalog), &group).unwrap(),
            format!("app/__groups__/{}", group.storage_key())
        );
    }

    #[test]
    fn test_catalog_rejects_two_authoritative_sources() {
        let group = AppDataGroup::StarmapIndex;
        let catalog = AppDataGroupCatalog {
            schema_version: APP_DATA_GROUP_CATALOG_SCHEMA_VERSION,
            groups: vec![AppDataGroupRecord {
                group_id: group.id(),
                active_generation: Some("a".repeat(40)),
                tree_snapshot: true,
            }],
        };
        assert!(catalog.validate().is_err());
    }

    #[test]
    fn test_catalog_accepts_legacy_schema_two_and_rejects_unknown_schema() {
        let group = AppDataGroup::StarmapIndex;
        let mut catalog = legacy_stats_catalog(&group, &"a".repeat(40));
        catalog.validate().unwrap();
        catalog.schema_version = 4;
        assert!(catalog.validate().is_err());
    }

    #[test]
    fn test_transitional_sidecar_is_folded_into_schema_three_and_deleted() {
        let provider = MemoryProvider::new();
        let group = AppDataGroup::StatsDevice("device-abc".to_string());
        let generation = "a".repeat(40);
        let catalog = legacy_stats_catalog(&group, &generation);
        provider
            .write(
                APP_DATA_GROUP_CATALOG_REMOTE_PATH,
                &serde_json::to_vec(&catalog).unwrap(),
                WritePrecondition::Unconditional,
            )
            .unwrap();
        let transitional = serde_json::json!({
            "schema_version": 3,
            "stable_groups": [group.id()]
        });
        provider
            .write(
                TRANSITIONAL_APP_DATA_GROUP_LAYOUT_REMOTE_PATH,
                &serde_json::to_vec(&transitional).unwrap(),
                WritePrecondition::Unconditional,
            )
            .unwrap();

        let mut loaded = load_remote_app_data_group_catalog(&provider).unwrap();
        assert!(loaded.is_transitional_stable(&group));
        assert_eq!(
            resolve_group_source_prefix(Some(&loaded.catalog), &group).unwrap(),
            format!(
                "app/__groups__/{}/__generations__/{}",
                group.storage_key(),
                generation
            )
        );

        loaded.catalog.upsert_tree(&group);
        write_remote_app_data_group_catalog_once(&provider, &loaded).unwrap();

        assert!(provider
            .read(TRANSITIONAL_APP_DATA_GROUP_LAYOUT_REMOTE_PATH)
            .unwrap()
            .is_none());
        let reloaded = load_remote_app_data_group_catalog(&provider).unwrap();
        assert_eq!(reloaded.catalog.schema_version, 3);
        let record = reloaded.catalog.record(&group).unwrap();
        assert!(record.tree_snapshot);
        assert!(record.active_generation.is_none());
        assert!(!reloaded.is_transitional_stable(&group));
    }
}
