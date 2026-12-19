//! GitHub REST 客户端 — 迁移自 `github_api_client.rs`，返回 [`ProviderError`]。
//!
//! 本模块是 GitHub API 交互的最底层，负责：
//! - HTTP 请求构造和响应解析
//! - HTTP 状态码到 [`ProviderError`] 的映射（`super::error::map_http_error`）
//! - 单次 PUT/DELETE 原语（`put_content_serial` / `delete_content_once`）
//!
//! 与旧 `github_api_client.rs` 的区别：返回 `ProviderError` 而非 `crate::Error`，
//! 让通用层不依赖 GitHub 特定错误名。调用方通过 `From<ProviderError> for crate::Error` 转换。
//!
//! SHA 冲突不再在此层自动刷新重试：Provider 层根据 [`WritePrecondition`] / [`DeletePrecondition`]
//! 语义决定是否在调用前读取远端 SHA（仅 `Unconditional` 分支会读），`IfMatch` 严格使用调用方
//! 给定版本，409 直接上报 `PreconditionFailed`，由 LWW engine 按乐观并发语义处理。

use base64::Engine;
use std::sync::Arc;
use writer_platform_api::{HttpRequest, HttpResponse, SyncTransport, TransportError};

use super::error::map_http_error;
use crate::sync::hash::GitObjectFormat;
use crate::sync::provider::error::ProviderError;
use crate::sync::provider::ProviderNetworkAccounting;

/// GitHub HTTP transport wrapper. It accounts only body payload bytes handed to/from the
/// platform transport; headers and bytes from failed calls are not observable here.
pub(crate) struct CountingTransport {
    inner: Arc<dyn SyncTransport>,
    accounting: Arc<ProviderNetworkAccounting>,
}

impl CountingTransport {
    pub(crate) fn new(
        inner: Arc<dyn SyncTransport>,
        accounting: Arc<ProviderNetworkAccounting>,
    ) -> Self {
        Self { inner, accounting }
    }
}

impl SyncTransport for CountingTransport {
    fn execute(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
        let request_body_bytes = request.body.as_ref().map_or(0, Vec::len);
        self.accounting.record_request(request_body_bytes);
        let started = std::time::Instant::now();
        let response = self.inner.execute(request);
        let elapsed = started.elapsed();
        self.accounting.record_http_execute(elapsed);
        let response = response.inspect_err(|error| {
            log::warn!(
                "sync.github_transport_error: category={} duration_ms={}",
                diagnostic_transport_category(&error.category),
                elapsed.as_millis()
            );
        })?;
        self.accounting.record_bytes_received(response.body.len());
        Ok(response)
    }
}

// 平台传输返回的分类是字符串。只有稳定枚举可进入日志，不记录原始错误链。
fn diagnostic_transport_category(category: &str) -> &str {
    match category {
        "dns_failed"
        | "connect_failed"
        | "connect_refused"
        | "connect_reset"
        | "connect_aborted"
        | "connect_permission_denied"
        | "network_unreachable"
        | "host_unreachable"
        | "timeout"
        | "response_read"
        | "network" => category,
        _ => "unknown",
    }
}

#[cfg(test)]
#[test]
fn github_transport_diagnostics_accept_only_known_categories() {
    assert_eq!(
        diagnostic_transport_category("connect_refused"),
        "connect_refused"
    );
    assert_eq!(diagnostic_transport_category("dns_failed"), "dns_failed");
    assert_eq!(
        diagnostic_transport_category("Bearer private-token"),
        "unknown"
    );
}

fn transport_err_to_provider(e: TransportError) -> ProviderError {
    ProviderError::Network {
        reason: format!("{}: {}", e.category, e.message),
    }
}

pub(crate) fn execute_get(
    transport: &dyn SyncTransport,
    url: &str,
    token: &str,
) -> Result<HttpResponse, ProviderError> {
    execute_get_with_accept(transport, url, token, "application/vnd.github+json")
}

fn execute_get_with_accept(
    transport: &dyn SyncTransport,
    url: &str,
    token: &str,
    accept: &str,
) -> Result<HttpResponse, ProviderError> {
    let request = HttpRequest {
        method: "GET".to_string(),
        url: url.to_string(),
        headers: vec![
            ("Authorization".to_string(), format!("Bearer {}", token)),
            ("User-Agent".to_string(), "WriterApp/1.0".to_string()),
            ("Accept".to_string(), accept.to_string()),
        ],
        body: None,
    };
    transport
        .execute(request)
        .map_err(transport_err_to_provider)
}

pub(crate) fn execute_json(
    transport: &dyn SyncTransport,
    method: &str,
    url: &str,
    token: &str,
    payload: &serde_json::Value,
) -> Result<HttpResponse, ProviderError> {
    let body_bytes = serde_json::to_vec(payload).map_err(|e| ProviderError::Other {
        reason: format!("json serialize: {}", e),
    })?;
    let request = HttpRequest {
        method: method.to_string(),
        url: url.to_string(),
        headers: vec![
            ("Authorization".to_string(), format!("Bearer {}", token)),
            ("User-Agent".to_string(), "WriterApp/1.0".to_string()),
            (
                "Accept".to_string(),
                "application/vnd.github+json".to_string(),
            ),
            ("Content-Type".to_string(), "application/json".to_string()),
        ],
        body: Some(body_bytes),
    };
    transport
        .execute(request)
        .map_err(transport_err_to_provider)
}

fn is_success_status(status: u16) -> bool {
    (200..300).contains(&status)
}

/// GitHub 文件内容：字节 + 可选 SHA（blob hash）。
pub(crate) type GitHubContent = Option<(Vec<u8>, Option<String>)>;

/// 获取远程文件内容和 SHA。
///
/// 返回 `Some((bytes, sha))` 表示文件存在，`None` 表示 404（文件不存在，非错误）。
#[allow(clippy::too_many_lines)]
pub(crate) fn get_content(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    branch: &str,
    path: &str,
) -> Result<GitHubContent, ProviderError> {
    let url = format!("{}/contents/{}?ref={}", api_base, path, branch);
    let Some(json) = get_content_object(transport, &url, token, path)? else {
        return Ok(None);
    };
    let sha = json["sha"].as_str().map(str::to_owned);
    let bytes = match json["encoding"].as_str() {
        // GitHub omits inline content for files over 1 MB. Request the bytes
        // from the same API URL and pinned revision, never a download_url from
        // the response (which could be on a different host or ref).
        Some("none") => {
            let raw =
                execute_get_with_accept(transport, &url, token, "application/vnd.github.raw+json")?;
            if raw.status != 200 {
                return Err(map_http_error(
                    &format!("get raw contents {path}"),
                    raw.status,
                    String::from_utf8_lossy(&raw.body).into_owned(),
                ));
            }
            raw.body
        }
        Some("base64") | None => {
            let content = json["content"]
                .as_str()
                .ok_or_else(|| ProviderError::Other {
                    reason: format!("contents response missing file bytes for {path}"),
                })?;
            base64::engine::general_purpose::STANDARD
                .decode(content.replace('\n', "").as_bytes())
                .map_err(|e| ProviderError::Other {
                    reason: format!("invalid base64 for {path}: {e}"),
                })?
        }
        Some(encoding) => {
            return Err(ProviderError::Other {
                reason: format!("unsupported contents encoding for {path}: {encoding}"),
            })
        }
    };
    if let Some(size) = json["size"].as_u64() {
        if bytes.len() as u64 != size {
            return Err(ProviderError::Other {
                reason: format!(
                    "contents size mismatch for {path}: expected {size}, received {}",
                    bytes.len()
                ),
            });
        }
    }
    Ok(Some((bytes, sha)))
}

fn get_content_object(
    transport: &dyn SyncTransport,
    url: &str,
    token: &str,
    path: &str,
) -> Result<Option<serde_json::Value>, ProviderError> {
    let resp =
        execute_get_with_accept(transport, url, token, "application/vnd.github.object+json")?;
    if resp.status == 404 {
        return Ok(None);
    }
    if !is_success_status(resp.status) {
        return Err(map_http_error(
            &format!("get contents {path}"),
            resp.status,
            String::from_utf8_lossy(&resp.body).into_owned(),
        ));
    }
    serde_json::from_slice(&resp.body)
        .map(Some)
        .map_err(|e| ProviderError::Other {
            reason: format!("invalid contents json for {path}: {e}"),
        })
}

/// 仅获取远程文件的 SHA，不下载内容。用于 DELETE 操作的前置查询。
pub(crate) fn get_content_sha(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    branch: &str,
    path: &str,
) -> Result<Option<String>, ProviderError> {
    let url = format!("{api_base}/contents/{path}?ref={branch}");
    Ok(get_content_object(transport, &url, token, path)?
        .and_then(|json| json["sha"].as_str().map(str::to_owned)))
}

/// 上传或更新远程文件（单次尝试）。
///
/// `sha = Some(...)` 时为更新已有文件，`sha = None` 时为创建新文件。
/// 返回 HTTP 状态码、响应体和新文件的 SHA（从响应中解析）。
///
/// GitHub PUT API 响应格式：
/// ```json
/// {
///   "content": { "sha": "new_blob_sha", ... },
///   "commit": { "sha": "commit_sha", ... }
/// }
/// ```
/// 新 SHA 从 `content.sha` 提取，用于避免写入后重新读取的竞态条件。
pub(crate) fn put_content_once(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    branch: &str,
    path: &str,
    content: &[u8],
    sha: Option<&str>,
) -> Result<(u16, String, Option<String>), ProviderError> {
    let url = format!("{}/contents/{}", api_base, path);
    let mut payload = serde_json::json!({
        "message": format!("WriterApp sync {}", path),
        "content": base64::engine::general_purpose::STANDARD.encode(content),
        "branch": branch,
    });
    if let Some(sha) = sha {
        payload["sha"] = serde_json::json!(sha);
    }
    let resp = execute_json(transport, "PUT", &url, token, &payload)?;
    let body = String::from_utf8(resp.body).unwrap_or_default();
    // 从响应中解析新 SHA，避免写入后重新读取的竞态条件
    let new_sha = if is_success_status(resp.status) {
        serde_json::from_str(&body)
            .ok()
            .and_then(|json: serde_json::Value| {
                json["content"]["sha"].as_str().map(|s| s.to_string())
            })
    } else {
        None
    };
    Ok((resp.status, body, new_sha))
}

/// 上传文件，返回原始 HTTP 状态码、响应体和新文件的 SHA。
///
/// 调用方根据状态码和 [`WritePrecondition`] 语义决定如何处理冲突（409）。
/// 新 SHA 从 PUT 响应中解析，避免写入后重新读取的竞态条件。
/// Provider 层不再在此处刷新 SHA 自动重试，由 LWW engine 按乐观并发语义处理。
pub(crate) fn put_content_serial(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    branch: &str,
    path: &str,
    content: &[u8],
    remote_sha: Option<String>,
) -> Result<(u16, String, Option<String>), ProviderError> {
    put_content_once(
        transport,
        api_base,
        token,
        branch,
        path,
        content,
        remote_sha.as_deref(),
    )
}

/// 删除远程文件（单次尝试）。需要提供文件的当前 SHA。
///
/// 返回 HTTP 状态码和响应体。404 视为成功（文件已不存在）。
///
/// SHA 的获取由 Provider 层（`GitHubProvider::delete`）按 [`DeletePrecondition`] 语义决定：
/// `IfMatch` 严格使用调用方给定版本，`Unconditional` 先读远端 SHA。
/// 本函数不做任何 SHA 刷新或重试。
pub(crate) fn delete_content_once(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    branch: &str,
    path: &str,
    sha: &str,
) -> Result<(u16, String), ProviderError> {
    let url = format!("{}/contents/{}", api_base, path);
    let payload = serde_json::json!({
        "message": format!("WriterApp delete {}", path),
        "sha": sha,
        "branch": branch,
    });
    let resp = execute_json(transport, "DELETE", &url, token, &payload)?;
    let body = String::from_utf8(resp.body).unwrap_or_default();
    Ok((resp.status, body))
}

/// 查询远端 Git tree，`recursive` 仅在调用方确实需要整棵子树时开启。
///
/// 404 由调用方处理（区分空仓库/分支不存在）。按目录读取的项目发现和
/// 前置校验应使用 `recursive = false` 或直接按路径点查，避免下载整仓树。
pub(crate) fn get_tree(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    treeish: &str,
    recursive: bool,
) -> Result<HttpResponse, ProviderError> {
    let recursive_suffix = if recursive { "?recursive=1" } else { "" };
    let url = format!("{}/git/trees/{}{}", api_base, treeish, recursive_suffix);
    execute_get(transport, &url, token)
}

/// 查询远端 Git tree（recursive），返回原始 HTTP 响应。
///
/// 供 `GitHubProvider::list` 解析 tree 结构。404 由调用方处理（区分空仓库/分支不存在）。
pub(crate) fn get_tree_recursive(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    branch: &str,
) -> Result<HttpResponse, ProviderError> {
    get_tree(transport, api_base, token, branch, true)
}

/// 解析 `/git/trees` 响应中的条目与截断标记。
pub(crate) fn parse_tree_response(
    body: &str,
    context: &str,
) -> Result<(Vec<TreeEntry>, bool), ProviderError> {
    let json: serde_json::Value =
        serde_json::from_str(body).map_err(|error| ProviderError::Other {
            reason: format!("invalid tree JSON for {context}: {error}"),
        })?;
    let items = json["tree"]
        .as_array()
        .ok_or_else(|| ProviderError::Other {
            reason: format!("tree response missing 'tree' array for {context}"),
        })?;
    let truncated = json["truncated"].as_bool() == Some(true);
    let mut entries = Vec::with_capacity(items.len());
    for item in items {
        let (Some(path), Some(entry_type), Some(sha)) = (
            item["path"].as_str(),
            item["type"].as_str(),
            item["sha"].as_str(),
        ) else {
            return Err(ProviderError::Other {
                reason: format!("tree response contains an incomplete entry for {context}"),
            });
        };
        entries.push(TreeEntry {
            path: path.to_string(),
            entry_type: entry_type.to_string(),
            sha: sha.to_string(),
        });
    }
    Ok((entries, truncated))
}

/// Git tree 响应中的单个条目。
#[derive(Clone)]
pub(crate) struct TreeEntry {
    pub path: String,
    pub entry_type: String,
    pub sha: String,
}

/// 查询远端 ref 是否存在（用于 list 的 404 诊断：区分空仓库 vs 分支不存在）。
pub(crate) fn get_ref(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    branch: &str,
) -> Result<HttpResponse, ProviderError> {
    let url = format!("{}/git/ref/heads/{}", api_base, branch);
    execute_get(transport, &url, token)
}

/// 查询分支当前指向的 commit SHA，不读取 tree 或文件正文。
///
/// 404 表示该分支当前不存在；其他非成功状态是查询错误，不能被当作未变化。
pub(crate) fn get_ref_revision(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    branch: &str,
) -> Result<Option<String>, ProviderError> {
    let response = get_ref(transport, api_base, token, branch)?;
    if response.status == 404 {
        return Ok(None);
    }
    if !(200..300).contains(&response.status) {
        return Err(map_http_error(
            "get ref",
            response.status,
            String::from_utf8(response.body).unwrap_or_default(),
        ));
    }

    let json: serde_json::Value =
        serde_json::from_slice(&response.body).map_err(|error| ProviderError::Other {
            reason: format!("invalid ref json: {error}"),
        })?;
    json["object"]["sha"]
        .as_str()
        .map(str::to_string)
        .map(Some)
        .ok_or_else(|| ProviderError::Other {
            reason: "ref response missing object SHA".to_string(),
        })
}

/// GitHub compare API 单次返回的文件上限；达到上限即视为不完整。
const COMPARE_FILES_LIMIT: usize = 300;

/// 比较两个提交之间变化的文件路径（Issue #1065 复审 #5）。
///
/// GitHub 的三点比较列出的是 merge base 到 `head` 的变化。只有响应中
/// 的 merge base 就是请求的 `base` 时，路径才可用作两个提交之间的差异；
/// 否则返回 `Ok(None)`，由调用方重新读取远端。
pub(crate) fn compare_changed_paths(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    base: &str,
    head: &str,
) -> Result<Option<Vec<String>>, ProviderError> {
    let url = format!("{api_base}/compare/{base}...{head}");
    let response = execute_get(transport, &url, token)?;
    if response.status == 404 || response.status == 422 {
        // 422: base 是孤立提交或没有共同祖先，无法给出可靠差异。
        return Ok(None);
    }
    if !(200..300).contains(&response.status) {
        return Err(map_http_error(
            "compare commits",
            response.status,
            String::from_utf8(response.body).unwrap_or_default(),
        ));
    }
    let json: serde_json::Value =
        serde_json::from_slice(&response.body).map_err(|error| ProviderError::Other {
            reason: format!("invalid compare json: {error}"),
        })?;
    if !json["merge_base_commit"]["sha"]
        .as_str()
        .is_some_and(|sha| sha.eq_ignore_ascii_case(base))
    {
        // 只有 base 本身是共同祖先时，files 才是 base..head 的直接差异。
        // 回退、分叉或拿不到共同祖先时，缓存失效与增量目标选择都退回完整扫描。
        return Ok(None);
    }
    let Some(files) = json["files"].as_array() else {
        // 没有 files 数组（纯 fast-forward 但无文件差异时也可能缺省）：不可靠。
        return Ok(None);
    };
    // GitHub compare 单次最多返回 300 个文件，达到上限时不能确认数组完整。
    if files.len() >= COMPARE_FILES_LIMIT {
        log::info!(
            "[sync] GitHub compare returned {COMPARE_FILES_LIMIT}+ files; falling back to full scan"
        );
        return Ok(None);
    }
    let mut paths: Vec<String> = Vec::new();
    for file in files {
        if let Some(name) = file["filename"].as_str() {
            paths.push(name.to_string());
        }
        // rename 会有旧路径消失 + 新路径出现，两个路径都受影响。
        if let Some(previous) = file["previous_filename"].as_str() {
            paths.push(previous.to_string());
        }
        if file["filename"].as_str().is_none() {
            // 缺字段说明响应被裁剪，不能作为完整差异。
            return Ok(None);
        }
    }
    paths.sort();
    paths.dedup();
    Ok(Some(paths))
}

/// 读取提交对象的 root tree SHA。提交不存在/不可达时返回 `None`。
pub(crate) fn get_commit_tree_sha(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    commit_sha: &str,
) -> Result<Option<String>, ProviderError> {
    let response = get_commit(transport, api_base, token, commit_sha)?;
    if matches!(response.status, 404 | 422) {
        return Ok(None);
    }
    if !(200..300).contains(&response.status) {
        return Err(map_http_error(
            "get commit",
            response.status,
            String::from_utf8(response.body).unwrap_or_default(),
        ));
    }
    let json: serde_json::Value =
        serde_json::from_slice(&response.body).map_err(|error| ProviderError::Other {
            reason: format!("invalid commit json: {error}"),
        })?;
    json["tree"]["sha"]
        .as_str()
        .map(str::to_string)
        .map(Some)
        .ok_or_else(|| ProviderError::Other {
            reason: "commit response missing tree SHA".to_string(),
        })
}

/// 读取一个目录 tree 的直接子项（非递归）；404/422 或截断时返回 `None`。
fn read_directory_entries(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    tree_sha: &str,
) -> Result<Option<Vec<TreeEntry>>, ProviderError> {
    let response = get_tree(transport, api_base, token, tree_sha, false)?;
    if matches!(response.status, 404 | 422) {
        return Ok(None);
    }
    if !(200..300).contains(&response.status) {
        return Err(map_http_error(
            "get directory tree diff",
            response.status,
            String::from_utf8(response.body).unwrap_or_default(),
        ));
    }
    let body = String::from_utf8(response.body).unwrap_or_default();
    let (entries, truncated) = parse_tree_response(&body, "directory tree diff")?;
    if truncated {
        return Ok(None);
    }
    Ok(Some(entries))
}

/// 用 Git Database tree API 逐目录比较 base..head 的完整变更路径集合。
///
/// 只递归内容 SHA 不同的子树；相同子树不展开，大小不设上限，也不依赖
/// recursive tree 的 10 万条目 / 7MB 截断上限。只有提交或目录树不可读时
/// 返回 `None`，由调用方退回完整扫描。
pub(crate) fn changed_paths_between_trees(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    base: &str,
    head: &str,
) -> Result<Option<Vec<String>>, ProviderError> {
    let Some(base_tree) = get_commit_tree_sha(transport, api_base, token, base)? else {
        return Ok(None);
    };
    let Some(head_tree) = get_commit_tree_sha(transport, api_base, token, head)? else {
        return Ok(None);
    };
    let mut pending: Vec<(String, Option<String>, Option<String>)> =
        vec![(String::new(), Some(base_tree), Some(head_tree))];
    let mut paths: Vec<String> = Vec::new();
    while let Some((prefix, base_sha, head_sha)) = pending.pop() {
        if base_sha == head_sha {
            continue;
        }
        let Some(base_entries) = (match &base_sha {
            Some(sha) => read_directory_entries(transport, api_base, token, sha)?,
            None => Some(Vec::new()),
        }) else {
            return Ok(None);
        };
        let Some(head_entries) = (match &head_sha {
            Some(sha) => read_directory_entries(transport, api_base, token, sha)?,
            None => Some(Vec::new()),
        }) else {
            return Ok(None);
        };
        let mut base_map: std::collections::HashMap<String, TreeEntry> = base_entries
            .into_iter()
            .map(|entry| (entry.path.clone(), entry))
            .collect();
        let mut head_map: std::collections::HashMap<String, TreeEntry> = head_entries
            .into_iter()
            .map(|entry| (entry.path.clone(), entry))
            .collect();
        let names: std::collections::BTreeSet<String> = base_map
            .keys()
            .chain(head_map.keys())
            .cloned()
            .collect();
        for name in names {
            let full = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            let base_entry = base_map.remove(&name);
            let head_entry = head_map.remove(&name);
            match (base_entry, head_entry) {
                (Some(base_entry), Some(head_entry))
                    if base_entry.entry_type == head_entry.entry_type
                        && base_entry.sha == head_entry.sha => {}
                (Some(base_entry), Some(head_entry)) => {
                    if base_entry.entry_type == "tree" && head_entry.entry_type == "tree" {
                        pending.push((full, Some(base_entry.sha), Some(head_entry.sha)));
                        continue;
                    }
                    if base_entry.entry_type == "tree" {
                        pending.push((full.clone(), Some(base_entry.sha), None));
                    } else {
                        paths.push(full.clone());
                    }
                    if head_entry.entry_type == "tree" {
                        pending.push((full, None, Some(head_entry.sha)));
                    } else if base_entry.entry_type == "tree" {
                        paths.push(full);
                    }
                }
                (Some(base_entry), None) => {
                    if base_entry.entry_type == "tree" {
                        pending.push((full, Some(base_entry.sha), None));
                    } else {
                        paths.push(full);
                    }
                }
                (None, Some(head_entry)) => {
                    if head_entry.entry_type == "tree" {
                        pending.push((full, None, Some(head_entry.sha)));
                    } else {
                        paths.push(full);
                    }
                }
                (None, None) => {}
            }
        }
    }
    paths.sort();
    paths.dedup();
    Ok(Some(paths))
}

/// 查询仓库根（用于 list 的 404 诊断：区分仓库不存在 vs 权限不足）。
pub(crate) fn get_repo(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
) -> Result<HttpResponse, ProviderError> {
    // api_base 形如 https://api.github.com/repos/owner/repo，repo 根即 api_base 本身。
    execute_get(transport, api_base, token)
}

/// 读取仓库存储格式；兼容未提供该接口、但仓库本身可访问的 GitHub Enterprise。
/// 不依据分支是否已经存在或已有对象 ID 的长度来猜测格式。
pub(crate) fn get_repo_object_format(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
) -> Result<Option<GitObjectFormat>, ProviderError> {
    let response = execute_get(transport, &format!("{api_base}/hash-algorithm"), token)?;
    if response.status == 404 {
        // 404 也可能是仓库不可访问。只有元数据接口成功才允许回退；此时继续
        // 透传对象 ID，不按猜测的算法生成 blob OID。
        let repo = get_repo(transport, api_base, token)?;
        if is_success_status(repo.status) {
            return Ok(None);
        }
        return Err(map_http_error(
            "get repo",
            repo.status,
            String::from_utf8_lossy(&repo.body).into_owned(),
        ));
    }
    if !is_success_status(response.status) {
        return Err(map_http_error(
            "get repository hash algorithm",
            response.status,
            String::from_utf8_lossy(&response.body).into_owned(),
        ));
    }
    let json: serde_json::Value =
        serde_json::from_slice(&response.body).map_err(|error| ProviderError::Other {
            reason: format!("invalid repository hash algorithm JSON: {error}"),
        })?;
    match json["hash_algorithm"].as_str() {
        Some("sha1") => Ok(Some(GitObjectFormat::Sha1)),
        Some("sha256") => Ok(Some(GitObjectFormat::Sha256)),
        Some(_) => Err(ProviderError::Other {
            reason: "unsupported GitHub repository hash algorithm".to_string(),
        }),
        None => Err(ProviderError::Other {
            reason: "repository metadata missing hash_algorithm".to_string(),
        }),
    }
}

// ── Git Database API（Issue #761）──
//
// 以下函数实现 Git Database API 的原子批量提交流程：
//   1. get_ref → 拿到 head commit SHA
//   2. get_commit → 拿到 tree SHA
//   3. post_blob（每个 Put 一次）→ 拿到文件内容的 blob SHA
//   4. post_trees（base_tree + tree entries，全部用 sha 引用）→ 新 tree SHA
//   5. post_commit（parent=head, tree=新 tree）→ 新 commit SHA
//   6. patch_ref（sha=新 commit, force=false）→ 更新 branch ref
//
// 任一步失败向上返回 ProviderError；ref 更新失败（409/422）由调用方映射成
// PreconditionFailed 回到 LWW/CAS 重试，不允许 force 覆盖别人刚提交的 head。

/// 查询 branch ref，返回原始 HTTP 响应（body 为 JSON：`{object: {sha: "..."}}`）。
///
/// 已由 `get_ref` 提供，这里仅文档化其在 batch 流程中的角色（第 1 步）。
///
/// 查询 commit 对象，返回原始 HTTP 响应。
///
/// body 为 JSON：`{sha, tree: {sha}, parents: [{sha}, ...], ...}`。
/// 调用方从 `tree.sha` 提取当前 tree SHA 作为 POST /git/trees 的 base_tree。
pub(crate) fn get_commit(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    commit_sha: &str,
) -> Result<HttpResponse, ProviderError> {
    let url = format!("{}/git/commits/{}", api_base, commit_sha);
    execute_get(transport, &url, token)
}

/// 创建 blob（`POST /git/blobs`），返回原始 HTTP 响应。
///
/// body 为 JSON：`{sha, url}`。调用方从 `sha` 提取 blob SHA，用于 tree entry。
///
/// `content` 是原始文件字节；本函数按 GitHub "Create a blob" 契约编码成
/// `{"content":"<base64>","encoding":"base64"}`。
/// Create a tree 的 `tree[].content` 是文件内容本身而不是 base64，
/// 因此 Put 必须先经本函数上传再在 tree entry 里用 `sha` 引用。
pub(crate) fn post_blob(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    content: &[u8],
) -> Result<HttpResponse, ProviderError> {
    let url = format!("{}/git/blobs", api_base);
    let payload = serde_json::json!({
        "content": base64::engine::general_purpose::STANDARD.encode(content),
        "encoding": "base64",
    });
    execute_json(transport, "POST", &url, token, &payload)
}

/// 创建 tree（可带 base_tree 增量修改），返回原始 HTTP 响应。
///
/// body 为 JSON：`{sha, tree: [...], ...}`。调用方从 `sha` 提取新 tree SHA。
///
/// `base_tree` 为父 tree SHA（来自 GET /git/commits/<head> 的 `tree.sha`），
/// `tree_entries` 为 JSON 数组，每个元素形如：
/// - Put：`{path, mode:"100644", type:"blob", sha:"<post_blob 返回的 blob sha>"}`
/// - ReuseVersion：`{path, mode:"100644", type:"blob", sha:"<已有 blob sha>"}`
/// - Delete：`{path, sha:null}`（从 tree 中移除）
///
/// 所有 entry 统一用 `sha` 引用 blob；tree 接口的 `content` 字段是文件内容本身
/// （不是 base64），直接塞 base64 文本会把真实文件写坏。
pub(crate) fn post_trees(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    base_tree: &str,
    tree_entries: &[serde_json::Value],
) -> Result<HttpResponse, ProviderError> {
    let url = format!("{}/git/trees", api_base);
    let payload = serde_json::json!({
        "base_tree": base_tree,
        "tree": tree_entries,
    });
    execute_json(transport, "POST", &url, token, &payload)
}

/// 创建 commit，返回原始 HTTP 响应。
///
/// body 为 JSON：`{sha, tree: {sha}, parents: [{sha}, ...], ...}`。
/// 调用方从 `sha` 提取新 commit SHA。
pub(crate) fn post_commit(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    message: &str,
    tree_sha: &str,
    parent_sha: &str,
) -> Result<HttpResponse, ProviderError> {
    let url = format!("{}/git/commits", api_base);
    let payload = serde_json::json!({
        "message": message,
        "tree": tree_sha,
        "parents": [parent_sha],
    });
    execute_json(transport, "POST", &url, token, &payload)
}

/// 更新 branch ref，返回原始 HTTP 响应。
///
/// `force=false` 保证不覆盖别人刚提交的 head；ref 更新失败（409）由调用方
/// 映射成 `ProviderError::PreconditionFailed`。
pub(crate) fn patch_ref(
    transport: &dyn SyncTransport,
    api_base: &str,
    token: &str,
    branch: &str,
    new_commit_sha: &str,
) -> Result<HttpResponse, ProviderError> {
    let url = format!("{}/git/refs/heads/{}", api_base, branch);
    let payload = serde_json::json!({
        "sha": new_commit_sha,
        "force": false,
    });
    execute_json(transport, "PATCH", &url, token, &payload)
}
