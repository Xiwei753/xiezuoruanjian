//! 同步 Provider 模块
//!
//! 本模块包含所有同步后端的实现：
//! - `model.rs` / `capabilities.rs` / `error.rs` / `memory.rs` - provider-neutral 契约层
//! - `github/` - GitHub API Provider 实现
//!
//! ## SyncProvider trait
//!
//! [`SyncProvider`] 是 provider-neutral 的远端同步契约，只描述远端对象的
//! list/read/write/delete 四个原语，不涉及 SyncConfig/SyncSecrets/SyncTransport。
//! LWW engine 通过此 trait 与具体后端解耦，GitHub/Memory 各自实现。

pub mod capabilities;
pub mod error;
pub mod git_https;
pub mod memory;
pub mod model;
pub mod round;
pub mod router;

pub use crate::sync::hash::GitObjectFormat;

#[cfg(feature = "github-api")]
pub mod github;

/// Provider 配置选择 — provider-neutral 的强类型枚举。
///
/// 每个 Provider 的持久化配置定义在各自模块，通过此枚举统一容纳。
/// 序列化使用 internally tagged enum（`#[serde(tag = "type")]`），
/// 线格式示例：`{"type":"github","remote_url":"...","branch":"main",...}`。
///
/// 新增 Provider 时在此枚举追加变体，无需改动 `SyncConfig`/`SyncConfigDto` 通用字段。
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProviderConfig {
    #[cfg(feature = "github-api")]
    #[serde(rename = "github")]
    GitHub(github::config::GitHubProviderConfig),
    #[serde(rename = "git_https")]
    GitHttps(git_https::GitHttpsProviderConfig),
}

/// Provider 密钥选择 — provider-neutral 的强类型枚举。
///
/// 敏感凭证不进 `ProviderConfig`（持久化到 config.json 不安全），
/// 由 `SyncSecrets.provider_secrets` 携带，构造 Provider 时注入。
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProviderSecrets {
    /// 通用 Git HTTPS 密码 / PAT / API token。空串等同未提供（匿名读取）。
    #[serde(rename = "git_https")]
    GitHttps { secret: String },
    #[cfg(feature = "github-api")]
    #[serde(rename = "github")]
    GitHub { token: String },
}

/// Provider 边界的累计网络指标快照。
///
/// `set_operation_id()` 会切换上下文并清零当前累计值。字节数按 `metric_scope`
/// 说明的可观测范围统计，不代表网络线缆上的全部字节。
///
/// 当前 scope：
/// - `github_execute_body_bytes`：SyncTransport execute 次数及提交/返回的 HTTP body 字节；
///   不含 headers，也不含失败调用中未返回的响应字节。
/// - `git_https_provider_operations_pack_bytes_lower_bound`：Git provider 网络操作次数及
///   libgit2 回调报告的 pack 字节下界，不是逐 HTTP 请求数或完整 wire 字节数。
/// - `not_instrumented`：Provider 未实现网络计数。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ProviderNetworkMetrics {
    pub request_count: u64,
    #[serde(skip)]
    pub http_execute_us: Option<u64>,
    pub bytes_received: u64,
    pub bytes_sent: u64,
    pub operation_id: Option<String>,
    pub metric_scope: String,
}

impl Default for ProviderNetworkMetrics {
    fn default() -> Self {
        Self {
            request_count: 0,
            http_execute_us: None,
            bytes_received: 0,
            bytes_sent: 0,
            operation_id: None,
            metric_scope: "not_instrumented".to_string(),
        }
    }
}

/// Provider 内部共享的指标累计器。只保存计数与 operation_id，不保存请求内容。
#[derive(Debug)]
pub(crate) struct ProviderNetworkAccounting {
    metric_scope: &'static str,
    state: std::sync::Mutex<ProviderNetworkMetrics>,
}

impl ProviderNetworkAccounting {
    pub(crate) fn new(metric_scope: &'static str) -> Self {
        Self {
            metric_scope,
            state: std::sync::Mutex::new(ProviderNetworkMetrics {
                metric_scope: metric_scope.to_string(),
                ..ProviderNetworkMetrics::default()
            }),
        }
    }

    /// 设置当前操作上下文并开始一轮新的累计窗口。
    pub(crate) fn set_operation_id(&self, operation_id: Option<&str>) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.request_count = 0;
        state.http_execute_us = None;
        state.bytes_received = 0;
        state.bytes_sent = 0;
        state.operation_id = operation_id.map(str::to_string);
    }

    /// 记录一次 provider 请求尝试以及交给传输层的请求 body 字节数。
    pub(crate) fn record_request(&self, bytes_sent: usize) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.request_count = state.request_count.saturating_add(1);
        state.bytes_sent = state
            .bytes_sent
            .saturating_add(u64::try_from(bytes_sent).unwrap_or(u64::MAX));
    }

    #[cfg(feature = "github-api")]
    pub(crate) fn record_http_execute(&self, elapsed: std::time::Duration) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        let elapsed_us = u64::try_from(elapsed.as_micros()).unwrap_or(u64::MAX);
        state.http_execute_us = Some(
            state
                .http_execute_us
                .unwrap_or(0)
                .saturating_add(elapsed_us),
        );
    }

    pub(crate) fn record_bytes_received(&self, bytes: usize) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.bytes_received = state
            .bytes_received
            .saturating_add(u64::try_from(bytes).unwrap_or(u64::MAX));
    }

    pub(crate) fn record_bytes_sent(&self, bytes: usize) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.bytes_sent = state
            .bytes_sent
            .saturating_add(u64::try_from(bytes).unwrap_or(u64::MAX));
    }

    pub(crate) fn snapshot(&self) -> ProviderNetworkMetrics {
        let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        ProviderNetworkMetrics {
            request_count: state.request_count,
            http_execute_us: state.http_execute_us,
            bytes_received: state.bytes_received,
            bytes_sent: state.bytes_sent,
            operation_id: state.operation_id.clone(),
            metric_scope: self.metric_scope.to_string(),
        }
    }
}

impl ProviderSecrets {
    /// 返回任意 Provider 的密钥；用于通用安全存储迁移。
    pub fn any_secret(&self) -> Option<&str> {
        match self {
            ProviderSecrets::GitHttps { secret } => Some(secret.as_str()),
            #[cfg(feature = "github-api")]
            ProviderSecrets::GitHub { token } => Some(token.as_str()),
        }
    }

    /// 返回可作为 GitHub API token 使用的密钥。
    ///
    /// 旧 GitHub 配置保存为 `GitHub` 变体；切换到通用 Git HTTPS 后，
    /// 同一串令牌仍可用于 `api.github.com` 自动后备。
    #[cfg(feature = "github-api")]
    pub fn github_token(&self) -> Option<&str> {
        self.any_secret().filter(|secret| !secret.is_empty())
    }
}

/// Provider-neutral 远端同步契约 — 所有同步后端必须满足此接口。
///
/// trait 只描述远端对象的 CRUD 原语，不携带 SyncConfig/SyncSecrets/SyncTransport,
/// 具体后端的认证/传输在构造 Provider 实例时注入（见 `GitHubProvider::new`）。
///
/// ## 方法语义
///
/// - `capabilities()`：返回远端能力集合，engine 据此调整策略。
/// - `remote_revision()`：读取分支当前提交标识，不支持此能力的 Provider 返回 `None`。
/// - `list(prefix)`：枚举远端以 `prefix + "/"` 开头的对象，剥掉前缀返回。
///   `prefix` 为空时返回全部。返回 `RemoteEntry`（path + version，无内容）。
/// - `read(path)`：读取远端对象完整内容，返回 `Option<RemoteObject>`（None 表示不存在）。
/// - `write(path, content, precondition)`：写入对象，返回新版本。
///   precondition 检查失败返回 `ProviderError::PreconditionFailed`。
/// - `delete(path, precondition)`：删除对象。
/// - `commit_batch(mutations, message)`：一次原子提交一组 mutation。
///   仅在 `capabilities().batch == true` 时保证实现；默认实现返回
///   `ProviderError::Other { "batch not supported" }`，让不支持 batch 的
///   Provider 仍能实现 trait 而不破坏现有调用方。调用方必须在 `batch == false`
///   时降级到逐文件 write/delete 路径，不调用此方法。
///
/// ## 线程安全
///
/// trait 要求 `Send + Sync`，方法接受 `&self`，实现内部处理并发。
/// 调用方可在多线程共享 `&dyn SyncProvider`。
pub trait SyncProvider: Send + Sync {
    /// 设置当前 operation_id 并重置本 Provider 的累计网络指标。
    ///
    /// 调用方可在一个同步 phase/run 开始前设置 ID，随后调用
    /// [`network_metrics`](Self::network_metrics) 读取该窗口内的累计值。
    fn set_operation_id(&self, _operation_id: Option<&str>) {}

    /// 读取自最近一次 [`set_operation_id`](Self::set_operation_id) 后累计的指标。
    fn network_metrics(&self) -> ProviderNetworkMetrics {
        ProviderNetworkMetrics::default()
    }

    /// 返回远端能力集合。
    fn capabilities(&self) -> capabilities::SyncCapabilities;

    /// 远端已探明的 Git 对象格式。非 Git 或尚未读取元数据时返回 `None`；
    /// 此方法不发起网络请求，不靠版本串长度猜测格式。
    fn git_object_format(&self) -> Option<GitObjectFormat> {
        None
    }

    /// 只读查询远端当前分支的版本标识。
    ///
    /// 默认返回 `None` 表示 Provider 不支持分支级版本查询；支持该能力的 Provider
    /// 在分支尚未创建时也可返回 `None`。查询失败必须返回错误，不能当作版本未变化。
    fn remote_revision(&self) -> Result<Option<String>, error::ProviderError> {
        Ok(None)
    }

    /// 轻量远端版本探测：只读远端 refs，不下载对象、不构建完整 blob map。
    ///
    /// `remote_revision` 读取的是本轮使用的固定快照；空闲轮询只需要知道
    /// "远端 HEAD 还是不是上次消费的那个提交"，用本方法避免为一次无变化检查
    /// fetch + flatten 整棵树。默认实现回退到 `remote_revision`（对没有廉价
    /// refs 探测的 Provider 保持原语义）。
    fn probe_remote_revision(&self) -> Result<Option<String>, error::ProviderError> {
        self.remote_revision()
    }

    /// 相对 `base_revision` 发生变化的远端路径（新增/修改/删除），`None` 表示
    /// 该 Provider 无法可靠给出差异，调用方必须回到完整扫描。
    ///
    /// Git 实现用固定 commit 的 tree diff（相同子树直接跳过），因此代价只跟
    /// 实际变化的路径数相关，不跟仓库体积相关。
    fn changed_paths_since(
        &self,
        _base_revision: &str,
    ) -> Result<Option<Vec<String>>, error::ProviderError> {
        Ok(None)
    }

    /// 远端 HEAD 已被轻量探测确认未变时，用本地缓存的 commit/tree 构造本轮
    /// 固定快照，避免再走一次 fetch。返回 `false` 表示本地没有该提交，
    /// 调用方继续走正常 fetch。
    fn warm_snapshot_from_cache(&self, _revision: &str) -> bool {
        false
    }

    /// 枚举远端以 `prefix + "/"` 开头的对象，剥掉前缀返回。
    fn list(&self, prefix: &str) -> Result<Vec<model::RemoteEntry>, error::ProviderError>;

    /// 枚举远端指定前缀下的对象，剥掉前缀返回。
    ///
    /// 与 [`list`](Self::list) 的完整语义相同，但支持按目录逐步读取的 Provider
    /// 可以覆盖此方法，只读取该前缀对应的子树，而不是整个仓库的递归树。
    fn list_objects(&self, prefix: &str) -> Result<Vec<model::RemoteEntry>, error::ProviderError> {
        self.list(prefix)
    }

    /// 批量预加载多个目标的远端清单存储文件列表。
    ///
    /// 只是性能优化：不实现或预加载失败的 Provider 仍由
    /// [`list_manifest_files`](Self::list_manifest_files) 按目标回退读取。
    fn prefetch_manifest_files(
        &self,
        _target_prefixes: &[String],
    ) -> Result<(), error::ProviderError> {
        Ok(())
    }

    /// 列出目标前缀下 `app-meta/sync/` 的清单存储文件（相对目标前缀返回）。
    /// 默认通过窄前缀 `list` 实现；能按目录读取的 Provider 应覆盖此方法，
    /// 避免为了发布清单而拉取目标下所有作品对象。
    fn list_manifest_files(
        &self,
        target_prefix: &str,
    ) -> Result<Vec<model::RemoteEntry>, error::ProviderError> {
        let target_prefix = target_prefix.trim_matches('/');
        let sync_prefix = if target_prefix.is_empty() {
            "app-meta/sync".to_string()
        } else {
            format!("{target_prefix}/app-meta/sync")
        };
        let entries = self.list(&sync_prefix)?;
        Ok(entries
            .into_iter()
            .map(|entry| model::RemoteEntry {
                path: format!("app-meta/sync/{}", entry.path.trim_start_matches('/')),
                version: entry.version,
            })
            .collect())
    }

    /// 列出远端还有普通对象的作品 id（`projects/<id>/` 下存在非同步元数据对象）。
    ///
    /// 默认实现沿用 `list("projects")` 并过滤同步元数据与 generation 目录。
    /// 能按目录读取远端元数据的 Provider 可覆盖此方法，避免为发现作品而拉取
    /// 整个仓库的递归树。
    fn list_project_ids(&self) -> Result<Vec<String>, error::ProviderError> {
        let entries = self.list("projects")?;
        Ok(crate::sync::full_sync::discovery::project_ids_from_entries(
            entries,
        ))
    }

    /// 读取远端对象完整内容，不存在返回 `None`。
    fn read(&self, path: &str) -> Result<Option<model::RemoteObject>, error::ProviderError>;

    /// 写入对象，返回新版本。precondition 检查失败返回 `PreconditionFailed`。
    fn write(
        &self,
        path: &str,
        content: &[u8],
        precondition: model::WritePrecondition,
    ) -> Result<model::RemoteVersion, error::ProviderError>;

    /// 删除对象。precondition 检查失败返回 `PreconditionFailed` 或 `NotFound`。
    fn delete(
        &self,
        path: &str,
        precondition: model::DeletePrecondition,
    ) -> Result<(), error::ProviderError>;

    /// 一次原子提交一组 mutation。
    ///
    /// 默认实现返回 `ProviderError::Other { "batch not supported" }`，
    /// 不支持 batch 的 Provider 不需重写。支持 batch 的 Provider（GitHub、Memory）
    /// 各自重写为 Git Database API / 锁内事务。
    ///
    /// 调用方必须在 `capabilities().batch == true` 时才调用此方法；
    /// `batch == false` 时应降级到逐文件 write/delete 路径。
    fn commit_batch(
        &self,
        mutations: &[model::BatchMutation],
        message: &str,
    ) -> Result<model::BatchCommitResult, error::ProviderError> {
        let _ = (mutations, message);
        Err(error::ProviderError::Other {
            reason: "batch not supported".to_string(),
        })
    }

    /// 在已知远端基线上执行一次批量提交。
    ///
    /// 支持分支级版本的 Provider 必须核对 `expected_revision` 与提交时的实际
    /// HEAD；不一致返回 `PreconditionFailed`，由调用方重新 fetch + LWW。
    /// 默认实现忽略基线，兼容不需要分支前置条件的 Provider。
    fn commit_batch_at(
        &self,
        expected_revision: Option<&model::RemoteVersion>,
        mutations: &[model::BatchMutation],
        message: &str,
    ) -> Result<model::BatchCommitResult, error::ProviderError> {
        let _ = expected_revision;
        self.commit_batch(mutations, message)
    }

    /// 远端连通性/认证诊断。不支持诊断的 Provider 返回 `Other`。
    fn diagnose(&self) -> Result<crate::sync::types::SyncDiagnosticsResult, error::ProviderError> {
        Err(error::ProviderError::Other {
            reason: "diagnostics not supported".to_string(),
        })
    }
}

// ---- Provider-neutral 契约层 re-export ----
pub use capabilities::*;
pub use error::*;
pub use git_https::{GitHttpsProvider, GitHttpsProviderConfig, GitHttpsRuntimeConfig};
pub use memory::*;
pub use model::*;

#[cfg(feature = "github-api")]
pub use github::*;
