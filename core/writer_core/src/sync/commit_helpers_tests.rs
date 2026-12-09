use super::*;

#[test]
fn remote_node_delete_after_open_uses_only_real_local_changes() {
    use crate::starmap::{store::StarMapStore, types::StarMapPoint};
    use crate::sync::provider::memory::MemoryProvider;
    use crate::sync::types::{ManifestFileRecord, SyncManifest, SyncState, SyncTarget};

    for moved in [false, true] {
        let app = tempfile::tempdir().unwrap();
        let root = app.path();
        let owner = "sm_test";
        let node_id = "n1";
        let group = AppDataGroup::Starmap(owner.into());
        let target = SyncTarget::app_data_group(group.clone());
        let rel = crate::starmap::package_storage::node_rel_path(owner, node_id);
        let rel_string = rel.to_str().unwrap();
        let path = root.join(&rel);
        let original = br#"{"instanceId":"n1","assetId":"shared-n1","position":{"x":1.0,"y":2.0},"createdAt":5,"updatedAt":6}"#;
        crate::storage::atomic_write_bytes(&path, original).unwrap();
        let mut state = SyncState::default();
        state
            .known_files
            .insert(rel_string.into(), crate::sync::hash::content_md5(original));
        crate::sync::SyncService::save_sync_state_for_target(root, &target, &state).unwrap();

        let mut store = StarMapStore::new(root, owner);
        store.ensure_object_loaded(node_id).unwrap();
        if moved {
            store
                .move_node_instance(node_id, StarMapPoint { x: 15.0, y: 2.0 }, None)
                .unwrap();
            store.flush_save_queue().unwrap();
            let bytes = std::fs::read(&path).unwrap();
            let instance: crate::starmap::types::StarMapNodeInstance =
                serde_json::from_slice(&bytes).unwrap();
            assert_eq!(instance.starmap_id, owner);
            assert_eq!(instance.asset_id, "shared-n1");
            assert_eq!(instance.position.x, 15.0);
        }

        let manifest = SyncManifest {
            files: vec![ManifestFileRecord {
                path: rel_string.into(),
                content_hash: String::new(),
                updated_at_ms: 123,
                deleted_at_ms: Some(123),
                device_id: "test_remote".into(),
                op: "delete".into(),
                schema_version: 1,
            }],
        };
        let provider = MemoryProvider::with_entries([(
            target.remote_path(crate::sync::lww::SYNC_MANIFEST_PATH),
            serde_json::to_vec(&manifest).unwrap(),
        )]);
        let run = StagingRun::create_for_app_group(root, root.to_owned(), group.clone()).unwrap();
        let stage = crate::sync::staging::download::stage_remote_changes(
            &provider,
            &target,
            root,
            &run.staging_root(),
        )
        .unwrap();
        assert!(stage.has_index);
        let report = TargetSyncResult {
            target_kind: "app".into(),
            group_id: Some(group.id()),
            project_id: None,
            remote_prefix: target.remote_prefix,
            failure_path: None,
            failure_phase: None,
            result: crate::sync::types::SyncResult::success(),
        };
        let guard = crate::storage::WorkspaceWriteLock::acquire(root).unwrap();
        let result = commit_single_target_staging(&run, &report, "legacy-owner-test", &guard);
        assert!(matches!(result.result, TargetCommitResult::Ok));
        let conflicts = result.conflicts.unwrap_or_default();
        if moved {
            assert_eq!(conflicts.len(), 1);
            assert_eq!(conflicts[0].kind, SyncConflictKind::RemoteDeleted);
            assert!(path.exists());
        } else {
            assert!(conflicts.is_empty());
            assert!(!path.exists());
        }
    }
}

#[test]
fn sync_legacy_zero_time_does_not_replace_known_or_unverified_times() {
    assert_eq!(
        sync_body_occurred_at_ms(12_345, Some("2025-05-06T00:30:00+08:00")),
        12_345
    );
    assert_eq!(sync_body_occurred_at_ms(0, None), 0);
    assert_eq!(sync_body_occurred_at_ms(0, Some("not a date")), 0);
}

#[test]
fn sync_legacy_zero_time_uses_verified_source_edit_time_in_replay() {
    use crate::sync::provider::memory::MemoryProvider;
    use crate::sync::types::{ManifestFileRecord, SyncManifest, SyncTarget};

    let app = tempfile::tempdir().unwrap();
    let projects = app.path().join("projects");
    let project = projects.join("p1");
    let chapter = crate::chapter::create_chapter(&project, "v1", "临时章节").unwrap();
    let body = "远端正文";
    let original = "2025-05-06T00:30:00+08:00";
    let original_ms = chrono::DateTime::parse_from_rfc3339(original)
        .unwrap()
        .timestamp_millis();
    let mut meta = chapter.clone();
    meta.updated_at = original.into();
    meta.content_sha256 = sha256_text(body);
    meta.hash = crate::sync::hash::content_md5(body.as_bytes());

    let body_rel = format!("volumes/v1/chapters/{}/chapter.md", chapter.id);
    let meta_rel = format!("volumes/v1/chapters/{}/chapter.meta.json", chapter.id);
    let mut state = crate::sync::SyncService::load_sync_state(&project).unwrap();
    for path in [&body_rel, &meta_rel] {
        state.known_files.insert(
            path.clone(),
            crate::sync::hash::content_md5(&std::fs::read(project.join(path)).unwrap()),
        );
    }
    crate::sync::SyncService::save_sync_state(&project, &state).unwrap();
    let bytes = [
        (body_rel.clone(), body.as_bytes().to_vec()),
        (meta_rel.clone(), serde_json::to_vec(&meta).unwrap()),
    ];
    let remote = SyncTarget::project("p1");
    let manifest = SyncManifest {
        files: bytes
            .iter()
            .map(|(path, content)| ManifestFileRecord {
                path: path.clone(),
                content_hash: crate::sync::hash::content_md5(content),
                updated_at_ms: 0,
                deleted_at_ms: None,
                device_id: if path == &body_rel {
                    "body-device"
                } else {
                    "meta-device"
                }
                .into(),
                op: "upsert".into(),
                schema_version: 1,
            })
            .collect(),
    };
    let provider = MemoryProvider::with_entries(
        bytes
            .into_iter()
            .map(|(rel, content)| (remote.remote_path(&rel), content))
            .chain(std::iter::once((
                remote.remote_path(crate::sync::lww::SYNC_MANIFEST_PATH),
                serde_json::to_vec(&manifest).unwrap(),
            ))),
    );
    let run = StagingRun::create(app.path(), project.clone()).unwrap();
    crate::sync::staging::download::stage_remote_changes(
        &provider,
        &remote,
        &project,
        &run.staging_root(),
    )
    .unwrap();
    let target = TargetSyncResult {
        target_kind: "project".into(),
        project_id: Some("p1".into()),
        remote_prefix: remote.remote_prefix,
        group_id: None,
        failure_path: None,
        failure_phase: None,
        result: crate::sync::types::SyncResult::success(),
    };
    let guard = crate::storage::WorkspaceWriteLock::acquire(app.path()).unwrap();
    let commit = commit_single_target_staging(&run, &target, "timestamp-test", &guard);
    assert!(matches!(commit.result, TargetCommitResult::Ok));
    let saved: crate::chapter::Chapter =
        serde_json::from_slice(&std::fs::read(project.join(meta_rel)).unwrap()).unwrap();
    assert_eq!(saved.updated_at, original);
    let receipt = commit.chapter_receipts.first().unwrap();
    assert_eq!(receipt.source_device_id, "body-device");
    let core = crate::facade::WriterCore::new(app.path(), &projects);
    core.record_sync_content_change_at(
        &receipt.key.project_id,
        &receipt.key.volume_id,
        &receipt.key.chapter_id,
        receipt.before_text.as_deref(),
        receipt.after_text.as_deref(),
        receipt.event_id.as_deref().unwrap(),
        &receipt.source_device_id,
        "",
        receipt.occurred_at_ms,
    )
    .unwrap();
    let frame = core
        .get_stats_api()
        .replay_chapter_proof(&crate::writing_stats::replay::ProofReplayRequest {
            chapter_id: chapter.id,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(frame.text, body);
    assert_eq!(frame.timestamp_ms, original_ms);
}

#[test]
fn sync_deletes_unchanged_chapter_but_preserves_edits_to_either_file() {
    for edited in [None, Some("chapter.md"), Some("chapter.meta.json")] {
        let app = tempfile::tempdir().unwrap();
        let project = app.path().join("projects/p1");
        let chapter = crate::chapter::create_chapter(&project, "v1", "测试章节").unwrap();
        crate::chapter::save_chapter(&project, "v1", &chapter.id, "同步过的正文").unwrap();
        let chapter_dir = format!("volumes/v1/chapters/{}", chapter.id);
        let mut state = crate::sync::SyncService::load_sync_state(&project).unwrap();
        for name in ["chapter.md", "chapter.meta.json"] {
            let path = format!("{chapter_dir}/{name}");
            let bytes = std::fs::read(project.join(&path)).unwrap();
            state
                .known_files
                .insert(path, crate::sync::hash::content_md5(&bytes));
        }
        crate::sync::SyncService::save_sync_state(&project, &state).unwrap();
        match edited {
            Some("chapter.md") => {
                std::fs::write(project.join(&chapter_dir).join("chapter.md"), "离线编辑").unwrap();
            }
            Some("chapter.meta.json") => {
                crate::chapter::rename_chapter(&project, "v1", &chapter.id, "离线改名").unwrap();
            }
            _ => {}
        }

        let run = StagingRun::create(app.path(), project.clone()).unwrap();
        let manifest = run
            .staging_root()
            .join(crate::sync::lww::SYNC_MANIFEST_PATH);
        crate::storage::atomic_write_bytes(&manifest, br#"{"files":[]}"#).unwrap();
        let target = TargetSyncResult {
            target_kind: "project".to_string(),
            project_id: Some("p1".to_string()),
            remote_prefix: "projects/p1".to_string(),
            group_id: None,
            failure_path: None,
            failure_phase: None,
            result: crate::sync::types::SyncResult::success(),
        };
        let guard = crate::storage::WorkspaceWriteLock::acquire(app.path()).unwrap();
        let commit = commit_single_target_staging(&run, &target, "delete-test", &guard);
        assert!(matches!(commit.result, TargetCommitResult::Ok));
        if let Some(name) = edited {
            for file in ["chapter.md", "chapter.meta.json"] {
                assert!(project.join(&chapter_dir).join(file).is_file());
            }
            assert!(commit.chapter_changes.is_empty());
            assert!(commit.conflicts.unwrap().iter().any(|conflict| {
                conflict.kind == SyncConflictKind::RemoteDeleted
                    && Path::new(&conflict.local_path).ends_with(name)
            }));
        } else {
            assert!(!project.join(&chapter_dir).exists());
            assert_eq!(commit.chapter_changes.len(), 1);
            assert!(commit.chapter_changes[0].deleted);
            let state = crate::sync::SyncService::load_sync_state(&project).unwrap();
            assert!(state.tombstones.is_empty());
            for file in ["chapter.md", "chapter.meta.json"] {
                let relative = Path::new(&chapter_dir).join(file);
                assert!(state
                    .deleted_files
                    .contains(&format!("{chapter_dir}/{file}")));
                assert!(commit
                    .committed_paths
                    .iter()
                    .any(|path| path.deleted && path.path.ends_with(&relative)));
            }
        }
    }
}

#[test]
fn sync_uses_only_edit_time_matching_the_received_body() {
    let app = tempfile::tempdir().unwrap();
    let project = app.path().join("projects/p1");
    let chapter = crate::chapter::create_chapter(&project, "v1", "第一章").unwrap();
    let dir = PathBuf::from(format!("volumes/v1/chapters/{}", chapter.id));
    let target = TargetSyncResult {
        target_kind: "project".to_string(),
        project_id: Some("p1".to_string()),
        remote_prefix: "projects/p1".to_string(),
        group_id: None,
        failure_path: None,
        failure_phase: None,
        result: crate::sync::types::SyncResult::success(),
    };
    let guard = crate::storage::WorkspaceWriteLock::acquire(app.path()).unwrap();
    let origin = "2025-11-01T13:47:00+08:00";
    for (index, body, hash_body, expected) in [
        (0, "远端正文", "远端正文", origin),
        (1, "远端改写", "另一版正文", ""),
    ] {
        let run = StagingRun::create(app.path(), project.clone()).unwrap();
        let mut incoming = chapter.clone();
        incoming.updated_at = origin.to_string();
        incoming.content_sha256 = sha256_text(hash_body);
        let plan = CommitPlan {
            content_actions: vec![
                CommitAction::Apply {
                    rel_path: dir.join("chapter.md"),
                    content: body.as_bytes().to_vec(),
                },
                CommitAction::Apply {
                    rel_path: dir.join("chapter.meta.json"),
                    content: serde_json::to_vec_pretty(&incoming).unwrap(),
                },
            ],
            ..CommitPlan::default()
        };
        let committed =
            commit_object_plan(&run, &target, &plan, &guard, &format!("time-{index}")).unwrap();
        assert!(matches!(committed.result, TargetCommitResult::Ok));
        let stored = crate::chapter::read_chapter(&project, "v1", &chapter.id).unwrap();
        assert_eq!(stored.content, body);
        assert_eq!(stored.meta.updated_at, expected);
    }
}

#[test]
fn sync_updates_and_clears_note_without_changing_body() {
    let app = tempfile::tempdir().unwrap();
    let project = app.path().join("projects/p1");
    let chapter = crate::chapter::create_chapter(&project, "v1", "第一章").unwrap();
    crate::chapter::save_chapter(&project, "v1", &chapter.id, "不变的正文").unwrap();
    crate::chapter::update_chapter_note(&project, "v1", &chapter.id, "旧备注").unwrap();
    let original = crate::chapter::read_chapter(&project, "v1", &chapter.id).unwrap();
    let key = ChapterKey::new("p1", "v1", chapter.id.as_str());
    let meta_path = super::super::chapter_mutation_plan::chapter_meta_rel_path(&key);
    let target = TargetSyncResult {
        target_kind: "project".to_string(),
        project_id: Some("p1".to_string()),
        remote_prefix: "projects/p1".to_string(),
        group_id: None,
        failure_path: None,
        failure_phase: None,
        result: crate::sync::types::SyncResult::success(),
    };
    let guard = crate::storage::WorkspaceWriteLock::acquire(app.path()).unwrap();

    for (index, note) in [Some("新备注"), Some(""), None].into_iter().enumerate() {
        let run = StagingRun::create(app.path(), project.clone()).unwrap();
        let mut incoming = original.meta.clone();
        incoming.note = note.map(str::to_string);
        incoming.updated_at = "2025-11-01T00:00:00Z".to_string();
        let bytes = serde_json::to_vec_pretty(&incoming).unwrap();
        let plan = CommitPlan {
            content_actions: vec![CommitAction::Apply {
                rel_path: meta_path.clone(),
                content: bytes.clone(),
            }],
            confirmations: vec![crate::sync::staging::BaselineUpdate {
                rel_path: meta_path.clone(),
                content_hash: Some(crate::sync::hash::content_md5(&bytes)),
            }],
            ..CommitPlan::default()
        };
        let committed =
            commit_object_plan(&run, &target, &plan, &guard, &format!("note-{index}")).unwrap();
        assert!(matches!(committed.result, TargetCommitResult::Ok));
        assert_eq!(committed.chapter_changes.len(), 1);
        assert!(!committed.chapter_changes[0].content_changed);
        assert!(committed
            .applied_paths
            .iter()
            .any(|path| path.path.ends_with(&meta_path)));
        assert!(!committed
            .applied_paths
            .iter()
            .any(|path| path.path.ends_with("chapter.md")));

        let stored = crate::chapter::read_chapter(&project, "v1", &chapter.id).unwrap();
        assert_eq!(stored.meta.note.as_deref(), note);
        assert_eq!(stored.content, original.content);
        assert_eq!(stored.meta.title, original.meta.title);
        assert_eq!(stored.meta.updated_at, original.meta.updated_at);
    }

    // 同一章下一轮再有远端元数据更新时，本机落盘时间/版本与远端字节
    // 不同也不报冲突；用户真的改了同一对象，仍走原来的冲突裁决。
    let run = StagingRun::create(app.path(), project.clone()).unwrap();
    let state = crate::sync::SyncService::load_sync_state(&project).unwrap();
    let live = std::fs::read(project.join(&meta_path)).unwrap();
    let rel = meta_path.to_string_lossy();
    assert_ne!(
        state.known_files[rel.as_ref()],
        crate::sync::hash::content_md5(&live)
    );
    let mut remote = original.meta.clone();
    remote.title = "远端改名".to_string();
    let bytes = serde_json::to_vec_pretty(&remote).unwrap();
    let manifest = serde_json::json!({"files": [{
        "path": rel, "content_hash": crate::sync::hash::content_md5(&bytes),
        "updated_at_ms": 1, "device_id": "remote-fixture", "op": "upsert"
    }]});
    let staging = run.staging_root();
    crate::storage::atomic_write_bytes(&staging.join(&meta_path), &bytes).unwrap();
    crate::storage::atomic_write_bytes(
        &staging.join(crate::sync::lww::SYNC_MANIFEST_PATH),
        &serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    let plan = run.compute_commit_plan(&project, &HashMap::new()).unwrap();
    assert!(plan.conflict.is_empty());
    assert!(plan.content_actions.iter().any(|action| matches!(
        action, CommitAction::Apply { rel_path, .. } if rel_path == &meta_path
    )));

    crate::chapter::rename_chapter(&project, "v1", &chapter.id, "真正的本地改名").unwrap();
    let plan = run.compute_commit_plan(&project, &HashMap::new()).unwrap();
    assert!(plan
        .conflict
        .iter()
        .any(|conflict| conflict.rel_path == meta_path));
}
