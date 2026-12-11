use super::*;

use crate::sync::types::AppDataGroup;
use crate::sync::SyncService;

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

#[test]
fn test_recent_edits_device_partitions_belong_to_global() {
    let group = AppDataGroup::Global;
    assert!(group.owns_path("recent_edits/devices/device-abc.json"));
    assert!(group.owns_path("recent_edits/devices/device_abc-1.json"));
    assert!(!group.owns_path("recent_edits.json"));
    assert!(!group.owns_path("recent_edits/devices/../device-abc.json"));
    assert!(!group.owns_path("recent_edits/devices/device-abc.json/extra"));
    assert!(!group.owns_path("recent_edits/devices/device abc.json"));
    assert!(SyncService::is_whitelisted_app_group_path(
        "recent_edits/devices/device-abc.json",
        &group
    ));
    assert!(!SyncService::is_whitelisted_app_group_path(
        "recent_edits.json",
        &group
    ));
}
