//! # 同步 DTO 层 — Core 内部类型与 JSON 线格式的双向转换
//!
//! 本模块定义跨语言边界（FFI/HTTP）使用的数据传输对象。
//! 线格式约定：
//! - 枚举使用字符串表示（如 `"idle"`, `"syncing"`），而非数字或嵌套 JSON，
//!   以保证 UniFFI/JNI/JSON 各端可无损解析
//! - `_to_wire` 后缀函数将 Rust 枚举转换为线格式字符串
//! - `From<Dto>` / `From<Internal>` 实现双向转换
//!
//!  ：`SyncConfigDto`/`SyncSecretsDto` 改成 provider-neutral，
//! GitHub 特定字段只在 `ProviderConfigDto::GitHub` / `ProviderSecretsDto::GitHub` 中。

/// Provider 配置 DTO — provider-neutral 强类型枚举。
///
/// 与 `crate::sync::provider::ProviderConfig` 一一对应，线格式使用 internally tagged enum。
/// UniFFI `[Enum] interface` 生成带命名字段的 Rust 枚举变体。
///
/// 注意：DTO 层 GitHub 变体不门控 `#[cfg(feature = "github-api")]`，因为
/// UniFFI UDL 生成的代码要求该变体在所有 feature 下都存在。仅与内部
/// `ProviderConfig` 的双向转换 impl 在 github-api feature 下提供。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProviderConfigDto {
    #[serde(rename = "git_https")]
    GitHttps {
        remote_url: String,
        branch: String,
        username: String,
    },
    #[serde(rename = "github")]
    GitHub {
        remote_url: String,
        branch: String,
        username: String,
        transport: String,
    },
}

impl From<crate::sync::provider::ProviderConfig> for ProviderConfigDto {
    fn from(c: crate::sync::provider::ProviderConfig) -> Self {
        match c {
            crate::sync::provider::ProviderConfig::GitHttps(git) => ProviderConfigDto::GitHttps {
                remote_url: git.remote_url,
                branch: git.branch,
                username: git.username,
            },
            #[cfg(feature = "github-api")]
            crate::sync::provider::ProviderConfig::GitHub(gh) => ProviderConfigDto::GitHub {
                remote_url: gh.remote_url,
                branch: gh.branch,
                username: gh.username,
                transport: sync_protocol_to_wire(&gh.transport),
            },
        }
    }
}

impl From<ProviderConfigDto> for Option<crate::sync::provider::ProviderConfig> {
    fn from(c: ProviderConfigDto) -> Self {
        match c {
            ProviderConfigDto::GitHttps {
                remote_url,
                branch,
                username,
            } => Some(crate::sync::provider::ProviderConfig::GitHttps(
                crate::sync::provider::GitHttpsProviderConfig {
                    remote_url,
                    branch,
                    username,
                },
            )),
            #[cfg(feature = "github-api")]
            ProviderConfigDto::GitHub {
                remote_url,
                branch,
                username,
                transport,
            } => Some(crate::sync::provider::ProviderConfig::GitHub(
                crate::sync::provider::github::config::GitHubProviderConfig {
                    remote_url,
                    branch,
                    username,
                    transport: sync_protocol_from_wire(&transport),
                },
            )),
            #[cfg(not(feature = "github-api"))]
            ProviderConfigDto::GitHub {
                remote_url,
                branch,
                username,
                ..
            } => Some(crate::sync::provider::ProviderConfig::GitHttps(
                crate::sync::provider::GitHttpsProviderConfig {
                    remote_url,
                    branch,
                    username,
                },
            )),
        }
    }
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncConfigDto {
    pub enabled: bool,
    pub active_provider: String,
    pub provider_config: Option<ProviderConfigDto>,
    pub auto_sync: bool,
    pub sync_interval_seconds: u32,
    pub has_network_permission: bool,
    pub has_network_state_permission: bool,
}

impl SyncConfigDto {
    /// Git HTTPS attempts anonymous access when no secret is configured.
    /// Legacy GitHub profiles also take the Git route for HTTPS URLs.
    pub fn requires_access_token(&self) -> bool {
        matches!(
            self.provider_config.as_ref(),
            Some(ProviderConfigDto::GitHub { remote_url, .. })
                if !crate::sync::provider::router::is_https(remote_url)
        )
    }
}

impl From<crate::sync::SyncConfig> for SyncConfigDto {
    fn from(c: crate::sync::SyncConfig) -> Self {
        Self {
            enabled: c.enabled,
            active_provider: c.active_provider,
            provider_config: c.provider_config.map(Into::into),
            auto_sync: c.auto_sync,
            sync_interval_seconds: c.sync_interval_seconds,
            has_network_permission: c.has_network_permission,
            has_network_state_permission: c.has_network_state_permission,
        }
    }
}

impl From<SyncConfigDto> for crate::sync::SyncConfig {
    fn from(c: SyncConfigDto) -> Self {
        crate::sync::SyncConfig {
            enabled: c.enabled,
            active_provider: c.active_provider,
            provider_config: c.provider_config.and_then(Into::into),
            auto_sync: c.auto_sync,
            sync_interval_seconds: c.sync_interval_seconds,
            has_network_permission: c.has_network_permission,
            has_network_state_permission: c.has_network_state_permission,
        }
    }
}

/// Provider 密钥 DTO — provider-neutral 强类型枚举。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProviderSecretsDto {
    #[serde(rename = "git_https")]
    GitHttps { secret: String },
    #[serde(rename = "github")]
    GitHub { token: String },
}

impl From<crate::sync::provider::ProviderSecrets> for ProviderSecretsDto {
    fn from(s: crate::sync::provider::ProviderSecrets) -> Self {
        match s {
            crate::sync::provider::ProviderSecrets::GitHttps { secret } => {
                ProviderSecretsDto::GitHttps { secret }
            }
            #[cfg(feature = "github-api")]
            crate::sync::provider::ProviderSecrets::GitHub { token } => {
                ProviderSecretsDto::GitHub { token }
            }
        }
    }
}

impl From<ProviderSecretsDto> for crate::sync::provider::ProviderSecrets {
    fn from(s: ProviderSecretsDto) -> Self {
        match s {
            ProviderSecretsDto::GitHttps { secret } => {
                crate::sync::provider::ProviderSecrets::GitHttps { secret }
            }
            #[cfg(feature = "github-api")]
            ProviderSecretsDto::GitHub { token } => {
                crate::sync::provider::ProviderSecrets::GitHub { token }
            }
            #[cfg(not(feature = "github-api"))]
            ProviderSecretsDto::GitHub { token } => {
                crate::sync::provider::ProviderSecrets::GitHttps { secret: token }
            }
        }
    }
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncSecretsDto {
    pub provider_secrets: Option<ProviderSecretsDto>,
}

impl From<crate::sync::SyncSecrets> for SyncSecretsDto {
    fn from(s: crate::sync::SyncSecrets) -> Self {
        Self {
            provider_secrets: s.provider_secrets.map(Into::into),
        }
    }
}

impl From<SyncSecretsDto> for crate::sync::SyncSecrets {
    fn from(s: SyncSecretsDto) -> Self {
        crate::sync::SyncSecrets {
            provider_secrets: s.provider_secrets.map(Into::into),
        }
    }
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncStateDto {
    pub status: String,
    pub last_sync_time: Option<i64>,
    pub last_error: Option<String>,
    pub conflicts: Option<Vec<SyncConflictDto>>,
}

/// `SyncConflictKind` → 线格式字符串。
pub(crate) fn sync_conflict_kind_to_wire(kind: &crate::sync::SyncConflictKind) -> String {
    match kind {
        crate::sync::SyncConflictKind::BothChanged => "both_changed".to_string(),
        crate::sync::SyncConflictKind::RemoteDeleted => "remote_deleted".to_string(),
    }
}

/// 线格式字符串 → `SyncConflictKind`。未知值默认 `BothChanged`。
fn sync_conflict_kind_from_wire(s: &str) -> crate::sync::SyncConflictKind {
    match s {
        "remote_deleted" => crate::sync::SyncConflictKind::RemoteDeleted,
        _ => crate::sync::SyncConflictKind::BothChanged,
    }
}

/// SyncConflictDto.kind 的 serde 默认值函数。
fn default_conflict_kind() -> String {
    "both_changed".to_string()
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncConflictDto {
    pub local_path: String,
    pub remote_path: String,
    pub local_hash: String,
    pub remote_hash: String,
    pub base_hash: String,
    pub created_at: i64,
    pub description: String,
    /// 冲突类型线格式（`"both_changed"` / `"remote_deleted"`）。
    /// 旧数据缺少此字段时默认 `"both_changed"`。
    #[serde(default = "default_conflict_kind")]
    pub kind: String,
    /// 远端副本快照相对 sync_root 的路径（`BothChanged` 时有值）。
    /// 旧数据缺少此字段时默认 `None`。
    #[serde(default)]
    pub remote_snapshot_path: Option<String>,
}

impl From<crate::sync::SyncConflict> for SyncConflictDto {
    fn from(c: crate::sync::SyncConflict) -> Self {
        Self {
            local_path: c.local_path,
            remote_path: c.remote_path,
            local_hash: c.local_hash,
            remote_hash: c.remote_hash,
            base_hash: c.base_hash,
            created_at: c.created_at,
            description: c.description,
            kind: sync_conflict_kind_to_wire(&c.kind),
            remote_snapshot_path: c.remote_snapshot_path,
        }
    }
}

impl From<crate::sync::SyncState> for SyncStateDto {
    fn from(s: crate::sync::SyncState) -> Self {
        Self {
            status: "idle".to_string(),
            last_sync_time: s.last_sync_time,
            last_error: s.last_error,
            conflicts: Some(s.conflicts.into_iter().map(Into::into).collect()),
        }
    }
}

impl From<SyncConflictDto> for crate::sync::SyncConflict {
    fn from(c: SyncConflictDto) -> Self {
        crate::sync::SyncConflict {
            local_path: c.local_path,
            remote_path: c.remote_path,
            local_hash: c.local_hash,
            remote_hash: c.remote_hash,
            base_hash: c.base_hash,
            created_at: c.created_at,
            description: c.description,
            kind: sync_conflict_kind_from_wire(&c.kind),
            remote_snapshot_path: c.remote_snapshot_path,
            // DTO 层不携带内部 graph 快照目录；从 wire 反序列化的冲突
            // 不会有远端整图快照，设为 None。
            remote_graph_snapshot_dir: None,
        }
    }
}

impl From<SyncStateDto> for crate::sync::SyncState {
    fn from(s: SyncStateDto) -> Self {
        crate::sync::SyncState {
            last_sync_time: s.last_sync_time,
            last_error: s.last_error,
            conflicts: s
                .conflicts
                .unwrap_or_default()
                .into_iter()
                .map(Into::into)
                .collect(),
            ..Default::default()
        }
    }
}

/// 同步冲突预览 DTO — 供平台层展示本地/远端内容并让用户选择。
///
/// 平台层只拿此 DTO，不直接读 `conflicts.json`，QML 更不能自己拼磁盘路径。
/// - `local_content`：当前本地正文。
/// - `remote_content`：`BothChanged` 时返回保存的远端 snapshot 正文；`RemoteDeleted` 时为 `None`。
/// - `remote_deleted`：`RemoteDeleted` 时为 `true`，不伪造空字符串为远端正文。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncConflictPreviewDto {
    pub path: String,
    pub kind: String,
    pub created_at: i64,
    pub conflict_revision: String,
    /// 只为可写回的章节正文生成，绑定冲突与本地版本。
    pub merge_token: Option<String>,
    pub local_content: String,
    pub remote_content: Option<String>,
    pub remote_deleted: bool,
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncDiagnosticsResultDto {
    pub success: bool,
    pub provider_type: String,
    pub has_network_permission: bool,
    pub has_network_state_permission: bool,
    pub network_state: String,
    pub network_ok: bool,
    pub auth_ok: bool,
    pub remote_ok: bool,
    pub network_status: String,
    pub auth_status: String,
    pub error_category: String,
    pub raw_error: Option<String>,
    pub provider_details: Option<String>,
}

impl From<crate::sync::SyncDiagnosticsResult> for SyncDiagnosticsResultDto {
    fn from(d: crate::sync::SyncDiagnosticsResult) -> Self {
        Self {
            success: d.success,
            provider_type: d.provider_type,
            has_network_permission: d.has_network_permission,
            has_network_state_permission: d.has_network_state_permission,
            network_state: d.network_state,
            network_ok: d.network_ok,
            auth_ok: d.auth_ok,
            remote_ok: d.remote_ok,
            network_status: d.network_status,
            auth_status: d.auth_status,
            error_category: d.error_category,
            raw_error: d.raw_error,
            provider_details: d.provider_details,
        }
    }
}

/// 同步能力查询结果 — 告知平台端同步是否可执行及阻塞原因。
///
/// - `can_run`：同步是否可立即执行
/// - `block_reason_code`：阻塞原因代码（如 `"no_internet"`、`"sync_in_progress"`），
///   平台端 i18n 层根据此代码映射用户可见提示
/// - `block_message_key`：阻塞原因的 i18n key（备选，当 reason_code 不够描述时使用）
/// - `message_args`：i18n 模板参数（如同步进度百分比）
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncCapabilityDto {
    pub can_run: bool,
    pub block_reason_code: Option<String>,
    pub block_message_key: Option<String>,
    pub message_args: std::collections::HashMap<String, String>,
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncOperationCountsDto {
    pub uploaded: u32,
    pub downloaded: u32,
    pub local_deleted: u32,
    pub remote_deleted: u32,
    pub overwritten: u32,
    pub ignored: u32,
    pub conflicts: u32,
    /// 未解决冲突总数（跨所有项目，区别于 `conflicts` 本次同步产生数）。
    /// 诊断包用，由 `list_all_sync_conflicts` 聚合得到。
    pub conflict_count: u32,
}

/// 当前正在处理的同步 target — 诊断用，让导出包能知道同步卡在哪个 target。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncCurrentTargetDto {
    pub target_remote_prefix: Option<String>,
    pub project_id: Option<String>,
    pub phase: Option<String>,
}

/// 同步操作状态 — 描述一次同步操作的进度和结果。
///
/// - `operation_id`：操作唯一标识（用于取消和进度跟踪）
/// - `operation_kind`：操作类型（`"sync"` / `"pull"` / `"push"` / `"diagnose"`）
/// - `status_code`：操作状态（`"idle"` / `"running"` / `"completed"` / `"failed"`）
/// - `phase_key`：当前阶段 i18n key（如 `"uploading"` / `"downloading"` / `"resolving_conflicts"`）
/// - `summary_key`：完成摘要 i18n key（如 `"sync_completed"` / `"sync_completed_with_conflicts"`）
/// - `current_target`：当前正在处理的 target（诊断用，运行中才有值）
/// - `finished_targets` / `total_targets`：target 进度计数
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncOperationStateDto {
    pub operation_id: String,
    pub operation_kind: String,
    pub status_code: String,
    pub phase_key: Option<String>,
    pub summary_key: Option<String>,
    pub summary_args: std::collections::HashMap<String, String>,
    pub current_target: Option<SyncCurrentTargetDto>,
    pub finished_targets: u32,
    pub total_targets: u32,
    pub counts: SyncOperationCountsDto,
    /// Whether Commit changed the local live workspace. Counts may include staging recovery.
    #[serde(default)]
    pub local_content_changed: bool,
    pub raw_error: Option<String>,
}

/// `AllSyncConflictEntryDto.target_kind` 的 serde 默认值函数。
///
/// 旧数据缺少 `targetKind` 字段时默认 `"project"`，保持向后兼容
/// （历史诊断包/缓存里只有 Project target 冲突条目）。
fn default_target_kind_project() -> String {
    "project".to_string()
}

/// 全局冲突摘要条目 — 诊断包用，只保留路径语义和类型，不含正文/快照内容。
///
/// `target_kind` 标识冲突所属的同步 target：
/// - `"project"`：作品 target，root = `projects_root/project_id`，
///   `project_id` / `project_title` 为真实作品信息。
/// - `"app"`：App target（星图等应用级数据），root = `app_data_root`，
///   `project_id` / `project_title` 为空字符串（App target 不属于任何作品）。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AllSyncConflictEntryDto {
    pub project_id: String,
    pub project_title: String,
    pub path: String,
    /// `"both_changed"` / `"remote_deleted"`。
    pub kind: String,
    pub created_at: i64,
    #[serde(default)]
    pub conflict_revision: String,
    /// 同步 target 类型线格式（`"app"` / `"project"`）。
    /// 旧数据缺少此字段时默认 `"project"`，保持向后兼容。
    #[serde(default = "default_target_kind_project")]
    pub target_kind: String,
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncPlanDto {
    pub files_to_upload: Vec<String>,
    pub files_to_download: Vec<String>,
    pub files_to_delete_local: Vec<String>,
    pub files_to_delete_remote: Vec<String>,
    pub ignored_files: Vec<String>,
    pub conflicts: Vec<String>,
}

impl From<crate::sync::SyncPlan> for SyncPlanDto {
    fn from(p: crate::sync::SyncPlan) -> Self {
        Self {
            files_to_upload: p.files_to_upload,
            files_to_download: p.files_to_download,
            files_to_delete_local: p.files_to_delete_local,
            files_to_delete_remote: p.files_to_delete_remote,
            ignored_files: p.ignored_files,
            conflicts: p.conflicts,
        }
    }
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncResultDto {
    pub status: String,
    pub uploaded_files: Vec<String>,
    pub downloaded_files: Vec<String>,
    pub local_deletes: Vec<String>,
    pub remote_deletes: Vec<String>,
    pub overwritten_files: Vec<String>,
    pub ignored_files: Vec<String>,
    pub conflicts: Vec<SyncConflictDto>,
    pub error: Option<String>,
    pub error_category: Option<String>,
    pub message_key: Option<String>,
    pub search_index_rebuild_error: Option<String>,
}

impl From<crate::sync::SyncResult> for SyncResultDto {
    fn from(r: crate::sync::SyncResult) -> Self {
        Self {
            status: sync_status_to_wire(&r.status),
            uploaded_files: r.uploaded_files,
            downloaded_files: r.downloaded_files,
            local_deletes: r.local_deletes,
            remote_deletes: r.remote_deletes,
            overwritten_files: r.overwritten_files,
            ignored_files: r.ignored_files,
            conflicts: r.conflicts.into_iter().map(Into::into).collect(),
            error: r.error,
            error_category: r.error_category,
            message_key: r.message_key,
            search_index_rebuild_error: r.search_index_rebuild_error,
        }
    }
}

/// `GitHubTransport` → 线格式字符串。
/// 保留供 UniFFI/JNI 层或其他 DTO 转换使用。
///
/// `SyncProtocol` 已移到
/// `sync/provider/github/config.rs::GitHubTransport`。
#[cfg(feature = "github-api")]
fn sync_transport_to_wire(
    transport: crate::sync::provider::github::config::GitHubTransport,
) -> String {
    match transport {
        crate::sync::provider::github::config::GitHubTransport::HttpsToken => {
            "https_token".to_string()
        }
        crate::sync::provider::github::config::GitHubTransport::SshDeployKey => {
            "ssh_deploy_key".to_string()
        }
    }
}

/// 线格式字符串 → `GitHubTransport`。
#[cfg(feature = "github-api")]
fn sync_transport_from_wire(s: &str) -> crate::sync::provider::github::config::GitHubTransport {
    match s {
        "ssh" | "ssh_deploy_key" => {
            crate::sync::provider::github::config::GitHubTransport::SshDeployKey
        }
        _ => crate::sync::provider::github::config::GitHubTransport::HttpsToken,
    }
}

/// `GitHubTransport` → 线格式字符串（与 `sync_transport_to_wire` 同映射，命名更直观）。
#[cfg(feature = "github-api")]
fn sync_protocol_to_wire(
    transport: &crate::sync::provider::github::config::GitHubTransport,
) -> String {
    sync_transport_to_wire(transport.clone())
}

/// 线格式字符串 → `GitHubTransport`（与 `sync_transport_from_wire` 同映射）。
#[cfg(feature = "github-api")]
fn sync_protocol_from_wire(s: &str) -> crate::sync::provider::github::config::GitHubTransport {
    sync_transport_from_wire(s)
}

/// 将 `SyncStatus` 枚举转换为线格式字符串。
/// `RecoverableError`/`FatalError`/`Error` 携带的详细信息在线格式中丢失，
/// 平台端需通过 `error`/`error_category` 字段获取具体错误原因。
pub(crate) fn sync_status_to_wire(status: &crate::sync::SyncStatus) -> String {
    match status {
        crate::sync::SyncStatus::Idle => "idle",
        crate::sync::SyncStatus::Syncing => "syncing",
        crate::sync::SyncStatus::Success => "success",
        crate::sync::SyncStatus::ConfiguredNotTested => "configured_not_tested",
        crate::sync::SyncStatus::Conflict => "conflict",
        crate::sync::SyncStatus::PartialConflict => "partial_conflict",
        crate::sync::SyncStatus::RecoverableError(_) => "recoverable_error",
        crate::sync::SyncStatus::FatalError(_) => "fatal_error",
        crate::sync::SyncStatus::Error(_) => "error",
        crate::sync::SyncStatus::NoChanges => "no_changes",
        crate::sync::SyncStatus::LatestWinsApplied => "latest_wins_applied",
    }
    .to_string()
}

/// 将线格式状态字符串反序列化为 `SyncStatus`。
///
/// 与 `sync_status_to_wire` 同一映射。未知 code 映射为 `FatalError`：平台预处理
/// 失败宁可落在终态（需要用户处理），不给"可自动重试"的错觉。
///
/// 删除 `dirty_repo_blocked` / `branch_missing_recovered`
/// 映射——这两个变体已从 `SyncStatus` 删除。旧持久化数据中的这两个 code 会落到
/// 兜底 `FatalError("preflight")`，调用方可在 migration 边界显式处理。
pub(crate) fn sync_status_from_wire(s: &str) -> crate::sync::SyncStatus {
    match s {
        "idle" => crate::sync::SyncStatus::Idle,
        "syncing" => crate::sync::SyncStatus::Syncing,
        "success" => crate::sync::SyncStatus::Success,
        "configured_not_tested" => crate::sync::SyncStatus::ConfiguredNotTested,
        "conflict" => crate::sync::SyncStatus::Conflict,
        "partial_conflict" => crate::sync::SyncStatus::PartialConflict,
        "recoverable_error" => crate::sync::SyncStatus::RecoverableError("preflight".to_string()),
        "fatal_error" => crate::sync::SyncStatus::FatalError("preflight".to_string()),
        "no_changes" => crate::sync::SyncStatus::NoChanges,
        "latest_wins_applied" => crate::sync::SyncStatus::LatestWinsApplied,
        _ => crate::sync::SyncStatus::FatalError("preflight".to_string()),
    }
}

/// 单个 target 的同步结果 DTO。
///
/// 线格式 camelCase：这些 DTO 只经 Harmony FFI 的 JSON 通道消费，
/// 与仓库其它 DTO 同一命名约定，平台端不得自行发明字段名。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TargetSyncResultDto {
    pub target_kind: String,
    pub project_id: Option<String>,
    pub remote_prefix: String,
    pub result: SyncResultDto,
}

/// 单个 target 的 dry-run 计划 DTO。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TargetSyncPlanDto {
    pub target_kind: String,
    pub project_id: Option<String>,
    pub remote_prefix: String,
    pub plan: SyncPlanDto,
}

/// 一次同步中真正应用到某章节正文的按章回执。
///
/// 平台端用它决定是否需要重载编辑器：`contentChanged=false` 的章节不重载；
/// 同一章节仍有未保存编辑时进入冲突/协调流程，而不是用旧快照覆盖。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChapterChangeReceiptDto {
    pub project_id: String,
    pub volume_id: String,
    pub chapter_id: String,
    pub before: Option<super::volume::ChapterVersionDto>,
    pub after: Option<super::volume::ChapterVersionDto>,
    pub content_changed: bool,
    pub deleted: bool,
    pub operation_id: String,
}

impl From<crate::chapter::ChapterChangeReceipt> for ChapterChangeReceiptDto {
    fn from(receipt: crate::chapter::ChapterChangeReceipt) -> Self {
        Self {
            project_id: receipt.key.project_id,
            volume_id: receipt.key.volume_id,
            chapter_id: receipt.key.chapter_id,
            before: receipt.before.map(Into::into),
            after: receipt.after.map(Into::into),
            content_changed: receipt.content_changed,
            deleted: receipt.deleted,
            operation_id: receipt.operation_id,
        }
    }
}

/// 全量同步聚合结果 DTO。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FullSyncResultDto {
    pub overall_status: String,
    pub targets: Vec<TargetSyncResultDto>,
    pub total_uploaded: u32,
    pub total_downloaded: u32,
    pub total_local_deletes: u32,
    pub total_remote_deletes: u32,
    pub total_overwritten: u32,
    pub total_ignored: u32,
    pub total_conflicts: u32,
    /// Whether the completed Commit phase changed live local content.
    #[serde(default)]
    pub local_content_changed: bool,
    /// 本次同步真正变化的章节正文。`local_content_changed` 保留为摘要；
    /// 平台端应按这里的 `contentChanged`/`deleted` 逐章协调编辑器。
    #[serde(default)]
    pub chapter_changes: Vec<ChapterChangeReceiptDto>,
    pub error: Option<String>,
    pub error_category: Option<String>,
    pub message_key: Option<String>,
    /// 失败 target 的稳定阶段（来自 `TargetSyncResult.failure_phase`）。
    /// 无具体阶段时用 `core_sync`，供平台层错误提示和诊断定位。
    #[serde(default)]
    pub failure_stage: Option<String>,
}

/// 选出与 `overall_status` 同优先级的失败 target 的 `failure_phase`。
/// 没有可定位阶段时返回 `core_sync`；非失败终态返回 `None`。
fn full_sync_failure_stage(r: &crate::sync::types::FullSyncResult) -> Option<String> {
    use crate::sync::SyncStatus;

    fn priority(status: &SyncStatus) -> u8 {
        match status {
            SyncStatus::FatalError(_) | SyncStatus::Error(_) => 4,
            SyncStatus::Conflict | SyncStatus::PartialConflict => 3,
            SyncStatus::RecoverableError(_) => 1,
            _ => 0,
        }
    }

    if let Some(phase) = &r.round_failure_phase {
        return Some(phase.clone());
    }
    let overall_priority = priority(&r.overall_status);
    if overall_priority == 0 {
        return None;
    }
    let failing = r
        .targets
        .iter()
        .find(|t| priority(&t.result.status) == overall_priority)
        .or_else(|| r.targets.iter().find(|t| priority(&t.result.status) > 0));
    failing
        .and_then(|t| t.failure_phase.as_deref())
        .map(str::trim)
        .filter(|phase| !phase.is_empty())
        .or_else(|| {
            r.targets
                .iter()
                .filter_map(|t| t.failure_phase.as_deref())
                .map(str::trim)
                .find(|phase| !phase.is_empty())
        })
        .map(str::to_string)
        .or_else(|| Some("core_sync".to_string()))
}

impl From<crate::sync::types::FullSyncResult> for FullSyncResultDto {
    fn from(r: crate::sync::types::FullSyncResult) -> Self {
        let failure_stage = full_sync_failure_stage(&r);
        Self {
            overall_status: sync_status_to_wire(&r.overall_status),
            targets: r.targets.into_iter().map(Into::into).collect(),
            total_uploaded: r.total_uploaded,
            total_downloaded: r.total_downloaded,
            total_local_deletes: r.total_local_deletes,
            total_remote_deletes: r.total_remote_deletes,
            total_overwritten: r.total_overwritten,
            total_ignored: r.total_ignored,
            total_conflicts: r.total_conflicts,
            local_content_changed: false,
            chapter_changes: Vec::new(),
            error: r.error,
            error_category: r.error_category,
            message_key: r.message_key,
            failure_stage,
        }
    }
}

impl From<crate::sync::types::TargetSyncResult> for TargetSyncResultDto {
    fn from(t: crate::sync::types::TargetSyncResult) -> Self {
        Self {
            target_kind: t.target_kind,
            project_id: t.project_id,
            remote_prefix: t.remote_prefix,
            result: t.result.into(),
        }
    }
}

/// 全量同步 dry-run 聚合结果 DTO。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FullSyncDryRunResultDto {
    pub targets: Vec<TargetSyncPlanDto>,
    pub total_to_upload: u32,
    pub total_to_download: u32,
    pub total_to_delete_local: u32,
    pub total_to_delete_remote: u32,
    pub total_ignored: u32,
    pub total_conflicts: u32,
}

impl From<crate::sync::types::FullSyncDryRunResult> for FullSyncDryRunResultDto {
    fn from(r: crate::sync::types::FullSyncDryRunResult) -> Self {
        Self {
            targets: r.targets.into_iter().map(Into::into).collect(),
            total_to_upload: r.total_to_upload,
            total_to_download: r.total_to_download,
            total_to_delete_local: r.total_to_delete_local,
            total_to_delete_remote: r.total_to_delete_remote,
            total_ignored: r.total_ignored,
            total_conflicts: r.total_conflicts,
        }
    }
}

impl From<crate::sync::types::TargetSyncPlan> for TargetSyncPlanDto {
    fn from(t: crate::sync::types::TargetSyncPlan) -> Self {
        Self {
            target_kind: t.target_kind,
            project_id: t.project_id,
            remote_prefix: t.remote_prefix,
            plan: t.plan.into(),
        }
    }
}

/// 全量同步诊断结果 DTO。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct FullSyncDiagnosticsResultDto {
    pub diagnostics: SyncDiagnosticsResultDto,
}

impl From<crate::sync::types::FullSyncDiagnosticsResult> for FullSyncDiagnosticsResultDto {
    fn from(d: crate::sync::types::FullSyncDiagnosticsResult) -> Self {
        Self {
            diagnostics: d.diagnostics.into(),
        }
    }
}

/// 全量同步持久状态 DTO。
///
/// 与 `crate::sync::full_sync_state::FullSyncState` 对齐。overall_status 用线格式字符串
/// （与 `FullSyncResultDto.overall_status` 同一映射），last_*_time 为 Unix 秒。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct FullSyncStateDto {
    pub overall_status: String,
    pub last_attempt_time: Option<i64>,
    pub last_success_time: Option<i64>,
    pub failed_targets: Vec<String>,
}

impl From<crate::sync::full_sync_state::FullSyncState> for FullSyncStateDto {
    fn from(s: crate::sync::full_sync_state::FullSyncState) -> Self {
        Self {
            overall_status: sync_status_to_wire(&s.overall_status),
            last_attempt_time: s.last_attempt_time,
            last_success_time: s.last_success_time,
            failed_targets: s.failed_targets,
        }
    }
}

/// 最近一次完整同步报告 DTO。路径仅为相对路径或远端组路径，detail 已脱敏。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct FullSyncReportDto {
    pub attempted_at: i64,
    pub completed_groups: u32,
    pub failed_groups: u32,
    pub pending_groups: u32,
    pub failures: Vec<FullSyncReportFailureDto>,
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct FullSyncReportFailureDto {
    pub target_kind: String,
    pub group_id: String,
    pub path: String,
    pub phase: String,
    pub error_category: String,
    pub message_key: String,
    pub detail: String,
    pub occurred_at: i64,
}

impl From<crate::sync::full_sync_state::FullSyncReport> for FullSyncReportDto {
    fn from(report: crate::sync::full_sync_state::FullSyncReport) -> Self {
        Self {
            attempted_at: report.attempted_at,
            completed_groups: report.completed_groups,
            failed_groups: report.failed_groups,
            pending_groups: report.pending_groups,
            failures: report
                .failures
                .into_iter()
                .map(|failure| FullSyncReportFailureDto {
                    target_kind: failure.target_kind,
                    group_id: failure.group_id,
                    path: failure.path,
                    phase: failure.phase,
                    error_category: failure.error_category,
                    message_key: failure.message_key,
                    detail: failure.detail,
                    occurred_at: failure.occurred_at,
                })
                .collect(),
        }
    }
}

/// 旧→新同步 profile 迁移结果 DTO（  / D）。
///
/// 用 `outcome_kind` 字段区分变体，避免 UniFFI enum-with-data 的复杂性：
/// - `"not_needed"`：新全局已存在，无需迁移
/// - `"migrated"`：迁移成功，`config` / `secrets` 字段填充
/// - `"needs_reconfigure"`：多项目冲突，`reason` 字段填充
/// - `"no_legacy_config"`：没找到任何旧配置
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct LegacyMigrationOutcomeDto {
    pub outcome_kind: String,
    pub config: Option<SyncConfigDto>,
    pub secrets: Option<SyncSecretsDto>,
    pub reason: Option<String>,
}

impl From<crate::storage::migration::LegacyMigrationOutcome> for LegacyMigrationOutcomeDto {
    fn from(o: crate::storage::migration::LegacyMigrationOutcome) -> Self {
        match o {
            crate::storage::migration::LegacyMigrationOutcome::NotNeeded => Self {
                outcome_kind: "not_needed".to_string(),
                config: None,
                secrets: None,
                reason: None,
            },
            crate::storage::migration::LegacyMigrationOutcome::Migrated { config, secrets } => {
                Self {
                    outcome_kind: "migrated".to_string(),
                    config: Some(config.into()),
                    secrets: Some(secrets.into()),
                    reason: None,
                }
            }
            crate::storage::migration::LegacyMigrationOutcome::NeedsReconfigure { reason } => {
                Self {
                    outcome_kind: "needs_reconfigure".to_string(),
                    config: None,
                    secrets: None,
                    reason: Some(reason),
                }
            }
            crate::storage::migration::LegacyMigrationOutcome::NoLegacyConfig => Self {
                outcome_kind: "no_legacy_config".to_string(),
                config: None,
                secrets: None,
                reason: None,
            },
        }
    }
}

/// 旧 profile 的精确 generation metadata DTO。
///
/// 详见 [`crate::storage::migration::LegacyProfileMetadata`]。
/// 调用方（平台层 DataStore）通过此结构精确告诉 Core 应该读取哪个
/// `sync_token_<base>_g<N>` key，避免 Core 猜测枚举上限。
///
/// - `source = "app"`：旧应用级 profile；`project_id` 应为 None
/// - `source = "project:<id>"`：旧作品级 profile；`project_id` 应为 Some(id)
/// - `active_generation = Some(n)`：精确读取 `sync_token_<base>_g{n}`
/// - `active_generation = None`：回退 base key / 文件
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct LegacyProfileMetadataDto {
    pub source: String,
    pub project_id: Option<String>,
    pub active_generation: Option<u32>,
}

impl From<LegacyProfileMetadataDto> for crate::storage::migration::LegacyProfileMetadata {
    fn from(d: LegacyProfileMetadataDto) -> Self {
        Self {
            source: d.source,
            project_id: d.project_id,
            active_generation: d.active_generation,
        }
    }
}

impl From<crate::storage::migration::LegacyProfileMetadata> for LegacyProfileMetadataDto {
    fn from(m: crate::storage::migration::LegacyProfileMetadata) -> Self {
        Self {
            source: m.source,
            project_id: m.project_id,
            active_generation: m.active_generation,
        }
    }
}
