#![allow(clippy::unwrap_used, clippy::expect_used)] // 集成测试夹具。
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use writer_core::api::WriterCoreApi;
use writer_core::storage::git_repo_layout::{open_repo, GitRepoLayout};
use writer_core::storage::{ensure_workspace_repo, git_runtime};

#[test]
fn chapter_move_reindexes_and_records_history_before_returning() {
    git_runtime::ensure_initialized().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().to_path_buf();
    let projects = root.join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    let layout = GitRepoLayout::new(root.clone());
    ensure_workspace_repo(&layout).unwrap();
    let api = WriterCoreApi::new(&root, &projects);
    let project = api.create_project("Move fixture").unwrap().id;
    let source = api.create_volume(&project, "Source").unwrap().id;
    let target = api.create_volume(&project, "Target").unwrap().id;
    let chapter = api.create_chapter(&project, &source, "Chapter").unwrap().id;
    let body = "Synthetic chapter, 汉字 and 🌠\nSecond paragraph.";
    api.save_chapter_content(&project, &source, &chapter, body)
        .unwrap();

    api.update_chapter_note(&project, &source, &chapter, "MemoToken")
        .unwrap();

    let repo = open_repo(&layout).unwrap();
    let before = repo.head().unwrap().peel_to_commit().unwrap().id();
    let (send, receive) = mpsc::channel();
    let (p, s, t, c) = (
        project.clone(),
        source.clone(),
        target.clone(),
        chapter.clone(),
    );
    let worker = std::thread::spawn(move || {
        send.send(api.move_chapter_to_volume(&p, &s, &t, &c, 0))
            .unwrap();
        api
    });
    let outcome = receive
        .recv_timeout(Duration::from_secs(15))
        .expect("chapter move did not return; check for a Core lock held during indexing")
        .unwrap();
    let api = worker.join().unwrap();
    assert!(outcome.moved);
    assert!(!outcome.history_pending);
    for (query, scope) in [
        ("Chapter", "chapterTitle"),
        ("Synthetic", "chapterBody"),
        ("MemoToken", "chapterNote"),
    ] {
        let result = api.global_search_json(query, scope, 10, None).unwrap();
        let matches: Vec<writer_core::search::SearchResult> =
            serde_json::from_str(&result).unwrap();
        assert_eq!(
            matches.len(),
            1,
            "expected only the target volume for {scope}"
        );
        assert_eq!(
            matches[0].target.volume_id.as_deref(),
            Some(target.as_str())
        );
        assert_eq!(
            matches[0].target.chapter_id.as_deref(),
            Some(chapter.as_str())
        );
    }

    let relative_body = |volume: &str| {
        Path::new("projects")
            .join(&project)
            .join("volumes")
            .join(volume)
            .join("chapters")
            .join(&chapter)
            .join("chapter.md")
    };
    let old_path = relative_body(&source);
    let new_path = relative_body(&target);
    let commit = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(commit.parent_id(0).unwrap(), before);
    assert_eq!(commit.message().unwrap().trim(), "move_chapter_to_volume");
    let tree = commit.tree().unwrap();
    assert!(tree.get_path(&old_path).is_err());
    let entry = tree.get_path(&new_path).unwrap();
    assert_eq!(
        repo.find_blob(entry.id()).unwrap().content(),
        body.as_bytes()
    );

    let reopened = WriterCoreApi::new(&root, &projects);
    assert!(reopened.open_chapter(&project, &source, &chapter).is_err());
    assert_eq!(
        reopened
            .open_chapter(&project, &target, &chapter)
            .unwrap()
            .content,
        body,
    );
}

#[cfg(unix)]
#[test]
fn failed_move_keeps_source_and_does_not_replay_another_transaction() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use writer_core::storage::SaveTransaction;

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let projects = root.join("projects");
    fs::create_dir_all(&projects).unwrap();
    let api = WriterCoreApi::new(root, &projects);
    let project = api.create_project("Recovery test").unwrap().id;
    let source = api.create_volume(&project, "Source").unwrap().id;
    let target = api.create_volume(&project, "Target").unwrap().id;
    let chapter = api.create_chapter(&project, &source, "Chapter").unwrap().id;
    let body = "Synthetic chapter being moved.";
    api.save_chapter_content(&project, &source, &chapter, body)
        .unwrap();

    let project_root = projects.join(&project);
    let other_dir = project_root.join("other");
    fs::create_dir(&other_dir).unwrap();
    let other_body = other_dir.join("draft.txt");
    fs::write(&other_body, "before").unwrap();
    let mut other_transaction = SaveTransaction::new(&project_root);
    other_transaction
        .add_file("other/draft.txt", "after")
        .unwrap();
    let other_id = other_transaction.transaction_id().to_owned();

    // Real EACCES after the other transaction's manifest is durable.
    fs::set_permissions(&other_dir, fs::Permissions::from_mode(0o555)).unwrap();
    let blocked = fs::write(other_dir.join("permissions-probe"), "").is_err();
    if !blocked {
        // Elevated test runners can bypass mode bits.
        fs::set_permissions(&other_dir, fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }
    let commit = other_transaction.commit();
    fs::set_permissions(&other_dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(commit.is_err());
    let other_manifest = project_root
        .join("app-meta/transactions")
        .join(&other_id)
        .join("manifest.json");
    assert!(other_manifest.is_file());
    assert_eq!(fs::read_to_string(&other_body).unwrap(), "before");

    let target_chapters = project_root.join("volumes").join(&target).join("chapters");
    fs::create_dir_all(&target_chapters).unwrap();
    fs::set_permissions(&target_chapters, fs::Permissions::from_mode(0o555)).unwrap();
    let result = api.move_chapter_to_volume(&project, &source, &target, &chapter, 0);
    fs::set_permissions(&target_chapters, fs::Permissions::from_mode(0o755)).unwrap();

    assert!(result.is_err());
    assert_eq!(fs::read_to_string(&other_body).unwrap(), "before");
    assert!(other_manifest.is_file());
    let source_body = project_root
        .join("volumes")
        .join(&source)
        .join("chapters")
        .join(&chapter)
        .join("chapter.md");
    assert_eq!(fs::read_to_string(source_body).unwrap(), body);
    assert!(!target_chapters.join(&chapter).exists());

    // A restart after the write obstruction is removed completes only this move.
    drop(api);
    let reopened = writer_core::api::bootstrap_core_api(root, &projects, None, None).unwrap();
    assert_eq!(
        reopened
            .open_chapter(&project, &target, &chapter)
            .unwrap()
            .content,
        body
    );
    assert!(reopened.open_chapter(&project, &source, &chapter).is_err());
    assert_eq!(fs::read_to_string(&other_body).unwrap(), "before");
    assert!(other_manifest.is_file());

    // The unrelated transaction can still commit under its own caller.
    other_transaction.commit().unwrap();
    assert_eq!(fs::read_to_string(other_body).unwrap(), "after");
}
