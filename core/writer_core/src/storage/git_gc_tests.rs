use super::*;

fn temp_repo_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "writer-core-git-gc-{name}-{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn commit_file(repo: &Repository, name: &str, content: &str) -> Oid {
    let workdir = repo.workdir().unwrap().to_path_buf();
    fs::write(workdir.join(name), content).unwrap();
    let mut index = repo.index().unwrap();
    index
        .add_path(std::path::Path::new(name))
        .unwrap();
    index.write().unwrap();
    let tree_id = index.write_tree().unwrap();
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
    .unwrap()
}

#[test]
fn collect_garbage_packs_and_prunes_loose_objects() {
    let dir = temp_repo_dir("prune");
    let repo = Repository::init(&dir).unwrap();
    for index in 0..80 {
        commit_file(&repo, "chapter.md", &format!("正文 {index}\n"));
    }
    drop(repo);

    let objects_dir = dir.join(".git").join("objects");
    let before = scan_loose_objects(&objects_dir).unwrap().len();
    assert!(before > 0, "测试仓库应产生 loose object");

    // 阈值取到最低，并关闭保留窗口，让本次整理立即生效。
    let policy = GitGcPolicy {
        loose_grace: Duration::ZERO,
        ..GitGcPolicy::new(1, 0)
    };
    let report = collect_garbage(&dir, &policy).unwrap();
    assert_eq!(report.skipped, None);
    assert!(report.packed_objects > 0);
    assert!(report.loose_removed > 0);

    // 整理后 HEAD 仍可解析，内容仍可读取。
    let repo = Repository::open(&dir).unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.message().unwrap_or_default(), "test commit");
    let remaining = scan_loose_objects(&objects_dir).unwrap().len();
    assert!(
        remaining < before,
        "loose object 应被减少：{remaining} < {before}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn collect_garbage_is_idempotent_when_below_threshold() {
    let dir = temp_repo_dir("threshold");
    let repo = Repository::init(&dir).unwrap();
    commit_file(&repo, "chapter.md", "正文\n");
    drop(repo);
    let policy = GitGcPolicy::new(10_000, u64::MAX);
    let report = collect_garbage(&dir, &policy).unwrap();
    assert_eq!(report.skipped, Some("below_threshold"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pack_index_layout_reads_v2_and_rejects_truncated() {
    let oid_len = 20usize;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&PACK_INDEX_V2_MAGIC);
    bytes.extend_from_slice(&2u32.to_be_bytes());
    let mut fanout = vec![0u8; FANOUT_ENTRIES * 4];
    fanout[(FANOUT_ENTRIES - 1) * 4..].copy_from_slice(&1u32.to_be_bytes());
    bytes.extend_from_slice(&fanout);
    bytes.extend_from_slice(&[7u8; 20]);
    let layout = pack_index_layout(&bytes, oid_len).unwrap();
    assert_eq!(layout.count, 1);
    assert_eq!(layout.start, 8 + FANOUT_ENTRIES * 4);
    assert_eq!(layout.entry_stride, oid_len);
    let oids = oids_from_index_bytes(&bytes, oid_len).unwrap();
    assert!(oid_set_contains(&oids, oid_len, &[7u8; 20]));
    assert!(!oid_set_contains(&oids, oid_len, &[8u8; 20]));

    let truncated = &bytes[..8 + FANOUT_ENTRIES * 4];
    assert!(pack_index_layout(truncated, oid_len).is_err());
}

#[test]
fn pack_index_layout_skips_v1_offsets() {
    let oid_len = 20usize;
    let mut bytes = vec![0u8; FANOUT_ENTRIES * 4];
    bytes[(FANOUT_ENTRIES - 1) * 4..].copy_from_slice(&2u32.to_be_bytes());
    bytes.extend_from_slice(&[1u8; 20]);
    bytes.extend_from_slice(&0u32.to_be_bytes());
    bytes.extend_from_slice(&[2u8; 20]);
    bytes.extend_from_slice(&0u32.to_be_bytes());
    let oids = oids_from_index_bytes(&bytes, oid_len).unwrap();
    assert_eq!(oids.len(), 40);
    assert!(oid_set_contains(&oids, oid_len, &[1u8; 20]));
    assert!(oid_set_contains(&oids, oid_len, &[2u8; 20]));
    assert!(!oid_set_contains(&oids, oid_len, &[3u8; 20]));
}
