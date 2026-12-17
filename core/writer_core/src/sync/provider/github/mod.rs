//! GitHub Provider — 基于 GitHub REST API 的 [`SyncProvider`] 实现。
//!
//! 本模块仅在 `github-api` feature 启用时编译。
//!
//! [`GitHubProvider`] 持有 [`GitHubRuntimeConfig`] + `SyncTransport`，
//! 实现 [`SyncProvider`] 的 list/read/write/delete 原语；作品发现使用按目录
//! 读取的 `list_project_ids`，不拉取整个仓库的递归 tree。
//! 所有 GitHub 特定逻辑（HTTP 状态映射、Contents API、Git tree API）封闭在此模块内，
//! 通用 LWW engine 只依赖 [`crate::sync::provider::SyncProvider`] trait。
//! 首次查询分支前使用 GitHub 的仓库 hash-algorithm 接口探测 SHA-1 / SHA-256。
//! Git Database、Contents API 返回的完整对象 ID 直接作为远端版本，不与内容摘要混存。
//!
//! 持久化配置 [`GitHubProviderConfig`]（不含 token）存在 `SyncConfig.provider_config`，
//! 运行时配置 [`GitHubRuntimeConfig`]（含 token + 推导的 api_base_url）由
//! `GitHubRuntimeConfig::from_persisted` 在构造 Provider 时从持久化配置 + secrets 推导。

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use writer_platform_api::SyncTransport;

use self::config::GitHubRuntimeConfig;
use self::error::map_http_error;
use crate::sync::full_sync::discovery::{is_project_content_path, is_remote_project_id};
use crate::sync::hash::{git_blob_oid, GitObjectFormat};
use crate::sync::provider::error::ProviderError;
use crate::sync::provider::model::{RemoteEntry, RemoteObject, RemoteVersion};
use crate::sync::provider::{ProviderNetworkAccounting, SyncProvider};
use crate::sync::types::SyncDiagnosticsResult;
use crate::sync::url::sanitize_remote_url;

const GITHUB_METRIC_SCOPE: &str = "github_execute_body_bytes";

pub mod client;
pub mod config;
pub mod error;
pub mod git_database;
mod manifest_cache;
mod provider_impl;

use manifest_cache::{
    is_manifest_blob, is_manifest_root_path, manifest_entries_from_files, sha256_hex,
    store_manifest_root_cache, valid_manifest_sha, valid_oid_filename,
};

// Keep one complete, immutable tree per recently used workspace across rounds. Each round must still
// authenticate and resolve its own HEAD before it can use this cache.
struct ReusableTree {
    scope: PathBuf,
    revision: String,
    tree: Arc<FrozenTree>,
}
static REUSABLE_TREES: Mutex<Vec<ReusableTree>> = Mutex::new(Vec::new());

struct FrozenTree {
    entries: Vec<RemoteEntry>,
    complete: bool,
}

// 旧索引可能已把回退前的条目标成回退后的提交；只丢弃索引，保留按内容缓存的 blob。
const MANIFEST_ROOT_CACHE_FILE: &str = "roots.v2.local.json";
const MANIFEST_TREE_CACHE_FILE: &str = "targets.local.json";
const MANIFEST_TREE_CONCURRENCY: usize = 8;

/// 当前远端提交下各目标清单根的 blob OID（`None` 表示该路径不存在）。
///
/// 这是本地可丢弃缓存：修改清单时才需要新的根内容，未变化的根按路径复用。
/// 缓存携带 revision，确认远端快进后按 compare 路径增量失效；回退、分叉
/// 或拿不到可靠变更集时清空，由读取时按目标提交重新拉取。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ManifestRootCache {
    revision: String,
    roots: BTreeMap<String, Option<String>>,
}

/// 固定提交下按目录路径缓存的非递归 tree，供按前缀查找清单目录使用。
#[derive(Default)]
struct FrozenDirTrees {
    revision: String,
    dirs: HashMap<String, Vec<client::TreeEntry>>,
}

/// 单个目标根的 tree SHA 与其下 `app-meta/sync` 清单文件列表。
///
/// Git tree 按内容寻址：目标根目录的 tree SHA 不变，其清单子树就不会变化；
/// 因此缓存以目标根 tree SHA 为版本，不需要为未变目标重复发 tree 请求。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedTargetManifest {
    tree_sha: String,
    files: BTreeMap<String, String>,
}

/// 目标前缀 → 清单存储文件列表的本地缓存。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct TargetManifestCache {
    targets: BTreeMap<String, CachedTargetManifest>,
}

/// GitHub Provider — 基于 GitHub REST API 的同步后端。
///
/// 由 `GitHubRuntimeConfig` + `SyncTransport` 构造，实现 `SyncProvider` trait。
/// 所有远端路径都是完整远端路径（含 remote_prefix），Provider 内部直接拼 GitHub Contents API URL。
///
/// transport 用 `Arc` 存储以支持从共享引用克隆（旧 `GitHubApiBackend` 持有 `&self` 无法 move）。
pub struct GitHubProvider {
    config: GitHubRuntimeConfig,
    transport: Arc<dyn SyncTransport>,
    network_accounting: Arc<ProviderNetworkAccounting>,
    /// 本轮固定使用的远端提交：首次读取后冻结，list/read/compare 都用它，
    /// 避免"比较的是 A、消费的是 B"（Issue #1065 复审 #6）。
    frozen_revision: Mutex<Option<String>>,
    /// 只缓存成功探测的结果。内部的 None 表示仓库可访问但服务未提供格式接口。
    object_format: Mutex<Option<Option<GitObjectFormat>>>,
    /// Complete recursive tree of the immutable revision pinned for this round.
    frozen_tree: Mutex<Option<Arc<FrozenTree>>>,
    /// Non-recursive directory trees resolved while looking up manifest storage.
    dir_trees: Mutex<Option<FrozenDirTrees>>,
    /// 目标根 tree SHA → `app-meta/sync` 清单文件列表的持久缓存。
    manifest_trees: Mutex<Option<TargetManifestCache>>,
    manifest_cache: Option<PathBuf>,
    /// 清单根路径 → OID 的本地缓存，独立于整仓递归树。
    manifest_roots: Mutex<Option<ManifestRootCache>>,
    /// 清单内容 sha256 → GitHub blob OID；按内容寻址路径直接命中本地缓存。
    manifest_contents: Mutex<Option<HashMap<String, String>>>,
}

impl GitHubProvider {
    /// 创建 GitHub Provider。
    ///
    /// `config` 携带 API base URL/token/branch 等运行时信息（含 token，不持久化），
    /// `transport` 为平台注入的 HTTP 客户端实现（用 `Arc` 共享所有权）。
    pub fn new(config: GitHubRuntimeConfig, transport: Arc<dyn SyncTransport>) -> Self {
        let network_accounting = Arc::new(ProviderNetworkAccounting::new(GITHUB_METRIC_SCOPE));
        let transport: Arc<dyn SyncTransport> = Arc::new(client::CountingTransport::new(
            transport,
            Arc::clone(&network_accounting),
        ));
        Self {
            config,
            transport,
            network_accounting,
            frozen_revision: Mutex::new(None),
            object_format: Mutex::new(None),
            frozen_tree: Mutex::new(None),
            dir_trees: Mutex::new(None),
            manifest_trees: Mutex::new(None),
            manifest_cache: None,
            manifest_roots: Mutex::new(None),
            manifest_contents: Mutex::new(None),
        }
    }

    /// 缓存不可变清单 blob、内容 sha256 到 blob OID 的索引以及按路径记录的清单根缓存。
    pub(crate) fn with_manifest_cache(mut self, app_data_root: &Path) -> Self {
        use sha2::{Digest, Sha256};
        let scope = format!("{}\n{}", self.config.api_base_url, self.config.branch);
        let key = format!("{:x}", Sha256::digest(scope.as_bytes()));
        self.manifest_cache = Some(
            app_data_root
                .join("app-meta/sync/github-manifests")
                .join(key),
        );
        self
    }

    fn manifest_content_sha(&self, path: &str) -> Option<String> {
        let (_, relative) = path.split_once("/app-meta/sync/manifest/")?;
        let suffix = relative.strip_suffix(".json")?;
        if let Some(sha) = suffix.strip_prefix("objects/") {
            return valid_manifest_sha(sha).then(|| sha.to_string());
        }
        let (_, sha) = suffix.strip_prefix("index/")?.rsplit_once('/')?;
        valid_manifest_sha(sha).then(|| sha.to_string())
    }

    fn scan_manifest_contents(&self) -> Option<HashMap<String, String>> {
        let dir = self.manifest_cache.as_ref()?;
        let entries = std::fs::read_dir(dir).ok()?;
        let mut by_sha = HashMap::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(oid) = name.to_str() else {
                continue;
            };
            if !valid_oid_filename(oid) {
                continue;
            }
            let Ok(content) = std::fs::read(entry.path()) else {
                continue;
            };
            by_sha.insert(sha256_hex(&content), oid.to_string());
        }
        Some(by_sha)
    }

    fn cached_manifest_blob(&self, path: &str, oid: &str) -> Option<RemoteObject> {
        if !valid_oid_filename(oid) {
            return None;
        }
        let content = std::fs::read(self.manifest_cache.as_ref()?.join(oid)).ok()?;
        if let Some(format) = self.git_object_format() {
            let actual = git_blob_oid(&content, format).ok()?;
            if !actual.eq_ignore_ascii_case(oid) {
                return None;
            }
        }
        Some(RemoteObject {
            path: path.to_string(),
            content,
            version: RemoteVersion(oid.to_string()),
        })
    }

    fn cached_manifest_content(&self, path: &str) -> Option<RemoteObject> {
        let expected = self.manifest_content_sha(path)?;
        self.manifest_cache.as_ref()?;
        {
            let mut contents = self
                .manifest_contents
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if contents.is_none() {
                *contents = self.scan_manifest_contents();
            }
        }
        let oid = {
            let contents = self
                .manifest_contents
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            contents.as_ref()?.get(&expected)?.clone()
        };
        let object = self.cached_manifest_blob(path, &oid)?;
        (sha256_hex(&object.content) == expected).then_some(object)
    }

    fn root_cache_for_revision(&self) -> Option<ManifestRootCache> {
        let dir = self.manifest_cache.as_ref()?;
        let revision = self
            .frozen_revision
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()?;
        let mut roots = self
            .manifest_roots
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if roots.is_none() {
            *roots = std::fs::read(dir.join(MANIFEST_ROOT_CACHE_FILE))
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        }
        let cache = roots.get_or_insert_with(|| ManifestRootCache {
            revision: revision.clone(),
            roots: BTreeMap::new(),
        });
        if cache.revision != revision {
            let changed = client::compare_changed_paths(
                self.transport(),
                &self.config.api_base_url,
                &self.config.token,
                &cache.revision,
                &revision,
            );
            match changed {
                Ok(Some(paths)) => {
                    for path in paths {
                        cache.roots.remove(&path);
                    }
                }
                _ => cache.roots.clear(),
            }
            cache.revision = revision;
            let _ = store_manifest_root_cache(dir, cache);
        }
        Some(cache.clone())
    }

    fn update_root_cache(&self, path: &str, version: Option<String>) {
        let Some(dir) = self.manifest_cache.as_ref() else {
            return;
        };
        let Some(mut cache) = self.root_cache_for_revision() else {
            return;
        };
        let version = version.filter(|version| valid_oid_filename(version));
        if cache
            .roots
            .get(path)
            .is_some_and(|cached| cached == &version)
        {
            return;
        }
        cache.roots.insert(path.to_string(), version);
        let _ = store_manifest_root_cache(dir, &cache);
        let mut roots = self
            .manifest_roots
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *roots = Some(cache);
    }

    fn cache_manifest_blob(&self, path: &str, content: &[u8], version: Option<&str>) {
        let Some(dir) = self.manifest_cache.as_ref() else {
            return;
        };
        if !is_manifest_blob(path) {
            return;
        }
        let Some(version) = version.filter(|version| valid_oid_filename(version)) else {
            return;
        };
        let _ = crate::storage::transaction::atomic_write_bytes(&dir.join(version), content);
        let sha = sha256_hex(content);
        {
            let mut contents = self
                .manifest_contents
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(contents) = contents.as_mut() {
                contents.insert(sha, version.to_string());
            }
        }
        if is_manifest_root_path(path) {
            self.update_root_cache(path, Some(version.to_string()));
        }
    }

    fn list_project_ids_from_trees(&self) -> Result<Vec<String>, ProviderError> {
        let transport = self.transport();
        let api_base = &self.config.api_base_url;
        let token = &self.config.token;
        let reference = self.effective_ref();

        let root_response = client::get_tree(transport, api_base, token, &reference, false)?;
        let root_status = root_response.status;
        let root_body = String::from_utf8(root_response.body).unwrap_or_default();
        if root_status == 404 {
            diagnose_tree_404(transport, api_base, token, &reference, "projects")?;
            return Ok(Vec::new());
        }
        if !is_success_status(root_status) {
            return Err(map_http_error(
                "get repository tree",
                root_status,
                root_body,
            ));
        }
        let (root_entries, root_truncated) =
            client::parse_tree_response(&root_body, "repository tree")?;
        if root_truncated {
            return Err(ProviderError::Other {
                reason: "GitHub returned a truncated tree while listing projects".to_string(),
            });
        }
        let Some(projects_tree) = root_entries
            .into_iter()
            .find(|entry| entry.path == "projects" && entry.entry_type == "tree")
        else {
            return Ok(Vec::new());
        };

        let projects_response =
            client::get_tree(transport, api_base, token, &projects_tree.sha, false)?;
        let projects_status = projects_response.status;
        let projects_body = String::from_utf8(projects_response.body).unwrap_or_default();
        if !is_success_status(projects_status) {
            return Err(map_http_error(
                "get projects tree",
                projects_status,
                projects_body,
            ));
        }
        let (project_entries, projects_truncated) =
            client::parse_tree_response(&projects_body, "projects tree")?;
        if projects_truncated {
            return Err(ProviderError::Other {
                reason: "GitHub returned a truncated projects tree".to_string(),
            });
        }

        let mut project_ids = BTreeSet::new();
        for project in project_entries {
            if project.entry_type != "tree" || !is_remote_project_id(&project.path) {
                continue;
            }
            let tree_response = client::get_tree(transport, api_base, token, &project.sha, false)?;
            let tree_status = tree_response.status;
            let tree_body = String::from_utf8(tree_response.body).unwrap_or_default();
            if !is_success_status(tree_status) {
                return Err(map_http_error("get project tree", tree_status, tree_body));
            }
            let (entries, truncated) = client::parse_tree_response(&tree_body, "project tree")?;
            if truncated {
                return Err(ProviderError::Other {
                    reason: "GitHub returned a truncated project tree".to_string(),
                });
            }
            if entries
                .iter()
                .any(|entry| is_project_content_path(&entry.path))
            {
                project_ids.insert(project.path);
            }
        }
        Ok(project_ids.into_iter().collect())
    }

    fn directory_tree_entries(
        &self,
        cache: &mut FrozenDirTrees,
        directory: &str,
        treeish: &str,
    ) -> Result<Option<Vec<client::TreeEntry>>, ProviderError> {
        if let Some(entries) = cache.dirs.get(directory) {
            return Ok(Some(entries.clone()));
        }
        let response = client::get_tree(
            self.transport(),
            &self.config.api_base_url,
            &self.config.token,
            treeish,
            false,
        )?;
        let status = response.status;
        let body = String::from_utf8(response.body).unwrap_or_default();
        if status == 404 {
            return Ok(None);
        }
        if !is_success_status(status) {
            return Err(map_http_error("get manifest directory tree", status, body));
        }
        let (entries, truncated) = client::parse_tree_response(&body, "manifest directory tree")?;
        if truncated {
            return Err(ProviderError::Other {
                reason: "GitHub returned a truncated directory tree".to_string(),
            });
        }
        cache.dirs.insert(directory.to_string(), entries.clone());
        Ok(Some(entries))
    }

    /// 按目录树解析远端路径对应目录的 tree SHA，不读取该目录自身的内容树。
    fn target_tree_sha_for_path(&self, path: &str) -> Result<Option<String>, ProviderError> {
        let path = path.trim_matches('/');
        if path.is_empty() {
            return Ok(None);
        }
        let components: Vec<&str> = path
            .split('/')
            .filter(|component| !component.is_empty())
            .collect();
        let reference = self.effective_ref();
        let mut cache = self
            .dir_trees
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let cache = cache.get_or_insert_with(|| FrozenDirTrees {
            revision: reference.clone(),
            dirs: HashMap::new(),
        });
        if cache.revision != reference {
            cache.revision = reference.clone();
            cache.dirs.clear();
        }
        let Some(mut entries) = self.directory_tree_entries(cache, "", &reference)? else {
            return Ok(None);
        };
        let mut directory = String::new();
        for (index, component) in components.iter().enumerate() {
            let Some(entry) = entries
                .iter()
                .find(|entry| entry.path == *component && entry.entry_type == "tree")
            else {
                return Ok(None);
            };
            let tree_sha = entry.sha.clone();
            if index + 1 == components.len() {
                return Ok(Some(tree_sha));
            }
            directory = if directory.is_empty() {
                (*component).to_string()
            } else {
                format!("{directory}/{component}")
            };
            entries = match self.directory_tree_entries(cache, &directory, &tree_sha)? {
                Some(entries) => entries,
                None => return Ok(None),
            };
        }
        Ok(None)
    }

    fn list_objects_from_trees(&self, prefix: &str) -> Result<Vec<RemoteEntry>, ProviderError> {
        let prefix = prefix.trim_matches('/');
        if prefix.is_empty() {
            return self.list(prefix);
        }
        let Some(tree_sha) = self.target_tree_sha_for_path(prefix)? else {
            return Ok(Vec::new());
        };
        let response = client::get_tree(
            self.transport(),
            &self.config.api_base_url,
            &self.config.token,
            &tree_sha,
            true,
        )?;
        let status = response.status;
        let body = String::from_utf8(response.body).unwrap_or_default();
        if status == 404 {
            return Ok(Vec::new());
        }
        if !is_success_status(status) {
            return Err(map_http_error("get recursive prefix tree", status, body));
        }
        let (entries, truncated) = client::parse_tree_response(&body, "recursive prefix tree")?;
        if truncated {
            return Err(ProviderError::Other {
                reason: "GitHub returned a truncated recursive prefix tree".to_string(),
            });
        }
        let mut files: Vec<RemoteEntry> = entries
            .into_iter()
            .filter(|entry| entry.entry_type == "blob")
            .map(|entry| RemoteEntry {
                path: entry.path.trim_start_matches('/').to_string(),
                version: RemoteVersion(entry.sha),
            })
            .collect();
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(files)
    }

    fn list_manifest_files_from_reference(
        &self,
        manifest_root: &str,
    ) -> Result<Vec<RemoteEntry>, ProviderError> {
        let transport = self.transport();
        let api_base = &self.config.api_base_url;
        let token = &self.config.token;
        let reference = self.effective_ref();
        let manifest_root = manifest_root.trim_matches('/');
        let components: Vec<&str> = manifest_root
            .split('/')
            .filter(|component| !component.is_empty())
            .collect();
        let mut cache = self
            .dir_trees
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let cache = cache.get_or_insert_with(|| FrozenDirTrees {
            revision: reference.clone(),
            dirs: HashMap::new(),
        });
        if cache.revision != reference {
            cache.revision = reference.clone();
            cache.dirs.clear();
        }
        let Some(mut entries) = self.directory_tree_entries(cache, "", &reference)? else {
            return Ok(Vec::new());
        };
        let mut directory = String::new();
        for (index, component) in components.iter().enumerate() {
            let Some(entry) = entries
                .iter()
                .find(|entry| entry.path == *component && entry.entry_type == "tree")
            else {
                return Ok(Vec::new());
            };
            let tree_sha = entry.sha.clone();
            directory = if directory.is_empty() {
                (*component).to_string()
            } else {
                format!("{directory}/{component}")
            };
            if index + 1 == components.len() {
                let response = client::get_tree(transport, api_base, token, &tree_sha, true)?;
                let status = response.status;
                let body = String::from_utf8(response.body).unwrap_or_default();
                if status == 404 {
                    return Ok(Vec::new());
                }
                if !is_success_status(status) {
                    return Err(map_http_error("get recursive manifest tree", status, body));
                }
                let (entries, truncated) =
                    client::parse_tree_response(&body, "recursive manifest tree")?;
                if truncated {
                    return Err(ProviderError::Other {
                        reason: "GitHub returned a truncated recursive manifest tree".to_string(),
                    });
                }
                let files: BTreeMap<String, String> = entries
                    .into_iter()
                    .filter(|entry| entry.entry_type == "blob")
                    .map(|entry| {
                        (
                            format!("app-meta/sync/{}", entry.path.trim_start_matches('/')),
                            entry.sha,
                        )
                    })
                    .collect();
                return Ok(manifest_entries_from_files(&files));
            }
            entries = match self.directory_tree_entries(cache, &directory, &tree_sha)? {
                Some(entries) => entries,
                None => return Ok(Vec::new()),
            };
        }
        Ok(Vec::new())
    }

    fn list_manifest_files_from_trees(
        &self,
        target_prefix: &str,
    ) -> Result<Vec<RemoteEntry>, ProviderError> {
        let target_prefix = target_prefix.trim_matches('/');
        if target_prefix.is_empty() {
            return self.list_manifest_files_from_reference("app-meta/sync");
        }
        let Some(tree_sha) = self.target_tree_sha_for_path(target_prefix)? else {
            return Ok(Vec::new());
        };
        if let Some(files) = self.cached_target_manifest_files(target_prefix, &tree_sha) {
            return Ok(files);
        }
        let files = self.fetch_target_manifest_files(&tree_sha)?;
        let entries = manifest_entries_from_files(&files);
        self.store_target_manifest_files_batch(vec![(target_prefix.to_string(), tree_sha, files)]);
        Ok(entries)
    }

    fn cached_manifest_version(&self, path: &str) -> Option<Option<RemoteVersion>> {
        self.manifest_cache.as_ref()?;
        if !is_manifest_blob(path) {
            return None;
        }
        let tree = self.frozen_tree.lock().ok()?;
        let entries = &tree.as_ref().filter(|tree| tree.complete)?.entries;
        Some(
            entries
                .binary_search_by(|entry| entry.path.as_str().cmp(path))
                .ok()
                .map(|index| entries[index].version.clone()),
        )
    }

    fn prune_manifest_cache(&self, entries: &[RemoteEntry]) {
        let Some(dir) = &self.manifest_cache else {
            return;
        };
        let Ok(files) = std::fs::read_dir(dir) else {
            return;
        };
        let live: HashSet<_> = entries
            .iter()
            .filter(|entry| is_manifest_blob(&entry.path))
            .map(|entry| entry.version.as_str())
            .collect();
        for entry in files.flatten() {
            let name = entry.file_name();
            if name
                .to_str()
                .is_some_and(|oid| valid_oid_filename(oid) && !live.contains(oid))
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        if let Ok(mut contents) = self.manifest_contents.lock() {
            *contents = None;
        }
    }

    /// 本轮固定提交；没有固定值（极早期失败/诊断）时回退到分支名。
    fn effective_ref(&self) -> String {
        self.frozen_revision
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
            .unwrap_or_else(|| self.config.branch.clone())
    }

    /// 冻结本轮远端提交（幂等）。
    fn freeze_revision(&self, revision: &str) {
        if let Ok(mut guard) = self.frozen_revision.lock() {
            if guard.is_none() {
                *guard = Some(revision.to_string());
            }
        }
    }

    fn transport(&self) -> &dyn SyncTransport {
        self.transport.as_ref()
    }

    fn discover_object_format(&self) -> Result<(), ProviderError> {
        let mut format = self
            .object_format
            .lock()
            .map_err(|_| ProviderError::Other {
                reason: "GitHub repository format lock poisoned".to_string(),
            })?;
        if format.is_none() {
            *format = Some(client::get_repo_object_format(
                self.transport(),
                &self.config.api_base_url,
                &self.config.token,
            )?);
        }
        Ok(())
    }
}

impl GitHubProvider {
    /// 同步诊断 — 迁移自 `github_backend.rs` 的 diagnose 逻辑。
    ///
    /// 逐步检查网络、认证、仓库、分支可达性，结果填充到 `SyncDiagnosticsResult`。
    /// 即使某步失败也返回 `Ok(result)`，错误信息放在 `result.error_category` / `result.raw_error`，
    /// 供 UI 按步骤展示诊断链路。
    pub fn diagnose(&self) -> Result<SyncDiagnosticsResult, ProviderError> {
        let mut result = SyncDiagnosticsResult::new();
        result.provider_type = "github_api".to_string();
        let sanitized_url = sanitize_remote_url(&self.config.remote_url)
            .sanitized_url
            .clone();
        result.provider_details = Some(format!("remote_url: {}", sanitized_url));

        let transport = self.transport();
        let api_base = &self.config.api_base_url;
        let token = &self.config.token;
        let branch = &self.config.branch;

        let api_url = format!("{}/git/ref/heads/{}", api_base, branch);
        match client::execute_get(transport, &api_url, token) {
            Ok(resp) => {
                let status = resp.status;
                let body = String::from_utf8(resp.body).unwrap_or_default();
                apply_diagnose_status(&mut result, status, &body);
            }
            Err(e) => {
                let err_str = e.to_string();
                result.raw_error = Some(err_str.clone());
                result.error_category = "network".to_string();
                result.network_ok = false;
                result.network_status = "failed".to_string();
            }
        }

        Ok(result)
    }
}

/// 根据 HTTP 状态码填充诊断结果（200/401/403/404/其他）。
///
/// 把 `diagnose` 内的状态分支拆出来，避免 `match` → `if` → `if/else` 三层嵌套。
fn apply_diagnose_status(result: &mut SyncDiagnosticsResult, status: u16, body: &str) {
    if status == 200 {
        result.success = true;
        result.network_ok = true;
        result.network_status = "ok".to_string();
        result.auth_ok = true;
        result.auth_status = "ok".to_string();
        result.remote_ok = true;
        return;
    }
    let truncated = body.chars().take(200).collect::<String>();
    result.raw_error = Some(format!("HTTP {} (body truncated): {}", status, truncated));
    if status == 401 || status == 403 {
        result.network_ok = true;
        result.network_status = "ok".to_string();
        result.auth_ok = false;
        result.auth_status = "failed".to_string();
        // GitHub 401/403 在 provider 层转成通用
        // AuthFailed/PermissionDenied code（from_code 仍兼容旧 token_invalid/
        // token_permission_denied 字符串）。
        let category = if status == 401 {
            "auth_failed"
        } else {
            "permission_denied"
        };
        result.error_category = category.to_string();
    } else if status == 404 {
        result.network_ok = true;
        result.network_status = "ok".to_string();
        result.auth_ok = true;
        result.auth_status = "ok".to_string();
        result.remote_ok = false;
        result.error_category = "not_found".to_string();
    } else {
        result.network_ok = false;
        result.network_status = "failed".to_string();
        result.error_category = "network".to_string();
    }
}

/// 处理 `list` 中 tree API 返回 404 的诊断分支。
///
/// - ref 200 → 空仓库（分支存在但无 tree），返回空 Vec。
/// - ref 404 → 分支不存在，返回 `ProviderError::Other`（reason 标注 remote branch not found）。
/// - ref 401/403 → 认证/权限错误。
/// - ref 其他 → 网络错误。
fn diagnose_tree_404(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    branch: &str,
    prefix: &str,
) -> Result<Vec<RemoteEntry>, ProviderError> {
    let _ = prefix; // prefix 仅用于日志，此处不剥前缀。
    let ref_resp = client::get_ref(transport, api_base, token, branch)?;
    let ref_status = ref_resp.status;
    if (200..300).contains(&ref_status) {
        // 分支存在但 tree 404 → 空仓库。
        return Ok(Vec::new());
    }
    if ref_status == 404 {
        // 分支不存在；再查 repo 区分仓库不存在 vs 权限不足。
        let repo_resp = client::get_repo(transport, api_base, token)?;
        let repo_status = repo_resp.status;
        if (200..300).contains(&repo_status) {
            return Err(ProviderError::Other {
                reason: format!("remote branch not found: {}", branch),
            });
        }
        return Err(map_http_error(
            "get repo",
            repo_status,
            String::from_utf8(repo_resp.body).unwrap_or_default(),
        ));
    }
    Err(map_http_error(
        "get ref",
        ref_status,
        String::from_utf8(ref_resp.body).unwrap_or_default(),
    ))
}

fn is_success_status(status: u16) -> bool {
    (200..300).contains(&status)
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

#[cfg(test)]
mod tests;
