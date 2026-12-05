use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use writer_core::api::WriterCoreApi;
use writer_core::storage::git_repo_layout::{GitRepoLayout, open_repo};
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
    });
    let outcome = receive
        .recv_timeout(Duration::from_secs(15))
        .expect("chapter move did not return; check for a Core lock held during indexing")
        .unwrap();
    worker.join().unwrap();
    assert!(outcome.moved);
    assert!(!outcome.history_pending);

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
