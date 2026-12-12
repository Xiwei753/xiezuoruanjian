//! 同步目标、配置、密钥与策略。

use super::*;

/// 所有远端路径统一走 `remote_prefix + "/" + local_relative_path`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncTarget {
    pub scope: SyncScope,
    pub remote_prefix: String,
    /// `Some` 时表示版本化 App group；`None` 保持旧 App / Project 语义。
    #[serde(default)]
    pub app_group: Option<AppDataGroup>,
}

impl SyncTarget {
    /// 应用级目标：本地根 = `app_data_root`，远端前缀 = `app`。
    pub fn app() -> Self {
        Self {
            scope: SyncScope::App,
            remote_prefix: "app".to_string(),
            app_group: None,
        }
    }

    /// 版本化 App 数据组目标。
    pub fn app_data_group(group: AppDataGroup) -> Self {
        Self {
            scope: SyncScope::App,
            remote_prefix: format!("app/__groups__/{}", group.storage_key()),
            app_group: Some(group),
        }
    }

    /// 作品级目标：本地根 = `projects_root/<project_id>`，远端前缀 = `projects/<project_id>`。
    pub fn project(project_id: &str) -> Self {
        Self {
            scope: SyncScope::Project,
            remote_prefix: format!("projects/{}", project_id),
            app_group: None,
        }
    }

    /// 将本地相对路径映射为远端路径：`remote_prefix + "/" + local_relative_path`。
    pub fn remote_path(&self, local_relative_path: &str) -> String {
        format!("{}/{}", self.remote_prefix, local_relative_path)
    }
}

/// 同步配置 — 全局唯一，持久化为 `<app_data_root>/app-meta/sync/config.local.json`。
///
/// 一次全量同步 = 设置 + 全局星图 + 统计事件 + 全部作品。
/// App/Project 的区分由 `SyncTarget` 内部携带，`SyncConfig` 不再携带"我是应用同步还是作品同步"的产品配置含义。
///
/// 非线程安全：只在主线程读写，同步引擎在同步期间持有快照。
/// `sync_interval_seconds` 最小有效值为 60（引擎侧 clamp），0 表示仅手动同步。
///
/// 敏感字段（token）不在 SyncConfig 中，由 [`SyncSecrets`] 单独管理，
/// 平台端安全存储注入。
///
/// ## 通用字段 vs Provider 特定字段
///
/// `enabled / auto_sync / sync_interval_seconds / active_provider / provider_config`
/// 为通用字段，所有 Provider 共用。GitHub 特定字段（remote_url / branch / username /
/// transport）只存在 `sync/provider/github/config.rs` 的 [`GitHubProviderConfig`] 中，
/// 通过 `provider_config: Option<ProviderConfig>` 容纳。
///
/// 旧 JSON 在 `facade/sync_config_ops.rs::load_sync_config` 边界一次性迁移：
/// 顶层 `remote_url`/`branch`/`username`/`transport`/`backend_type` 转换为
/// `provider_config = ProviderConfig::GitHub(...)`，保存新格式后旧字段不再出现。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncConfig {
    /// 是否启用同步
    pub enabled: bool,
    /// 活跃 Provider 类型（"github_api" 等）。
    /// 后续 WebDAV/CloudKit 等 Provider 接入后在此处选择。
    #[serde(default = "default_active_provider")]
    pub active_provider: String,
    /// Provider 特定持久化配置 — provider-neutral 强类型枚举。
    /// `None` 表示尚未配置具体 Provider（如刚启用同步但未填 GitHub URL）。
    #[serde(default)]
    pub provider_config: Option<crate::sync::provider::ProviderConfig>,
    /// 是否启用自动同步
    pub auto_sync: bool,
    /// 自动同步间隔（秒），最小有效值 60，0 表示仅手动
    pub sync_interval_seconds: u32,
    /// Whether the platform grants network access permission.
    /// Android sets this based on INTERNET permission; desktop platforms always true.
    #[serde(default = "default_true", alias = "android_has_internet_permission")]
    pub has_network_permission: bool,
    /// Whether the platform grants network state query permission.
    /// Android sets this based on ACCESS_NETWORK_STATE permission; desktop platforms always true.
    #[serde(
        default = "default_true",
        alias = "android_has_access_network_state_permission"
    )]
    pub has_network_state_permission: bool,
}

impl SyncConfig {
    /// 返回 GitHub remote_url（若 `provider_config` 为 GitHub 变体）；否则空字符串。
    #[cfg(feature = "github-api")]
    pub fn github_remote_url(&self) -> String {
        match &self.provider_config {
            Some(crate::sync::provider::ProviderConfig::GitHttps(git)) => git.remote_url.clone(),
            #[cfg(feature = "github-api")]
            Some(crate::sync::provider::ProviderConfig::GitHub(gh)) => gh.remote_url.clone(),
            None => String::new(),
        }
    }

    /// 返回当前 Provider 的远端分支；无配置时返回 `main`。
    pub fn github_branch(&self) -> String {
        match &self.provider_config {
            Some(crate::sync::provider::ProviderConfig::GitHttps(git)) => git.branch.clone(),
            #[cfg(feature = "github-api")]
            Some(crate::sync::provider::ProviderConfig::GitHub(gh)) => gh.branch.clone(),
            None => "main".to_string(),
        }
    }

    /// 设置 GitHub provider_config 字段（测试辅助）。
    #[cfg(test)]
    #[cfg(feature = "github-api")]
    pub fn set_github_config(
        &mut self,
        remote_url: String,
        branch: String,
        username: String,
        transport: crate::sync::provider::github::config::GitHubTransport,
    ) {
        self.provider_config = Some(crate::sync::provider::ProviderConfig::GitHub(
            crate::sync::provider::github::config::GitHubProviderConfig {
                remote_url,
                branch,
                username,
                transport,
            },
        ));
        self.active_provider = "github_api".to_string();
    }

    /// 非 github-api feature 下无 GitHub provider，`set_github_config` 为空操作。
    #[cfg(test)]
    #[cfg(not(feature = "github-api"))]
    pub fn set_github_config(
        &mut self,
        _remote_url: String,
        _branch: String,
        _username: String,
        _transport: (),
    ) {
        // github-api feature 未启用时无 GitHub provider 可设置。
    }
}

pub(crate) fn default_true() -> bool {
    true
}

pub(crate) fn default_active_provider() -> String {
    "github_api".to_string()
}

/// 同步密钥 — 敏感凭证，不持久化到 config.json，由平台端安全存储注入。
///
/// `provider_secrets` 为 provider-neutral 强类型枚举，当前仅 GitHub { token }。
/// 旧 `token`/`ssh_private_key` 顶层字段已删除，由 `ProviderSecrets::GitHub { token }` 容纳。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SyncSecrets {
    #[serde(default)]
    pub provider_secrets: Option<crate::sync::provider::ProviderSecrets>,
}

impl SyncSecrets {
    /// 返回任意 Provider 的密钥（Git HTTPS 或旧 GitHub）。
    pub fn any_secret(&self) -> Option<String> {
        self.provider_secrets
            .as_ref()
            .and_then(|s| s.any_secret())
            .filter(|secret| !secret.is_empty())
            .map(str::to_string)
    }

    /// 返回 GitHub token（若 `provider_secrets` 为 GitHub 变体）；否则 None。
    #[cfg(feature = "github-api")]
    pub fn github_token(&self) -> Option<String> {
        self.any_secret()
    }

    /// 非 github-api feature 下无 GitHub provider，统一返回 None。
    #[cfg(not(feature = "github-api"))]
    pub fn github_token(&self) -> Option<String> {
        None
    }

    /// 从任意 Provider 密钥构造 `SyncSecrets`（通用 Git HTTPS 存储）。
    pub fn from_secret(secret: String) -> Self {
        SyncSecrets {
            provider_secrets: Some(crate::sync::provider::ProviderSecrets::GitHttps { secret }),
        }
    }

    /// 从 GitHub token 构造 `SyncSecrets`（github-api feature 下）。
    #[cfg(feature = "github-api")]
    pub fn from_github_token(token: String) -> Self {
        SyncSecrets {
            provider_secrets: Some(crate::sync::provider::ProviderSecrets::GitHub { token }),
        }
    }

    /// 非 github-api feature 下无 GitHub provider，token 被丢弃，返回空 secrets。
    #[cfg(not(feature = "github-api"))]
    pub fn from_github_token(_token: String) -> Self {
        SyncSecrets::default()
    }

    /// 是否为空（无任何 Provider 密钥）。
    pub fn is_empty(&self) -> bool {
        self.provider_secrets.is_none()
    }
}

/// 通用同步策略 — LWW engine 所需的 provider-neutral 配置。
///
/// 从 [`SyncConfig`] 转换而来，只携带 engine 决策需要的通用字段，
/// 不含任何 GitHub 特定参数（token/api_base_url 等在创建 Provider 时解析）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncPolicy {
    /// 是否启用同步。
    pub enabled: bool,
    /// 是否启用自动同步。
    pub auto_sync: bool,
    /// 自动同步间隔（秒），最小有效值 60，0 表示仅手动。
    pub sync_interval_seconds: u32,
    /// 平台是否授予网络访问权限。
    pub has_network_permission: bool,
}

impl SyncPolicy {
    /// 从 `SyncConfig` 转换为通用同步策略。
    pub fn from_config(config: &SyncConfig) -> Self {
        Self {
            enabled: config.enabled,
            auto_sync: config.auto_sync,
            sync_interval_seconds: config.sync_interval_seconds,
            has_network_permission: config.has_network_permission,
        }
    }
}

impl Default for SyncPolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            auto_sync: false,
            sync_interval_seconds: 60,
            has_network_permission: true,
        }
    }
}
