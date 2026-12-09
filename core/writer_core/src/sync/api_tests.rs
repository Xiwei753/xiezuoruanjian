use crate::api::WriterCoreApi;
use tempfile::tempdir;

#[test]
fn test_get_sync_capability_scenarios() {
    let temp_dir = tempdir().unwrap();
    std::fs::create_dir_all(temp_dir.path().join("projects")).unwrap();
    let api = WriterCoreApi::new(temp_dir.path(), temp_dir.path().join("projects"));
    // 场景 1: 同步未启用
    let mut config = api.load_sync_config().unwrap();
    config.enabled = false;
    api.save_sync_config(config).unwrap();

    let cap = api.get_sync_capability().unwrap();
    assert!(!cap.can_run);
    assert_eq!(cap.block_reason_code.as_deref(), Some("DISABLED"));
    assert_eq!(
        cap.block_message_key.as_deref(),
        Some("sync.block.disabled")
    );

    // Git HTTPS supports anonymous access without a token or a system keyring.
    let mut config = api.load_sync_config().unwrap();
    config.enabled = true;
    config.active_provider = "git_https".into();
    config.provider_config = Some(crate::api::ProviderConfigDto::GitHttps {
        remote_url: "https://git.example/test/repo".into(),
        branch: "main".into(),
        username: String::new(),
    });
    api.save_sync_config(config).unwrap();

    let cap = api.get_sync_capability().unwrap();
    assert!(cap.can_run);
    assert!(cap.block_reason_code.is_none());
    assert!(cap.block_message_key.is_none());

    // An actual read error must not masquerade as an empty credential.
    let secrets_path = temp_dir.path().join("app-meta/sync/secrets.local.json");
    std::fs::write(secrets_path, b"not json").unwrap();
    assert!(api.get_sync_capability().is_err());
}

#[cfg(feature = "github-api")]
#[test]
fn legacy_github_https_allows_anonymous_but_api_route_requires_token() {
    let temp_dir = tempdir().unwrap();
    let api = WriterCoreApi::new(temp_dir.path(), temp_dir.path().join("projects"));
    let mut config = api.load_sync_config().unwrap();
    config.enabled = true;
    config.active_provider = "github_api".into();
    config.provider_config = Some(crate::api::ProviderConfigDto::GitHub {
        remote_url: "https://github.com/test/repo".into(),
        branch: "main".into(),
        username: String::new(),
        transport: "https_token".into(),
    });
    api.save_sync_config(config.clone()).unwrap();
    assert!(api.get_sync_capability().unwrap().can_run);

    if let Some(crate::api::ProviderConfigDto::GitHub { remote_url, .. }) =
        config.provider_config.as_mut()
    {
        *remote_url = "http://git.example/api/v3/repos/test/repo".into();
    }
    api.save_sync_config(config).unwrap();
    let cap = api.get_sync_capability().unwrap();
    assert!(!cap.can_run);
    assert_eq!(cap.block_reason_code.as_deref(), Some("TOKEN_MISSING"));
    assert_eq!(
        cap.block_message_key.as_deref(),
        Some("sync.block.token_missing")
    );
}

#[test]
fn test_get_sync_capability_remote_url_missing() {
    let temp_dir = tempdir().unwrap();
    std::fs::create_dir_all(temp_dir.path().join("projects")).unwrap();
    let api = WriterCoreApi::new(temp_dir.path(), temp_dir.path().join("projects"));
    let mut config = api.load_sync_config().unwrap();
    config.enabled = true;
    config.active_provider = "git_https".into();
    config.provider_config = Some(crate::api::ProviderConfigDto::GitHttps {
        remote_url: "".to_string(),
        branch: "main".to_string(),
        username: String::new(),
    });
    api.save_sync_config(config).unwrap();

    let cap = api.get_sync_capability().unwrap();
    assert!(!cap.can_run);
    assert_eq!(cap.block_reason_code.as_deref(), Some("REMOTE_URL_MISSING"));
}

#[test]
fn test_load_save_app_sync_state_roundtrip() {
    use std::path::Path;

    let temp_dir = tempdir().unwrap();
    std::fs::create_dir_all(temp_dir.path().join("projects")).unwrap();
    let api = WriterCoreApi::new(temp_dir.path(), temp_dir.path().join("projects"));

    // 初始状态：文件不存在，返回默认 state（含自动生成的 device_id）。
    let initial = api.load_app_sync_state().unwrap();
    assert!(initial.last_sync_time.is_none());

    // 保存一个非默认 state。
    let mut state = initial.clone();
    state.last_sync_time = Some(1_700_000_000);
    api.save_app_sync_state(state.clone()).unwrap();

    // 验证写入了正确路径：<app_data_root>/app-meta/sync/state.local.json
    let state_path = temp_dir.path().join("app-meta/sync/state.local.json");
    assert!(
        state_path.exists(),
        "app sync state file should exist at <app_data_root>/app-meta/sync/state.local.json"
    );
    let content = std::fs::read_to_string(&state_path).unwrap();
    assert!(
        content.contains("1700000000"),
        "saved state should contain last_sync_time"
    );

    // 读回验证 roundtrip。
    let loaded = api.load_app_sync_state().unwrap();
    assert_eq!(loaded.last_sync_time, Some(1_700_000_000));

    // 验证不与作品级 state 冲突：作品级 state 在 project_root 下。
    let project = api.create_project("State Isolation Test").unwrap();
    let project_state_path = temp_dir
        .path()
        .join("projects")
        .join(&project.id)
        .join("app-meta/sync/state.local.json");
    assert!(
        !project_state_path.exists(),
        "app sync state must not leak into project dir"
    );
    let _project_initial = api.load_sync_state(&project.id).unwrap();
    assert!(
        !Path::exists(&project_state_path)
            || !std::fs::read_to_string(&project_state_path)
                .unwrap()
                .contains("1700000000"),
        "project state must not contain app-level last_sync_time"
    );

    // 确认 app state 文件与 project state 文件路径不同。
    assert_ne!(state_path, project_state_path);
}

#[test]
fn test_app_sync_state_independent_from_project_sync_state() {
    let temp_dir = tempdir().unwrap();
    std::fs::create_dir_all(temp_dir.path().join("projects")).unwrap();
    let api = WriterCoreApi::new(temp_dir.path(), temp_dir.path().join("projects"));
    let project = api.create_project("Proj").unwrap();
    let pid = &project.id;

    // 写入作品级 state。
    let mut proj_state = api.load_sync_state(pid).unwrap();
    proj_state.last_sync_time = Some(1_111_111_111);
    // load_sync_state 返回 DTO，但 save 不在 API 层暴露——通过 core 直接保存。
    api.core_write()
        .save_sync_state(pid, &proj_state.clone().into())
        .unwrap();

    // 写入应用级 state。
    let mut app_state = api.load_app_sync_state().unwrap();
    app_state.last_sync_time = Some(2_222_222_222);
    api.save_app_sync_state(app_state.clone()).unwrap();

    // 两者互不影响。
    let proj_loaded = api.load_sync_state(pid).unwrap();
    let app_loaded = api.load_app_sync_state().unwrap();
    assert_eq!(proj_loaded.last_sync_time, Some(1_111_111_111));
    assert_eq!(app_loaded.last_sync_time, Some(2_222_222_222));
}

/// 平台预处理失败窄接口 — 线格式状态码映射与
/// full_state 持久化（FatalError / "preflight"，保留旧 last_success_time）。
#[test]
fn test_record_full_sync_preflight_failure_wire_mapping() {
    use crate::sync::full_sync_state::FullSyncState;
    use crate::sync::types::SyncStatus;

    let temp_dir = tempdir().unwrap();
    std::fs::create_dir_all(temp_dir.path().join("projects")).unwrap();
    let api = WriterCoreApi::new(temp_dir.path(), temp_dir.path().join("projects"));

    // 上一次整体成功（旧绿灯）
    api.core_write()
        .save_full_sync_state(&FullSyncState {
            receipt_id: None,
            overall_status: SyncStatus::Success,
            last_attempt_time: Some(1000),
            last_success_time: Some(1000),
            failed_targets: vec![],
        })
        .unwrap();

    // "fatal_error" → FatalError / "preflight"
    api.record_full_sync_preflight_failure("fatal_error".to_string(), "preflight".to_string())
        .unwrap();
    let state = api.load_full_sync_state().unwrap().expect("state exists");
    assert_eq!(state.overall_status, "fatal_error");
    assert_eq!(state.failed_targets, vec!["preflight".to_string()]);
    assert_eq!(state.last_success_time, Some(1000));

    // "recoverable_error" → RecoverableError（Android 预处理失败也可选择可重试语义）
    api.record_full_sync_preflight_failure(
        "recoverable_error".to_string(),
        "preflight".to_string(),
    )
    .unwrap();
    let state = api.load_full_sync_state().unwrap().expect("state exists");
    assert_eq!(state.overall_status, "recoverable_error");

    // 未知 code 默认 FatalError，不落可重试语义
    api.record_full_sync_preflight_failure("bogus_code".to_string(), "preflight".to_string())
        .unwrap();
    let state = api.load_full_sync_state().unwrap().expect("state exists");
    assert_eq!(state.overall_status, "fatal_error");
}

#[test]
fn latest_sync_report_requires_matching_persisted_receipt_even_in_same_second() {
    use crate::sync::full_sync_state::{FullSyncReport, FullSyncState};
    use crate::sync::types::SyncStatus;

    let tmp = tempdir().unwrap();
    let projects = tmp.path().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    let api = WriterCoreApi::new(tmp.path(), &projects);
    let old_state = FullSyncState {
        receipt_id: None,
        overall_status: SyncStatus::Success,
        last_attempt_time: Some(100),
        last_success_time: Some(100),
        failed_targets: vec![],
    };
    let old_report = FullSyncReport {
        attempted_at: 100,
        completed_groups: 2,
        ..FullSyncReport::default()
    };
    api.core_write()
        .persist_full_sync_outcome(old_state, old_report);
    assert_eq!(
        api.load_full_sync_report_for_latest_state()
            .unwrap()
            .unwrap()
            .completed_groups,
        2
    );

    // Simulate the latest terminal state being persisted, but not its report.
    let mut next = FullSyncState::failed_before_targets(
        api.core_read().load_full_sync_state().unwrap().as_ref(),
        SyncStatus::RecoverableError("test failure".into()),
        100,
        "preflight",
    );
    next.receipt_id = Some(uuid::Uuid::new_v4());
    api.core_write().save_full_sync_state(&next).unwrap();
    let reopened = WriterCoreApi::new(tmp.path(), &projects);
    assert!(reopened
        .load_full_sync_report_for_latest_state()
        .unwrap()
        .is_none());
    assert_eq!(
        reopened
            .load_latest_full_sync_report()
            .unwrap()
            .unwrap()
            .completed_groups,
        2
    );

    // A real early failure writes both halves, so its own details are shown.
    reopened
        .record_full_sync_preflight_failure("recoverable_error".into(), "preflight".into())
        .unwrap();
    let latest = reopened
        .load_full_sync_report_for_latest_state()
        .unwrap()
        .unwrap();
    assert_eq!(latest.completed_groups, 0);
    assert_eq!(latest.failed_groups, 1);
}
