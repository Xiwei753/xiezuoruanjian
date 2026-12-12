use super::*;
use git2::Repository;

fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "writer-core-maintenance-{name}-{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&root).unwrap();
    root
}

/// 建一个带若干提交的临时仓库，让工作区历史仓库有 loose object 可整理。
fn init_repo_with_commits(root: &Path, commits: usize) {
    let repo = Repository::init(root).unwrap();
    for index in 0..commits {
        let file = root.join("chapter.md");
        fs::write(&file, format!("正文 {index}\n")).unwrap();
        let mut index_file = repo.index().unwrap();
        index_file
            .add_path(std::path::Path::new("chapter.md"))
            .unwrap();
        index_file.write().unwrap();
        let tree_id = index_file.write_tree().unwrap();
        let tree = repo.find_tree(tree_id).unwrap();
        let signature = git2::Signature::now("Test", "test@example.invalid").unwrap();
        let parents = match repo.head() {
            Ok(head) => vec![head.peel_to_commit().unwrap()],
            Err(_) => Vec::new(),
        };
        let parent_refs: Vec<&git2::Commit<'_>> = parents.iter().collect();
        repo.commit(
            Some("HEAD"),
            &signature,
            &signature,
            "test commit",
            &tree,
            parent_refs.as_slice(),
        )
        .unwrap();
    }
}

#[test]
fn repack_interval_only_blocks_recent_repack() {
    let now = 1_800_000_000i64;
    let interval = MIN_REPACK_INTERVAL_SECS;
    assert!(!within_interval(0, now, interval));
    assert!(within_interval(now - 60, now, interval));
    assert!(!within_interval(now - interval - 1, now, interval));
    // 时钟回拨：上次时间在未来时不阻塞整理。
    assert!(!within_interval(now + 3600, now, interval));
}

#[test]
fn force_repacks_small_repo_and_records_state() {
    let root = temp_root("force");
    init_repo_with_commits(&root, 3);
    let report = maintain_workspace(&root, &GitRepoLayout::new(root.clone()), true).unwrap();
    assert!(report.ran);
    assert_eq!(report.repos.len(), 1);
    assert!(report.repos[0].skipped.is_none());
    assert!(report.repos[0].packed_objects > 0);

    let state = load_state(&root.join(MAINTENANCE_STATE_REL_PATH));
    assert!(state.last_success_at > 0);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn small_repo_is_left_alone_without_force() {
    let root = temp_root("below");
    init_repo_with_commits(&root, 3);
    let report = maintain_workspace(&root, &GitRepoLayout::new(root.clone()), false).unwrap();
    assert!(!report.ran);
    assert_eq!(report.skipped_reason, Some("nothing_to_repack"));
    assert!(report.repos.is_empty());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn prunes_stale_staging_runs() {
    let root = temp_root("staging");
    let staging = root.join(STAGING_REL_DIR);
    let run = staging.join("run-1").join("staging");
    fs::create_dir_all(&run).unwrap();
    fs::write(run.join("chapter.md"), b"body").unwrap();

    // `max_age = 0` 时任何已完成写入的 run 都算过期。
    let (removed, freed) = prune_stale_staging_runs(&staging, Duration::ZERO);
    assert_eq!(removed, 1);
    assert!(freed >= 4);
    assert!(!staging.join("run-1").exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn keeps_fresh_staging_runs() {
    let root = temp_root("fresh");
    let staging = root.join(STAGING_REL_DIR);
    fs::create_dir_all(staging.join("run-1")).unwrap();
    let (removed, _) = prune_stale_staging_runs(&staging, STAGING_MAX_AGE);
    assert_eq!(removed, 0);
    assert!(staging.join("run-1").exists());
    let _ = fs::remove_dir_all(&root);
}
