//! Git Smart HTTP 仓库缓存与提交实现。
//!
//! 每轮同步使用一个独立 bare 仓库缓存：fetch 远端分支、按 blob OID 读取对象，
//! `commit_batch` 以固定 base tree OID + 本轮变更只重建受影响目录，再执行普通
//! （非强制）push。缓存与用户正文目录分离；后续同步只下载新增对象。
//!
//! 错误优先识别 TLS 证书校验失败，再按 libgit2 `ErrorCode` 分类、用
//! `ErrorClass` 兜底：只有明确的 DNS/连接拒绝/超时/重置/EOF 等传输不可达
//! 才可触发 GitHub API 后备；证书验证失败、认证、权限和 non-fast-forward
//! 保留准确错误，不会被 `Http`/`Ssl` 或泛型 class 中的握手关键词误报为网络。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use git2::{
    build::TreeUpdateBuilder, AutotagOption, Commit, DiffOptions, Direction, ErrorClass, ErrorCode,
    FetchOptions, FileMode, ObjectFormat, ObjectType, Oid, PushOptions, Repository,
    RepositoryInitOptions, Signature, Tree,
};

use super::config::GitHttpsRuntimeConfig;
use super::credentials;
use crate::sync::provider::error::ProviderError;
use crate::sync::provider::model::{
    BatchMutation, DeletePrecondition, RemoteEntry, RemoteVersion, WritePrecondition,
};
use crate::sync::provider::ProviderNetworkAccounting;

const REMOTE_NAME: &str = "origin";
const AUTHOR_NAME: &str = "Sujian";
const AUTHOR_EMAIL: &str = "sync@sujian.invalid";

/// 远端分支快照：固定 base commit/tree OID + 按需解析的 path→blob 缓存。
///
/// 只有真正被查询过的路径才写入 `blobs`；提交后的新快照会预填本批变更路径，
/// 未涉及路径保持惰性。不再有进程级全树缓存，也不在 fetch 时展开整棵树。
#[derive(Debug, Default)]
pub(crate) struct Snapshot {
    pub head: Option<Oid>,
    pub tree: Option<Oid>,
    blobs: Mutex<HashMap<String, Oid>>,
}

impl Clone for Snapshot {
    fn clone(&self) -> Self {
        Self {
            head: self.head,
            tree: self.tree,
            blobs: Mutex::new(self.blob_map()),
        }
    }
}

impl Snapshot {
    fn new(head: Option<Oid>, tree: Option<Oid>) -> Self {
        Self {
            head,
            tree,
            blobs: Mutex::new(HashMap::new()),
        }
    }

    /// 按路径取 blob OID：先查已解析缓存，未命中沿 tree 分量下钻并写回缓存。
    pub(crate) fn blob_oid(
        &self,
        repo: &Repository,
        path: &str,
    ) -> Result<Option<Oid>, ProviderError> {
        if let Some(oid) = self.blob_map_get(path) {
            return Ok(Some(oid));
        }
        let Some(oid) = lookup_blob(repo, self.tree, path)? else {
            return Ok(None);
        };
        self.blob_map_insert(path, oid);
        Ok(Some(oid))
    }

    /// 递归枚举整棵树；只有 `list()` 需要全量视图时调用。
    pub(crate) fn list_blobs(
        &self,
        repo: &Repository,
    ) -> Result<Vec<(String, Oid)>, ProviderError> {
        let Some(tree_oid) = self.tree else {
            return Ok(Vec::new());
        };
        let tree = repo
            .find_tree(tree_oid)
            .map_err(|err| map_git_error(err, "find_snapshot_tree"))?;
        let mut blobs = HashMap::new();
        flatten_tree(repo, &tree, "", &mut blobs)?;
        Ok(sorted_blobs(blobs))
    }

    fn blob_map(&self) -> HashMap<String, Oid> {
        self.blobs
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    fn blob_map_get(&self, path: &str) -> Option<Oid> {
        self.blobs
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(path)
            .copied()
    }

    fn blob_map_insert(&self, path: &str, oid: Oid) {
        self.blobs
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(path.to_string(), oid);
    }

    fn overlay_put(&self, path: &str, oid: Oid) {
        self.blob_map_insert(path, oid);
    }

    fn overlay_remove(&self, path: &str) {
        self.blobs
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(path);
    }
}

fn log_provider_error(operation: &'static str, error: &ProviderError) {
    log::warn!(
        "sync.git_error: operation={} reason_code={}",
        operation,
        error.stable_code()
    );
}

fn logged_provider_error(operation: &'static str, error: ProviderError) -> ProviderError {
    log_provider_error(operation, &error);
    error
}

fn ensure_git_runtime(operation: &'static str) -> Result<(), ProviderError> {
    crate::storage::git_runtime::ensure_tls_initialized().map_err(|err| {
        let reason = err.to_string();
        let mapped = if reason.contains("ca_store_unavailable") {
            ProviderError::TlsCaUnavailable { reason }
        } else {
            ProviderError::GitRuntimeInit { reason }
        };
        logged_provider_error(operation, mapped)
    })
}

/// SHA-1 保留原缓存路径；SHA-256 放在独立的相邻目录，不打开或改写旧缓存。
fn cache_path(base: &Path, format: ObjectFormat) -> PathBuf {
    match format {
        ObjectFormat::Sha1 => base.to_path_buf(),
        ObjectFormat::Sha256 => {
            let mut path = base.as_os_str().to_os_string();
            path.push(".sha256");
            path.into()
        }
    }
}

/// 只打开实际对象格式匹配的 bare 仓库；缓存目录损坏时不重建覆盖。
pub(crate) fn open_or_init(base: &Path, format: ObjectFormat) -> Result<Repository, ProviderError> {
    let path = cache_path(base, format);
    let cache_dir = path.as_path();
    match Repository::open(cache_dir) {
        Ok(repo) if repo.is_bare() && repo.object_format() == format => Ok(repo),
        Ok(_) => Err(logged_provider_error(
            "open_or_init",
            ProviderError::LocalGitCache {
                reason: format!("existing git cache is not a bare {format} repository"),
            },
        )),
        Err(open_error) if open_error.code() != ErrorCode::NotFound => Err(logged_provider_error(
            "open_or_init",
            ProviderError::LocalGitCache {
                reason: format!("open git cache failed: {}", open_error.message()),
            },
        )),
        Err(_) => {
            std::fs::create_dir_all(cache_dir).map_err(|err| {
                logged_provider_error(
                    "open_or_init",
                    ProviderError::LocalGitCache {
                        reason: format!("create git cache dir failed: {err}"),
                    },
                )
            })?;
            let mut options = RepositoryInitOptions::new();
            options.bare(true).object_format(format);
            Repository::init_opts(cache_dir, &options).map_err(|err| {
                logged_provider_error(
                    "open_or_init",
                    ProviderError::LocalGitCache {
                        reason: format!("init git cache failed: {}", err.message()),
                    },
                )
            })
        }
    }
}

fn remote<'repo>(
    repo: &'repo Repository,
    config: &GitHttpsRuntimeConfig,
) -> Result<git2::Remote<'repo>, ProviderError> {
    match repo.find_remote(REMOTE_NAME) {
        Ok(remote) => {
            // 缓存目录按远端 URL 哈希隔离，正常不会出现不同 URL；若配置被改动，
            // 不能静默复用旧地址的对象，也不能覆盖这个缓存里的 remote。
            if remote.url_bytes() != config.remote_url.as_bytes() {
                return Err(logged_provider_error(
                    "remote",
                    ProviderError::RemoteConfig {
                        reason: "cached git repository remote URL does not match the current configuration"
                            .to_string(),
                    },
                ));
            }
            Ok(remote)
        }
        Err(err) if err.code() == ErrorCode::NotFound => {
            repo.remote(REMOTE_NAME, &config.remote_url).map_err(|err| {
                logged_provider_error(
                    "remote",
                    ProviderError::RemoteConfig {
                        reason: format!("configure git remote failed: {}", err.message()),
                    },
                )
            })
        }
        Err(err) => Err(logged_provider_error(
            "remote",
            ProviderError::RemoteConfig {
                reason: format!("open git remote failed: {}", err.message()),
            },
        )),
    }
}

/// 协议广告同时携带对象格式和分支引用；空仓库也可独立协商格式。
#[derive(Clone, Copy, Debug)]
pub(crate) struct RemoteProbe {
    pub format: ObjectFormat,
    pub head: Option<Oid>,
}

/// 空诊断与传输中断（如 EINTR）是 HarmonyOS 上偶发的瞬时失败：复用同一连接
/// 重试没有意义，重建连接/fetch/push 会话最多尝试 3 次。超时通常意味着当前
/// 网络无法直连远端，直接交给上层回退 GitHub API，避免每轮再等一次超时。
pub(crate) fn is_retryable_transport_error(error: &ProviderError) -> bool {
    match error {
        ProviderError::ConnectWithoutDiagnostic => true,
        ProviderError::Network { reason } => {
            let lower = reason.to_ascii_lowercase();
            !lower.contains("timed out") && !lower.contains("timeout")
        }
        _ => false,
    }
}

fn probe_remote_once(
    config: &GitHttpsRuntimeConfig,
    accounting: &Arc<ProviderNetworkAccounting>,
    branch_ref: &str,
) -> Result<RemoteProbe, ProviderError> {
    let mut remote = git2::Remote::create_detached(config.remote_url.as_str())
        .map_err(|err| map_git_error(err, "create_detached_remote"))?;
    let callbacks = credentials::callbacks(&config.username, config.secret.as_deref());
    accounting.record_request(0);
    let mut connection = remote
        .connect_auth(
            Direction::Fetch,
            Some(callbacks),
            Some(credentials::proxy_options()),
        )
        .map_err(|err| map_git_error(err, "connect_auth"))?;
    let format = connection
        .remote()
        .object_format()
        .map_err(|err| map_git_error(err, "probe_object_format"))?;
    let head = connection
        .list()
        .map_err(|err| map_git_error(err, "list"))?
        .iter()
        .find(|head| head.name() == branch_ref)
        .map(|head| head.oid());
    Ok(RemoteProbe { format, head })
}

/// 无本地仓库的轻量探测：只 connect + list refs，不初始化缓存、不下载对象。
pub(crate) fn probe_remote(
    config: &GitHttpsRuntimeConfig,
    accounting: &Arc<ProviderNetworkAccounting>,
) -> Result<RemoteProbe, ProviderError> {
    ensure_git_runtime("probe_remote")?;
    let started = Instant::now();
    let branch_ref = format!("refs/heads/{}", config.branch);
    log::info!(
        "sync.git_probe: env_https_proxy={} env_http_proxy={} env_no_proxy={}",
        std::env::var_os("https_proxy").is_some() || std::env::var_os("HTTPS_PROXY").is_some(),
        std::env::var_os("http_proxy").is_some() || std::env::var_os("HTTP_PROXY").is_some(),
        std::env::var_os("no_proxy").is_some() || std::env::var_os("NO_PROXY").is_some(),
    );
    const MAX_ATTEMPTS: usize = 3;
    const MAX_TRANSIENT_ATTEMPT: std::time::Duration = std::time::Duration::from_secs(6);
    let mut last_error: Option<ProviderError> = None;
    for attempt in 1..=MAX_ATTEMPTS {
        let attempt_started = Instant::now();
        match probe_remote_once(config, accounting, &branch_ref) {
            Ok(probe) => {
                log::info!(
                    "sync.git_timing: phase=refs object_format={} elapsed_ms={} attempts={}",
                    probe.format,
                    started.elapsed().as_millis(),
                    attempt
                );
                return Ok(probe);
            }
            Err(error)
                if attempt < MAX_ATTEMPTS
                    && attempt_started.elapsed() < MAX_TRANSIENT_ATTEMPT
                    && is_retryable_transport_error(&error) =>
            {
                log::info!(
                    "sync.git_probe: retrying transient error attempt={} elapsed_ms={} reason_code={}",
                    attempt,
                    attempt_started.elapsed().as_millis(),
                    error.stable_code()
                );
                last_error = Some(error);
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            Err(error) => return Err(error),
        }
    }
    Err(last_error.unwrap_or(ProviderError::ConnectWithoutDiagnostic))
}

/// 远端版本只使用完整 OID，不接受缩写，也不把旧格式 OID 补零当成新格式。
pub(crate) fn parse_oid(repo: &Repository, value: &str) -> Result<Oid, git2::Error> {
    let format = repo.object_format();
    let length = match format {
        ObjectFormat::Sha1 => 40,
        ObjectFormat::Sha256 => 64,
    };
    if value.len() != length {
        return Err(git2::Error::from_str("expected a full Git object ID"));
    }
    Oid::from_str_ext(value, format)
}

/// 用固定 commit 的 tree diff 计算相对 `base` 发生变化的路径。
///
/// `diff_tree_to_tree` 对相同子树直接跳过，代价只跟实际差异相关。`base` 不在
/// 本地缓存（浅克隆/被 GC/首次同步）时返回 `None`，调用方回到完整扫描。
mod preconditions;
pub(crate) use preconditions::*;
mod errors;
use errors::map_git_error;
#[cfg(test)]
use errors::{classify_git_error, message_kind};

pub(crate) fn changed_paths_between(
    repo: &Repository,
    base: &str,
    head: Oid,
) -> Result<Option<Vec<String>>, ProviderError> {
    let Ok(base_oid) = parse_oid(repo, base) else {
        return Ok(None);
    };
    let (Ok(base_commit), Ok(head_commit)) = (repo.find_commit(base_oid), repo.find_commit(head))
    else {
        return Ok(None);
    };
    let (Ok(base_tree), Ok(head_tree)) = (base_commit.tree(), head_commit.tree()) else {
        return Ok(None);
    };
    let mut options = DiffOptions::new();
    let diff = repo
        .diff_tree_to_tree(Some(&base_tree), Some(&head_tree), Some(&mut options))
        .map_err(|err| map_git_error(err, "diff_tree_to_tree"))?;
    let mut paths: Vec<String> = Vec::new();
    diff.foreach(
        &mut |delta, _| {
            // rename/类型变更同时影响旧路径所在目标与新路径所在目标。
            for file in [delta.old_file(), delta.new_file()] {
                if let Some(path) = file.path() {
                    paths.push(path.to_string_lossy().replace('\\', "/"));
                }
            }
            true
        },
        None,
        None,
        None,
    )
    .map_err(|err| map_git_error(err, "diff_foreach"))?;
    paths.sort();
    paths.dedup();
    Ok(Some(paths))
}

/// fetch 指定分支并构建快照。分支不存在视为空仓库（允许首次 push）。
pub(crate) fn fetch_snapshot(
    repo: &Repository,
    config: &GitHttpsRuntimeConfig,
    accounting: &Arc<ProviderNetworkAccounting>,
    branch_seen: bool,
) -> Result<Snapshot, ProviderError> {
    if !branch_seen {
        return Ok(Snapshot::default());
    }
    let mut remote = remote(repo, config)?;
    let branch_ref = format!("refs/heads/{}", config.branch);
    let tracking_ref = format!("refs/remotes/{REMOTE_NAME}/{}", config.branch);
    let refspec = format!("+{branch_ref}:{tracking_ref}");
    let started = Instant::now();
    let mut last_received_bytes = 0usize;
    let mut first_bytes_ms = None;
    let mut all_objects_received_ms = None;
    let mut fetched_head = None;
    let mut fetch_options = FetchOptions::new();
    let mut callbacks = credentials::callbacks(&config.username, config.secret.as_deref());
    callbacks.transfer_progress(|progress| {
        let received_bytes = progress.received_bytes();
        let delta = received_bytes.saturating_sub(last_received_bytes);
        if delta > 0 {
            first_bytes_ms.get_or_insert_with(|| started.elapsed().as_millis());
            accounting.record_bytes_received(delta);
            last_received_bytes = received_bytes;
        }
        if progress.total_objects() > 0 && progress.received_objects() == progress.total_objects() {
            all_objects_received_ms.get_or_insert_with(|| started.elapsed().as_millis());
        }
        true
    });
    callbacks.update_tips(|name, _, new| {
        if name == tracking_ref {
            fetched_head = Some(new);
        }
        true
    });
    fetch_options.remote_callbacks(callbacks);
    fetch_options.report_unchanged(true);
    fetch_options.proxy_options(credentials::proxy_options());
    fetch_options.download_tags(AutotagOption::None);
    accounting.record_request(0);
    let result = remote.fetch(
        &[refspec],
        Some(&mut fetch_options),
        Some("sujian sync fetch"),
    );
    drop(fetch_options);
    let elapsed_ms = started.elapsed().as_millis();
    log::info!(
        "sync.git_timing: phase=fetch elapsed_ms={elapsed_ms} first_bytes_ms={first_bytes_ms:?} all_objects_received_ms={all_objects_received_ms:?} after_receive_ms={:?} pack_bytes={last_received_bytes} ok={}",
        all_objects_received_ms.map(|received| elapsed_ms.saturating_sub(received)),
        result.is_ok()
    );
    result.map_err(|err| map_git_error(err, "fetch"))?;

    // A tracking ref can survive remote branch deletion; use this fetch's update.
    let head = fetched_head.ok_or_else(|| ProviderError::PreconditionFailed {
        path: branch_ref,
        reason: "the advertised branch disappeared before fetch".to_string(),
    })?;
    let commit = repo
        .find_commit(head)
        .map_err(|err| map_git_error(err, "find_fetched_commit"))?;

    Ok(Snapshot::new(Some(head), Some(commit.tree_id())))
}

/// 按路径分量从 tree 根下钻查询单个 blob；不会展开整棵树。
fn lookup_blob(
    repo: &Repository,
    tree_oid: Option<Oid>,
    path: &str,
) -> Result<Option<Oid>, ProviderError> {
    let Some(tree_oid) = tree_oid else {
        return Ok(None);
    };
    if !is_valid_blob_path(path) {
        return Ok(None);
    }
    let mut components: Vec<&str> = path.split('/').collect();
    let Some(file_name) = components.pop() else {
        return Ok(None);
    };
    let mut current = repo
        .find_tree(tree_oid)
        .map_err(|err| map_git_error(err, "find_snapshot_tree"))?;
    for component in components {
        let child_oid = {
            let Some(entry) = current.get_name(component) else {
                return Ok(None);
            };
            if entry.kind() != Some(ObjectType::Tree) {
                return Ok(None);
            }
            entry.id()
        };
        current = repo
            .find_tree(child_oid)
            .map_err(|err| map_git_error(err, "read_tree_entry"))?;
    }
    let Some(entry) = current.get_name(file_name) else {
        return Ok(None);
    };
    if entry.kind() == Some(ObjectType::Blob) {
        Ok(Some(entry.id()))
    } else {
        Ok(None)
    }
}

/// 解析目录前缀对应的子树；缺失或指向 blob 时返回 `None`。
fn tree_at_path<'repo>(
    repo: &'repo Repository,
    root: Option<Oid>,
    path: &str,
) -> Result<Option<Tree<'repo>>, ProviderError> {
    let Some(root_oid) = root else {
        return Ok(None);
    };
    let mut current = repo
        .find_tree(root_oid)
        .map_err(|err| map_git_error(err, "find_snapshot_tree"))?;
    if path.is_empty() {
        return Ok(Some(current));
    }
    if !is_valid_blob_path(path) {
        return Ok(None);
    }
    for component in path.split('/') {
        let child_oid = {
            let Some(entry) = current.get_name(component) else {
                return Ok(None);
            };
            if entry.kind() != Some(ObjectType::Tree) {
                return Ok(None);
            }
            entry.id()
        };
        current = repo
            .find_tree(child_oid)
            .map_err(|err| map_git_error(err, "read_tree_entry"))?;
    }
    Ok(Some(current))
}

fn sorted_blobs(blobs: HashMap<String, Oid>) -> Vec<(String, Oid)> {
    let mut entries: Vec<(String, Oid)> = blobs.into_iter().collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries
}

fn flatten_tree(
    repo: &Repository,
    tree: &Tree<'_>,
    prefix: &str,
    out: &mut HashMap<String, Oid>,
) -> Result<(), ProviderError> {
    for entry in tree.iter() {
        let name = String::from_utf8_lossy(entry.name_bytes()).into_owned();
        let path = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        match entry.kind() {
            Some(ObjectType::Blob) => {
                out.insert(path, entry.id());
            }
            Some(ObjectType::Tree) => {
                let child = repo
                    .find_tree(entry.id())
                    .map_err(|err| map_git_error(err, "read_tree_entry"))?;
                flatten_tree(repo, &child, &path, out)?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// 可安全交给 libgit2 tree 更新器的 blob 路径。
fn is_valid_blob_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.ends_with('/')
        && !path.as_bytes().contains(&0)
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

fn validate_blob_path(path: &str) -> Result<(), ProviderError> {
    if !is_valid_blob_path(path) {
        return Err(ProviderError::Other {
            reason: format!("invalid repository path: {path}"),
        });
    }
    if path.len() >= 0x0fff {
        return Err(ProviderError::Other {
            reason: format!("repository path is too long: {path}"),
        });
    }
    Ok(())
}

/// 从本地已创建的 commit 重建快照，不访问网络、不展开 tree。
///
/// 只用于把本 provider 自己成功 push 的提交推进为下一轮基线；远端是否变化
/// 由普通（非强制）push 的 fast-forward 约束决定。
pub(crate) fn snapshot_from_commit(
    repo: &Repository,
    commit_oid: Oid,
) -> Result<Snapshot, ProviderError> {
    let commit = repo
        .find_commit(commit_oid)
        .map_err(|err| map_git_error(err, "find_committed_commit"))?;
    Ok(Snapshot::new(Some(commit_oid), Some(commit.tree_id())))
}

/// 在当前快照基础上提交一个 commit 并 push。返回新 commit OID 与本提交的本地快照。
pub(crate) fn commit_and_push(
    repo: &Repository,
    config: &GitHttpsRuntimeConfig,
    snapshot: &Snapshot,
    mutations: &[BatchMutation],
    message: &str,
    accounting: &Arc<ProviderNetworkAccounting>,
) -> Result<(Oid, Snapshot), ProviderError> {
    let built = build_tree(repo, snapshot, mutations)?;

    // No-change rounds must not publish a commit.  Git already has the exact
    // tree; compare the tree OID before creating a commit or pushing.
    if let (Some(head), Some(base_tree)) = (snapshot.head, built.base_tree) {
        if base_tree == built.tree {
            return Ok((head, snapshot.clone()));
        }
    }

    let signature = Signature::now(AUTHOR_NAME, AUTHOR_EMAIL)
        .map_err(|err| map_git_error(err, "create_signature"))?;

    let parent = snapshot
        .head
        .map(|oid| repo.find_commit(oid))
        .transpose()
        .map_err(|err| map_git_error(err, "load_parent_commit"))?;
    let parents: Vec<&Commit<'_>> = parent.iter().collect();
    let tree = repo
        .find_tree(built.tree)
        .map_err(|err| map_git_error(err, "find_written_tree"))?;
    let commit_oid = repo
        .commit(
            None,
            &signature,
            &signature,
            message,
            &tree,
            parents.as_slice(),
        )
        .map_err(|err| map_git_error(err, "create_commit"))?;

    let local_ref = format!("refs/heads/{}", config.branch);
    if !git2::Reference::is_valid_name(&local_ref) {
        return Err(ProviderError::Other {
            reason: format!("invalid branch name: {}", config.branch),
        });
    }
    repo.reference(&local_ref, commit_oid, true, "sujian sync commit")
        .map_err(|err| map_git_error(err, "update_local_branch"))?;

    push_branch(repo, config, &local_ref, &commit_oid, accounting)?;
    // 新基线按差量构造：快照固定新 commit/tree OID，只预填本批变更路径，
    // 其余路径继续按需查询（Issue #1065 复审 #5 / Issue #1062）。
    let committed_snapshot = Snapshot::new(Some(commit_oid), Some(built.tree));
    for mutation in mutations {
        match mutation {
            BatchMutation::Put { path, .. } => {
                if let Some(oid) = built.written_blobs.get(path) {
                    committed_snapshot.overlay_put(path, *oid);
                }
            }
            BatchMutation::ReuseVersion { path, version } => {
                if let Ok(oid) = parse_oid(repo, version.as_str()) {
                    committed_snapshot.overlay_put(path, oid);
                }
            }
            BatchMutation::Delete { path } | BatchMutation::DeleteIfMatch { path, .. } => {
                committed_snapshot.overlay_remove(path);
            }
            BatchMutation::CheckObject { .. } | BatchMutation::CheckPrefix { .. } => {}
        }
    }
    Ok((commit_oid, committed_snapshot))
}

struct TreeBuild {
    tree: Oid,
    base_tree: Option<Oid>,
    written_blobs: HashMap<String, Oid>,
}

enum TreeChange {
    Upsert(Oid),
    Remove,
}

/// 用固定 base tree OID + 本批变更直接重建 tree。
///
/// 只重建受影响目录，未变子树 OID 原样复用；不再先 `Index::read_tree` 装载
/// 整棵树，也不再展开整棵树来生成快照。
fn build_tree(
    repo: &Repository,
    snapshot: &Snapshot,
    mutations: &[BatchMutation],
) -> Result<TreeBuild, ProviderError> {
    let base_tree_oid = match snapshot.tree {
        Some(tree) => Some(tree),
        None => snapshot
            .head
            .map(|head| {
                repo.find_commit(head)
                    .map(|commit| commit.tree_id())
                    .map_err(|err| map_git_error(err, "find_base_commit"))
            })
            .transpose()?,
    };

    // 同一路径在一个 batch 里多次出现时以后出现的动作为准；libgit2 的
    // tree 更新器不允许重复条目。
    let mut changes: HashMap<String, TreeChange> = HashMap::new();
    let mut written_blobs: HashMap<String, Oid> = HashMap::new();
    for mutation in mutations {
        match mutation {
            BatchMutation::Put { path, content } => {
                validate_blob_path(path)?;
                let oid = repo
                    .blob(content)
                    .map_err(|err| map_git_error(err, "write_blob"))?;
                changes.insert(path.clone(), TreeChange::Upsert(oid));
                written_blobs.insert(path.clone(), oid);
            }
            BatchMutation::ReuseVersion { path, version } => {
                validate_blob_path(path)?;
                let oid = parse_oid(repo, version.as_str()).map_err(|_| {
                    ProviderError::PreconditionFailed {
                        path: path.clone(),
                        reason: format!("invalid blob version: {version}"),
                    }
                })?;
                if repo.find_blob(oid).is_err() {
                    return Err(ProviderError::PreconditionFailed {
                        path: path.clone(),
                        reason: "reused blob is not available in the local git cache".to_string(),
                    });
                }
                changes.insert(path.clone(), TreeChange::Upsert(oid));
            }
            BatchMutation::Delete { path } => {
                // 删除不存在的路径保持幂等，与 HTTP DELETE 语义一致；
                // 构建 tree 时会跳过 base 中不存在的路径。
                changes.insert(path.clone(), TreeChange::Remove);
            }
            BatchMutation::DeleteIfMatch { path, version } => {
                check_delete_precondition(
                    repo,
                    snapshot,
                    path,
                    &DeletePrecondition::IfMatch(version.clone()),
                )?;
                changes.insert(path.clone(), TreeChange::Remove);
            }
            BatchMutation::CheckObject {
                path,
                expected_version,
            } => check_object_precondition(repo, snapshot, path, expected_version.as_ref())?,
            BatchMutation::CheckPrefix {
                prefix,
                expected_entries,
            } => check_prefix_precondition(repo, snapshot, prefix, expected_entries)?,
        }
    }

    let base_tree = resolve_base_tree(repo, base_tree_oid)?;
    let mut updates = TreeUpdateBuilder::new();
    for (path, change) in &changes {
        match change {
            TreeChange::Upsert(oid) => {
                updates.upsert(path.as_str(), *oid, FileMode::Blob);
            }
            TreeChange::Remove => {
                // `git_treebuilder_remove` 对不存在的条目报错；幂等删除要求
                // 先确认 base 中确实存在该路径。
                if snapshot.blob_oid(repo, path)?.is_some() {
                    updates.remove(path.as_str());
                }
            }
        }
    }
    let tree = updates
        .create_updated(repo, &base_tree)
        .map_err(|err| map_git_error(err, "write_tree"))?;
    Ok(TreeBuild {
        tree,
        base_tree: base_tree_oid,
        written_blobs,
    })
}

/// 取 baseline tree；首次提交时以 Git 空 tree 作为基线。
fn resolve_base_tree<'repo>(
    repo: &'repo Repository,
    base_tree: Option<Oid>,
) -> Result<Tree<'repo>, ProviderError> {
    match base_tree {
        Some(oid) => repo
            .find_tree(oid)
            .map_err(|err| map_git_error(err, "find_base_tree")),
        None => {
            let builder = repo
                .treebuilder(None)
                .map_err(|err| map_git_error(err, "create_empty_tree"))?;
            let empty_oid = builder
                .write()
                .map_err(|err| map_git_error(err, "write_empty_tree"))?;
            repo.find_tree(empty_oid)
                .map_err(|err| map_git_error(err, "find_empty_tree"))
        }
    }
}

fn push_branch(
    repo: &Repository,
    config: &GitHttpsRuntimeConfig,
    local_ref: &str,
    commit_oid: &Oid,
    accounting: &Arc<ProviderNetworkAccounting>,
) -> Result<(), ProviderError> {
    const MAX_ATTEMPTS: usize = 3;
    for attempt in 1..=MAX_ATTEMPTS {
        match push_branch_once(repo, config, local_ref, commit_oid, accounting) {
            Ok(()) => {
                if attempt > 1 {
                    log::info!("sync.git_timing: phase=push attempts={}", attempt);
                }
                return Ok(());
            }
            Err(error)
                if attempt < MAX_ATTEMPTS && is_retryable_transport_error(&error) =>
            {
                log::info!(
                    "sync.git_push: retrying transient error attempt={} reason_code={}",
                    attempt,
                    error.stable_code()
                );
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            Err(error) => return Err(error),
        }
    }
    Err(ProviderError::ConnectWithoutDiagnostic)
}

fn push_branch_once(
    repo: &Repository,
    config: &GitHttpsRuntimeConfig,
    local_ref: &str,
    commit_oid: &Oid,
    accounting: &Arc<ProviderNetworkAccounting>,
) -> Result<(), ProviderError> {
    let mut remote = remote(repo, config)?;
    let rejection: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let rejection_sink = Arc::clone(&rejection);

    let mut callbacks = credentials::callbacks(&config.username, config.secret.as_deref());
    callbacks.push_update_reference(move |refname, message| {
        if let Some(message) = message {
            if let Ok(mut slot) = rejection_sink.lock() {
                *slot = Some(format!("{refname}: {message}"));
            }
        }
        Ok(())
    });
    let progress_accounting = Arc::clone(accounting);
    let mut last_sent_bytes = 0usize;
    callbacks.push_transfer_progress(move |_current, _total, sent_bytes| {
        let delta = sent_bytes.saturating_sub(last_sent_bytes);
        if delta > 0 {
            progress_accounting.record_bytes_sent(delta);
            last_sent_bytes = sent_bytes;
        }
    });

    let mut push_options = PushOptions::new();
    push_options.remote_callbacks(callbacks);
    push_options.proxy_options(credentials::proxy_options());
    let refspec = format!("{local_ref}:refs/heads/{}", config.branch);
    accounting.record_request(0);
    let push_result = remote.push(&[refspec], Some(&mut push_options));

    if let Some(reason) = rejection.lock().ok().and_then(|mut slot| slot.take()) {
        return Err(classify_push_rejection(&reason));
    }
    if let Err(err) = push_result {
        let mapped = map_git_error(err, "push");
        // 只把能确定的 non-fast-forward 转为可重规划冲突；协议、钩子、本地
        // 或其他服务器限制保留原始错误，不能统一伪装成并发冲突。
        if let ProviderError::Other { reason } = &mapped {
            if is_non_fast_forward_reason(reason) {
                return Err(ProviderError::PreconditionFailed {
                    path: commit_oid.to_string(),
                    reason: reason.clone(),
                });
            }
        }
        return Err(mapped);
    }
    Ok(())
}

fn classify_push_rejection(reason: &str) -> ProviderError {
    let lower = reason.to_ascii_lowercase();
    if lower.contains("protected")
        || lower.contains("not allowed")
        || lower.contains("permission")
        || lower.contains("denied")
    {
        return ProviderError::PermissionDenied {
            reason: reason.to_string(),
        };
    }
    if is_non_fast_forward_reason(reason) {
        return ProviderError::PreconditionFailed {
            path: "refs/heads".to_string(),
            reason: reason.to_string(),
        };
    }
    ProviderError::Other {
        reason: reason.to_string(),
    }
}

/// 远端/ref 回调中可确定是并发基线变化的描述。
fn is_non_fast_forward_reason(reason: &str) -> bool {
    let lower = reason.to_ascii_lowercase();
    lower.contains("non-fast-forward")
        || lower.contains("non fast forward")
        || lower.contains("not a fast forward")
        || lower.contains("fetch first")
        || lower.contains("stale info")
        || lower.contains("failed to update ref")
        || lower.contains("cannot lock ref")
}

/// 校验写前置条件；调用方已持有最新快照。
#[cfg(test)]
#[path = "repository_tests.rs"]
mod tests;
