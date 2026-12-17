//! Manifest cache path helpers and frozen tree traversal utilities.

use std::path::Path;

use super::{ManifestRootCache, RemoteEntry, MANIFEST_ROOT_CACHE_FILE};

pub(super) fn is_manifest_blob(path: &str) -> bool {
    // All current and legacy manifests have an app-meta/sync/ parent.
    path.split_once("/app-meta/sync/").is_some_and(|(_, rel)| {
        rel == "manifest.sync.json"
            || rel.starts_with("manifest/")
            || rel.starts_with("manifest-shards/")
    })
}

pub(super) fn valid_oid_filename(oid: &str) -> bool {
    matches!(oid.len(), 40 | 64) && oid.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(super) fn valid_manifest_sha(sha: &str) -> bool {
    sha.len() == 64 && sha.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(super) fn is_manifest_root_path(path: &str) -> bool {
    path == "app-meta/sync/manifest/root.json"
        || path.ends_with("/app-meta/sync/manifest/root.json")
}

pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

pub(super) fn store_manifest_root_cache(
    dir: &Path,
    cache: &ManifestRootCache,
) -> crate::Result<()> {
    std::fs::create_dir_all(dir).map_err(crate::Error::Io)?;
    let bytes = serde_json::to_vec(cache).map_err(crate::Error::Json)?;
    crate::storage::transaction::atomic_write_bytes(&dir.join(MANIFEST_ROOT_CACHE_FILE), &bytes)
}

pub(super) fn tree_entries_under(entries: &[RemoteEntry], prefix: &str) -> Vec<RemoteEntry> {
    if prefix.is_empty() {
        return entries.to_vec();
    }
    let needle = format!("{prefix}/");
    let start = entries.partition_point(|entry| entry.path.as_str() < needle.as_str());
    entries[start..]
        .iter()
        .map_while(|entry| {
            entry
                .path
                .strip_prefix(&needle)
                .map(|relative| RemoteEntry {
                    path: relative.to_owned(),
                    version: entry.version.clone(),
                })
        })
        .collect()
}
