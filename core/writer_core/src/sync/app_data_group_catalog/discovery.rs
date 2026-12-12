//! 本地应用数据组发现：索引、manifest 与目录扫描。

use super::*;

pub fn discover_local_app_data_groups(root: &std::path::Path) -> crate::Result<Vec<AppDataGroup>> {
    let mut groups = std::collections::BTreeMap::<String, AppDataGroup>::new();
    {
        let group = AppDataGroup::Global;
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

