//! Provider-neutral 远端错误 — 所有 SyncProvider 实现共用的错误类型。
//!
//! [`ProviderError`] 是 provider 无关的远端错误枚举，不携带任何 GitHub 特定名字。
//! 通过 [`ProviderError::to_sync_error_category`] 映射到通用 [`SyncErrorCategory`]，
//! 通过 [`ProviderError::is_retryable`] 让 engine 判断是否可重试。
//!
//! GitHub HTTP 状态码到 `ProviderError` 的映射由 `github/error.rs` 完成，
//! 本模块只定义通用错误形态。

use crate::sync::types::SyncErrorCategory;

/// Provider-neutral 远端错误。
///
/// 每个变体携带足够上下文（reason/path），便于 engine 决策和日志诊断。
/// 不包含任何 GitHub/Git 特定名字，保持通用层强类型纯净。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProviderError {
    /// 认证失败（token 无效/过期）。不可重试，需用户干预。
    #[error("auth failed: {reason}")]
    AuthFailed { reason: String },

    /// 权限不足（token 有效但无对应资源写/读权限）。不可重试，需用户干预。
    #[error("permission denied: {reason}")]
    PermissionDenied { reason: String },

    /// 远端对象不存在。
    #[error("not found: path={path}")]
    NotFound { path: String },

    /// 前置条件失败（乐观并发冲突：远端版本与 IfMatch 不一致，或 CreateNew 时对象已存在）。
    /// engine 应重新拉取远端版本后重试，或上报冲突让用户决策。
    #[error("precondition failed: path={path}, reason={reason}")]
    PreconditionFailed { path: String, reason: String },

    /// 速率限制。可重试，等待 `retry_after_secs` 后重试。
    #[error("rate limited: retry_after_secs={retry_after_secs}")]
    RateLimited { retry_after_secs: u64 },

    /// 网络错误（DNS/TLS/连接失败/超时）。可重试。
    #[error("network error: {reason}")]
    Network { reason: String },

    /// 建立 Git 连接失败，但底层未提供任何错误细节。
    #[error("Git connection failed without a diagnostic")]
    ConnectWithoutDiagnostic,

    /// 远端临时不可用（5xx 但非网络层错误）。可重试。
    #[error("temporary unavailable: {reason}")]
    TemporaryUnavailable { reason: String },

    /// libgit2/Git 运行时初始化失败（非网络、非证书问题）。
    #[error("git runtime init failed: {reason}")]
    GitRuntimeInit { reason: String },

    /// 平台注入的 CA 信任存储不可用/不可读，TLS 无法建立可信连接。
    #[error("tls ca unavailable: {reason}")]
    TlsCaUnavailable { reason: String },

    /// 服务端证书验证失败（未知 CA、主机名不匹配、证书过期等）。
    #[error("tls certificate invalid: {reason}")]
    TlsCertificateInvalid { reason: String },

    /// 本地 Git 缓存目录/仓库损坏或不可写。
    #[error("local git cache error: {reason}")]
    LocalGitCache { reason: String },

    /// 本地缓存中的 remote 配置缺失、冲突或无法写入。
    #[error("git remote config error: {reason}")]
    RemoteConfig { reason: String },

    /// 其他未分类错误。与 Core `Error::Other` 对齐：兜底视为可恢复，
    /// 允许 engine 退避重试（最多 max_retries 次），避免未知错误直接卡死用户。
    #[error("provider error: {reason}")]
    Other { reason: String },
}

impl ProviderError {
    /// 是否可重试。
    ///
    /// - `Network` / `RateLimited` / `TemporaryUnavailable` / `Other` → 可重试。
    /// - `AuthFailed` / `PermissionDenied` / `NotFound` / `PreconditionFailed` → 不可重试。
    ///
    /// `Other` 归为可重试是为了与 Core `Error::Other`（`recoverable() = true`）对齐，
    /// 保证 `ProviderError::is_retryable()` 与 `crate::Error::from(err).recoverable()`
    /// 对每个变体都返回相同值，engine 据此决定是否进入退避重试循环。
    pub fn is_retryable(&self) -> bool {
        match self {
            ProviderError::Network { .. }
            | ProviderError::RateLimited { .. }
            | ProviderError::TemporaryUnavailable { .. }
            | ProviderError::ConnectWithoutDiagnostic
            | ProviderError::Other { .. } => true,
            ProviderError::AuthFailed { .. }
            | ProviderError::PermissionDenied { .. }
            | ProviderError::NotFound { .. }
            | ProviderError::PreconditionFailed { .. }
            | ProviderError::GitRuntimeInit { .. }
            | ProviderError::TlsCaUnavailable { .. }
            | ProviderError::TlsCertificateInvalid { .. }
            | ProviderError::LocalGitCache { .. }
            | ProviderError::RemoteConfig { .. } => false,
        }
    }

    /// 映射到通用同步错误分类 [`SyncErrorCategory`]。
    ///
    /// 该映射让现有 UI/状态机继续工作，同时把 GitHub 特定错误名隔离在 Provider 实现内。
    /// `SyncErrorCategory` 已收成 provider-neutral
    /// 分类，本映射直接对应到新通用变体。
    /// 稳定的低层错误码，供日志/诊断使用。不得包含 URL、token 或本地路径。
    pub fn stable_code(&self) -> &'static str {
        match self {
            ProviderError::AuthFailed { .. } => "auth_failed",
            ProviderError::PermissionDenied { .. } => "permission_denied",
            ProviderError::NotFound { .. } => "not_found",
            ProviderError::PreconditionFailed { .. } => "precondition_failed",
            ProviderError::RateLimited { .. } => "rate_limited",
            ProviderError::Network { .. } => "network",
            ProviderError::ConnectWithoutDiagnostic => "connect_without_diagnostic",
            ProviderError::TemporaryUnavailable { .. } => "temporary_unavailable",
            ProviderError::GitRuntimeInit { .. } => "git_runtime_init",
            ProviderError::TlsCaUnavailable { .. } => "tls_ca_unavailable",
            ProviderError::TlsCertificateInvalid { .. } => "tls_certificate_invalid",
            ProviderError::LocalGitCache { .. } => "local_git_cache",
            ProviderError::RemoteConfig { .. } => "git_remote_config",
            ProviderError::Other { .. } => "other",
        }
    }

    pub fn to_sync_error_category(&self) -> SyncErrorCategory {
        match self {
            ProviderError::AuthFailed { .. } => SyncErrorCategory::AuthFailed,
            ProviderError::PermissionDenied { .. } => SyncErrorCategory::PermissionDenied,
            ProviderError::NotFound { .. } => SyncErrorCategory::NotFound,
            ProviderError::PreconditionFailed { .. } => SyncErrorCategory::PreconditionFailed,
            ProviderError::RateLimited { .. } => SyncErrorCategory::RateLimited,
            ProviderError::Network { .. } | ProviderError::TemporaryUnavailable { .. } => {
                SyncErrorCategory::Network
            }
            ProviderError::GitRuntimeInit { .. }
            | ProviderError::TlsCaUnavailable { .. }
            | ProviderError::TlsCertificateInvalid { .. }
            | ProviderError::LocalGitCache { .. }
            | ProviderError::RemoteConfig { .. }
            | ProviderError::ConnectWithoutDiagnostic
            | ProviderError::Other { .. } => SyncErrorCategory::Other,
        }
    }
}

/// 将 [`ProviderError`] 转为 Core 统一 [`crate::Error`]。
///
/// 映射规则（见   ）：
/// - `AuthFailed` / `PermissionDenied` → `SyncAuthFailed`
/// - `Network` / `TemporaryUnavailable` → `SyncNetworkUnavailable`
/// - `RateLimited` → `SyncRateLimited`
/// - `NotFound` → `SyncRemoteError { category: "not_found" }`
/// - `PreconditionFailed` → `SyncRemoteError { category: "precondition_failed" }`
/// - `Other` → `Other`
///
/// `SyncRemoteError` 是 provider-neutral 的远端错误载体，
/// 其 `category` 字段是稳定 API 契约，不随 Provider 实现变化。
impl From<ProviderError> for crate::Error {
    fn from(err: ProviderError) -> Self {
        match err {
            ProviderError::AuthFailed { reason } => crate::Error::SyncAuthFailed { reason },
            ProviderError::PermissionDenied { reason } => crate::Error::SyncAuthFailed { reason },
            ProviderError::NotFound { path } => crate::Error::SyncRemoteError {
                category: "not_found".to_string(),
                context: "read".to_string(),
                status: 404,
                body_preview: path,
            },
            ProviderError::PreconditionFailed { path, reason } => crate::Error::SyncRemoteError {
                category: "precondition_failed".to_string(),
                context: "conditional_write".to_string(),
                status: 409,
                body_preview: format!("path={path}, reason={reason}"),
            },
            ProviderError::RateLimited { retry_after_secs } => {
                crate::Error::SyncRateLimited { retry_after_secs }
            }
            ProviderError::Network { reason } => crate::Error::SyncNetworkUnavailable { reason },
            ProviderError::TemporaryUnavailable { reason } => {
                crate::Error::SyncNetworkUnavailable { reason }
            }
            ProviderError::GitRuntimeInit { reason } => crate::Error::SyncRemoteError {
                category: "git_runtime_init".to_string(),
                context: "git_runtime".to_string(),
                status: 0,
                body_preview: reason,
            },
            ProviderError::TlsCaUnavailable { reason } => crate::Error::SyncRemoteError {
                category: "tls_ca_unavailable".to_string(),
                context: "git_transport".to_string(),
                status: 0,
                body_preview: reason,
            },
            ProviderError::TlsCertificateInvalid { reason } => crate::Error::SyncRemoteError {
                category: "tls_certificate_invalid".to_string(),
                context: "git_transport".to_string(),
                status: 0,
                body_preview: reason,
            },
            ProviderError::LocalGitCache { reason } => crate::Error::SyncRemoteError {
                category: "local_git_cache".to_string(),
                context: "git_cache".to_string(),
                status: 0,
                body_preview: reason,
            },
            ProviderError::RemoteConfig { reason } => crate::Error::SyncRemoteError {
                category: "git_remote_config".to_string(),
                context: "git_config".to_string(),
                status: 0,
                body_preview: reason,
            },
            ProviderError::ConnectWithoutDiagnostic => crate::Error::Other(err.to_string()),
            ProviderError::Other { reason } => crate::Error::Other(reason),
        }
    }
}

#[cfg(test)]
mod tests;
