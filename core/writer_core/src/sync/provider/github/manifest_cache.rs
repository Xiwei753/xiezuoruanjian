//! Cached manifest directory listings and frozen tree traversal.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};

use writer_platform_api::SyncTransport;

use super::{
    client, is_success_status, map_http_error, CachedTargetManifest, GitHubProvider,
    ManifestRootCache, ProviderError, RemoteEntry, RemoteVersion, TargetManifestCache,
    MANIFEST_ROOT_CACHE_FILE, MANIFEST_TREE_CACHE_FILE, MANIFEST_TREE_CONCURRENCY,
};

impl GitHubProvider {
    fn load_target_manifest_cache(&self) -> TargetManifestCache {
        let Some(dir) = self.manifest_cache.as_ref() else {
            return TargetManifestCache::default();
        };
        std::fs::read(dir.join(MANIFEST_TREE_CACHE_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub(super) fn cached_target_manifest_files(
        &self,
        target_prefix: &str,
        tree_sha: &str,
    ) -> Option<Vec<RemoteEntry>> {
        let mut cache = self
            .manifest_trees
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if cache.is_none() {
            *cache = Some(self.load_target_manifest_cache());
        }
        let entry = cache.as_ref()?.targets.get(target_prefix)?;
        if entry.tree_sha != tree_sha {
            return None;
        }
        Some(manifest_entries_from_files(&entry.files))
    }

    pub(super) fn store_target_manifest_files_batch(
        &self,
        entries: Vec<(String, String, BTreeMap<String, String>)>,
    ) {
        if entries.is_empty() {
            return;
        }
        let mut cache = self
            .manifest_trees
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if cache.is_none() {
            *cache = Some(self.load_target_manifest_cache());
        }
        let Some(cache) = cache.as_mut() else {
            return;
        };
        for (prefix, tree_sha, files) in entries {
            cache
                .targets
                .insert(prefix, CachedTargetManifest { tree_sha, files });
        }
        let Some(dir) = self.manifest_cache.as_ref() else {
            return;
        };
        let Ok(bytes) = serde_json::to_vec(cache) else {
            return;
        };
        let _ = std::fs::create_dir_all(dir);
        let _ = crate::storage::transaction::atomic_write_bytes(
            &dir.join(MANIFEST_TREE_CACHE_FILE),
            &bytes,
        );
    }

    /// 一次读取目标根 tree、`app-meta` 与 `app-meta/sync` 递归子树，
    /// 得到目标前缀下全部清单存储文件及 blob OID。
    pub(super) fn fetch_target_manifest_files(
        &self,
        target_tree_sha: &str,
    ) -> Result<BTreeMap<String, String>, ProviderError> {
        fetch_manifest_files_for_tree(
            self.transport(),
            &self.config.api_base_url,
            &self.config.token,
            target_tree_sha,
        )
    }

    pub(super) fn prefetch_manifest_files_from_trees(
        &self,
        target_prefixes: &[String],
    ) -> Result<(), ProviderError> {
        let prefixes: BTreeSet<String> = target_prefixes
            .iter()
            .map(|prefix| prefix.trim_matches('/').to_string())
            .filter(|prefix| !prefix.is_empty())
            .collect();
        let mut pending: Vec<(String, String)> = Vec::new();
        for prefix in prefixes {
            let Some(tree_sha) = self.target_tree_sha_for_path(&prefix)? else {
                continue;
            };
            if self
                .cached_target_manifest_files(&prefix, &tree_sha)
                .is_some()
            {
                continue;
            }
            pending.push((prefix, tree_sha));
        }
        if pending.is_empty() {
            return Ok(());
        }
        let transport = Arc::clone(&self.transport);
        let api_base = self.config.api_base_url.clone();
        let token = self.config.token.clone();
        let workers = MANIFEST_TREE_CONCURRENCY.min(pending.len());
        let queue = Mutex::new(std::collections::VecDeque::from(pending));
        let results: Mutex<
            Vec<(
                String,
                String,
                Result<BTreeMap<String, String>, ProviderError>,
            )>,
        > = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let next = {
                        let mut queue = queue
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        queue.pop_front()
                    };
                    let Some((prefix, tree_sha)) = next else {
                        break;
                    };
                    let fetched = fetch_manifest_files_for_tree(
                        transport.as_ref(),
                        api_base.as_str(),
                        token.as_str(),
                        &tree_sha,
                    );
                    results
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .push((prefix, tree_sha, fetched));
                });
            }
        });
        let collected = results
            .into_inner()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut successes = Vec::new();
        let mut first_error = None;
        for (prefix, tree_sha, fetched) in collected {
            match fetched {
                Ok(files) => successes.push((prefix, tree_sha, files)),
                Err(error) => {
                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                }
            }
        }
        self.store_target_manifest_files_batch(successes);
        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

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

pub(super) fn manifest_entries_from_files(files: &BTreeMap<String, String>) -> Vec<RemoteEntry> {
    files
        .iter()
        .map(|(path, oid)| RemoteEntry {
            path: path.clone(),
            version: RemoteVersion(oid.clone()),
        })
        .collect()
}

/// 从目标根 tree SHA 读出该目标 `app-meta/sync` 的清单文件列表。
///
/// 只发三次 tree GET：目标根目录非递归、`app-meta` 非递归、`app-meta/sync`
/// 递归。目标根 tree SHA 由上层按目录树缓存取得；同一目标根 SHA 的后续轮次
/// 直接复用持久缓存，不再发清单 tree 请求。
fn fetch_manifest_files_for_tree(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    target_tree_sha: &str,
) -> Result<BTreeMap<String, String>, ProviderError> {
    let response = client::get_tree(transport, api_base, token, target_tree_sha, false)?;
    let status = response.status;
    let body = String::from_utf8(response.body).unwrap_or_default();
    if status == 404 {
        return Ok(BTreeMap::new());
    }
    if !is_success_status(status) {
        return Err(map_http_error("get target tree", status, body));
    }
    let (entries, truncated) = client::parse_tree_response(&body, "target tree")?;
    if truncated {
        return Err(ProviderError::Other {
            reason: "GitHub returned a truncated target tree".to_string(),
        });
    }
    let Some(app_meta) = entries
        .into_iter()
        .find(|entry| entry.path == "app-meta" && entry.entry_type == "tree")
    else {
        return Ok(BTreeMap::new());
    };

    let response = client::get_tree(transport, api_base, token, &app_meta.sha, false)?;
    let status = response.status;
    let body = String::from_utf8(response.body).unwrap_or_default();
    if status == 404 {
        return Ok(BTreeMap::new());
    }
    if !is_success_status(status) {
        return Err(map_http_error("get app-meta tree", status, body));
    }
    let (entries, truncated) = client::parse_tree_response(&body, "app-meta tree")?;
    if truncated {
        return Err(ProviderError::Other {
            reason: "GitHub returned a truncated app-meta tree".to_string(),
        });
    }
    let Some(sync_tree) = entries
        .into_iter()
        .find(|entry| entry.path == "sync" && entry.entry_type == "tree")
    else {
        return Ok(BTreeMap::new());
    };

    let response = client::get_tree(transport, api_base, token, &sync_tree.sha, true)?;
    let status = response.status;
    let body = String::from_utf8(response.body).unwrap_or_default();
    if status == 404 {
        return Ok(BTreeMap::new());
    }
    if !is_success_status(status) {
        return Err(map_http_error("get recursive manifest tree", status, body));
    }
    let (entries, truncated) = client::parse_tree_response(&body, "recursive manifest tree")?;
    if truncated {
        return Err(ProviderError::Other {
            reason: "GitHub returned a truncated recursive manifest tree".to_string(),
        });
    }
    let mut files = BTreeMap::new();
    for entry in entries {
        if entry.entry_type != "blob" {
            continue;
        }
        let relative = entry.path.trim_matches('/');
        if relative.is_empty() {
            continue;
        }
        files.insert(format!("app-meta/sync/{relative}"), entry.sha);
    }
    Ok(files)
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
