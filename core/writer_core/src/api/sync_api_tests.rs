#[cfg(feature = "github-api")]
use super::*;
#[cfg(feature = "github-api")]
use tempfile::tempdir;

#[test]
fn publish_timeout_uses_network_retry_but_permissions_do_not() {
    use super::*;
    use crate::sync::provider::ProviderError;
    let mut result = WriterCoreApi::full_sync_noop_result();
    result.error_category = Some(
        remote_publish_category(&ProviderError::Network {
            reason: "fixture upload timeout".into(),
        })
        .into(),
    );
    assert!(full_sync_has_network_failure(&result));
    assert!(!full_sync_has_precondition_failure(&result));
    result.error_category = Some(
        remote_publish_category(&ProviderError::PermissionDenied {
            reason: "fixture denied".into(),
        })
        .into(),
    );
    assert!(!full_sync_has_network_failure(&result));
    result.error_category = Some(
        remote_publish_category(&ProviderError::PreconditionFailed {
            path: "fixture".into(),
            reason: "branch moved".into(),
        })
        .into(),
    );
    assert!(full_sync_has_precondition_failure(&result));
    assert!(!full_sync_has_network_failure(&result));
}

#[test]
fn backed_off_autosync_does_not_construct_provider_or_report_success() {
    use super::*;
    use crate::sync::{full_sync_state::FullSyncCheckpoint, SyncConfig};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let api = WriterCoreApi::new(root, root.join("projects"));
    let config = SyncConfig {
        enabled: true,
        active_provider: "git_https".into(),
        provider_config: None,
        auto_sync: true,
        sync_interval_seconds: 60,
        has_network_permission: true,
        has_network_state_permission: true,
    };
    // No provider: entering provider creation would fail, rather than return a backoff.
    let checkpoint: FullSyncCheckpoint = serde_json::from_value(serde_json::json!({
        "repository_identity": repository_identity(&config).unwrap(),
        "remote_revision": "fixture-head",
        "next_retry_at": chrono::Utc::now().timestamp() + 600,
        "consecutive_failures": 1,
    }))
    .unwrap();
    checkpoint.save(root).unwrap();
    let result = api
        .perform_full_sync(config.into(), false, None, None, None)
        .unwrap();
    assert_eq!(result.overall_status, "recoverable_error");
    assert_eq!(result.error_category.as_deref(), Some("retry_backoff"));
    assert_eq!(
        result.message_key.as_deref(),
        Some("sync.result.retry_backoff")
    );
    assert_eq!(
        FullSyncCheckpoint::load(root)
            .unwrap()
            .unwrap()
            .next_retry_at,
        checkpoint.next_retry_at
    );
}

#[test]
fn global_push_failure_is_persisted_without_becoming_a_failed_data_group() {
    use super::WriterCoreApi;
    use crate::sync::{SyncResult, SyncStatus, TargetSyncResult};
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let api = WriterCoreApi::new(root, root.join("projects"));
    let core = api.core_write();
    let target = || TargetSyncResult {
        target_kind: "app".into(),
        project_id: None,
        remote_prefix: "app".into(),
        group_id: Some("global".into()),
        failure_path: None,
        failure_phase: None,
        result: SyncResult::success(),
    };
    core.finalize_full_sync(vec![target()], None, true, &[]);
    let previous = core
        .load_full_sync_state()
        .unwrap()
        .unwrap()
        .last_success_time;
    assert!(previous.is_some());
    let result = core.finalize_full_sync(
        vec![target()],
        Some(crate::facade::RoundPhaseFailure {
            phase: "remote_publish",
            category: "remote_publish_network".into(),
            message: "fixture upload timed out".into(),
            message_key: Some("sync.result.network_failed".into()),
        }),
        false,
        &[],
    );
    let report = core.load_latest_full_sync_report().unwrap().unwrap();
    assert!(matches!(
        result.overall_status,
        SyncStatus::RecoverableError(_)
    ));
    assert_eq!(
        (
            report.completed_groups,
            report.failed_groups,
            report.pending_groups
        ),
        (1, 0, 0)
    );
    assert_eq!(report.failures.len(), 1);
    assert_eq!(report.failures[0].target_kind, "global");
    assert_eq!(report.failures[0].phase, "remote_publish");
    assert_eq!(report.failures[0].error_category, "remote_publish_network");
    assert_eq!(
        core.load_full_sync_state()
            .unwrap()
            .unwrap()
            .last_success_time,
        previous
    );
}

#[test]
fn replanning_keeps_the_local_changes_of_the_failed_publish_attempt() {
    use super::*;
    let mut first = WriterCoreApi::full_sync_noop_result();
    first.local_content_changed = true;
    first.total_downloaded = 1;
    first.chapter_changes.push(ChapterChangeReceiptDto {
        project_id: "fixture-project".into(),
        volume_id: "fixture-volume".into(),
        chapter_id: "fixture-chapter".into(),
        before: None,
        after: None,
        content_changed: true,
        deleted: true,
        operation_id: "fixture-sync".into(),
    });
    let result = finish_replanned_sync(
        Ok(first.clone()),
        Ok(WriterCoreApi::full_sync_noop_result()),
    )
    .unwrap();
    assert!(result.local_content_changed);
    assert_eq!(result.total_downloaded, 1);
    assert_eq!(result.chapter_changes, first.chapter_changes);
    let result = finish_replanned_sync(
        Ok(first.clone()),
        Err(crate::api::error::WriterError::PreconditionFailed(
            "fixture".into(),
        )),
    )
    .unwrap();
    assert_eq!(result.chapter_changes, first.chapter_changes);
}

#[test]
fn partial_sync_indexes_committed_star_map_definition() {
    use super::WriterCoreApi;
    use crate::starmap::types::{
        StarMapNodeDefinition, StarMapNodeInstance, StarMapNodeKind, StarMapPoint,
    };
    use crate::sync::{
        full_sync::{FullSyncPlan, PlannedTarget},
        provider::{
            memory::MemoryProvider, model::RemoteVersion, round::RoundProvider, SyncProvider,
        },
        types::{
            AppDataGroup, ManifestFileRecord, PlannedTargetKind, SyncManifest, SyncPolicy,
            SyncState, SyncTarget,
        },
    };
    fn remote_file(target: &SyncTarget, rel: &str, bytes: Vec<u8>) -> [(String, Vec<u8>); 2] {
        let manifest = SyncManifest {
            files: vec![ManifestFileRecord {
                path: rel.into(),
                content_hash: crate::sync::hash::content_md5(&bytes),
                updated_at_ms: 123,
                deleted_at_ms: None,
                device_id: "search-test".into(),
                op: "upsert".into(),
                schema_version: 1,
            }],
        };
        [
            (target.remote_path(rel), bytes),
            (
                target.remote_path(crate::sync::lww::SYNC_MANIFEST_PATH),
                serde_json::to_vec(&manifest).unwrap(),
            ),
        ]
    }

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let api = WriterCoreApi::new(root, root.join("projects"));
    let owner = api.create_starmap("Fixture", "", None).unwrap().starmap_id;
    let canvas = SyncTarget::app_data_group(AppDataGroup::Starmap(owner.clone()));
    let library = SyncTarget::app_data_group(AppDataGroup::StarmapIndex);
    let mut instance = StarMapNodeInstance {
        instance_id: "node-a".into(),
        asset_id: "asset-a".into(),
        position: StarMapPoint { x: 1.0, y: 0.0 },
        starmap_id: owner.clone(),
        project_id: None,
        created_at: 1,
        updated_at: 2,
    };
    let old = serde_json::to_vec_pretty(&instance).unwrap();
    instance.position.x = 2.0;
    let rel = crate::starmap::package_storage::save_node_instance(root, &owner, &instance).unwrap();
    let rel = rel.to_str().unwrap();
    let mut state = SyncState::default();
    state
        .known_files
        .insert(rel.into(), crate::sync::hash::content_md5(&old));
    crate::sync::SyncService::save_sync_state_for_target(root, &canvas, &state).unwrap();
    instance.position.x = 3.0;
    let canvas_entries = remote_file(&canvas, rel, serde_json::to_vec_pretty(&instance).unwrap());

    let definition = StarMapNodeDefinition {
        asset_id: "asset-a".into(),
        title: "Lighthouse".into(),
        kind: StarMapNodeKind::Note,
        payload: None,
        content: Default::default(),
        anchors: Vec::new(),
        portal: None,
        style: Default::default(),
        provenance: Default::default(),
        created_at: 1,
        updated_at: 2,
    };
    let def_path = crate::starmap::library::node_definition_rel_path(&definition.asset_id);
    let provider = MemoryProvider::with_entries(canvas_entries.into_iter().chain(remote_file(
        &library,
        def_path.to_str().unwrap(),
        serde_json::to_vec_pretty(&definition).unwrap(),
    )));
    let sync = |targets: Vec<SyncTarget>| {
        let mut plan = FullSyncPlan {
            sync_policy: SyncPolicy {
                enabled: true,
                ..Default::default()
            },
            force_sync: true,
            app_data_root: root.into(),
            targets: targets
                .into_iter()
                .map(|target| PlannedTarget {
                    target,
                    local_root: root.into(),
                    staging_root: None,
                    target_kind: PlannedTargetKind::App,
                    project_id: None,
                    target_live_root: root.into(),
                    baseline_root: None,
                })
                .collect(),
        };
        let runs = crate::sync::staging::prepare_staging_runs(&mut plan).unwrap();
        let revision = provider.remote_revision().unwrap();
        let round = RoundProvider::new(&provider, revision.clone().map(RemoteVersion::new));
        api.perform_full_sync_with_provider_for_run(
            &provider,
            &round,
            &plan,
            runs,
            None,
            None,
            None,
            "search-test",
            revision.as_deref(),
        )
        .unwrap()
        .result
    };
    let search = |query| -> Vec<serde_json::Value> {
        serde_json::from_str(
            &api.global_search_json(query, "starmapNode", 10, None)
                .unwrap(),
        )
        .unwrap()
    };
    api.rebuild_search_index_json(None).unwrap();
    assert!(search("Lighthouse").is_empty());
    let cache_only = crate::search::SearchTarget {
        starmap_id: Some(owner),
        node_id: Some("marker".into()),
        ..Default::default()
    };
    api.enqueue_search_index_update_public(
        "upsert",
        "cache-only",
        "starmapNode",
        "Retainedmarker",
        "",
        Some(&cache_only),
    )
    .unwrap();
    assert_eq!(search("Retainedmarker").len(), 1);
    let unchanged = sync(vec![canvas.clone()]);
    assert_eq!(unchanged.overall_status, "partial_conflict");
    assert_eq!(search("Retainedmarker").len(), 1);
    assert!(!root.join(&def_path).exists());

    let result = sync(vec![canvas, library]);
    assert_eq!(result.overall_status, "partial_conflict");
    assert!(result.local_content_changed);
    assert!(root.join(&def_path).is_file());
    assert_eq!(search("Lighthouse").len(), 1);
}

fn sync_global_test_target(
    api: &super::WriterCoreApi,
    root: &std::path::Path,
    provider: &crate::sync::provider::memory::MemoryProvider,
) -> super::RoundOutcome {
    use crate::sync::{
        full_sync::{FullSyncPlan, PlannedTarget},
        provider::{model::RemoteVersion, round::RoundProvider, SyncProvider},
        types::{AppDataGroup, PlannedTargetKind, SyncPolicy, SyncTarget},
    };

    let mut plan = FullSyncPlan {
        sync_policy: SyncPolicy {
            enabled: true,
            ..Default::default()
        },
        force_sync: true,
        app_data_root: root.into(),
        targets: vec![PlannedTarget {
            target: SyncTarget::app_data_group(AppDataGroup::Global),
            local_root: root.into(),
            staging_root: None,
            target_kind: PlannedTargetKind::App,
            project_id: None,
            target_live_root: root.into(),
            baseline_root: None,
        }],
    };
    let runs = crate::sync::staging::prepare_staging_runs(&mut plan).unwrap();
    let revision = provider.remote_revision().unwrap();
    let round = RoundProvider::new(provider, revision.clone().map(RemoteVersion::new));
    api.perform_full_sync_with_provider_for_run(
        provider,
        &round,
        &plan,
        runs,
        None,
        None,
        None,
        "proof-alias-test",
        revision.as_deref(),
    )
    .unwrap()
}

#[test]
fn proof_device_aliases_sync_independently_and_publish_reset() {
    use super::WriterCoreApi;
    use crate::sync::provider::{memory::MemoryProvider, SyncProvider};

    fn aliases(api: &WriterCoreApi) -> serde_json::Value {
        serde_json::from_str(&api.proof_device_aliases_json().unwrap()).unwrap()
    }

    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let api_a = WriterCoreApi::new(a.path(), a.path().join("projects"));
    let api_b = WriterCoreApi::new(b.path(), b.path().join("projects"));
    let remote = MemoryProvider::new();

    api_a.set_proof_device_alias("device-a", "书桌").unwrap();
    api_b.set_proof_device_alias("device-b", "手机").unwrap();
    let published = sync_global_test_target(&api_a, a.path(), &remote);
    assert!(published.published_revision.is_some());
    assert!(published.result.total_uploaded > 0);
    assert!(!api_a.sync_has_pending_mutations());

    // Same device, same workspace, and nobody has touched the remote.
    let before_repeat = remote.list("").unwrap();
    let saved = a
        .path()
        .join("settings/proof-device-aliases/device-device-a.json");
    let saved_stamp = std::fs::metadata(&saved).unwrap().modified().unwrap();
    let saved_bytes = std::fs::read(&saved).unwrap();
    let repeat = sync_global_test_target(&api_a, a.path(), &remote);
    assert_eq!(repeat.result.total_downloaded, 0);
    assert_eq!(repeat.result.total_uploaded, 0);
    assert_eq!(repeat.result.total_conflicts, 0);
    assert!(!repeat.result.local_content_changed);
    assert!(repeat.published_revision.is_none());
    assert_eq!(remote.list("").unwrap(), before_repeat);
    assert_eq!(std::fs::read(&saved).unwrap(), saved_bytes);
    assert_eq!(
        std::fs::metadata(&saved).unwrap().modified().unwrap(),
        saved_stamp
    );

    sync_global_test_target(&api_b, b.path(), &remote);
    let imported = sync_global_test_target(&api_a, a.path(), &remote);
    assert!(imported.result.total_downloaded > 0);
    assert!(imported.result.local_content_changed);
    let both = serde_json::json!({"device-a":"书桌", "device-b":"手机"});
    assert_eq!(aliases(&api_a), both);
    assert_eq!(aliases(&api_b), both);

    api_b.set_proof_device_alias("device-a", "   ").unwrap();
    sync_global_test_target(&api_b, b.path(), &remote);
    sync_global_test_target(&api_a, a.path(), &remote);
    let remaining = serde_json::json!({"device-b":"手机"});
    assert_eq!(aliases(&api_a), remaining);
    assert_eq!(aliases(&api_b), remaining);
}

#[test]
fn lost_publish_response_does_not_republish_or_reload_identical_content() {
    use crate::sync::provider::{memory::MemoryProvider, SyncProvider};

    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let api = super::WriterCoreApi::new(root, root.join("projects"));
    let remote = MemoryProvider::new();
    api.set_proof_device_alias("device-a", "书桌").unwrap();
    let saved = root.join("settings/proof-device-aliases/device-device-a.json");
    let original = std::fs::read(&saved).unwrap();
    let original_stamp = std::fs::metadata(&saved).unwrap().modified().unwrap();

    remote.lose_next_write_receipt();
    let lost = sync_global_test_target(&api, root, &remote);
    assert!(!lost.publish_succeeded);
    assert_eq!(lost.result.total_uploaded, 0);
    assert_eq!(lost.result.total_remote_deletes, 0);
    assert_eq!(
        lost.result.error_category.as_deref(),
        Some("remote_publish_network")
    );
    assert_eq!(lost.result.failure_stage.as_deref(), Some("remote_publish"));
    assert!(api.sync_has_pending_mutations());
    let published = remote.list("").unwrap();
    assert!(published.iter().any(|entry| remote
        .read(&entry.path)
        .unwrap()
        .is_some_and(|object| object.content == original)));

    let retry = sync_global_test_target(&api, root, &remote);
    assert!(retry.publish_succeeded, "{:?}", retry.result);
    assert_eq!(retry.result.total_conflicts, 0);
    assert_eq!(retry.result.total_uploaded, 0);
    assert_eq!(retry.result.total_downloaded, 0);
    assert!(!retry.result.local_content_changed);
    assert!(retry.published_revision.is_none());
    assert!(!api.sync_has_pending_mutations());
    assert_eq!(remote.list("").unwrap(), published);
    assert_eq!(std::fs::read(&saved).unwrap(), original);
    assert_eq!(
        std::fs::metadata(&saved).unwrap().modified().unwrap(),
        original_stamp
    );
}

#[test]
fn durable_sync_of_checkpoint_invalidates_an_open_chapter_timeline() {
    use crate::writing_stats::{checkpoint, proof::content_hash_of_text};
    let dir = tempfile::tempdir().unwrap();
    let api = super::WriterCoreApi::new(dir.path(), dir.path().join("projects"));
    let make_checkpoint = |text: &str| {
        checkpoint::ProofCheckpoint::new(
            "chapter",
            "device-a",
            0,
            "session",
            1,
            text,
            &content_hash_of_text(text),
            "",
            "baseline",
        )
    };
    checkpoint::append_checkpoint(dir.path(), &make_checkpoint("before")).unwrap();
    let request =
        r#"{"chapterId":"chapter","deviceId":"device-a","targetIndex":0,"autoAdvance":true}"#;
    let current = || -> serde_json::Value {
        serde_json::from_str(&api.replay_chapter_proof_json(request).unwrap()).unwrap()
    };
    assert_eq!(current()["text"], "before");
    let path = checkpoint::checkpoint_path(dir.path(), "device-a", "chapter");
    std::fs::remove_file(&path).unwrap();
    checkpoint::append_checkpoint(dir.path(), &make_checkpoint("after")).unwrap();
    {
        // Qt sync and replay can hold independent Core instances.
        let sync_api = super::WriterCoreApi::new(dir.path(), dir.path().join("projects"));
        let core = sync_api.core_write();
        super::WriterCoreApi::coordinate_stores_after_commit(
            &core,
            &[crate::sync::commit_helpers::CommittedPath {
                path: path.strip_prefix(dir.path()).unwrap().to_path_buf(),
                deleted: false,
            }],
        )
        .unwrap();
    }
    assert_eq!(current()["text"], "after");
}

#[test]
fn proof_device_aliases_are_fresh_checkpoint_replay_presentation() {
    use crate::writing_stats::{checkpoint, proof::content_hash_of_text};
    let dir = tempfile::tempdir().unwrap();
    let api = super::WriterCoreApi::new(dir.path(), dir.path().join("projects"));
    let text = "临时正文";
    let checkpoint = checkpoint::ProofCheckpoint::new(
        "chapter",
        "device-a",
        0,
        "session",
        1,
        text,
        &content_hash_of_text(text),
        "",
        "baseline",
    );
    checkpoint::append_checkpoint(dir.path(), &checkpoint).unwrap();
    let request = r#"{"chapterId":"chapter","deviceId":"device-a","targetIndex":0}"#;
    let replay = || -> serde_json::Value {
        serde_json::from_str(&api.replay_chapter_proof_json(request).unwrap()).unwrap()
    };
    let before = replay();
    assert_eq!(before["branches"], serde_json::json!([]));
    assert!(before.get("deviceAliases").is_none());
    api.set_proof_device_alias("device-a", "书桌").unwrap();
    api.set_proof_device_alias("unrelated", "其他设备").unwrap();
    let named = replay();
    assert_eq!(
        named["deviceAliases"],
        serde_json::json!({"device-a":"书桌"})
    );
    let mut named_frame = named;
    named_frame.as_object_mut().unwrap().remove("deviceAliases");
    assert_eq!(named_frame, before);
    api.set_proof_device_alias("device-a", "").unwrap();
    assert_eq!(replay(), before);
}

#[test]
#[cfg(feature = "github-api")]
fn test_load_sync_secrets_global() {
    let temp_dir = tempdir().unwrap();
    std::fs::create_dir_all(temp_dir.path().join("projects")).unwrap();
    let api = WriterCoreApi::new(temp_dir.path(), temp_dir.path().join("projects"));

    // Test loading when no secrets exist (should return default/empty struct)
    let loaded_empty = api.load_sync_secrets().unwrap();
    assert!(loaded_empty.provider_secrets.is_none());

    // Save some dummy secrets
    let dummy_secrets = SyncSecretsDto {
        provider_secrets: Some(ProviderSecretsDto::GitHub {
            token: "ghp_dummy123".to_string(),
        }),
    };
    api.save_sync_secrets(dummy_secrets.clone()).unwrap();

    // Test loading the saved secrets
    let loaded_secrets = api.load_sync_secrets().unwrap();
    assert_eq!(
        loaded_secrets.provider_secrets,
        dummy_secrets.provider_secrets
    );
}

#[test]
#[cfg(feature = "github-api")]
fn save_sync_config_returns_true_on_success() {
    let temp_dir = tempdir().unwrap();
    std::fs::create_dir_all(temp_dir.path().join("projects")).unwrap();
    let api = WriterCoreApi::new(temp_dir.path(), temp_dir.path().join("projects"));

    let config = SyncConfigDto {
        enabled: true,
        active_provider: "github_api".to_string(),
        provider_config: Some(ProviderConfigDto::GitHub {
            remote_url: "https://github.com/test/repo.git".to_string(),
            branch: "main".to_string(),
            username: "".to_string(),
            transport: "https_token".to_string(),
        }),
        auto_sync: false,
        sync_interval_seconds: 300,
        has_network_permission: true,
        has_network_state_permission: true,
    };

    let result = api.save_sync_config(config);
    assert!(result.unwrap());
}

#[test]
#[cfg(feature = "github-api")]
fn sync_profile_preserves_an_unchanged_credential_and_requires_one_for_a_new_origin() {
    let dir = tempdir().unwrap();
    let api = WriterCoreApi::new(dir.path(), dir.path().join("projects"));
    let remote = |url: &str| ProviderConfigDto::GitHttps {
        remote_url: url.to_string(),
        branch: "main".to_string(),
        username: String::new(),
    };
    let update = |url: &str, credential: Option<String>| {
        api.update_sync_profile(
            |config| config.provider_config = Some(remote(url)),
            credential,
        )
    };
    update(
        "https://git.example/first",
        Some("fixture-token".to_string()),
    )
    .unwrap();

    let path = dir.path().join("app-meta/sync/secrets.local.json");
    let original = serde_json::to_vec(&api.load_sync_secrets().unwrap()).unwrap();
    // Write compact native JSON so any redundant atomic save is observable.
    let native: crate::sync::SyncSecrets =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let compact = serde_json::to_vec(&native).unwrap();
    std::fs::write(&path, &compact).unwrap();
    update("https://git.example/second", None).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), compact);
    assert_eq!(
        serde_json::to_vec(&api.load_sync_secrets().unwrap()).unwrap(),
        original
    );

    assert!(matches!(
        update("https://new.example/repo", None),
        Err(SyncProfileUpdateError::CredentialRequiredForNewOrigin)
    ));
    assert_eq!(
        api.load_sync_config().unwrap().provider_config,
        Some(remote("https://git.example/second"))
    );
    update("https://new.example/repo", Some(String::new())).unwrap();
    assert!(api.load_sync_secrets().unwrap().provider_secrets.is_none());
}

#[test]
#[cfg(feature = "github-api")]
fn sync_profile_accepts_the_first_remote_with_an_existing_credential() {
    let dir = tempdir().unwrap();
    let api = WriterCoreApi::new(dir.path(), dir.path().join("projects"));
    api.update_sync_profile(
        |config| config.provider_config = None,
        Some("fixture-token".to_string()),
    )
    .unwrap();

    api.update_sync_profile(
        |config| {
            config.active_provider = "git_https".to_string();
            config.provider_config = Some(ProviderConfigDto::GitHttps {
                remote_url: "https://github.com/example/book.git".to_string(),
                branch: "main".to_string(),
                username: String::new(),
            });
        },
        None,
    )
    .unwrap();

    let config = api.load_sync_config().unwrap();
    assert_eq!(
        config.provider_config,
        Some(ProviderConfigDto::GitHttps {
            remote_url: "https://github.com/example/book.git".to_string(),
            branch: "main".to_string(),
            username: String::new(),
        })
    );
    assert!(api.load_sync_secrets().unwrap().provider_secrets.is_some());
}

#[test]
#[cfg(feature = "github-api")]
fn sync_profile_does_not_overwrite_an_undecodable_secret() {
    let dir = tempdir().unwrap();
    let api = WriterCoreApi::new(dir.path(), dir.path().join("projects"));
    let path = dir.path().join("app-meta/sync/secrets.local.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let invalid = br#"{"provider_secrets":{"type":"git_https","secret":42}}"#;
    std::fs::write(&path, invalid).unwrap();

    assert!(matches!(
        api.update_sync_profile(
            |config| config.enabled = true,
            Some("replacement".to_string())
        ),
        Err(SyncProfileUpdateError::LoadSecrets(_))
    ));
    assert!(!api.load_sync_config().unwrap().enabled);
    assert_eq!(std::fs::read(&path).unwrap().as_slice(), invalid);
}

/// `classify_starmap_committed_path` 区分真实画布、共享定义和库索引。
#[test]
fn classify_starmap_committed_paths_keeps_library_out_of_canvases() {
    use super::{classify_starmap_committed_path, StarmapCommittedPath};
    use std::path::PathBuf;

    let canvas = |path: &str| classify_starmap_committed_path(&PathBuf::from(path));
    assert_eq!(
        canvas("starmaps/sm_1.meta.json"),
        Some(StarmapCommittedPath::Canvas("sm_1".to_string()))
    );
    assert_eq!(
        canvas("starmaps/sm_1/graph.json"),
        Some(StarmapCommittedPath::Canvas("sm_1".to_string()))
    );
    assert_eq!(
        canvas("starmaps/sm_1/nodes/00/n1.json"),
        Some(StarmapCommittedPath::Canvas("sm_1".to_string()))
    );
    assert_eq!(
        canvas("starmaps/sm_1/edges/e1.json"),
        Some(StarmapCommittedPath::Canvas("sm_1".to_string()))
    );
    assert_eq!(
        canvas("starmaps/library/nodes/af/asset_1.json"),
        Some(StarmapCommittedPath::SharedNode("asset_1".to_string()))
    );
    assert_eq!(
        canvas("starmaps/library/index.json"),
        Some(StarmapCommittedPath::LibraryIndex)
    );
    assert_eq!(
        canvas("starmaps/library/references.json"),
        Some(StarmapCommittedPath::LibraryIndex)
    );
    assert_eq!(canvas("starmaps/index.json"), None);
    assert_eq!(canvas("projects/p1/chapter.json"), None);
    assert_eq!(canvas("starmaps/"), None);
}

#[test]
fn local_content_signal_distinguishes_editor_data_from_sync_bookkeeping() {
    use std::path::Path;
    for path in [
        "app-meta/sync/groups/global/state.local.json",
        "projects/p/app-meta/sync/state.local.json",
        "projects/p/app-meta/sync/conflicts.json",
    ] {
        assert!(
            !super::sync_changes_workspace_content(Path::new(path)),
            "{path}"
        );
    }
    for path in [
        "settings/proof-device-aliases/device-example.json",
        "projects/p/volumes/v/chapters/c/chapter.md",
        "starmaps/demo/nodes/example.json",
    ] {
        assert!(
            super::sync_changes_workspace_content(Path::new(path)),
            "{path}"
        );
    }
}
