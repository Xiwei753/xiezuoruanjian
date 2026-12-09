use super::*;
use crate::sync::provider::memory::MemoryProvider;
use crate::sync::provider::SyncProvider;

#[test]
fn writes_are_deferred_until_flush_and_visible_to_reads() {
    let inner = MemoryProvider::new();
    let round = RoundProvider::new(&inner, None);

    round
        .write("a.txt", b"a", WritePrecondition::CreateNew)
        .unwrap();
    assert!(inner.read("a.txt").unwrap().is_none());
    assert_eq!(round.read("a.txt").unwrap().unwrap().content, b"a".to_vec());

    round.flush().unwrap();
    assert_eq!(inner.read("a.txt").unwrap().unwrap().content, b"a".to_vec());
}

#[test]
fn flush_and_prefixed_listing_do_not_enumerate_the_whole_remote() {
    let inner = MemoryProvider::new();
    for path in ["projects/P/a.txt", "projects/P/b.txt", "other/c.txt"] {
        inner
            .write(path, b"x", WritePrecondition::Unconditional)
            .unwrap();
    }
    let round = RoundProvider::new(&inner, None);
    round
        .write("projects/P/d.txt", b"new", WritePrecondition::CreateNew)
        .unwrap();
    round.flush().unwrap();
    assert!(
        round
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .base_entries
            .is_none(),
        "flush 不得为了消除空变更而缓存全库条目"
    );
    let listed = round.list("projects/P").unwrap();
    assert_eq!(listed.len(), 3);
    assert!(
        round
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .base_entries
            .is_none(),
        "按 prefix 列目录不得退化成全库枚举缓存"
    );
}

#[test]
fn write_preconditions_run_against_the_overlay() {
    let inner = MemoryProvider::new();
    let existing = inner
        .write("a.txt", b"remote", WritePrecondition::Unconditional)
        .unwrap();
    let round = RoundProvider::new(&inner, None);

    assert!(matches!(
        round.write("a.txt", b"x", WritePrecondition::CreateNew),
        Err(ProviderError::PreconditionFailed { .. })
    ));
    assert!(matches!(
        round.write(
            "a.txt",
            b"x",
            WritePrecondition::IfMatch(RemoteVersion::new("stale"))
        ),
        Err(ProviderError::PreconditionFailed { .. })
    ));

    round
        .write("a.txt", b"next", WritePrecondition::IfMatch(existing))
        .unwrap();
    round.flush().unwrap();
    assert_eq!(inner.read("a.txt").unwrap().unwrap().content, b"next");
}

#[test]
fn retain_keeps_manifest_storage_in_same_commit() {
    use crate::sync::decision::{DecisionOp, DecisionOrigin, DurableObjectDecision};

    let inner = MemoryProvider::new();
    let round = RoundProvider::new(&inner, None);
    for (path, bytes) in [
        (
            "projects/P/app-meta/sync/manifest/root.json",
            b"root".as_slice(),
        ),
        (
            "projects/P/app-meta/sync/manifest/objects/abc.json",
            b"obj".as_slice(),
        ),
        (
            "projects/P/volumes/v1/chapters/c1/chapter.md",
            b"one".as_slice(),
        ),
        (
            "projects/P/volumes/v1/chapters/c2/chapter.md",
            b"two".as_slice(),
        ),
    ] {
        round
            .write(path, bytes, WritePrecondition::CreateNew)
            .unwrap();
    }
    let decision = DurableObjectDecision {
        transaction_id: "tx".to_string(),
        identity: "volumes/v1/chapters/c1/chapter.md".to_string(),
        op: DecisionOp::Upsert,
        base_hash: None,
        final_hash: "hash".to_string(),
        final_version: Some(1),
        mutation_seq: 1,
        origin: DecisionOrigin::Local,
        content: Some(std::sync::Arc::from(b"one".to_vec())),
        dependencies: Vec::new(),
    };
    // 旧单文件不再能成为发布依据；但迁移清理的 Delete 必须保留。
    round
        .write(
            "projects/P/app-meta/sync/manifest.sync.json",
            b"legacy".as_slice(),
            WritePrecondition::CreateNew,
        )
        .unwrap();
    round
        .delete(
            "projects/P/app-meta/sync/manifest-shards/volumes.json",
            DeletePrecondition::Unconditional,
        )
        .unwrap();
    let removed = round.retain_decided_objects(&[(
        "projects/P/volumes/v1/chapters/c1/chapter.md".to_string(),
        decision,
    )]);
    assert_eq!(removed, 2, "未决议业务对象与旧单文件 Put 必须被过滤");
    round.flush().unwrap();

    assert!(inner
        .read("projects/P/app-meta/sync/manifest/root.json")
        .unwrap()
        .is_some());
    assert!(inner
        .read("projects/P/app-meta/sync/manifest/objects/abc.json")
        .unwrap()
        .is_some());
    assert!(inner
        .read("projects/P/volumes/v1/chapters/c1/chapter.md")
        .unwrap()
        .is_some());
    assert!(inner
        .read("projects/P/volumes/v1/chapters/c2/chapter.md")
        .unwrap()
        .is_none());
    assert!(
        inner
            .read("projects/P/app-meta/sync/manifest.sync.json")
            .unwrap()
            .is_none(),
        "旧单文件 Put 不得发布"
    );
}

#[test]
fn virtual_round_versions_stay_inside_the_overlay() {
    let inner = MemoryProvider::new();
    let round = RoundProvider::new(&inner, None);

    let first = round
        .write("catalog.json", b"one", WritePrecondition::CreateNew)
        .unwrap();
    assert!(first.as_str().starts_with("round:"));
    let second = round
        .write(
            "catalog.json",
            b"two",
            WritePrecondition::IfMatch(first.clone()),
        )
        .unwrap();
    assert!(matches!(
        round.write("catalog.json", b"three", WritePrecondition::IfMatch(first)),
        Err(ProviderError::PreconditionFailed { .. })
    ));

    round.flush().unwrap();
    assert_eq!(inner.read("catalog.json").unwrap().unwrap().content, b"two");
    assert!(second.as_str().starts_with("round:"));
}

#[test]
fn flush_rechecks_preconditions_against_the_real_remote() {
    let inner = MemoryProvider::new();
    let baseline = inner
        .write("catalog.json", b"one", WritePrecondition::Unconditional)
        .unwrap();
    let round = RoundProvider::new(&inner, None);
    round
        .write("catalog.json", b"two", WritePrecondition::IfMatch(baseline))
        .unwrap();

    // Another client advances the branch after this round was planned.
    inner
        .write("catalog.json", b"other", WritePrecondition::Unconditional)
        .unwrap();

    assert!(matches!(
        round.flush(),
        Err(ProviderError::PreconditionFailed { .. })
    ));
    assert_eq!(
        inner.read("catalog.json").unwrap().unwrap().content,
        b"other"
    );
}

#[test]
fn explicit_checks_are_sanitized_to_real_baselines() {
    let inner = MemoryProvider::new();
    let round = RoundProvider::new(&inner, None);
    let virtual_version = round
        .write("catalog.json", b"one", WritePrecondition::CreateNew)
        .unwrap();

    round
        .commit_batch(
            &[BatchMutation::CheckObject {
                path: "catalog.json".to_string(),
                expected_version: Some(virtual_version),
            }],
            "test",
        )
        .unwrap();

    round.flush().unwrap();
    assert_eq!(inner.read("catalog.json").unwrap().unwrap().content, b"one");
}
