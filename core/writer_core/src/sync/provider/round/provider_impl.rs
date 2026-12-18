//! SyncProvider adapter for the fixed snapshot and buffered round overlay.

use super::{BufferedValue, RoundProvider};
use crate::sync::provider::capabilities::SyncCapabilities;
use crate::sync::provider::error::ProviderError;
use crate::sync::provider::model::{
    BatchCommitResult, BatchMutation, DeletePrecondition, RemoteEntry, RemoteObject, RemoteVersion,
    WritePrecondition,
};
use crate::sync::provider::{GitObjectFormat, ProviderNetworkMetrics, SyncProvider};

impl SyncProvider for RoundProvider<'_> {
    fn set_operation_id(&self, operation_id: Option<&str>) {
        self.inner.set_operation_id(operation_id);
    }

    fn network_metrics(&self) -> ProviderNetworkMetrics {
        self.inner.network_metrics()
    }

    fn capabilities(&self) -> SyncCapabilities {
        self.inner.capabilities()
    }

    fn git_object_format(&self) -> Option<GitObjectFormat> {
        self.inner.git_object_format()
    }

    fn remote_revision(&self) -> Result<Option<String>, ProviderError> {
        self.inner.remote_revision()
    }

    fn path_version_in_snapshot(&self, path: &str) -> Result<Option<RemoteVersion>, ProviderError> {
        self.inner.path_version_in_snapshot(path)
    }

    fn list(&self, prefix: &str) -> Result<Vec<RemoteEntry>, ProviderError> {
        self.overlay_entries(prefix)
    }

    fn read(&self, path: &str) -> Result<Option<RemoteObject>, ProviderError> {
        let buffered = {
            let state = self.lock_state()?;
            state.entries.get(path).cloned()
        };
        match buffered {
            Some(Some(BufferedValue::Content(content))) => {
                let version = Self::buffered_version(&content);
                Ok(Some(RemoteObject {
                    path: path.to_string(),
                    content: content.to_vec(),
                    version,
                }))
            }
            Some(Some(BufferedValue::Version(version))) => {
                // The target path is new (for example a stable path replacing
                // an old generation path).  Resolve the reused blob by finding
                // a currently reachable path with the same version; delegating
                // `read(new_path)` would incorrectly return None.
                let entries = self.all_remote_entries()?;
                let source = entries.into_iter().find(|entry| entry.version == version);
                let Some(source) = source else {
                    return Err(ProviderError::PreconditionFailed {
                        path: path.to_string(),
                        reason: format!(
                            "reused blob version {} is not reachable",
                            version.as_str()
                        ),
                    });
                };
                let object = self.inner.read(&source.path)?;
                Ok(object.map(|mut object| {
                    object.path = path.to_string();
                    object.version = version;
                    object
                }))
            }
            Some(None) => Ok(None),
            None => self.inner.read(path),
        }
    }

    fn write(
        &self,
        path: &str,
        content: &[u8],
        precondition: WritePrecondition,
    ) -> Result<RemoteVersion, ProviderError> {
        self.check_write_precondition(path, &precondition)?;
        let version = Self::buffered_version(content);
        let mut state = self.lock_state()?;
        state.entries.insert(
            path.to_string(),
            Some(BufferedValue::Content(std::sync::Arc::from(content))),
        );
        Ok(version)
    }

    fn delete(&self, path: &str, precondition: DeletePrecondition) -> Result<(), ProviderError> {
        self.check_delete_precondition(path, &precondition)?;
        let mut state = self.lock_state()?;
        state.entries.insert(path.to_string(), None);
        Ok(())
    }

    fn commit_batch(
        &self,
        mutations: &[BatchMutation],
        _message: &str,
    ) -> Result<BatchCommitResult, ProviderError> {
        for mutation in mutations {
            self.apply_mutation(mutation)?;
        }
        Ok(BatchCommitResult {
            revision: RemoteVersion::new("round"),
            touched_paths: mutations
                .iter()
                .filter(|mutation| {
                    !matches!(
                        mutation,
                        BatchMutation::CheckObject { .. } | BatchMutation::CheckPrefix { .. }
                    )
                })
                .map(|mutation| mutation.path().to_string())
                .collect(),
            path_versions: std::collections::BTreeMap::new(),
        })
    }

    fn diagnose(&self) -> Result<crate::sync::types::SyncDiagnosticsResult, ProviderError> {
        self.inner.diagnose()
    }
}
