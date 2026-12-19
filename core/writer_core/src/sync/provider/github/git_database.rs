//! Git Database API 批量原子提交 — Issue #761 Part 2。
//!
//! 一次 `commit_batch` 的实现顺序固定为：
//! 1. GET 当前 branch ref（`GET /git/ref/heads/<branch>`）→ 拿到 head commit SHA；
//! 2. GET 当前 commit（`GET /git/commits/<sha>`）→ 拿到 tree SHA；
//!    对 `CheckObject` / `DeleteIfMatch` 按路径点查 Contents API 的 SHA，
//!    `CheckPrefix` 只读取该前缀对应子树；
//! 3. 非 UTF-8 二进制 Put 先 POST `/git/blobs`（`{"content":"<base64>","encoding":"base64"}`）
//!    → 拿到 blob SHA；UTF-8 文本 Put 直接在 tree entry 的 `content` 写入正文；
//! 4. POST `/git/trees`，带 `base_tree`（第 2 步的 tree SHA）：
//!    - Put（UTF-8）用 tree entry 的 `content`（文件内容本身，不是 base64）；
//!    - Put（二进制）用 tree entry 的 `sha`（第 3 步创建的 blob SHA）；
//!    - ReuseVersion 用 tree entry 的 `sha`（直接引用已有 blob SHA，不重新上传正文）；
//!    - Delete 用 `sha: null`（从 tree 中移除该路径）；
//! 5. POST `/git/commits`，parent=第 1 步读到的 head，tree=第 4 步返回的新 tree SHA；
//! 6. PATCH `/git/refs/heads/<branch>`，`sha`=第 5 步的新 commit SHA，`force=false`。
//!
//! Create a tree 的 `tree[].content` 是 UTF-8 文件内容本身，不是 base64；
//! base64 只用于非 UTF-8 二进制的 Create a blob / Contents API。
//!
//! ref 更新失败（409/422）映射成 `ProviderError::PreconditionFailed`，回到现有 LWW/CAS
//! 重试，不允许 force 覆盖别人刚提交的 head。
//!
//! 参考官方接口：
//! - <https://docs.github.com/en/rest/git/blobs>
//! - <https://docs.github.com/en/rest/git/trees>
//! - <https://docs.github.com/en/rest/git/commits>
//! - <https://docs.github.com/en/rest/git/refs>

use std::collections::{BTreeMap, HashMap};

use writer_platform_api::SyncTransport;

use super::client::{
    get_commit, get_content_sha, get_ref, get_tree, parse_tree_response, patch_ref, post_blob,
    post_commit, post_trees,
};
use super::error::map_http_error;
use crate::sync::provider::error::ProviderError;
use crate::sync::provider::model::{BatchCommitResult, BatchMutation, RemoteVersion};

/// 从 HTTP 响应 JSON 中提取字符串字段。
fn extract_str(json: &serde_json::Value, field: &str) -> Result<String, ProviderError> {
    json[field]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| ProviderError::Other {
            reason: format!("git_database: missing field `{field}` in response"),
        })
}

/// 从 `GET /git/ref/heads/<branch>` 响应中提取 head commit SHA。
///
/// 响应形如 `{object: {sha: "...", type: "commit"}, ref: "refs/heads/main"}`。
fn parse_ref_head_sha(body: &str) -> Result<String, ProviderError> {
    let json: serde_json::Value = serde_json::from_str(body).map_err(|e| ProviderError::Other {
        reason: format!("git_database: invalid ref json: {e}"),
    })?;
    extract_str(&json["object"], "sha")
}

/// 从 `GET /git/commits/<sha>` 响应中提取 tree SHA。
///
/// 响应形如 `{sha, tree: {sha: "...", type: "tree"}, parents: [...]}`。
fn parse_commit_tree_sha(body: &str) -> Result<String, ProviderError> {
    let json: serde_json::Value = serde_json::from_str(body).map_err(|e| ProviderError::Other {
        reason: format!("git_database: invalid commit json: {e}"),
    })?;
    extract_str(&json["tree"], "sha")
}

/// 从 `POST /git/trees` 响应中提取新 tree SHA。
fn parse_tree_sha(body: &str) -> Result<String, ProviderError> {
    let json: serde_json::Value = serde_json::from_str(body).map_err(|e| ProviderError::Other {
        reason: format!("git_database: invalid trees json: {e}"),
    })?;
    extract_str(&json, "sha")
}

/// 从 `POST /git/commits` 响应中提取新 commit SHA。
fn parse_commit_sha(body: &str) -> Result<String, ProviderError> {
    let json: serde_json::Value = serde_json::from_str(body).map_err(|e| ProviderError::Other {
        reason: format!("git_database: invalid commit create json: {e}"),
    })?;
    extract_str(&json, "sha")
}

/// 从 `POST /git/blobs` 响应中提取 blob SHA。
fn parse_blob_sha(body: &str) -> Result<String, ProviderError> {
    let json: serde_json::Value = serde_json::from_str(body).map_err(|e| ProviderError::Other {
        reason: format!("git_database: invalid blob json: {e}"),
    })?;
    extract_str(&json, "sha")
}

/// 上传单个 Put 的内容为 blob，返回 blob SHA（tree entry 引用用）。
fn create_blob(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    content: &[u8],
) -> Result<String, ProviderError> {
    let resp = post_blob(transport, api_base, token, content)?;
    let body = String::from_utf8(resp.body).unwrap_or_default();
    if !(200..300).contains(&resp.status) {
        return Err(map_http_error("git_database post_blob", resp.status, body));
    }
    parse_blob_sha(&body)
}

/// 把一组 [`BatchMutation`] 转成 Git tree entries（JSON 数组）。
///
/// - Put（UTF-8 文本）：直接写入 tree entry 的 `content`（文件内容本身，
///   不是 base64），一次 Create a tree 请求可发布全部文本对象，避免逐文件
///   `POST /git/blobs` 在弱网下串行数千次；
/// - Put（非 UTF-8 二进制）：先经 `POST /git/blobs` 上传，entry 用 blob SHA，
///   避免二进制经 JSON 文本编码损坏；
/// - ReuseVersion：`{path, mode:"100644", type:"blob", sha:"<已有 blob sha>"}`；
/// - Delete：`{path, sha:null}`（GitHub 约定：sha=null 表示从 tree 移除）。
fn mutations_to_tree_entries(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    mutations: &[BatchMutation],
) -> Result<Vec<serde_json::Value>, ProviderError> {
    let mut entries = Vec::with_capacity(mutations.len());
    for m in mutations {
        match m {
            BatchMutation::Put { path, content } => {
                if let Ok(text) = std::str::from_utf8(content) {
                    entries.push(serde_json::json!({
                        "path": path,
                        "mode": "100644",
                        "type": "blob",
                        "content": text,
                    }));
                    continue;
                }
                let blob_sha = create_blob(transport, api_base, token, content)?;
                entries.push(serde_json::json!({
                    "path": path,
                    "mode": "100644",
                    "type": "blob",
                    "sha": blob_sha,
                }));
            }
            BatchMutation::ReuseVersion { path, version } => {
                entries.push(serde_json::json!({
                    "path": path,
                    "mode": "100644",
                    "type": "blob",
                    "sha": version.as_str(),
                }));
            }
            BatchMutation::Delete { path } => {
                entries.push(serde_json::json!({
                    "path": path,
                    "mode": "100644",
                    "type": "blob",
                    "sha": serde_json::Value::Null,
                }));
            }
            BatchMutation::DeleteIfMatch { path, .. } => {
                entries.push(serde_json::json!({
                    "path": path,
                    "mode": "100644",
                    "type": "blob",
                    "sha": serde_json::Value::Null,
                }));
            }
            BatchMutation::CheckObject { .. } | BatchMutation::CheckPrefix { .. } => {}
        }
    }
    Ok(entries)
}

/// 在 commit_batch 所基于的同一远端快照上校验条件 mutation。
///
/// 发布批次通常只有逐个对象的 `CheckObject`：按路径点查 Contents API 的 SHA，
/// 不再为一次发布下载整个仓库的递归 tree。只有 `CheckPrefix` 需要目录集合，
/// 才从固定提交的 base tree 沿前缀逐层定位后读取该子树。
/// 后续 ref 使用 force=false 更新；若校验后远端推进，ref 更新会失败。
fn validate_batch_preconditions(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    head_sha: &str,
    base_tree_sha: &str,
    mutations: &[BatchMutation],
) -> Result<(), ProviderError> {
    if !mutations.iter().any(|mutation| {
        matches!(
            mutation,
            BatchMutation::DeleteIfMatch { .. }
                | BatchMutation::CheckObject { .. }
                | BatchMutation::CheckPrefix { .. }
        )
    }) {
        return Ok(());
    }

    let mut checked_versions: HashMap<String, Option<String>> = HashMap::new();
    for mutation in mutations {
        match mutation {
            BatchMutation::DeleteIfMatch { path, version } => {
                let current = content_version_at(
                    transport,
                    api_base,
                    token,
                    head_sha,
                    path,
                    &mut checked_versions,
                )?;
                if current.as_deref() != Some(version.as_str()) {
                    return Err(ProviderError::PreconditionFailed {
                        path: path.clone(),
                        reason: format!(
                            "version mismatch: expected={version}, current={:?}",
                            current.as_deref()
                        ),
                    });
                }
            }
            BatchMutation::CheckObject {
                path,
                expected_version,
            } => {
                let current = content_version_at(
                    transport,
                    api_base,
                    token,
                    head_sha,
                    path,
                    &mut checked_versions,
                )?;
                if current.as_deref() != expected_version.as_ref().map(|version| version.as_str()) {
                    return Err(ProviderError::PreconditionFailed {
                        path: path.clone(),
                        reason: format!(
                            "object version mismatch: expected={expected_version:?}, current={:?}",
                            current.as_deref()
                        ),
                    });
                }
            }
            BatchMutation::CheckPrefix {
                prefix,
                expected_entries,
            } => {
                let versions =
                    prefix_blob_versions(transport, api_base, token, base_tree_sha, prefix)?;
                let mut current_entries: Vec<(String, String)> = versions.into_iter().collect();
                current_entries.sort_by(|a, b| a.0.cmp(&b.0));
                let mut expected: Vec<(String, String)> = expected_entries
                    .iter()
                    .map(|entry| (entry.path.clone(), entry.version.0.clone()))
                    .collect();
                expected.sort_by(|a, b| a.0.cmp(&b.0));
                if current_entries != expected {
                    return Err(ProviderError::PreconditionFailed {
                        path: prefix.clone(),
                        reason: "directory object set or version changed".to_string(),
                    });
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn content_version_at(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    reference: &str,
    path: &str,
    cache: &mut HashMap<String, Option<String>>,
) -> Result<Option<String>, ProviderError> {
    if let Some(version) = cache.get(path) {
        return Ok(version.clone());
    }
    let version = get_content_sha(transport, api_base, token, reference, path)?;
    cache.insert(path.to_string(), version.clone());
    Ok(version)
}

fn prefix_blob_versions(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    base_tree_sha: &str,
    prefix: &str,
) -> Result<HashMap<String, String>, ProviderError> {
    let prefix = prefix.trim_matches('/');
    let mut tree_sha = base_tree_sha.to_string();
    if !prefix.is_empty() {
        for segment in prefix.split('/') {
            let response = get_tree(transport, api_base, token, &tree_sha, false)?;
            if response.status == 404 {
                return Ok(HashMap::new());
            }
            let body = String::from_utf8(response.body).unwrap_or_default();
            if !(200..300).contains(&response.status) {
                return Err(map_http_error(
                    "git_database get tree for batch preconditions",
                    response.status,
                    body,
                ));
            }
            let (entries, truncated) = parse_tree_response(&body, "batch precondition prefix")?;
            if truncated {
                return Err(ProviderError::PreconditionFailed {
                    path: prefix.to_string(),
                    reason: "tree was truncated; cannot verify batch preconditions".to_string(),
                });
            }
            let Some(next) = entries
                .into_iter()
                .find(|entry| entry.path == segment && entry.entry_type == "tree")
            else {
                return Ok(HashMap::new());
            };
            tree_sha = next.sha;
        }
    }

    let response = get_tree(transport, api_base, token, &tree_sha, true)?;
    if response.status == 404 {
        return Ok(HashMap::new());
    }
    let body = String::from_utf8(response.body).unwrap_or_default();
    if !(200..300).contains(&response.status) {
        return Err(map_http_error(
            "git_database get tree for batch preconditions",
            response.status,
            body,
        ));
    }
    let (entries, truncated) = parse_tree_response(&body, "batch precondition subtree")?;
    if truncated {
        return Err(ProviderError::PreconditionFailed {
            path: prefix.to_string(),
            reason: "recursive tree was truncated; cannot verify batch preconditions".to_string(),
        });
    }
    Ok(entries
        .into_iter()
        .filter(|entry| entry.entry_type == "blob")
        .map(|entry| (entry.path, entry.sha))
        .collect())
}

/// 执行 Git Database API 原子批量提交。
///
/// 调用方为 `GitHubProvider::commit_batch`，传入已构造好的 mutations 和 commit message。
/// 任一步 HTTP 错误向上返回 `ProviderError`；ref PATCH 返回 409/422 时映射成
/// `PreconditionFailed`，让 LWW/CAS 重试。
///
/// 成功返回 [`BatchCommitResult`]，`revision` 为新 commit SHA，`touched_paths`
/// 为本次 batch 实际生效的路径（来自 mutations 的 path）。
pub(crate) fn commit_batch_via_git_database(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    branch: &str,
    mutations: &[BatchMutation],
    message: &str,
) -> Result<BatchCommitResult, ProviderError> {
    commit_batch_via_git_database_at(transport, api_base, token, branch, None, mutations, message)
}

fn unchanged_revision(head: String) -> BatchCommitResult {
    BatchCommitResult {
        revision: RemoteVersion(head),
        touched_paths: Vec::new(),
        path_versions: std::collections::BTreeMap::new(),
    }
}

/// 带远端基线校验的 Git Database 提交。
///
/// `expected_head` 是整轮规划使用的 branch HEAD。提交前重新 GET ref 后必须
/// 仍等于该值；否则其他设备已更新远端，旧 LWW 结果不能提交到新 base。
pub(crate) fn commit_batch_via_git_database_at(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    branch: &str,
    expected_head: Option<&str>,
    mutations: &[BatchMutation],
    message: &str,
) -> Result<BatchCommitResult, ProviderError> {
    // 1. GET /git/ref/heads/<branch> → head commit SHA
    let ref_resp = get_ref(transport, api_base, token, branch)?;
    let ref_body = String::from_utf8(ref_resp.body).unwrap_or_default();
    if !(200..300).contains(&ref_resp.status) {
        return Err(map_http_error(
            "git_database get_ref",
            ref_resp.status,
            ref_body,
        ));
    }
    let head_sha = parse_ref_head_sha(&ref_body)?;
    if let Some(expected_head) = expected_head {
        if expected_head != head_sha {
            return Err(ProviderError::PreconditionFailed {
                path: format!("refs/heads/{branch}"),
                reason: "remote branch head changed since the sync plan was built".to_string(),
            });
        }
    }

    if mutations.is_empty() {
        return Ok(unchanged_revision(head_sha));
    }

    // 2. GET /git/commits/<head_sha> → tree SHA
    let commit_resp = get_commit(transport, api_base, token, &head_sha)?;
    let commit_body = String::from_utf8(commit_resp.body).unwrap_or_default();
    if !(200..300).contains(&commit_resp.status) {
        return Err(map_http_error(
            "git_database get_commit",
            commit_resp.status,
            commit_body,
        ));
    }
    let base_tree_sha = parse_commit_tree_sha(&commit_body)?;

    validate_batch_preconditions(
        transport,
        api_base,
        token,
        &head_sha,
        &base_tree_sha,
        mutations,
    )?;

    // 3. UTF-8 Put 直接内联到 tree entry；二进制 Put 才先 POST /git/blobs。
    let tree_entries = mutations_to_tree_entries(transport, api_base, token, mutations)?;

    // A check-only batch has already validated the remote snapshot. Do not
    // send a write request merely to rediscover that nothing changed.
    if tree_entries.is_empty() {
        return Ok(unchanged_revision(head_sha));
    }

    // 4. POST /git/trees（base_tree + tree entries）→ 新 tree SHA
    let trees_resp = post_trees(transport, api_base, token, &base_tree_sha, &tree_entries)?;
    let trees_body = String::from_utf8(trees_resp.body).unwrap_or_default();
    if !(200..300).contains(&trees_resp.status) {
        return Err(map_http_error(
            "git_database post_trees",
            trees_resp.status,
            trees_body,
        ));
    }
    let new_tree_sha = parse_tree_sha(&trees_body)?;

    // No-change rounds must not create an empty commit or PATCH the ref.  The
    // GitHub tree API returns the same SHA when the complete tree is unchanged.
    if new_tree_sha == base_tree_sha {
        return Ok(unchanged_revision(head_sha));
    }

    // 5. POST /git/commits（parent=head, tree=新 tree）→ 新 commit SHA
    let new_commit_resp = post_commit(
        transport,
        api_base,
        token,
        message,
        &new_tree_sha,
        &head_sha,
    )?;
    let new_commit_body = String::from_utf8(new_commit_resp.body).unwrap_or_default();
    if !(200..300).contains(&new_commit_resp.status) {
        return Err(map_http_error(
            "git_database post_commit",
            new_commit_resp.status,
            new_commit_body,
        ));
    }
    let new_commit_sha = parse_commit_sha(&new_commit_body)?;

    // 6. PATCH /git/refs/heads/<branch>（sha=新 commit, force=false）
    let patch_resp = patch_ref(transport, api_base, token, branch, &new_commit_sha)?;
    let patch_body = String::from_utf8(patch_resp.body).unwrap_or_default();
    if !(200..300).contains(&patch_resp.status) {
        // 409/422 → PreconditionFailed（ref 已被别人推进，回到 LWW/CAS 重试）。
        // GitHub "Update a reference" 对非 fast-forward 更新返回 409 或 422
        // （<https://docs.github.com/en/rest/git/refs>），两者都按乐观并发冲突处理；
        // `force=false` 保证绝不覆盖别人刚提交的 head。
        if matches!(patch_resp.status, 409 | 422) {
            return Err(ProviderError::PreconditionFailed {
                path: format!("refs/heads/{branch}"),
                reason: format!(
                    "git_database patch_ref {}: remote ref moved; {}",
                    patch_resp.status,
                    patch_body.chars().take(200).collect::<String>()
                ),
            });
        }
        return Err(map_http_error(
            "git_database patch_ref",
            patch_resp.status,
            patch_body,
        ));
    }

    let touched_paths = mutations
        .iter()
        .filter(|mutation| {
            !matches!(
                mutation,
                BatchMutation::CheckObject { .. } | BatchMutation::CheckPrefix { .. }
            )
        })
        .map(|mutation| mutation.path().to_string())
        .collect();
    // 成功发布的树使用服务器返回的 Put blob OID 或现有复用 OID，原样放入回执。
    // 删除没有 blob（sha:null），纯校验未进入树请求，不产生版本回执。
    let path_versions: BTreeMap<_, _> = tree_entries
        .iter()
        .filter_map(|entry| {
            Some((
                entry["path"].as_str()?.to_string(),
                RemoteVersion::new(entry["sha"].as_str()?),
            ))
        })
        .collect();
    Ok(BatchCommitResult {
        revision: RemoteVersion(new_commit_sha),
        touched_paths,
        path_versions,
    })
}

#[cfg(test)]
mod tests;
