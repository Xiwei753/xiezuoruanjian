//! Shared synchronization interface for the GitHub REST transport.

use super::{diagnose_tree_404, is_success_status, REUSABLE_TREES};
use std::sync::Arc;

use super::{
    client, git_database,
    manifest_cache::{
        is_manifest_blob, is_manifest_root_path, tree_entries_under, valid_oid_filename,
    },
    map_http_error, truncate, FrozenTree, GitHubProvider, ReusableTree,
};
use crate::sync::hash::{git_blob_oid, GitObjectFormat};
use crate::sync::provider::capabilities::SyncCapabilities;
use crate::sync::provider::error::ProviderError;
use crate::sync::provider::model::{
    BatchCommitResult, BatchMutation, DeletePrecondition, RemoteEntry, RemoteObject, RemoteVersion,
    WritePrecondition,
};
use crate::sync::provider::{ProviderNetworkMetrics, SyncProvider};
use crate::sync::types::SyncDiagnosticsResult;

/// UTF-8 Put 内联在 tree entry 中时服务端不回传 blob SHA；按仓库对象格式
/// 本地计算 Git blob OID 填入回执路径版本，与 blob 上传路径语义一致。
fn fill_inline_path_versions(
    provider: &GitHubProvider,
    mutations: &[BatchMutation],
    result: &mut BatchCommitResult,
) {
    let Some(format) = provider.git_object_format() else {
        return;
    };
    for mutation in mutations {
        let BatchMutation::Put { path, content } = mutation else {
            continue;
        };
        if result.path_versions.contains_key(path) {
            continue;
        }
        if let Ok(oid) = git_blob_oid(content, format) {
            result
                .path_versions
                .insert(path.clone(), RemoteVersion(oid));
        }
    }
}

impl SyncProvider for GitHubProvider {
    fn set_operation_id(&self, operation_id: Option<&str>) {
        self.network_accounting.set_operation_id(operation_id);
    }

    fn network_metrics(&self) -> ProviderNetworkMetrics {
        self.network_accounting.snapshot()
    }

    fn capabilities(&self) -> SyncCapabilities {
        SyncCapabilities::github()
    }

    fn git_object_format(&self) -> Option<GitObjectFormat> {
        self.object_format
            .lock()
            .ok()
            .and_then(|format| (*format).flatten())
    }

    fn remote_revision(&self) -> Result<Option<String>, ProviderError> {
        self.discover_object_format()?;
        if let Ok(guard) = self.frozen_revision.lock() {
            if let Some(revision) = guard.as_ref() {
                return Ok(Some(revision.clone()));
            }
        }
        let revision = client::get_ref_revision(
            self.transport(),
            &self.config.api_base_url,
            &self.config.token,
            &self.config.branch,
        )?;
        if let Some(revision) = revision.as_ref() {
            self.freeze_revision(revision);
        }
        Ok(revision)
    }

    /// REST 的 ref 查询本身就是轻量 HEAD 探测，不产生内容传输。
    ///
    /// 探测必须永远读真实 ref，不能返回本轮冻结值，否则"远端是否变化"永远
    /// 是同一个答案。
    fn probe_remote_revision(&self) -> Result<Option<String>, ProviderError> {
        self.discover_object_format()?;
        client::get_ref_revision(
            self.transport(),
            &self.config.api_base_url,
            &self.config.token,
            &self.config.branch,
        )
    }

    fn warm_snapshot_from_cache(&self, revision: &str) -> bool {
        // The core just verified this HEAD with an authenticated ref probe.
        // REST reads can address that commit directly, unlike Git which
        // needs a locally available commit object before it can skip fetch.
        if !valid_oid_filename(revision) {
            return false;
        }
        self.freeze_revision(revision);
        true
    }

    /// 用 compare API 取 base..HEAD 的变化路径（Issue #1065 复审 #5）：
    /// 与 git_https 的 tree 差异契约一致，拿不到可靠差异时返回 None。
    fn changed_paths_since(&self, base: &str) -> Result<Option<Vec<String>>, ProviderError> {
        let Some(head) = self.remote_revision()? else {
            return Ok(None);
        };
        if head == base {
            return Ok(Some(Vec::new()));
        }
        let compared = client::compare_changed_paths(
            self.transport(),
            &self.config.api_base_url,
            &self.config.token,
            base,
            &head,
        )?;
        if compared.is_some() {
            return Ok(compared);
        }
        // compare 达到 300 文件上限或无法给出可靠差异时，改用 Git Database
        // tree 直接比较 base/head 提交的完整 blob 集合；不退回逐 target 全量。
        log::info!(
            "[sync] GitHub compare unavailable or truncated; diffing base/head trees via Git Database"
        );
        client::changed_paths_between_trees(
            self.transport(),
            &self.config.api_base_url,
            &self.config.token,
            base,
            &head,
        )
    }

    fn list_project_ids(&self) -> Result<Vec<String>, ProviderError> {
        self.list_project_ids_from_trees()
    }

    fn list_objects(&self, prefix: &str) -> Result<Vec<RemoteEntry>, ProviderError> {
        self.list_objects_from_trees(prefix)
    }

    fn path_version_in_snapshot(&self, path: &str) -> Result<Option<RemoteVersion>, ProviderError> {
        self.snapshot_object_version(path)
    }

    fn list(&self, prefix: &str) -> Result<Vec<RemoteEntry>, ProviderError> {
        let transport = self.transport();
        let api_base = &self.config.api_base_url;
        let token = &self.config.token;
        // Different target rounds share this provider and the same immutable HEAD.
        // Do not cache a lookup by a moving branch name (including an unborn branch).
        let revision = self
            .frozen_revision
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let branch = revision.as_deref().unwrap_or(&self.config.branch);
        let mut cache = revision
            .as_ref()
            .map(|_| self.frozen_tree.lock().unwrap_or_else(|p| p.into_inner()));
        if let Some(tree) = cache.as_deref().and_then(Option::as_ref) {
            return Ok(tree_entries_under(&tree.entries, prefix));
        }

        if let (Some(revision), Some(scope), Some(cache)) = (
            revision.as_ref(),
            self.manifest_cache.as_ref(),
            cache.as_deref_mut(),
        ) {
            let shared = REUSABLE_TREES.lock().ok().and_then(|entries| {
                entries
                    .iter()
                    .find(|entry| &entry.scope == scope && &entry.revision == revision)
                    .map(|entry| Arc::clone(&entry.tree))
            });
            if let Some(tree) = shared {
                let selected = tree_entries_under(&tree.entries, prefix);
                *cache = Some(tree);
                return Ok(selected);
            }
        }

        let resp = client::get_tree_recursive(transport, api_base, token, branch)?;
        let status = resp.status;
        let body = String::from_utf8(resp.body).unwrap_or_default();

        if status == 404 {
            // tree 404 需区分：空仓库（ref 200）/ 分支不存在（ref 404 + repo 200）/ 权限不足。
            return diagnose_tree_404(transport, api_base, token, branch, prefix);
        }
        if !(200..300).contains(&status) {
            return Err(map_http_error("get recursive tree", status, body));
        }

        let json: serde_json::Value =
            serde_json::from_str(&body).map_err(|e| ProviderError::Other {
                reason: format!("invalid tree json: {}", e),
            })?;
        let tree = json["tree"]
            .as_array()
            .ok_or_else(|| ProviderError::Other {
                reason: "tree response missing 'tree' array".to_string(),
            })?;

        if json["truncated"].as_bool() == Some(true) {
            return Err(ProviderError::Other {
                reason: "GitHub returned a truncated recursive tree".to_string(),
            });
        }

        let mut complete = json["truncated"].as_bool() == Some(false);
        let mut entries: Vec<_> = tree
            .iter()
            .filter_map(|item| {
                if item["type"].as_str() != Some("blob") {
                    return None;
                }
                let (Some(path), Some(oid)) = (item["path"].as_str(), item["sha"].as_str()) else {
                    complete = false;
                    return None;
                };
                Some(RemoteEntry {
                    path: path.to_owned(),
                    version: RemoteVersion(oid.to_owned()),
                })
            })
            .collect();
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        let selected = tree_entries_under(&entries, prefix);
        if let Some(cache) = cache.as_deref_mut() {
            let tree = Arc::new(FrozenTree { entries, complete });
            if complete {
                self.prune_manifest_cache(&tree.entries);
                if let (Some(revision), Some(scope), Ok(mut shared)) = (
                    revision,
                    self.manifest_cache.as_ref(),
                    REUSABLE_TREES.lock(),
                ) {
                    shared.retain(|entry| &entry.scope != scope);
                    if shared.len() == 4 {
                        shared.remove(0);
                    }
                    shared.push(ReusableTree {
                        scope: scope.clone(),
                        revision,
                        tree: Arc::clone(&tree),
                    });
                }
            }
            *cache = Some(tree);
        }
        Ok(selected)
    }

    fn read(&self, path: &str) -> Result<Option<RemoteObject>, ProviderError> {
        let version = match self.cached_manifest_version(path) {
            // A complete pinned tree proves absence without a Contents API 404.
            Some(None) => return Ok(None),
            Some(Some(version)) => Some(version),
            None => None,
        };
        let cache = version.as_ref().and_then(|version| {
            let oid = version.as_str();
            if !valid_oid_filename(oid) {
                return None;
            }
            Some((
                self.manifest_cache.as_ref()?.join(oid),
                self.git_object_format()?,
                oid,
            ))
        });
        let matches_oid = |bytes: &[u8], format, oid: &str| {
            git_blob_oid(bytes, format).is_ok_and(|actual| actual.eq_ignore_ascii_case(oid))
        };
        if let (Some((file, format, oid)), Some(version)) = (&cache, &version) {
            if let Ok(content) = std::fs::read(file) {
                if matches_oid(&content, *format, oid) {
                    return Ok(Some(RemoteObject {
                        path: path.to_string(),
                        content,
                        version: version.clone(),
                    }));
                }
            }
        }
        if version.is_none() {
            if is_manifest_root_path(path) {
                if let Some(roots) = self.root_cache_for_revision() {
                    match roots.roots.get(path) {
                        Some(None) => return Ok(None),
                        Some(Some(oid)) => {
                            if let Some(object) = self.cached_manifest_blob(path, oid) {
                                return Ok(Some(object));
                            }
                        }
                        None => {}
                    }
                }
            } else if let Some(object) = self.cached_manifest_content(path) {
                return Ok(Some(object));
            }
        }

        let transport = self.transport();
        // 读取固定本轮快照：与 list / compare 使用同一个提交。
        let reference = self.effective_ref();
        let result = client::get_content(
            transport,
            &self.config.api_base_url,
            &self.config.token,
            &reference,
            path,
        )?;
        if let (Some((file, format, oid)), Some((content, _))) = (&cache, &result) {
            if matches_oid(content, *format, oid) {
                // This cache is disposable. A local I/O failure must not fail sync.
                let _ = crate::storage::transaction::atomic_write_bytes(file, content);
            }
        }
        if version.is_none() && is_manifest_blob(path) {
            match result.as_ref() {
                Some((content, sha)) => {
                    self.cache_manifest_blob(path, content, sha.as_deref());
                }
                None if is_manifest_root_path(path) => {
                    self.update_root_cache(path, None);
                }
                None => {}
            }
        }
        match result {
            Some((content, sha)) => Ok(Some(RemoteObject {
                path: path.to_string(),
                content,
                version: RemoteVersion(sha.unwrap_or_default()),
            })),
            None => Ok(None),
        }
    }

    fn write(
        &self,
        path: &str,
        content: &[u8],
        precondition: WritePrecondition,
    ) -> Result<RemoteVersion, ProviderError> {
        let transport = self.transport();
        let api_base = &self.config.api_base_url;
        let token = &self.config.token;
        let branch = &self.config.branch;

        // 根据前置条件决定传给 GitHub PUT 的 SHA。
        //
        // - IfMatch(v)：严格使用调用方给的版本，不查远端；409 直接返回 PreconditionFailed。
        //   绝不在此分支"刷新 SHA"——冲突就是冲突，由 LWW engine 按乐观并发语义处理。
        // - CreateNew：不查旧 SHA，直接以 None 创建；对象已存在时 GitHub 返回 409/422。
        // - Unconditional：Provider 自己先读取当前远端 SHA，存在则用当前 SHA 覆盖，
        //   不存在则传 None 创建。这是唯一允许"刷新 SHA"的分支。
        //   注意：读取 SHA 后到写入之间的竞态是允许的（LWW 引擎会在下次同步时检测冲突）。
        let remote_sha = match &precondition {
            WritePrecondition::IfMatch(v) => Some(v.0.clone()),
            WritePrecondition::CreateNew => None,
            WritePrecondition::Unconditional => {
                client::get_content_sha(transport, api_base, token, branch, path)?
            }
        };

        let (status, body, new_sha) = client::put_content_serial(
            transport, api_base, token, branch, path, content, remote_sha,
        )?;

        if is_success_status(status) {
            // 新 SHA 从 PUT 响应中解析，避免写入后重新读取的竞态条件。
            // 若响应中未包含 SHA（异常情况），回退到重新读取。
            let sha = if let Some(sha) = new_sha {
                sha
            } else {
                // 回退：响应中无 SHA 时重新读取（理论上不应发生）
                client::get_content_sha(transport, api_base, token, branch, path)?
                    .unwrap_or_default()
            };
            return Ok(RemoteVersion(sha));
        }

        match status {
            409 => Err(ProviderError::PreconditionFailed {
                path: path.to_string(),
                reason: match precondition {
                    WritePrecondition::IfMatch(_) => {
                        format!("remote version changed: {}", truncate(&body, 200))
                    }
                    WritePrecondition::CreateNew => {
                        format!("object already exists: {}", truncate(&body, 200))
                    }
                    WritePrecondition::Unconditional => {
                        format!(
                            "conditional write required by server: {}",
                            truncate(&body, 200)
                        )
                    }
                },
            }),
            // CreateNew 时 GitHub 对已存在文件 PUT 不带 SHA 会返回 422（validation failed），
            // 映射为 PreconditionFailed，语义与 409 一致。
            422 if matches!(precondition, WritePrecondition::CreateNew) => {
                Err(ProviderError::PreconditionFailed {
                    path: path.to_string(),
                    reason: format!("object already exists: {}", truncate(&body, 200)),
                })
            }
            _ => Err(map_http_error(
                &format!("put contents {}", path),
                status,
                body,
            )),
        }
    }

    fn delete(&self, path: &str, precondition: DeletePrecondition) -> Result<(), ProviderError> {
        let transport = self.transport();
        let api_base = &self.config.api_base_url;
        let token = &self.config.token;
        let branch = &self.config.branch;

        // 根据前置条件决定传给 GitHub DELETE 的 SHA。
        //
        // - IfMatch(v)：严格使用调用方给的版本，不查远端；409 直接返回 PreconditionFailed。
        //   绝不在此分支"刷新 SHA"——冲突就是冲突，由 LWW engine 按乐观并发语义处理。
        // - Unconditional：Provider 自己先读取当前远端 SHA，存在则用当前 SHA 删除，
        //   不存在则直接成功（无需删除）。这是唯一允许"刷新 SHA"的分支。
        //   注意：读取 SHA 后到删除之间的竞态是允许的（LWW 引擎会在下次同步时检测冲突）。
        let remote_sha = match &precondition {
            DeletePrecondition::IfMatch(v) => Some(v.0.clone()),
            DeletePrecondition::Unconditional => {
                client::get_content_sha(transport, api_base, token, branch, path)?
            }
        };

        // 远端文件不存在（remote_sha 为 None）时直接成功。
        // 这只可能出现在 Unconditional 分支（IfMatch 拿到 None 不会走到这里，因为
        // IfMatch 总是 Some）；语义为"无条件删除一个不存在的对象 = 已达成目标"。
        let Some(sha) = remote_sha else {
            return Ok(());
        };

        let (status, body) =
            client::delete_content_once(transport, api_base, token, branch, path, &sha)?;

        if is_success_status(status) || status == 404 {
            return Ok(());
        }

        match status {
            409 => Err(ProviderError::PreconditionFailed {
                path: path.to_string(),
                reason: match precondition {
                    DeletePrecondition::IfMatch(_) => {
                        format!("remote version changed: {}", truncate(&body, 200))
                    }
                    DeletePrecondition::Unconditional => {
                        format!(
                            "conditional delete required by server: {}",
                            truncate(&body, 200)
                        )
                    }
                },
            }),
            _ => Err(map_http_error(
                &format!("delete contents {}", path),
                status,
                body,
            )),
        }
    }

    /// GitHub 批量原子提交 — 走 Git Database API（Issue #761 Part 2）。
    ///
    /// 一次 `commit_batch` 在远端产生恰好 1 个新 commit，所有 mutation 在同一
    /// tree 内原子生效。ref PATCH 用 `force=false`，409 映射成
    /// `PreconditionFailed` 回到 LWW/CAS 重试。
    ///
    /// `message` 直接作为 commit message，调用方可附加业务上下文（如 generation id）。
    fn commit_batch(
        &self,
        mutations: &[BatchMutation],
        message: &str,
    ) -> Result<BatchCommitResult, ProviderError> {
        let mut result = git_database::commit_batch_via_git_database(
            self.transport(),
            &self.config.api_base_url,
            &self.config.token,
            &self.config.branch,
            mutations,
            message,
        )?;
        fill_inline_path_versions(self, mutations, &mut result);
        Ok(result)
    }

    fn commit_batch_at(
        &self,
        expected_revision: Option<&RemoteVersion>,
        mutations: &[BatchMutation],
        message: &str,
    ) -> Result<BatchCommitResult, ProviderError> {
        let mut result = git_database::commit_batch_via_git_database_at(
            self.transport(),
            &self.config.api_base_url,
            &self.config.token,
            &self.config.branch,
            expected_revision.map(RemoteVersion::as_str),
            mutations,
            message,
        )?;
        fill_inline_path_versions(self, mutations, &mut result);
        Ok(result)
    }

    fn diagnose(&self) -> Result<SyncDiagnosticsResult, ProviderError> {
        GitHubProvider::diagnose(self)
    }
}
