use super::*;

#[test]
fn plans_untracked_stats_files_in_an_initialized_partition_only_on_origin() {
    let workspace = tempfile::tempdir().unwrap();
    let live = workspace.path();
    let group = AppDataGroup::StatsDevice("fixture-origin".to_string());
    let state = live.join(group.local_state_path());
    std::fs::create_dir_all(state.parent().unwrap()).unwrap();
    let new_paths = [
        "stats/events/fixture-origin/2026-12-07.events.jsonl",
        "stats/events/fixture-origin/proof/archive/2026-12-06.events.jsonl.zst",
    ];
    let known_path = "stats/events/fixture-origin/2026-12-05.events.jsonl";
    let known_content = b"confirmed statistics";
    let known_hash = crate::sync::hash::content_md5(known_content);
    let mut baseline = SyncState::default();
    baseline
        .known_files
        .insert(known_path.to_string(), known_hash.clone());
    std::fs::write(state, serde_json::to_vec(&baseline).unwrap()).unwrap();
    for path in new_paths {
        let file = live.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, b"synthetic statistics").unwrap();
    }
    std::fs::write(live.join(known_path), known_content).unwrap();
    let manifest_rel = group.local_manifest_path();
    let run = StagingRun::create_for_app_group(live, live.to_path_buf(), group).unwrap();
    let manifest = run.staging_root().join(manifest_rel);
    std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    std::fs::write(
        manifest,
        serde_json::to_vec(&SyncManifest {
            files: vec![upsert_record(&baseline, known_path, &known_hash)],
        })
        .unwrap(),
    )
    .unwrap();
    let save_identity = |device_id: &str| {
        crate::settings::save_device_info(
            live,
            &crate::settings::DeviceInfo {
                device_id: device_id.to_string(),
                ..Default::default()
            },
        )
        .unwrap();
    };

    save_identity("fixture-other");
    let remote_plan = run.compute_commit_plan(live, &HashMap::new()).unwrap();
    assert!(remote_plan.uploads.is_empty());

    save_identity("fixture-origin");
    let owner_plan = run.compute_commit_plan(live, &HashMap::new()).unwrap();
    assert_eq!(
        owner_plan
            .uploads
            .iter()
            .map(|object| object.rel_path.as_path())
            .collect::<Vec<_>>(),
        new_paths.map(Path::new)
    );
    assert!(owner_plan.publish_deletes.is_empty());

    // 同一天继续输入时，远端与已确认版本相同也必须发现更长的本机日志。
    std::fs::write(live.join(known_path), b"confirmed statistics\nmore").unwrap();
    let appended = run.compute_commit_plan(live, &HashMap::new()).unwrap();
    assert_eq!(appended.uploads.len(), 3);
    assert_eq!(appended.uploads[0].rel_path, Path::new(known_path));
    assert!(appended.uploads[0].base_hash.is_some());
}

#[test]
fn correction_records_use_the_shared_object_verdicts() {
    let workspace = tempfile::tempdir().unwrap();
    let live = workspace.path().join("project");
    let run = StagingRun::create(workspace.path(), live.clone()).unwrap();
    let staging = run.staging_root();
    let path = concat!(
        "correction/results/c1/",
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef.json"
    );
    let base = br#"{"version":0}"#;
    let local = br#"{"version":1}"#;
    let remote = br#"{"version":2}"#;
    let mut state = SyncState::default();
    state
        .known_files
        .insert(path.to_string(), crate::sync::hash::content_md5(base));
    crate::storage::atomic_write_bytes(
        &live.join("app-meta/sync/state.local.json"),
        &serde_json::to_vec(&state).unwrap(),
    )
    .unwrap();
    crate::storage::atomic_write_bytes(&live.join(path), local).unwrap();

    let plan_for = |contents: &[u8], operation: &str| {
        let mut record = upsert_record(&state, path, &crate::sync::hash::content_md5(contents));
        record.updated_at_ms = i64::MAX;
        record.op = operation.to_string();
        if operation == "upsert" {
            crate::storage::atomic_write_bytes(&staging.join(path), contents).unwrap();
        } else {
            std::fs::remove_file(staging.join(path)).unwrap();
        }
        crate::storage::atomic_write_bytes(
            &staging.join(crate::sync::lww::SYNC_MANIFEST_PATH),
            &serde_json::to_vec(&SyncManifest {
                files: vec![record],
            })
            .unwrap(),
        )
        .unwrap();
        run.compute_commit_plan(&live, &HashMap::new()).unwrap()
    };

    let same = plan_for(local, "upsert");
    assert_eq!(same.noop, [PathBuf::from(path)]);
    assert!(same.content_actions.is_empty() && same.conflict.is_empty());

    let divergent = plan_for(remote, "upsert");
    assert!(divergent.content_actions.is_empty());
    assert!(matches!(
        divergent.conflict.as_slice(),
        [conflict] if conflict.rel_path == Path::new(path)
            && conflict.kind == crate::sync::types::SyncConflictKind::BothChanged
    ));

    crate::storage::atomic_write_bytes(&live.join(path), base).unwrap();
    let deleted = plan_for(&[], "delete");
    assert!(deleted.conflict.is_empty());
    assert!(matches!(
        deleted.content_actions.as_slice(),
        [CommitAction::Delete { rel_path }] if rel_path == Path::new(path)
    ));
}

#[test]
fn plans_first_pull_without_a_local_project_directory() {
    for projects_dir_exists in [false, true] {
        let workspace = tempfile::tempdir().unwrap();
        let projects = workspace.path().join("projects");
        if projects_dir_exists {
            std::fs::create_dir(&projects).unwrap();
        }
        let live = projects.join("fixture-project");
        let run = StagingRun::create(workspace.path(), live.clone()).unwrap();
        let staging = run.staging_root();
        let project =
            br#"{"id":"fixture-project","title":"Fixture","created_at":"","updated_at":""}"#;
        std::fs::write(staging.join("project.json"), project).unwrap();
        let manifest = staging.join(crate::sync::lww::SYNC_MANIFEST_PATH);
        std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
        std::fs::write(
            manifest,
            serde_json::to_vec(&serde_json::json!({
                "files": [{
                    "path": "project.json",
                    "content_hash": crate::sync::hash::content_md5(project),
                    "updated_at_ms": 1,
                    "device_id": "fixture-device",
                    "op": "upsert"
                }]
            }))
            .unwrap(),
        )
        .unwrap();

        let plan = run.compute_commit_plan(&live, &HashMap::new()).unwrap();
        assert!(matches!(
            plan.content_actions.as_slice(),
            [CommitAction::Apply { rel_path, content }]
                if rel_path == Path::new("project.json") && content.as_slice() == project
        ));
        assert!(plan.uploads.is_empty());
        assert!(plan.publish_deletes.is_empty());
        assert!(plan.conflict.is_empty());
        assert!(!live.exists());
    }
}

fn synthetic_pending_record(
    path: &str,
    transaction_id: &str,
    content: &[u8],
) -> crate::sync::local_mutations::LocalMutationRecord {
    crate::sync::local_mutations::LocalMutationRecord {
        schema_version: 1,
        transaction_id: transaction_id.to_string(),
        sync_root: String::new(),
        path: path.to_string(),
        object_type: None,
        object_id: None,
        op: "upsert".to_string(),
        base_hash: None,
        content_hash: crate::sync::hash::content_md5(content),
        updated_at_ms: 1,
        deleted_at_ms: None,
        device_id: "fixture-device".to_string(),
        object_revision: None,
        seq: 1,
    }
}

#[test]
fn resolves_peer_written_copy_without_baseline_but_keeps_user_conflict() {
    for (transaction_id, resolved) in [("peer_commit_object", true), ("save_chapter", false)] {
        let workspace = tempfile::tempdir().unwrap();
        let live = workspace.path().join("project");
        std::fs::create_dir_all(live.join("app-meta/sync")).unwrap();
        let run = StagingRun::create(workspace.path(), live.clone()).unwrap();
        let staging = run.staging_root();
        let path = "project.json";
        let local = b"peer old copy";
        let remote = b"remote newer copy";
        crate::storage::atomic_write_bytes(&live.join(path), local).unwrap();
        let mut state = SyncState::default();
        state.confirmed_mutation_seq.insert("placeholder".into(), 1);
        crate::storage::atomic_write_bytes(
            &live.join("app-meta/sync/state.local.json"),
            &serde_json::to_vec(&state).unwrap(),
        )
        .unwrap();
        std::fs::write(staging.join(path), remote).unwrap();
        let manifest = staging.join(crate::sync::lww::SYNC_MANIFEST_PATH);
        std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
        std::fs::write(
            &manifest,
            serde_json::to_vec(&serde_json::json!({
                "files": [{
                    "path": path,
                    "content_hash": crate::sync::hash::content_md5(remote),
                    "updated_at_ms": 2,
                    "device_id": "fixture-remote",
                    "op": "upsert"
                }]
            }))
            .unwrap(),
        )
        .unwrap();
        let mut ledger = HashMap::new();
        ledger.insert(
            path.to_string(),
            synthetic_pending_record(path, transaction_id, local),
        );
        let plan = run.compute_commit_plan(&live, &ledger).unwrap();
        if resolved {
            assert!(plan.conflict.is_empty(), "{transaction_id}");
            assert!(matches!(
                plan.content_actions.as_slice(),
                [CommitAction::Apply { rel_path, content }]
                    if rel_path == Path::new(path) && content.as_slice() == remote
            ));
        } else {
            assert!(
                matches!(
                    plan.conflict.as_slice(),
                    [conflict] if conflict.rel_path == Path::new(path)
                        && conflict.kind == crate::sync::types::SyncConflictKind::BothChanged
                ),
                "{transaction_id}"
            );
        }
    }
}

#[test]
fn resolves_untracked_stats_partition_without_baseline_by_owner() {
    let workspace = tempfile::tempdir().unwrap();
    let live = workspace.path().to_path_buf();
    crate::settings::save_device_info(
        &live,
        &crate::settings::DeviceInfo {
            device_id: "fixture-origin".to_string(),
            ..Default::default()
        },
    )
    .unwrap();
    let record = synthetic_pending_record(
        "stats/events/fixture-other/2026-12-24.events.jsonl",
        "save_chapter",
        b"local",
    );
    let other = StagingRun::create_for_app_group(
        &live,
        live.clone(),
        AppDataGroup::StatsDevice("fixture-other".to_string()),
    )
    .unwrap();
    assert_eq!(
        missing_baseline_conflict_verdict(&other, &live, Some(&record)).unwrap(),
        Some(ObjectVerdict::ApplyRemoteUpsert)
    );
    let own = StagingRun::create_for_app_group(
        &live,
        live.clone(),
        AppDataGroup::StatsDevice("fixture-origin".to_string()),
    )
    .unwrap();
    assert_eq!(
        missing_baseline_conflict_verdict(&own, &live, Some(&record)).unwrap(),
        Some(ObjectVerdict::PublishUpsert)
    );
}
