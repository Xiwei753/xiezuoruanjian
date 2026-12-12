//! 统一同步路由 — 通用 Git HTTPS 优先，GitHub 不可达时自动转 REST API。
//!
//! 用户不选择传输方式；只配置仓库地址、分支、用户名与密码/令牌。
//! - 非 `github.com` 仓库始终使用标准 Git Smart HTTP。
//! - 官方 `github.com` 仓库先探测 Git HTTPS；只有连接/传输不可达
//!   （DNS、超时、连接重置、代理拒绝）或 Git 连接未提供错误细节时，才改用 `api.github.com`。
//! - 认证失败、权限不足、TLS 证书错误、non-fast-forward 不做 API 后备。
//! - 一次完整同步只使用一种传输；后备时重新读取远端状态并重新规划。

use std::path::{Path, PathBuf};

#[cfg(feature = "github-api")]
use crate::sync::provider::error::ProviderError;
use crate::sync::provider::git_https::{
    GitHttpsProvider, GitHttpsProviderConfig, GitHttpsRuntimeConfig,
};
use crate::sync::provider::{ProviderConfig, SyncProvider};
use crate::sync::types::{SyncConfig, SyncSecrets};
use crate::sync::url::sanitize_remote_url;

const GIT_CACHE_DIR: &str = "app-meta/sync/git-cache";

/// Routing choice for a single sync operation. Replanning within that operation
/// keeps its chosen transport; the next operation starts with Git again.
#[derive(Default, PartialEq, Eq)]
pub(crate) enum SyncRoute {
    #[default]
    GitFirst,
    GithubApi,
}

impl SyncRoute {
    #[cfg(feature = "github-api")]
    fn probe_git(
        &mut self,
        probe: impl FnOnce() -> Result<(), ProviderError>,
    ) -> Result<Option<(&'static str, String)>, ProviderError> {
        if *self == Self::GithubApi {
            return Ok(None);
        }
        match probe() {
            Ok(()) => Ok(None),
            Err(error @ ProviderError::Network { .. })
            | Err(error @ ProviderError::ConnectWithoutDiagnostic) => {
                *self = Self::GithubApi;
                let code = error.stable_code();
                let reason = match error {
                    ProviderError::Network { reason } => reason,
                    other => other.to_string(),
                };
                Ok(Some((code, reason)))
            }
            Err(error) => Err(error),
        }
    }
}

/// 判断 URL 是否为官方 `github.com` 的 HTTPS 仓库（按主机精确匹配）。
pub fn is_github_https_remote(remote_url: &str) -> bool {
    let sanitized = sanitize_remote_url(remote_url).sanitized_url;
    let Some((scheme, rest)) = sanitized.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    let authority = rest.split('/').next().unwrap_or_default();
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default();
    host.eq_ignore_ascii_case("github.com")
        && rest
            .split_once('/')
            .map(|(_, path)| !path.trim_matches('/').is_empty())
            .unwrap_or(false)
}

pub(crate) fn is_https(remote_url: &str) -> bool {
    sanitize_remote_url(remote_url)
        .sanitized_url
        .to_ascii_lowercase()
        .starts_with("https://")
}

fn cache_dir(app_data_root: &Path, remote_url: &str) -> PathBuf {
    use sha2::{Digest, Sha256};
    let sanitized = sanitize_remote_url(remote_url).sanitized_url;
    let mut hasher = Sha256::new();
    hasher.update(sanitized.as_bytes());
    let digest = hasher.finalize();
    let key: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    app_data_root.join(GIT_CACHE_DIR).join(key)
}

/// 从持久化配置构造通用 Git HTTPS Provider。
fn git_provider(
    app_data_root: &Path,
    config: &GitHttpsProviderConfig,
    secrets: &SyncSecrets,
) -> crate::error::Result<GitHttpsProvider> {
    let runtime = GitHttpsRuntimeConfig::from_persisted(config, secrets.provider_secrets.as_ref())
        .map_err(crate::Error::from)?;
    let dir = cache_dir(app_data_root, &runtime.remote_url);
    Ok(GitHttpsProvider::new(runtime, dir))
}

/// 官方 GitHub HTTPS 不可达时，把通用配置转换为 REST 配置。
#[cfg(feature = "github-api")]
fn github_api_config(
    config: &GitHttpsProviderConfig,
) -> crate::sync::provider::github::config::GitHubProviderConfig {
    crate::sync::provider::github::config::GitHubProviderConfig {
        remote_url: sanitize_remote_url(&config.remote_url).sanitized_url,
        branch: config.branch.clone(),
        username: if config.username.is_empty() {
            "x-access-token".to_string()
        } else {
            config.username.clone()
        },
        transport: crate::sync::provider::github::config::GitHubTransport::HttpsToken,
    }
}

/// 统一 provider 工厂。
///
/// `create_github_api` 由 facade 注入：完成 transport 初始化并构造 GitHubProvider。
/// 只在 Git HTTPS 探测符合后备条件时调用。
pub fn create_provider<F>(
    config: &SyncConfig,
    secrets: &SyncSecrets,
    app_data_root: &Path,
    create_github_api: F,
) -> crate::error::Result<Box<dyn SyncProvider>>
where
    F: FnOnce(
        &crate::sync::provider::ProviderConfig,
    ) -> crate::error::Result<Box<dyn SyncProvider>>,
{
    create_provider_with_route(
        config,
        secrets,
        app_data_root,
        &mut SyncRoute::default(),
        None,
        create_github_api,
    )
}

pub(crate) fn create_provider_with_route<F>(
    config: &SyncConfig,
    secrets: &SyncSecrets,
    app_data_root: &Path,
    route: &mut SyncRoute,
    operation_id: Option<&str>,
    create_github_api: F,
) -> crate::error::Result<Box<dyn SyncProvider>>
where
    F: FnOnce(&ProviderConfig) -> crate::error::Result<Box<dyn SyncProvider>>,
{
    match config.provider_config.as_ref() {
        Some(ProviderConfig::GitHttps(git_config)) => create_git_or_fallback(
            git_config,
            secrets,
            app_data_root,
            route,
            operation_id,
            create_github_api,
        ),
        #[cfg(feature = "github-api")]
        Some(ProviderConfig::GitHub(github_config)) => {
            // 旧 GitHub 配置：HTTPS 仓库优先走 Git，其余（SSH/Enterprise）保持 API。
            if is_https(&github_config.remote_url) {
                let git_config = GitHttpsProviderConfig {
                    remote_url: github_config.remote_url.clone(),
                    branch: github_config.branch.clone(),
                    username: github_config.username.clone(),
                };
                create_git_or_fallback(
                    &git_config,
                    secrets,
                    app_data_root,
                    route,
                    operation_id,
                    create_github_api,
                )
            } else {
                time_route_step(operation_id, "github_api_init", || {
                    create_github_api(&ProviderConfig::GitHub(github_config.clone()))
                })
            }
        }
        None if config.active_provider == "git_https" => Err(crate::Error::Other(
            "missing git https provider config".into(),
        )),
        None => Err(crate::Error::NotImplemented),
        #[cfg(not(feature = "github-api"))]
        Some(_) => Err(crate::Error::NotImplemented),
    }
}

fn create_git_or_fallback<F>(
    git_config: &GitHttpsProviderConfig,
    secrets: &SyncSecrets,
    app_data_root: &Path,
    route: &mut SyncRoute,
    operation_id: Option<&str>,
    create_github_api: F,
) -> crate::error::Result<Box<dyn SyncProvider>>
where
    F: FnOnce(&ProviderConfig) -> crate::error::Result<Box<dyn SyncProvider>>,
{
    let mut provider = git_provider(app_data_root, git_config, secrets)?;

    if !is_github_https_remote(&provider.config().remote_url) {
        // 通用 Git 平台（GitLab/Gitee/Gitea/Forgejo/Bitbucket/自建）直接使用。
        log::info!(
            "sync.route: provider=git_https host_class=other fallback=false phase=git_probe"
        );
        return Ok(Box::new(provider));
    }

    #[cfg(feature = "github-api")]
    {
        match route
            .probe_git(|| time_route_step(operation_id, "git_probe", || provider.probe_for_route()))
        {
            Ok(reason) if *route == SyncRoute::GithubApi => {
                let reason_code = reason
                    .as_ref()
                    .map_or("operation_replan", |(code, _)| *code);
                log::warn!(
                    "sync.route: provider=github_api host_class=github fallback=true phase=git_probe reason_code={reason_code}"
                );
                fallback_to_github_api(
                    git_config,
                    operation_id,
                    create_github_api,
                    reason.map(|(_, reason)| reason),
                )
            }
            Ok(_) => {
                log::info!(
                    "sync.route: provider=git_https host_class=github fallback=false phase=git_probe"
                );
                Ok(Box::new(provider))
            }
            Err(error) => {
                log::warn!(
                    "sync.route: provider=git_https host_class=github fallback=false phase=git_probe git_operation=probe reason_code={}",
                    error.stable_code()
                );
                Err(crate::Error::from(error))
            }
        }
    }

    #[cfg(not(feature = "github-api"))]
    {
        let _ = (create_github_api, route);
        match time_route_step(operation_id, "git_probe", || provider.probe_for_route()) {
            Ok(()) => {
                log::info!(
                    "sync.route: provider=git_https host_class=github fallback=false phase=git_probe"
                );
                Ok(Box::new(provider))
            }
            Err(error) => {
                log::warn!(
                    "sync.route: provider=git_https host_class=github fallback=false phase=git_probe git_operation=probe reason_code={}",
                    error.stable_code()
                );
                Err(crate::Error::from(error))
            }
        }
    }
}

// Measure the underlying probe itself: a skipped probe on an API replan emits nothing.
fn time_route_step<T, E>(
    operation_id: Option<&str>,
    phase: &'static str,
    step: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    let Some(operation_id) = operation_id else {
        return step();
    };
    let started = std::time::Instant::now();
    let result = step();
    writer_diagnostics::record_event(writer_diagnostics::DiagnosticEvent {
        timestamp_ms: chrono::Utc::now().timestamp_millis(),
        sequence: 0,
        session_id: String::new(),
        level: writer_diagnostics::DiagnosticLevel::Info,
        origin: writer_diagnostics::DiagnosticOrigin::App,
        event: "sync.phase.end".to_string(),
        target: "sync.run".to_string(),
        message: None,
        fields: std::collections::BTreeMap::from([
            ("operation_id".to_string(), operation_id.into()),
            ("phase".to_string(), phase.into()),
            (
                "duration_ms".to_string(),
                u64::try_from(started.elapsed().as_millis())
                    .unwrap_or(u64::MAX)
                    .into(),
            ),
            (
                "outcome".to_string(),
                if result.is_ok() { "success" } else { "error" }.into(),
            ),
        ]),
    });
    result
}

#[cfg(feature = "github-api")]
fn fallback_to_github_api<F>(
    git_config: &GitHttpsProviderConfig,
    operation_id: Option<&str>,
    create_github_api: F,
    git_error: Option<String>,
) -> crate::error::Result<Box<dyn SyncProvider>>
where
    F: FnOnce(&ProviderConfig) -> crate::error::Result<Box<dyn SyncProvider>>,
{
    let api_config = github_api_config(git_config);
    log::info!(
        "sync.route: provider=github_api host_class=github fallback=true phase=github_api_fallback_init"
    );
    match time_route_step(operation_id, "github_api_init", || {
        create_github_api(&ProviderConfig::GitHub(api_config))
    }) {
        Ok(provider) => {
            log::info!(
                "sync.route: provider=github_api host_class=github fallback=true phase=github_api_fallback_init result=ok"
            );
            Ok(provider)
        }
        Err(api_error) => {
            let category = api_error.sync_category();
            log::warn!(
                "sync.route: provider=github_api host_class=github fallback=true phase=github_api_fallback_init result=error reason_code={}",
                if category.is_empty() { "other" } else { category }
            );
            match git_error {
                // 保留 API 自身的错误分类（例如令牌缺失/无效仍是认证错误），
                // 同时附带 Git HTTPS 不可达原因，避免把认证失败误报为网络被墙。
                Some(git_reason) => match api_error {
                    crate::Error::SyncAuthFailed { reason } => Err(crate::Error::SyncAuthFailed {
                        reason: format!("{reason} (Git HTTPS also unavailable: {git_reason})"),
                    }),
                    crate::Error::SyncNetworkUnavailable { reason } => {
                        Err(crate::Error::SyncNetworkUnavailable {
                            reason: format!("{reason} (Git HTTPS also unavailable: {git_reason})"),
                        })
                    }
                    other => Err(other),
                },
                None => Err(api_error),
            }
        }
    }
}

#[cfg(all(test, feature = "github-api"))]
mod tests {
    use super::*;

    #[test]
    fn github_fallback_stays_within_the_current_operation() {
        let mut first_run = SyncRoute::default();
        assert_eq!(
            first_run
                .probe_git(|| Err(ProviderError::Network {
                    reason: "connection reset".into(),
                }))
                .unwrap()
                .as_ref()
                .map(|(code, reason)| (*code, reason.as_str())),
            Some(("network", "connection reset"))
        );
        assert!(first_run == SyncRoute::GithubApi);
        assert_eq!(
            first_run
                .probe_git(|| panic!("API replan must stay on API"))
                .unwrap(),
            None
        );

        let mut next_run = SyncRoute::default();
        let mut probed = false;
        assert_eq!(
            next_run
                .probe_git(|| {
                    probed = true;
                    Ok(())
                })
                .unwrap(),
            None
        );
        assert!(probed && next_run == SyncRoute::GitFirst);
    }

    #[test]
    fn github_probe_without_a_diagnostic_switches_only_that_operation() {
        let mut route = SyncRoute::default();
        let reason = route
            .probe_git(|| Err(ProviderError::ConnectWithoutDiagnostic))
            .unwrap()
            .unwrap();
        assert_eq!(reason.0, "connect_without_diagnostic");
        assert!(route == SyncRoute::GithubApi);
        assert_eq!(
            route.probe_git(|| panic!("must not re-probe Git")).unwrap(),
            None
        );

        let mut next = SyncRoute::default();
        let error = ProviderError::Other {
            reason: "unrelated probe error".into(),
        };
        assert_eq!(next.probe_git(|| Err(error.clone())), Err(error));
        assert!(next == SyncRoute::GitFirst);
    }

    #[test]
    fn github_authentication_error_does_not_switch_routes() {
        let mut route = SyncRoute::default();
        let failure = route.probe_git(|| {
            Err(ProviderError::AuthFailed {
                reason: "credentials rejected".into(),
            })
        });
        assert!(matches!(failure, Err(ProviderError::AuthFailed { .. })));
        assert!(route == SyncRoute::GitFirst);
    }
}
