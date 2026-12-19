#![cfg(test)]

//! 批次发布按 Provider 已知格式区分真实 Git 版本和不透明版本。

use super::*;
use crate::sync::hash::GitObjectFormat;
use crate::sync::provider::capabilities::SyncCapabilities;
use crate::sync::provider::model::{RemoteObject, RemoteVersion};

struct Fixture {
    format: Option<GitObjectFormat>,
    version: RemoteVersion,
    writes: Mutex<Vec<BatchMutation>>,
}

impl SyncProvider for Fixture {
    fn capabilities(&self) -> SyncCapabilities {
        SyncCapabilities::git_https()
    }

    fn git_object_format(&self) -> Option<GitObjectFormat> {
        self.format
    }

    fn read(&self, path: &str) -> Result<Option<RemoteObject>, ProviderError> {
        Ok(Some(RemoteObject {
            path: path.to_string(),
            content: b"hello world".to_vec(),
            version: self.version.clone(),
        }))
    }

    fn list(&self, _: &str) -> Result<Vec<RemoteEntry>, ProviderError> {
        panic!("only the touched path needs to be read")
    }

    fn write(
        &self,
        _: &str,
        _: &[u8],
        _: WritePrecondition,
    ) -> Result<RemoteVersion, ProviderError> {
        panic!("fixture supports atomic batches")
    }

    fn delete(&self, _: &str, _: DeletePrecondition) -> Result<(), ProviderError> {
        panic!("fixture supports atomic batches")
    }

    fn commit_batch(
        &self,
        mutations: &[BatchMutation],
        _: &str,
    ) -> Result<BatchCommitResult, ProviderError> {
        self.writes.lock().unwrap().extend_from_slice(mutations);
        Ok(BatchCommitResult {
            revision: RemoteVersion::new("new-revision"),
            touched_paths: vec!["chapter.md".into()],
            path_versions: BTreeMap::from([("chapter.md".into(), RemoteVersion::new("new-blob"))]),
        })
    }
}

fn result(
    format: Option<GitObjectFormat>,
    old_oid: &str,
    bytes: &[u8],
) -> (RoundFlushOutcome, Vec<BatchMutation>) {
    let fixture = Fixture {
        format,
        version: RemoteVersion::new(old_oid),
        writes: Mutex::default(),
    };
    let round = RoundProvider::new(&fixture, Some(RemoteVersion::new("old-revision")));
    round
        .write("chapter.md", bytes, WritePrecondition::Unconditional)
        .unwrap();
    let outcome = round.flush().unwrap();
    (outcome, fixture.writes.into_inner().unwrap())
}

const SHA1: &str = "95d09f2b10159347eece71399a7e2e907ea3df4f";
const SHA256: &str = "fee53a18d32820613c0527aa79be5cb30173c823a9b448fa4817767cc84c6f03";

#[test]
fn identical_git_blob_is_acknowledged_without_a_batch_for_both_formats() {
    for (format, version) in [
        (GitObjectFormat::Sha1, SHA1),
        (GitObjectFormat::Sha256, SHA256),
    ] {
        let (outcome, writes) = result(Some(format), version, b"hello world");
        assert!(!outcome.committed);
        assert!(writes.is_empty());
        assert_eq!(outcome.receipts.len(), 1);
        assert_eq!(outcome.receipts[0].remote_version.as_deref(), Some(version));
        assert_eq!(outcome.result.revision.as_str(), "old-revision");
    }
}

#[test]
fn changed_bytes_or_unknown_format_still_reach_the_provider() {
    for (format, version, content) in [
        (Some(GitObjectFormat::Sha256), SHA1, &b"hello world"[..]),
        (Some(GitObjectFormat::Sha256), SHA256, &b"new content"[..]),
        (None, SHA1, &b"hello world"[..]),
    ] {
        let (outcome, writes) = result(format, version, content);
        assert!(outcome.committed);
        assert!(
            matches!(writes.as_slice(), [BatchMutation::Put { path, content: data }] if path == "chapter.md" && data == content)
        );
        assert_eq!(
            outcome.receipts[0].remote_version.as_deref(),
            Some("new-blob")
        );
    }
}
