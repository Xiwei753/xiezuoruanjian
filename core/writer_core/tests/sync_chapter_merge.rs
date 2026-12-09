#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use writer_core::api::bootstrap::bootstrap_core_api;
use writer_core::api::error::WriterError;
use writer_core::sync::types::SyncConflictKind;
use writer_core::sync::{SyncConflict, SyncService};

fn record_conflict(root: &Path, path: &str, remote: &str) -> String {
    let remote_hash = format!("{:x}", md5::compute(remote));
    let snapshot = format!("app-meta/sync/fixture-{remote_hash}.md");
    fs::create_dir_all(root.join("app-meta/sync")).unwrap();
    fs::write(root.join(&snapshot), remote).unwrap();
    SyncService::record_sync_conflict(
        root,
        SyncConflict {
            local_path: path.into(),
            remote_path: format!("project/{path}"),
            local_hash: format!("{:x}", md5::compute("local original")),
            remote_hash: remote_hash.clone(),
            base_hash: format!("{:x}", md5::compute("common base")),
            // 两次同一秒同一路径的冲突仍然必须可区分。
            created_at: 123,
            description: "test conflict".into(),
            kind: SyncConflictKind::BothChanged,
            remote_snapshot_path: Some(snapshot),
            remote_graph_snapshot_dir: None,
        },
        None,
    )
    .unwrap();
    remote_hash
}

#[test]
fn merge_rejects_new_conflict_and_new_local_version_before_writing() {
    let temp = tempfile::tempdir().unwrap();
    let projects = temp.path().join("projects");
    let api = bootstrap_core_api(temp.path(), projects.clone(), None, None).unwrap();
    let project = api.create_project("Conflict fixture").unwrap().id;
    let volume = api.create_volume(&project, "Volume").unwrap().id;
    let chapter = api.create_chapter(&project, &volume, "Chapter").unwrap().id;
    let path = format!("volumes/{volume}/chapters/{chapter}/chapter.md");
    let root = projects.join(&project);
    api.save_chapter_content(&project, &volume, &chapter, "local original")
        .unwrap();

    record_conflict(&root, &path, "remote original");
    let original = api
        .load_sync_conflict_preview("project", Some(&project), &path)
        .unwrap();
    let original_token = original.merge_token.unwrap();

    let new_remote_hash = record_conflict(&root, &path, "remote changed");
    let replaced = api
        .load_sync_conflict_preview("project", Some(&project), &path)
        .unwrap();
    assert_eq!(original.created_at, replaced.created_at);
    assert_ne!(original.conflict_revision, replaced.conflict_revision);
    assert!(matches!(
        api.merge_sync_chapter_conflict(&project, &path, &original_token, "stale merge"),
        Err(WriterError::SyncConflict(_))
    ));
    assert_eq!(
        fs::read_to_string(root.join(&path)).unwrap(),
        "local original"
    );
    assert_eq!(
        SyncService::list_conflicts(&root).unwrap()[0].remote_hash,
        new_remote_hash
    );

    let replaced_token = replaced.merge_token.unwrap();
    api.save_chapter_content(&project, &volume, &chapter, "local changed")
        .unwrap();
    assert!(matches!(
        api.merge_sync_chapter_conflict(&project, &path, &replaced_token, "stale merge"),
        Err(WriterError::SyncConflict(_))
    ));
    assert_eq!(
        fs::read_to_string(root.join(&path)).unwrap(),
        "local changed"
    );
    assert_eq!(
        SyncService::list_conflicts(&root).unwrap()[0].remote_hash,
        new_remote_hash
    );

    let current = api
        .load_sync_conflict_preview("project", Some(&project), &path)
        .unwrap();
    assert_eq!(current.local_content, "local changed");
    let token = current.merge_token.unwrap();
    assert!(api
        .merge_sync_chapter_conflict(&project, &path, &token, "merged")
        .unwrap());
    assert_eq!(fs::read_to_string(root.join(&path)).unwrap(), "merged");
    assert!(SyncService::list_conflicts(&root).unwrap().is_empty());
    assert!(matches!(
        api.merge_sync_chapter_conflict(&project, &path, &token, "attempt again"),
        Err(WriterError::SyncConflict(_))
    ));
    assert_eq!(fs::read_to_string(root.join(&path)).unwrap(), "merged");
}
