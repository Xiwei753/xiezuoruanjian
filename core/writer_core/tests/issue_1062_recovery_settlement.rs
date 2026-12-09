//! 回归 Core 启动时的中断恢复和禁用同步的 no-op 契约。

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;

use writer_core::api::{SyncConfigDto, WriterCoreApi};
use writer_core::sync::full_sync_state::FullSyncState;

fn api(temp: &tempfile::TempDir) -> WriterCoreApi {
    let projects = temp.path().join("projects");
    fs::create_dir_all(&projects).unwrap();
    WriterCoreApi::new(temp.path(), projects)
}

fn disabled_config() -> SyncConfigDto {
    SyncConfigDto {
        enabled: false,
        active_provider: String::new(),
        provider_config: None,
        auto_sync: false,
        sync_interval_seconds: 0,
        has_network_permission: false,
        has_network_state_permission: false,
    }
}

#[test]
fn interrupted_full_sync_is_marked_recoverable_on_cold_start() {
    let temp = tempfile::tempdir().unwrap();
    let mut previous = FullSyncState::started(None, 123);
    previous.last_success_time = Some(100);
    let path = temp.path().join("app-meta/sync/full_state.local.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, serde_json::to_vec(&previous).unwrap()).unwrap();
    let api = api(&temp);

    let started = api.load_full_sync_state().unwrap().unwrap();
    assert_eq!(started.overall_status, "syncing");
    assert!(api.recover_interrupted_full_sync_state().unwrap());
    let recovered = api.load_full_sync_state().unwrap().unwrap();
    assert_eq!(recovered.overall_status, "recoverable_error");
    assert_eq!(recovered.last_attempt_time, Some(123));
    assert_eq!(recovered.last_success_time, Some(100));
    assert_eq!(recovered.failed_targets, ["global"]);
    assert!(!api.recover_interrupted_full_sync_state().unwrap());

    let persisted: FullSyncState = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(
        persisted,
        FullSyncState::recover_interrupted(Some(&previous)).unwrap()
    );
}

#[test]
fn disabled_sync_remains_noop() {
    let temp = tempfile::tempdir().unwrap();
    let api = api(&temp);
    let result = api
        .perform_full_sync(disabled_config(), true, None, None, None)
        .unwrap();

    assert_eq!(result.overall_status, "success");
    assert!(result.error.is_none());
    assert!(result.targets.is_empty());
}

#[test]
fn legacy_full_scan_trigger_preserves_source_without_claiming_a_rebuild() {
    use writer_core::sync::SyncProgressSink;

    let temp = tempfile::tempdir().unwrap();
    let log_dir = temp.path().join("logs");
    writer_diagnostics::init(writer_diagnostics::DiagnosticsConfig {
        log_dir: log_dir.clone(),
        platform_name: "desktop".into(),
        device_id: "fixture".into(),
        app_version: "test".into(),
        build_key: "sync-trigger-test".into(),
        locale: "zh_CN".into(),
        timezone: "UTC".into(),
        session_id: "sync-trigger-test".into(),
        enabled: true,
        verbose: false,
    });
    let api = api(&temp);
    let progress =
        SyncProgressSink::new_for_operation_with_trigger(0, "fixture-full-scan", "full_scan");
    let result = api
        .perform_full_sync(disabled_config(), true, None, Some(progress), None)
        .unwrap();
    assert!(result.targets.is_empty());
    assert!(writer_diagnostics::flush());

    let log = fs::read_to_string(log_dir.join("sujian-current-sync-trigger-test.log")).unwrap();
    let events = log
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|entry| entry["fields"]["operation_id"] == "fixture-full-scan")
        .collect::<Vec<_>>();
    let start = events
        .iter()
        .find(|entry| entry["event"] == "sync.run.start")
        .unwrap();
    let end = events
        .iter()
        .find(|entry| entry["event"] == "sync.run.end")
        .unwrap();
    assert_eq!(start["fields"]["trigger"], "full_scan");
    assert_eq!(end["fields"]["trigger"], "full_scan");
    assert_eq!(start["fields"]["run_mode"], "incremental");
}
