use super::*;
use std::path::PathBuf;

struct TreeFixture {
    cache: Repository,
    config: GitHttpsRuntimeConfig,
    accounting: Arc<ProviderNetworkAccounting>,
    origin_path: PathBuf,
    snapshot: Snapshot,
    // Keep the temporary directory alive for the whole test; fields drop
    // top-to-bottom, so the repositories above close before the directory.
    _dir: tempfile::TempDir,
}

/// 本地 bare origin + 带多层目录的 base commit + fetch 出的惰性快照。
fn tree_fixture() -> TreeFixture {
    let dir = tempfile::tempdir().unwrap();
    let origin_path = dir.path().join("origin.git");
    Repository::init_bare(&origin_path).unwrap();

    let seed_dir = dir.path().join("seed");
    let seed = Repository::init(&seed_dir).unwrap();
    let base_paths = [
        ("a/b/unchanged.txt", b"keep".as_slice()),
        ("a/old.txt", b"old".as_slice()),
        ("z/untouched/deep.txt", b"deep".as_slice()),
    ];
    for (path, content) in base_paths {
        let full = seed_dir.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, content).unwrap();
    }
    let mut index = seed.index().unwrap();
    for (path, _) in base_paths {
        index.add_path(Path::new(path)).unwrap();
    }
    index.write().unwrap();
    let tree_oid = index.write_tree().unwrap();
    let tree = seed.find_tree(tree_oid).unwrap();
    let signature = Signature::now(AUTHOR_NAME, AUTHOR_EMAIL).unwrap();
    seed.commit(
        Some("refs/heads/main"),
        &signature,
        &signature,
        "base",
        &tree,
        &[],
    )
    .unwrap();

    let mut remote = seed
        .remote("origin", origin_path.to_str().unwrap())
        .unwrap();
    remote
        .push(&["refs/heads/main:refs/heads/main"], None)
        .unwrap();
    drop(remote);
    drop(tree);
    drop(index);
    drop(seed);

    let cache_dir = dir.path().join("cache");
    let cache = open_or_init(&cache_dir, ObjectFormat::Sha1).unwrap();
    let config = GitHttpsRuntimeConfig {
        remote_url: origin_path.to_string_lossy().into_owned(),
        branch: "main".to_string(),
        username: String::new(),
        secret: None,
    };
    let accounting = Arc::new(ProviderNetworkAccounting::new("git_https_test"));
    let probe = probe_remote(&config, &accounting).unwrap();
    assert_eq!(probe.format, ObjectFormat::Sha1);
    let snapshot = fetch_snapshot(&cache, &config, &accounting, probe.head.is_some()).unwrap();

    TreeFixture {
        cache,
        config,
        accounting,
        origin_path,
        snapshot,
        _dir: dir,
    }
}

#[test]
fn routed_head_reused_once_but_fresh_probe_does_not_change_round_snapshot() {
    use crate::sync::provider::SyncProvider;
    let fixture = tree_fixture();
    let cache_dir = fixture._dir.path().join("routed-cache");
    let mut provider = super::super::GitHttpsProvider::new(fixture.config.clone(), cache_dir);
    provider.probe_for_route().unwrap();
    let expected = fixture.snapshot.head.unwrap().to_string();
    assert_eq!(
        provider.probe_remote_revision().unwrap(),
        Some(expected.clone())
    );
    assert_eq!(provider.network_metrics().request_count, 1);
    assert_eq!(provider.remote_revision().unwrap(), Some(expected.clone()));
    assert_eq!(provider.network_metrics().request_count, 2);

    let writer = super::super::GitHttpsProvider::new(
        fixture.config.clone(),
        fixture._dir.path().join("second-cache"),
    );
    writer
        .write("new.txt", b"new", WritePrecondition::CreateNew)
        .unwrap();
    let updated = writer.remote_revision().unwrap().unwrap();
    assert_ne!(expected, updated);
    assert_eq!(provider.probe_remote_revision().unwrap(), Some(updated));
    assert_eq!(provider.network_metrics().request_count, 3);
    assert_eq!(provider.remote_revision().unwrap(), Some(expected));
    assert!(provider.read("new.txt").unwrap().is_none());
}

#[test]
fn format_change_requires_reopening_a_sync_round() {
    use crate::sync::hash::GitObjectFormat;
    use crate::sync::provider::SyncProvider;

    let fixture = tree_fixture();
    let cache = fixture._dir.path().join("routed-cache");
    let current = super::super::GitHttpsProvider::new(fixture.config.clone(), cache.clone());
    assert!(current.probe_remote_revision().unwrap().is_some());
    std::fs::rename(&fixture.origin_path, fixture._dir.path().join("old-origin")).unwrap();
    let mut options = RepositoryInitOptions::new();
    options.bare(true).object_format(ObjectFormat::Sha256);
    Repository::init_opts(&fixture.origin_path, &options).unwrap();
    assert!(matches!(
        current.probe_remote_revision(),
        Err(ProviderError::PreconditionFailed { .. })
    ));
    assert_eq!(current.git_object_format(), Some(GitObjectFormat::Sha1));

    let reopened = super::super::GitHttpsProvider::new(fixture.config, cache);
    assert_eq!(reopened.probe_remote_revision().unwrap(), None);
    assert_eq!(reopened.git_object_format(), Some(GitObjectFormat::Sha256));
}

#[test]
fn both_object_formats_round_trip_through_empty_git_remote() {
    use crate::sync::hash::GitObjectFormat;
    use crate::sync::provider::SyncProvider;

    for (format, expected_format, oid_len) in [
        (ObjectFormat::Sha1, GitObjectFormat::Sha1, 40),
        (ObjectFormat::Sha256, GitObjectFormat::Sha256, 64),
    ] {
        let fixture = tempfile::tempdir().unwrap();
        let origin_dir = fixture.path().join("origin");
        let cache_dir = fixture.path().join("cache");
        let mut options = RepositoryInitOptions::new();
        options.bare(true).object_format(format);
        let origin = Repository::init_opts(&origin_dir, &options).unwrap();
        let config = GitHttpsRuntimeConfig {
            remote_url: origin_dir.to_str().unwrap().to_string(),
            branch: "main".to_string(),
            username: String::new(),
            secret: None,
        };
        if format == ObjectFormat::Sha256 {
            // A cache from an earlier release must remain the original SHA-1 repo.
            Repository::init_bare(&cache_dir).unwrap();
        }
        let mut writer = super::super::GitHttpsProvider::new(config.clone(), cache_dir.clone());
        writer.probe_for_route().unwrap();
        assert_eq!(writer.probe_remote_revision().unwrap(), None);
        assert_eq!(writer.git_object_format(), Some(expected_format));
        assert!(!cache_path(&cache_dir, format).exists());
        assert_eq!(writer.network_metrics().request_count, 1);

        let payload = b"synthetic content\n";
        let initial_version = writer
            .write("notes/abc.md", payload, WritePrecondition::CreateNew)
            .unwrap();
        let initial_revision = writer.remote_revision().unwrap().unwrap();
        assert_eq!(initial_revision.len(), oid_len);
        assert_eq!(initial_version.as_str().len(), oid_len);
        assert_eq!(
            initial_version.as_str(),
            Oid::hash_object_ext(ObjectType::Blob, payload, format)
                .unwrap()
                .to_string()
        );
        let origin_ref = origin.find_reference("refs/heads/main").unwrap();
        assert_eq!(origin_ref.target().unwrap().to_string(), initial_revision);

        let mut fresh =
            super::super::GitHttpsProvider::new(config.clone(), fixture.path().join("fresh"));
        fresh.probe_for_route().unwrap();
        assert_eq!(
            fresh.probe_remote_revision().unwrap(),
            Some(initial_revision.clone())
        );
        let file = fresh.read("notes/abc.md").unwrap().unwrap();
        assert_eq!(file.content, payload);
        assert_eq!(file.version, initial_version);

        // Check write receipts use the actual new tree; reusing a version must
        // parse it with the same object format as the cache.
        let committed = fresh
            .commit_batch(
                &[
                    BatchMutation::ReuseVersion {
                        path: "notes/copy.md".to_string(),
                        version: file.version.clone(),
                    },
                    BatchMutation::DeleteIfMatch {
                        path: "notes/abc.md".to_string(),
                        version: file.version.clone(),
                    },
                ],
                "rename a synthetic note",
            )
            .unwrap();
        assert_eq!(committed.revision.as_str().len(), oid_len);
        assert_eq!(committed.path_versions["notes/copy.md"], file.version);
        assert_eq!(
            fresh
                .changed_paths_since(&initial_revision)
                .unwrap()
                .unwrap(),
            vec!["notes/abc.md", "notes/copy.md"]
        );

        let reused_cache =
            super::super::GitHttpsProvider::new(config, fixture.path().join("fresh"));
        let probed = reused_cache.probe_remote_revision().unwrap().unwrap();
        assert_eq!(probed, committed.revision.as_str());
        assert!(!reused_cache.warm_snapshot_from_cache(&probed[..oid_len - 1]));
        assert!(reused_cache.warm_snapshot_from_cache(&probed));
        assert_eq!(
            reused_cache.read("notes/copy.md").unwrap().unwrap().version,
            initial_version
        );
        assert!(reused_cache.read("notes/abc.md").unwrap().is_none());
        assert_eq!(reused_cache.network_metrics().request_count, 1);
        if format == ObjectFormat::Sha256 {
            let legacy = Repository::open_bare(&cache_dir).unwrap();
            assert_eq!(legacy.object_format(), ObjectFormat::Sha1);
            assert!(legacy.find_reference("refs/heads/main").is_err());
        }
    }
}

#[test]
fn removed_branch_during_fetch_is_not_a_stale_snapshot() {
    let fixture = tree_fixture();
    let origin = Repository::open_bare(&fixture.origin_path).unwrap();
    origin
        .find_reference("refs/heads/main")
        .unwrap()
        .delete()
        .unwrap();
    assert!(fetch_snapshot(&fixture.cache, &fixture.config, &fixture.accounting, true).is_err());
    origin
        .reference(
            "refs/heads/other",
            fixture.snapshot.head.unwrap(),
            false,
            "fixture",
        )
        .unwrap();
    assert!(
        fetch_snapshot(&fixture.cache, &fixture.config, &fixture.accounting, false)
            .unwrap()
            .head
            .is_none()
    );
}

fn entry_oid_at(repo: &Repository, tree_oid: Oid, path: &str) -> Oid {
    let mut tree = repo.find_tree(tree_oid).unwrap();
    let mut parts = path.split('/').peekable();
    while let Some(part) = parts.next() {
        let (entry_oid, has_more) = {
            let entry = tree.get_name(part).unwrap();
            (entry.id(), parts.peek().is_some())
        };
        if has_more {
            tree = repo.find_tree(entry_oid).unwrap();
        } else {
            return entry_oid;
        }
    }
    tree.id()
}

#[test]
fn batch_rebuilds_affected_subtrees_and_reuses_untouched_ones() {
    let fixture = tree_fixture();
    let TreeFixture {
        cache,
        config,
        accounting,
        origin_path,
        snapshot,
        _dir,
    } = fixture;

    // fetch 只记录 head/tree，不展开整棵树。
    assert!(snapshot.tree.is_some());
    assert!(snapshot.blob_map().is_empty());

    let base_head = snapshot.head.unwrap();
    let base_tree = snapshot.tree.unwrap();
    let base_unchanged = snapshot
        .blob_oid(&cache, "a/b/unchanged.txt")
        .unwrap()
        .unwrap();
    let base_deep = snapshot
        .blob_oid(&cache, "z/untouched/deep.txt")
        .unwrap()
        .unwrap();

    let new_content = b"new".as_slice();
    let new_oid = Oid::hash_object(ObjectType::Blob, new_content).unwrap();
    let mutations = vec![
        BatchMutation::Put {
            path: "a/new/file.txt".to_string(),
            content: new_content.to_vec(),
        },
        BatchMutation::Delete {
            path: "a/old.txt".to_string(),
        },
        BatchMutation::ReuseVersion {
            path: "a/b/unchanged.txt".to_string(),
            version: RemoteVersion::new(base_unchanged.to_string()),
        },
    ];

    let (commit_oid, committed) = commit_and_push(
        &cache,
        &config,
        &snapshot,
        &mutations,
        "test batch",
        &accounting,
    )
    .unwrap();

    assert_ne!(commit_oid, base_head);
    assert_eq!(committed.head, Some(commit_oid));
    let new_tree = committed.tree.unwrap();
    assert_ne!(new_tree, base_tree);

    // 未受影响子树 OID 与 base 完全相同；本轮重建过的 a/b 因内容未变
    // 也复用同一 OID。
    assert_eq!(
        entry_oid_at(&cache, new_tree, "z"),
        entry_oid_at(&cache, base_tree, "z")
    );
    assert_eq!(
        entry_oid_at(&cache, new_tree, "a/b"),
        entry_oid_at(&cache, base_tree, "a/b")
    );
    assert_eq!(entry_oid_at(&cache, new_tree, "a/new/file.txt"), new_oid);

    let listed: Vec<String> = committed
        .list_blobs(&cache)
        .unwrap()
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    assert_eq!(
        listed,
        vec![
            "a/b/unchanged.txt".to_string(),
            "a/new/file.txt".to_string(),
            "z/untouched/deep.txt".to_string(),
        ]
    );

    assert_eq!(
        committed.blob_oid(&cache, "a/new/file.txt").unwrap(),
        Some(new_oid)
    );
    assert_eq!(
        committed.blob_oid(&cache, "a/b/unchanged.txt").unwrap(),
        Some(base_unchanged)
    );
    assert_eq!(
        committed.blob_oid(&cache, "z/untouched/deep.txt").unwrap(),
        Some(base_deep)
    );
    assert_eq!(committed.blob_oid(&cache, "a/old.txt").unwrap(), None);
    assert_eq!(
        read_blob(&cache, &committed, "a/new/file.txt").unwrap(),
        Some(new_content.to_vec())
    );

    let origin = Repository::open(&origin_path).unwrap();
    assert_eq!(origin.refname_to_id("refs/heads/main").unwrap(), commit_oid);
    drop(origin);

    // 没有实际变更的 batch 不创建 commit、不 push。
    let (noop_commit, noop_snapshot) =
        commit_and_push(&cache, &config, &committed, &[], "noop", &accounting).unwrap();
    assert_eq!(noop_commit, commit_oid);
    assert_eq!(noop_snapshot.head, Some(commit_oid));
    assert_eq!(noop_snapshot.tree, Some(new_tree));

    // 删除不存在路径保持幂等，也不会产生新 commit。
    let (missing_commit, _) = commit_and_push(
        &cache,
        &config,
        &committed,
        &[BatchMutation::Delete {
            path: "a/missing.txt".to_string(),
        }],
        "noop delete",
        &accounting,
    )
    .unwrap();
    assert_eq!(missing_commit, commit_oid);

    let origin = Repository::open(&origin_path).unwrap();
    assert_eq!(origin.refname_to_id("refs/heads/main").unwrap(), commit_oid);
}

#[test]
fn lazy_preconditions_resolve_paths_from_base_tree() {
    let fixture = tree_fixture();
    let TreeFixture {
        cache,
        snapshot,
        _dir,
        ..
    } = fixture;

    let unchanged = snapshot
        .blob_oid(&cache, "a/b/unchanged.txt")
        .unwrap()
        .unwrap();
    let old = snapshot.blob_oid(&cache, "a/old.txt").unwrap().unwrap();

    assert!(check_write_precondition(
        &cache,
        &snapshot,
        "a/b/unchanged.txt",
        &WritePrecondition::IfMatch(RemoteVersion::new(unchanged.to_string())),
    )
    .is_ok());
    assert!(check_write_precondition(
        &cache,
        &snapshot,
        "a/old.txt",
        &WritePrecondition::CreateNew,
    )
    .is_err());
    assert!(matches!(
        check_delete_precondition(
            &cache,
            &snapshot,
            "a/old.txt",
            &DeletePrecondition::IfMatch(RemoteVersion::new(old.to_string())),
        ),
        Ok(())
    ));
    assert!(check_object_precondition(
        &cache,
        &snapshot,
        "z/untouched/deep.txt",
        Some(&RemoteVersion::new(
            snapshot
                .blob_oid(&cache, "z/untouched/deep.txt")
                .unwrap()
                .unwrap()
                .to_string(),
        )),
    )
    .is_ok());

    let expected = vec![RemoteEntry {
        path: "deep.txt".to_string(),
        version: RemoteVersion::new(
            snapshot
                .blob_oid(&cache, "z/untouched/deep.txt")
                .unwrap()
                .unwrap()
                .to_string(),
        ),
    }];
    assert!(check_prefix_precondition(&cache, &snapshot, "z/untouched", &expected).is_ok());
    assert!(check_prefix_precondition(&cache, &snapshot, "z/untouched", &[]).is_err());
}

#[test]
fn interrupted_ssl_transport_maps_to_network() {
    let error = classify_git_error(
        "fetch",
        "SSL error: syscall failure: Interrupted system call",
        ErrorCode::GenericError,
        ErrorClass::Ssl,
    );

    assert!(matches!(error, ProviderError::Network { .. }));
    assert_eq!(
        message_kind("SSL error: syscall failure: Interrupted system call"),
        "transport_interrupted"
    );
}

#[test]
fn interrupted_ssl_transport_with_os_class_maps_to_network() {
    let raw_message = "SSL error: syscall failure: Interrupted system call";
    let error = classify_git_error(
        "fetch",
        raw_message,
        ErrorCode::GenericError,
        ErrorClass::Os,
    );

    assert!(matches!(error, ProviderError::Network { .. }));
    assert_eq!(message_kind(raw_message), "transport_interrupted");
}

#[test]
fn interrupted_local_operation_is_not_network() {
    let error = classify_git_error(
        "read_blob",
        "Interrupted system call",
        ErrorCode::GenericError,
        ErrorClass::Ssl,
    );

    assert!(matches!(error, ProviderError::Other { .. }));
}

#[test]
fn interrupted_local_os_error_is_not_network() {
    let error = classify_git_error(
        "read_blob",
        "Interrupted system call",
        ErrorCode::GenericError,
        ErrorClass::Os,
    );

    assert!(matches!(error, ProviderError::Other { .. }));
}

#[test]
fn os_interruption_without_ssl_syscall_semantics_is_not_network() {
    let error = classify_git_error(
        "fetch",
        "Interrupted system call",
        ErrorCode::GenericError,
        ErrorClass::Os,
    );

    assert!(matches!(error, ProviderError::Other { .. }));
}

#[test]
fn certificate_error_wins_over_interrupted_transport() {
    let error = classify_git_error(
        "fetch",
        "certificate verify failed: Interrupted system call",
        ErrorCode::GenericError,
        ErrorClass::Ssl,
    );

    assert!(matches!(error, ProviderError::TlsCertificateInvalid { .. }));
}

#[test]
fn no_libgit2_diagnostic_is_distinct_only_while_opening_the_connection() {
    for message in ["no error", "an unknown git error occurred"] {
        assert_eq!(
            map_git_error(
                git2::Error::new(ErrorCode::GenericError, ErrorClass::None, message),
                "connect_auth",
            ),
            ProviderError::ConnectWithoutDiagnostic
        );
        for operation in ["create_detached_remote", "fetch", "push", "list"] {
            assert!(matches!(
                classify_git_error(
                    operation,
                    message,
                    ErrorCode::GenericError,
                    ErrorClass::None
                ),
                ProviderError::Other { .. }
            ));
        }
    }
    for (code, class, message) in [
        (ErrorCode::GenericError, ErrorClass::Ssl, "no error"),
        (
            ErrorCode::GenericError,
            ErrorClass::None,
            "another Git error",
        ),
    ] {
        assert!(matches!(
            classify_git_error("connect_auth", message, code, class),
            ProviderError::Other { .. }
        ));
    }
    assert!(matches!(
        classify_git_error(
            "connect_auth",
            "no error",
            ErrorCode::Auth,
            ErrorClass::None
        ),
        ProviderError::AuthFailed { .. }
    ));
    assert!(matches!(
        classify_git_error(
            "connect_auth",
            "no error",
            ErrorCode::Certificate,
            ErrorClass::None
        ),
        ProviderError::TlsCertificateInvalid { .. }
    ));
}
