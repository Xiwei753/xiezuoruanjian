use super::service::{ApiResult, WriterCoreApi};
use super::types::*;
use crate::sync::cancellation_token::{SyncCancellationToken, SyncProgressSink};
use sha2::{Digest, Sha256};
use std::time::Instant;

/// Which profile operation failed. The config file and platform secret store
/// are separate persistence destinations.
#[derive(Debug)]
pub enum SyncProfileUpdateError {
    LoadConfig(crate::api::error::WriterError),
    LoadSecrets(crate::api::error::WriterError),
    SaveConfig(crate::api::error::WriterError),
    SaveSecrets(crate::api::error::WriterError),
    CredentialRequiredForNewOrigin,
    RestoreSecretsAfterConfigError {
        config_error: crate::api::error::WriterError,
        restore_error: crate::api::error::WriterError,
    },
}

/// A persisted endpoint and its credential, owned by one sync operation.
pub struct SyncRunProfile {
    config: SyncConfigDto,
    secrets: crate::sync::SyncSecrets,
}

impl SyncRunProfile {
    pub fn config(&self) -> &SyncConfigDto {
        &self.config
    }

    pub fn set_network_permissions(&mut self, has_network: bool, has_network_state: bool) {
        self.config.has_network_permission = has_network;
        self.config.has_network_state_permission = has_network_state;
    }

    pub fn into_settings(self) -> (SyncConfigDto, SyncSecretsDto) {
        (self.config, self.secrets.into())
    }
}

#[derive(Debug)]
pub enum SyncProfileReadError {
    Config(crate::api::error::WriterError),
    Credentials(crate::api::error::WriterError),
}

impl From<SyncProfileReadError> for crate::api::error::WriterError {
    fn from(error: SyncProfileReadError) -> Self {
        match error {
            SyncProfileReadError::Config(error) | SyncProfileReadError::Credentials(error) => error,
        }
    }
}

fn profile_remote_url(config: &SyncConfigDto) -> &str {
    match &config.provider_config {
        Some(ProviderConfigDto::GitHub { remote_url, .. })
        | Some(ProviderConfigDto::GitHttps { remote_url, .. }) => remote_url,
        None => "",
    }
}

fn same_remote_origin(old_url: &str, new_url: &str) -> bool {
    if old_url == new_url {
        return true;
    }
    match (url::Url::parse(old_url), url::Url::parse(new_url)) {
        (Ok(old), Ok(new)) => old.host().is_some() && old.origin() == new.origin(),
        _ => false,
    }
}

fn record_sync_diagnostic(
    event: &str,
    target: &str,
    fields: std::collections::BTreeMap<String, serde_json::Value>,
) {
    writer_diagnostics::record_event(writer_diagnostics::DiagnosticEvent {
        timestamp_ms: chrono::Utc::now().timestamp_millis(),
        sequence: 0,
        session_id: String::new(),
        level: if event.starts_with("sync.object.")
            || event.starts_with("sync.target.")
            || (target == "sync.target" && event.starts_with("sync.phase."))
        {
            writer_diagnostics::DiagnosticLevel::Debug
        } else {
            writer_diagnostics::DiagnosticLevel::Info
        },
        origin: writer_diagnostics::DiagnosticOrigin::App,
        event: event.to_string(),
        target: target.to_string(),
        message: None,
        fields,
    });
}

fn sync_diagnostic_fields(
    operation_id: &str,
    phase: &str,
    target_digest: Option<&str>,
) -> std::collections::BTreeMap<String, serde_json::Value> {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(
        "operation_id".to_string(),
        serde_json::Value::String(operation_id.to_string()),
    );
    fields.insert(
        "phase".to_string(),
        serde_json::Value::String(phase.to_string()),
    );
    if let Some(target_digest) = target_digest {
        fields.insert(
            "target_digest".to_string(),
            serde_json::Value::String(target_digest.to_string()),
        );
    }
    fields
}

fn sync_error_category(error: &crate::api::error::WriterError) -> &str {
    match error {
        crate::api::error::WriterError::Io(_) | crate::api::error::WriterError::RetryableIo(_) => {
            "local_io"
        }
        crate::api::error::WriterError::Json(_) => "local_decode",
        crate::api::error::WriterError::RetryableNetwork(_) => "network",
        crate::api::error::WriterError::Authentication(_) => "authentication",
        crate::api::error::WriterError::SyncConflict(_)
        | crate::api::error::WriterError::Conflict(_) => "conflict",
        crate::api::error::WriterError::NotImplemented => "unsupported",
        crate::api::error::WriterError::SyncFailure { category, .. } => category,
        _ => "sync_error",
    }
}

fn core_sync_category(error: &crate::Error) -> String {
    let category = error.sync_category();
    if category.is_empty() {
        "other".to_string()
    } else {
        category.to_string()
    }
}

/// Provider 初始化错误在保留真实阶段/分类后，仍需保持网络类错误原有的
/// REST 后备重试语义；证书、CA、本地缓存等错误不进入此分支。
fn writer_error_is_retryable_network(error: &crate::api::error::WriterError) -> bool {
    use crate::api::error::WriterError;
    match error {
        WriterError::RetryableNetwork(_) => true,
        WriterError::SyncFailure { category, .. } => matches!(
            category.as_str(),
            "network" | "rate_limited" | "temporary_unavailable"
        ),
        _ => false,
    }
}

fn record_sync_phase_failure(
    operation_id: &str,
    phase: &str,
    error: &crate::api::error::WriterError,
) {
    let mut fields = sync_diagnostic_fields(operation_id, phase, None);
    fields.insert(
        "error_code".to_string(),
        serde_json::Value::String(error.code().to_string()),
    );
    fields.insert(
        "error_category".to_string(),
        serde_json::Value::String(sync_error_category(error).to_string()),
    );
    record_sync_diagnostic("sync.phase.failure", "sync.run", fields);
}

/// 把冻结的远端对象索引写成临时 v2 存储，供发布阶段读取。
fn sync_target_digest(target: &str) -> String {
    format!("{:x}", Sha256::digest(target.as_bytes()))
}

fn record_sync_object_transfer(
    operation_id: &str,
    target_digest: &str,
    object_path: &str,
    action: &str,
) {
    let mut fields = sync_diagnostic_fields(operation_id, "object_transfer", Some(target_digest));
    fields.insert(
        "object_path_digest".to_string(),
        serde_json::Value::String(sync_target_digest(object_path)),
    );
    // Issue #1073：transfer 阶段也带稳定对象身份，便于把下载/删除事实和
    // 后续 durable 决议按同一对象关联；仍只提供相对路径与身份，不含正文。
    fields.insert(
        "object_path".to_string(),
        serde_json::Value::String(object_path.to_string()),
    );
    let (object_type, object_id) = crate::sync::local_mutations::object_identity(object_path);
    if let Some(object_type) = object_type {
        fields.insert(
            "object_type".to_string(),
            serde_json::Value::String(object_type),
        );
    }
    if let Some(object_id) = object_id {
        fields.insert(
            "object_id".to_string(),
            serde_json::Value::String(object_id),
        );
    }
    fields.insert(
        "action".to_string(),
        serde_json::Value::String(action.to_string()),
    );
    record_sync_diagnostic("sync.object.transfer", "sync.object", fields);
}

struct SyncDiagnosticPhase {
    operation_id: String,
    phase: String,
    target_digest: Option<String>,
    started_at: Instant,
    network_metrics_start: Option<crate::sync::provider::ProviderNetworkMetrics>,
    network_metrics_delta: Option<crate::sync::provider::ProviderNetworkMetrics>,
    finished: bool,
}

impl SyncDiagnosticPhase {
    fn start(operation_id: &str, phase: &str, target_digest: Option<String>) -> Self {
        let guard = Self {
            operation_id: operation_id.to_string(),
            phase: phase.to_string(),
            target_digest,
            started_at: Instant::now(),
            network_metrics_start: None,
            network_metrics_delta: None,
            finished: false,
        };
        guard.record("sync.phase.start", None);
        guard
    }

    fn start_with_provider(
        operation_id: &str,
        phase: &str,
        target_digest: Option<String>,
        provider: &dyn crate::sync::provider::SyncProvider,
    ) -> Self {
        let mut guard = Self::start(operation_id, phase, target_digest);
        guard.network_metrics_start = Some(provider.network_metrics());
        guard
    }

    fn finish(mut self, outcome: &str) {
        self.record("sync.phase.end", Some(outcome));
        self.finished = true;
    }

    fn finish_with_provider(
        mut self,
        outcome: &str,
        provider: &dyn crate::sync::provider::SyncProvider,
    ) {
        let end = provider.network_metrics();
        let start = self.network_metrics_start.take().unwrap_or_default();
        self.network_metrics_delta = Some(crate::sync::provider::ProviderNetworkMetrics {
            request_count: end.request_count.saturating_sub(start.request_count),
            bytes_received: end.bytes_received.saturating_sub(start.bytes_received),
            bytes_sent: end.bytes_sent.saturating_sub(start.bytes_sent),
            operation_id: end.operation_id,
            metric_scope: end.metric_scope,
        });
        self.record("sync.phase.end", Some(outcome));
        self.finished = true;
    }

    fn record(&self, event: &str, outcome: Option<&str>) {
        let mut fields = sync_diagnostic_fields(
            &self.operation_id,
            &self.phase,
            self.target_digest.as_deref(),
        );
        if let Some(outcome) = outcome {
            fields.insert(
                "outcome".to_string(),
                serde_json::Value::String(outcome.to_string()),
            );
        }
        if event.ends_with(".end") {
            fields.insert(
                "duration_ms".to_string(),
                serde_json::Value::Number(serde_json::Number::from(
                    u64::try_from(self.started_at.elapsed().as_millis()).unwrap_or(u64::MAX),
                )),
            );
            if let Some(metrics) = &self.network_metrics_delta {
                fields.insert(
                    "request_count".to_string(),
                    serde_json::Value::Number(serde_json::Number::from(metrics.request_count)),
                );
                fields.insert(
                    "bytes_received".to_string(),
                    serde_json::Value::Number(serde_json::Number::from(metrics.bytes_received)),
                );
                fields.insert(
                    "bytes_sent".to_string(),
                    serde_json::Value::Number(serde_json::Number::from(metrics.bytes_sent)),
                );
                fields.insert(
                    "metric_scope".to_string(),
                    serde_json::Value::String(metrics.metric_scope.clone()),
                );
            }
        }
        let target = if self.target_digest.is_some() {
            "sync.target"
        } else {
            "sync.run"
        };
        record_sync_diagnostic(event, target, fields);
    }
}

impl Drop for SyncDiagnosticPhase {
    fn drop(&mut self) {
        if !self.finished {
            self.record("sync.phase.end", Some("interrupted"));
            self.finished = true;
        }
    }
}

/// 一次同步的显式运行模式。
///
/// `force_sync` 只表示"绕过周期间隔/防抖"（手动、启动、交接、前台、网络恢复），
/// 不再表示"绕过本地/远端版本比对"。真正需要重建索引或重新核对全树的场景
/// （迁移、基线缺失、用户显式要求修复）走 [`SyncRunMode::RebuildIndex`]。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SyncRunMode {
    Incremental,
    RebuildIndex,
}

impl SyncRunMode {
    /// 平台触发名 `rebuild` / `full_scan` 表示显式重建；其余一律增量。
    fn from_trigger(trigger: &str) -> Self {
        if trigger.eq_ignore_ascii_case("rebuild") || trigger.eq_ignore_ascii_case("full_scan") {
            Self::RebuildIndex
        } else {
            Self::Incremental
        }
    }
}

/// 一轮编排的实际产出。
///
/// 只返回 `FullSyncResultDto` 会让"本轮到底推送了哪个提交"丢失在内部函数里，
/// 外层只能靠重新读 HEAD 猜测（Issue #1065 复审 #1）。远端发布事实必须和
/// 结果一起返回：checkpoint 用真实推送回执推进，而不是前后 HEAD 相等。
struct RoundOutcome {
    result: FullSyncResultDto,
    /// 本轮实际创建的远端提交（未发布时为 None）。
    published_revision: Option<String>,
    /// 本轮远端发布是否成功完成（含"确认无需提交"）。只有成功发布才能确认
    /// 本地 mutation；失败/跳过时账本事实必须保持未确认（复审 #3）。
    publish_succeeded: bool,
}

fn add_fingerprint_field(hasher: &mut Sha256, key: &str, value: &[u8]) {
    hasher.update((key.len() as u64).to_le_bytes());
    hasher.update(key.as_bytes());
    hasher.update((value.len() as u64).to_le_bytes());
    hasher.update(value);
}

/// 本轮开始前各 target 的未确认 mutation 快照（path → op/hash/seq）。
///
/// 推送成功后只按这份快照确认确实随本轮提交发布的事实；同步期间新写入的
/// 更大序号保留为下一轮 outbox。

fn repository_identity(config: &crate::sync::SyncConfig) -> Option<String> {
    match serde_json::to_vec(&(&config.active_provider, &config.provider_config)) {
        Ok(identity) => Some(format!("{:x}", Sha256::digest(identity))),
        Err(error) => {
            log::warn!("[sync] failed to serialize repository identity for checkpoint: {error}");
            None
        }
    }
}

/// GitHub 仓库是否还值得在完整同步失败后改用 API 重试。
///
/// 仅当配置指向官方 `github.com` HTTPS 仓库、且本轮尚未判定 Git 不可达时成立。
/// 认证/权限/证书/non-fast-forward 不会走到 `RetryableNetwork`，因此不会被重试。
fn full_sync_has_network_failure(result: &FullSyncResultDto) -> bool {
    matches!(result.error_category.as_deref(), Some("network" | "remote_publish_network"))
        || result
            .targets
            .iter()
            .any(|target| target.result.error_category.as_deref() == Some("network"))
}

/// 远端版本在规划后变化，旧 batch 已不能安全提交。
///
/// `PreconditionFailed` 在完整同步结果中稳定映射为 `precondition_failed`。
/// 必须重新执行整轮同步（新 provider、新远端快照、重新 LWW），不能在
/// generation 层重放旧 mutations。
fn full_sync_has_precondition_failure(result: &FullSyncResultDto) -> bool {
    matches!(
        result.error_category.as_deref(),
        Some("precondition_failed" | "remote_precondition_failed")
    )
        || result
            .targets
            .iter()
            .any(|target| target.result.error_category.as_deref() == Some("precondition_failed"))
}

fn should_retry_full_sync_via_github_api(config: &crate::sync::SyncConfig) -> bool {
    use crate::sync::provider::{router, ProviderConfig};

    if router::is_git_known_unreachable() {
        return false;
    }
    match config.provider_config.as_ref() {
        Some(ProviderConfig::GitHttps(git)) => router::is_github_https_remote(&git.remote_url),
        #[cfg(feature = "github-api")]
        Some(ProviderConfig::GitHub(github)) => router::is_github_https_remote(&github.remote_url),
        _ => false,
    }
}

fn remote_publish_category(error: &crate::sync::provider::ProviderError) -> &'static str {
    use crate::sync::provider::ProviderError;
    match error {
        ProviderError::Network { .. } => "remote_publish_network",
        ProviderError::PreconditionFailed { .. } => "remote_precondition_failed",
        ProviderError::RateLimited { .. } => "remote_rate_limited",
        ProviderError::AuthFailed { .. } | ProviderError::PermissionDenied { .. } => "remote_auth_failed",
        _ => "remote_publish_failed",
    }
}

fn carry_committed_sync_changes(previous: FullSyncResultDto, next: &mut FullSyncResultDto) {
    next.local_content_changed |= previous.local_content_changed;
    next.total_downloaded = next.total_downloaded.saturating_add(previous.total_downloaded);
    next.total_overwritten = next.total_overwritten.saturating_add(previous.total_overwritten);
    next.total_local_deletes = next.total_local_deletes.saturating_add(previous.total_local_deletes);
    let mut changes = previous.chapter_changes;
    for receipt in std::mem::take(&mut next.chapter_changes) {
        if let Some(first) = changes.iter_mut().find(|first| {
            first.project_id == receipt.project_id
                && first.volume_id == receipt.volume_id
                && first.chapter_id == receipt.chapter_id
        }) {
            first.after = receipt.after;
            first.content_changed |= receipt.content_changed;
            first.deleted = receipt.deleted;
        } else {
            changes.push(receipt);
        }
    }
    next.chapter_changes = changes;
}

fn finish_replanned_sync(
    previous: ApiResult<FullSyncResultDto>,
    mut next: ApiResult<FullSyncResultDto>,
) -> ApiResult<FullSyncResultDto> {
    if let Ok(previous) = previous {
        if let Ok(output) = &mut next {
            carry_committed_sync_changes(previous, output);
        } else if previous.local_content_changed || !previous.chapter_changes.is_empty() {
            // 重试在返回 DTO 之前失败时，原轮已经落盘的变更仍须交给平台协调。
            return Ok(previous);
        }
    }
    next
}

impl WriterCoreApi {
    /// 旧→新同步 profile 一次性迁移（  / D）。
    ///
    /// 详见 `crate::storage::migration`。失败时返回 `WriterError`；
    /// 冲突时返回 `NeedsReconfigure`（非 Err），由 UI 引导用户重选全局仓库。
    pub fn migrate_legacy_sync_profile(&self) -> ApiResult<LegacyMigrationOutcomeDto> {
        self.core_write()
            .migrate_legacy_sync_profile()
            .map(Into::into)
            .map_err(Into::into)
    }

    /// 旧→新同步 profile 一次性迁移，接受精确 generation metadata。
    ///
    /// 详见 `crate::storage::migration::LegacySyncProfileMigrator::migrate_with_metadata`。
    /// 当 metadata 中某 source 有 `active_generation = Some(n)` 时，精确读取
    /// `sync_token_<base>_g{n}`；当 `active_generation = None` 时回退 base key / 文件。
    pub fn migrate_legacy_sync_profile_with_metadata(
        &self,
        metadata: Vec<LegacyProfileMetadataDto>,
    ) -> ApiResult<LegacyMigrationOutcomeDto> {
        self.core_write()
            .migrate_legacy_sync_profile_with_metadata(
                &metadata.into_iter().map(Into::into).collect::<Vec<_>>(),
            )
            .map(Into::into)
            .map_err(Into::into)
    }

    /// 加载全局同步配置。
    pub fn load_sync_config(&self) -> ApiResult<SyncConfigDto> {
        self.core_read()
            .load_sync_config()
            .map(Into::into)
            .map_err(Into::into)
    }

    /// Hold the same workspace lock as profile saves. Qt may use a fresh
    /// Core instance per operation, so a Core read guard alone cannot pair
    /// the two persisted reads. Never consult the legacy platform override.
    pub fn load_sync_run_profile(&self) -> Result<SyncRunProfile, SyncProfileReadError> {
        let _workspace_lock = crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)
            .map_err(|error| SyncProfileReadError::Config(error.into()))?;
        let core = self.core_read();
        let config = core
            .load_sync_config()
            .map_err(|error| SyncProfileReadError::Config(error.into()))?;
        let secrets = core
            .load_sync_secrets()
            .map_err(|error| SyncProfileReadError::Credentials(error.into()))?;
        Ok(SyncRunProfile {
            config: config.into(),
            secrets,
        })
    }

    /// 保存全局同步配置。成功返回 true。
    pub fn save_sync_config(&self, config: SyncConfigDto) -> ApiResult<bool> {
        self.core_write()
            .save_sync_config(&config.into())
            .map(|_| true)
            .map_err(crate::api::error::WriterError::from)?;
        //   sync config 是同步引擎运行状态
        // （app-meta/sync/config.local.json），不进入本地用户版本历史。
        // is_workspace_history_path 已把 SyncEngineState 排除，这里不再调
        // record_workspace_history。
        Ok(true)
    }

    /// Edit the persisted profile under one Core guard. A missing credential
    /// update keeps the existing global credential; an empty string clears it.
    pub fn update_sync_profile(
        &self,
        edit_config: impl FnOnce(&mut SyncConfigDto),
        credential_update: Option<String>,
    ) -> Result<(SyncConfigDto, SyncSecretsDto), SyncProfileUpdateError> {
        use SyncProfileUpdateError::*;

        let _workspace_lock = crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)
            .map_err(|error| LoadConfig(error.into()))?;
        let core = self.core_write();
        let before = core
            .load_sync_config()
            .map_err(|error| LoadConfig(error.into()))?;
        let before_secrets = core
            .load_sync_secrets()
            .map_err(|error| LoadSecrets(error.into()))?;
        let mut config: SyncConfigDto = before.clone().into();
        let old_url = profile_remote_url(&config).to_string();
        edit_config(&mut config);
        let new_url = profile_remote_url(&config);
        let saved_credential = before_secrets.any_secret();
        if credential_update.is_none()
            && !new_url.is_empty()
            && !same_remote_origin(&old_url, new_url)
            && saved_credential.is_some()
        {
            return Err(CredentialRequiredForNewOrigin);
        }
        let after = config.clone().into();

        let mut changed_secrets = None;
        if let Some(credential) = credential_update {
            let new_credential = (!credential.is_empty()).then_some(credential);
            if saved_credential != new_credential {
                let secrets = new_credential
                    .map(crate::sync::SyncSecrets::from_secret)
                    .unwrap_or_default();
                // Do not publish a changed endpoint when its requested
                // credential could not be saved.
                core.save_sync_secrets(&secrets)
                    .map_err(|error| SaveSecrets(error.into()))?;
                changed_secrets = Some(secrets);
            }
        }
        if before != after {
            if let Err(config_error) = core.save_sync_config(&after) {
                if changed_secrets.is_some() {
                    if let Err(restore_error) = core.save_sync_secrets(&before_secrets) {
                        return Err(RestoreSecretsAfterConfigError {
                            config_error: config_error.into(),
                            restore_error: restore_error.into(),
                        });
                    }
                }
                return Err(SaveConfig(config_error.into()));
            }
        }
        Ok((config, changed_secrets.unwrap_or(before_secrets).into()))
    }

    /// 加载全局同步密钥（token 等）。
    /// 先查 API 层 override snapshot，
    /// 没有再短暂 core_read 从 secure storage/file 读取。
    pub fn load_sync_secrets(&self) -> ApiResult<SyncSecretsDto> {
        if let Some(secrets) = self.secrets_override_snapshot() {
            return Ok(secrets.into());
        }
        self.core_read()
            .load_sync_secrets()
            .map(Into::into)
            .map_err(Into::into)
    }

    /// 保存全局同步密钥。成功返回 true。
    ///
    /// 凭据写入根本不是历史内容，
    /// 不调用 `record_workspace_history`。凭据路径由
    /// [`crate::storage::workspace_paths::is_workspace_secret_path`]
    /// 在底层统一排除，永不进入 history change set。
    pub fn save_sync_secrets(&self, secrets: SyncSecretsDto) -> ApiResult<bool> {
        self.core_write()
            .save_sync_secrets(&secrets.into())
            .map(|_| true)
            .map_err(crate::api::error::WriterError::from)
    }

    ///  五：设置进程级 secrets override。
    /// 直接写 API 层 Mutex，不再透传到 facade::WriterCore。
    pub fn set_sync_secrets_override(&self, secrets: SyncSecretsDto) -> ApiResult<()> {
        self.set_secrets_override(Some(secrets.into()));
        Ok(())
    }

    ///  十：清除进程级 secrets override。
    pub fn clear_sync_secrets_override(&self) -> ApiResult<()> {
        self.set_secrets_override(None);
        Ok(())
    }

    ///  五：按 generation 保存凭据到安全存储。
    pub fn save_sync_secrets_for_generation(
        &self,
        generation: u64,
        secrets: SyncSecretsDto,
    ) -> ApiResult<bool> {
        self.core_write()
            .save_sync_secrets_for_generation(generation, &secrets.into())
            .map(|_| true)
            .map_err(Into::into)
    }

    ///  五：读取指定 generation 的安全存储凭据；缺失返回 None。
    pub fn load_sync_secrets_for_generation(
        &self,
        generation: u64,
    ) -> ApiResult<Option<SyncSecretsDto>> {
        self.core_read()
            .load_sync_secrets_for_generation(generation)
            .map(|opt| opt.map(Into::into))
            .map_err(Into::into)
    }

    ///  五：删除指定 generation 的安全存储凭据。
    pub fn delete_sync_secrets_for_generation(&self, generation: u64) -> ApiResult<()> {
        self.core_write()
            .delete_sync_secrets_for_generation(generation)
            .map_err(Into::into)
    }

    /// Project target 同步状态。
    pub fn load_sync_state(&self, project_id: &str) -> ApiResult<SyncStateDto> {
        self.core_read()
            .load_sync_state(project_id)
            .map(Into::into)
            .map_err(Into::into)
    }

    /// App target 同步状态。
    pub fn load_app_sync_state(&self) -> ApiResult<SyncStateDto> {
        self.core_read()
            .load_app_sync_state()
            .map(Into::into)
            .map_err(Into::into)
    }

    /// 保存 App target 同步状态。
    pub fn save_app_sync_state(&self, state: SyncStateDto) -> ApiResult<()> {
        self.core_write()
            .save_app_sync_state(&state.into())
            .map_err(crate::api::error::WriterError::from)?;
        //   App target 同步状态是同步引擎运行状态
        // （app-meta/sync/state.local.json），不进入本地用户版本历史。
        // is_workspace_history_path 已把 SyncEngineState 排除，这里不再调
        // record_workspace_history。
        Ok(())
    }

    /// 全量同步持久状态。
    ///
    /// 读取 `<app_data_root>/app-meta/sync/full_state.local.json`。
    /// 文件不存在或 JSON 损坏时返回 None，不报错。
    pub fn load_full_sync_state(&self) -> ApiResult<Option<FullSyncStateDto>> {
        self.core_read()
            .load_full_sync_state()
            .map(|opt| opt.map(Into::into))
            .map_err(Into::into)
    }

    /// 最近一次持久化的完整同步报告，供各平台页面和诊断包读取。
    pub fn load_latest_full_sync_report(&self) -> ApiResult<Option<FullSyncReportDto>> {
        self.core_read()
            .load_latest_full_sync_report()
            .map(|opt| opt.map(Into::into))
            .map_err(Into::into)
    }

    /// Recent report only if it belongs to the latest persisted sync state.
    pub fn load_full_sync_report_for_latest_state(&self) -> ApiResult<Option<FullSyncReportDto>> {
        self.core_read()
            .load_full_sync_report_for_latest_state()
            .map(|opt| opt.map(Into::into))
            .map_err(Into::into)
    }

    /// 冷启动恢复中断的 Syncing 状态，并继续发布上次中断的 sync target
    /// durable commit 决议。
    ///
    /// 读取 `full_state.local.json`，只有旧状态是 `Syncing` 才原子改成
    /// `RecoverableError("previous_full_sync_interrupted")`；其它终态不动。
    /// 然后扫描每个 target 的固定 commit decision 路径，按那份 `Decided`
    /// 继续发布尚未完成的文件；重复调用幂等。
    /// 只能在新 Core/WriterAppService 实例启动时执行一次。
    pub fn recover_interrupted_full_sync_state(&self) -> ApiResult<bool> {
        let state_changed = self.core_write().recover_interrupted_full_sync_state()?;
        let recovered = self.recover_pending_sync_commit_decisions();
        if recovered.is_empty() {
            return Ok(state_changed);
        }
        Ok(true)
    }

    /// 按每个 target 的固定 durable commit decision 继续发布未完成对象。
    ///
    /// 只按 manifest 里的 before/after 决定发布，不重新比较哪一边更新；
    /// 已发布的条目只确认，未发布的条目幂等补写。进程启动与每轮同步 Prepare
    /// 前都会调用，重复调用幂等。
    fn recover_pending_sync_commit_decisions(
        &self,
    ) -> Vec<crate::sync::commit_helpers::RecoveredSyncCommit> {
        let (app_data_root, projects_root) = {
            let core = self.core_read();
            (core.app_data_root.clone(), core.projects_root.clone())
        };
        let recovered = crate::sync::commit_helpers::recover_pending_sync_commits(
            &app_data_root,
            &projects_root,
        );
        if recovered.is_empty() {
            return recovered;
        }
        let mut applied_paths: Vec<std::path::PathBuf> = Vec::new();
        let mut chapter_changes = 0usize;
        for item in &recovered {
            applied_paths.extend(item.applied_paths.iter().map(|path| path.path.clone()));
            chapter_changes += item.chapter_changes.len();
            log::info!(
                "[sync] commit recovery: target={} applied={} chapter_changes={} pending={} superseded={}",
                item.target_live_root.display(),
                item.applied_paths.len(),
                item.chapter_changes.len(),
                item.pending.len(),
                item.superseded.len()
            );
            if !item.pending.is_empty() {
                log::warn!(
                    "[sync] commit recovery still pending for {}: {}",
                    item.target_live_root.display(),
                    item.pending.join(", ")
                );
            }
            if !item.superseded.is_empty() {
                log::warn!(
                    "[sync] commit recovery superseded objects for {}: {}",
                    item.target_live_root.display(),
                    item.superseded.join(", ")
                );
            }
        }
        if !applied_paths.is_empty() {
            let committed: Vec<crate::sync::commit_helpers::CommittedPath> = recovered
                .iter()
                .flat_map(|item| item.applied_paths.iter().cloned())
                .collect();
            {
                let core = self.core_write();
                if let Err(error) = Self::coordinate_stores_after_commit(&core, &committed) {
                    log::warn!(
                        "[sync] store coordination after commit recovery failed: {error}"
                    );
                }
                // 恢复发布同样可能留下 journal 证明投影；按回执所属 project
                // root 结算，避免启动恢复后统计一直停在 pending。
                let mut project_roots = std::collections::HashSet::new();
                for item in &recovered {
                    let target_root = item.target_live_root.as_path();
                    for change in &item.chapter_changes {
                        let project_root = if target_root.join("projects").is_dir() {
                            target_root.join("projects").join(&change.key.project_id)
                        } else {
                            target_root.to_path_buf()
                        };
                        project_roots.insert(project_root);
                    }
                }
                for project_root in project_roots {
                    if let Err(error) =
                        core.retry_pending_chapter_proof_projections(&project_root)
                    {
                        log::warn!(
                            "[sync] pending chapter proof retry after recovery failed for {}: {error}",
                            project_root.display()
                        );
                    }
                }
            }
            // 与正常 sync commit 同一 history/账本口径：同步自身写盘不能被
            // 投影成待上传的本地 mutation（服务层按该 message 跳过）。
            self.record_workspace_paths_history(&applied_paths, "full_sync_commit");
        }
        log::info!(
            "[sync] commit recovery finished: {} object(s), {} chapter change(s)",
            applied_paths.len(),
            chapter_changes
        );
        recovered
    }

    /// 平台预处理失败写同一份 Core FullSyncState 的窄接口。
    ///
    /// 只负责更新 `<app_data_root>/app-meta/sync/full_state.local.json`（与
    /// `perform_full_sync` 同一份），不新建平台第二份状态。覆盖 Android 正文 flush /
    /// app data barrier / credentials override 等 Core 根本没进入 full sync 的失败路径。
    ///
    /// - `status`：线格式状态码（`"fatal_error"` / `"recoverable_error"` / ...，与
    ///   `FullSyncStateDto.overall_status` 同一映射）；未知 code 视为 `FatalError`；
    /// - `failed_target`：传 `"preflight"`，不要伪造某个 project id。
    ///
    /// 保留旧 `last_success_time`，保证重启后顶部不会出现旧绿灯。
    pub fn record_full_sync_preflight_failure(
        &self,
        status: String,
        failed_target: String,
    ) -> ApiResult<()> {
        let parsed = super::types::sync_status_from_wire(&status);
        self.core_write()
            .record_full_sync_preflight_failure(parsed, &failed_target)
            .map_err(Into::into)
    }

    /// 平台预处理/Provider 初始化失败时保留 Core 原始分类与阶段。
    pub fn record_full_sync_preflight_failure_typed(
        &self,
        status: String,
        failed_target: String,
        error_category: String,
        phase: String,
        detail: String,
    ) -> ApiResult<()> {
        let parsed = super::types::sync_status_from_wire(&status);
        self.core_write()
            .record_full_sync_preflight_failure_typed(
                parsed,
                &failed_target,
                &error_category,
                &phase,
                &detail,
            )
            .map_err(Into::into)
    }

    /// 全量同步诊断 — 只测一次仓库、分支、token。
    pub fn perform_full_sync_diagnostics(
        &self,
        config: SyncConfigDto,
    ) -> ApiResult<FullSyncDiagnosticsResultDto> {
        let secrets = self.secrets_override_snapshot().unwrap_or_default();
        self.perform_full_sync_diagnostics_with_profile(SyncRunProfile { config, secrets })
    }

    pub fn perform_full_sync_diagnostics_with_profile(
        &self,
        profile: SyncRunProfile,
    ) -> ApiResult<FullSyncDiagnosticsResultDto> {
        let SyncRunProfile { config, secrets } = profile;
        self.core_write()
            .perform_full_sync_diagnostics(&config.into(), &secrets)
            .map(Into::into)
            .map_err(Into::into)
    }

    /// 全量同步 dry-run — 枚举 App target + 所有 Project target。
    ///
    ///   dry-run 网络 IO（读远端 catalog）在 core_write
    /// 锁外执行，拆三段短锁，避免阻塞正文/作品读取。
    ///   dry-run 用 core_read read-only state loader，
    /// 绝不写本地文件，绝不写远端（discover_legacy_remote_catalog 只读）。
    pub fn perform_full_sync_dry_run(
        &self,
        config: SyncConfigDto,
    ) -> ApiResult<FullSyncDryRunResultDto> {
        let secrets = self.secrets_override_snapshot().unwrap_or_default();
        self.perform_full_sync_dry_run_with_profile(SyncRunProfile { config, secrets })
    }

    pub fn perform_full_sync_dry_run_with_profile(
        &self,
        profile: SyncRunProfile,
    ) -> ApiResult<FullSyncDryRunResultDto> {
        let SyncRunProfile { config, secrets } = profile;
        let sync_config: crate::sync::SyncConfig = config.into();

        //   三段短锁 — 网络 IO 不持 core 写锁。
        // 1a. 短锁 A：创建 provider（transport 初始化可能涉及本地 IO）。
        let provider = if sync_config.enabled {
            // 短读锁只 clone 平台路径与 transport factory；provider 构造（含 Git 探测、
            // GitHub API 初始化）在锁外完成，不阻塞设置/正文读取。
            let (app_data_root, sync_transport) = {
                let core = self.core_read();
                (core.app_data_root.clone(), core.sync_transport.clone())
            };
            match crate::facade::WriterCore::create_sync_provider_unlocked(
                &app_data_root,
                sync_transport.as_ref(),
                &sync_config,
                &secrets,
            ) {
                Ok(p) => p,
                Err(e) => {
                    //   provider 创建失败 → 返回错误，
                    // 不降级为空 catalog（dry-run 是预览，但不能返回假的远端事实）。
                    log::warn!("[sync] dry-run: create_sync_provider_unlocked failed: {e}");
                    return Err(crate::api::error::WriterError::from(e));
                }
            }
        } else {
            // sync disabled → 不做网络 IO，用空 catalog。
            //   回退问题：短锁 snapshot paths，锁外扫描。
            let (app_data_root, projects_root) = {
                let core = self.core_read();
                (core.app_data_root.clone(), core.projects_root.clone())
            };
            return crate::facade::WriterCore::build_full_sync_dry_run_unlocked(
                &app_data_root,
                &projects_root,
                &sync_config,
                &[],
            )
            .map(Into::into)
            .map_err(Into::into);
        };
        // 写锁已释放。
        // 1b. 无锁：列出远端仍有普通对象的作品（只读目录）。
        let remote_project_ids =
            crate::sync::full_sync::discovery::discover_remote_project_ids(provider.as_ref())
                .map_err(|e| {
                    log::warn!("[sync] dry-run: discover_remote_project_ids failed: {e}");
                    crate::api::error::WriterError::from(e)
                })?;

        // 1c. 短锁 B（read）：snapshot paths，锁外扫描。
        //   回退问题：恢复短锁+锁外扫描。
        let (app_data_root, projects_root) = {
            let core = self.core_read();
            (core.app_data_root.clone(), core.projects_root.clone())
        };
        crate::facade::WriterCore::build_full_sync_dry_run_unlocked(
            &app_data_root,
            &projects_root,
            &sync_config,
            &remote_project_ids,
        )
        .map(Into::into)
        .map_err(Into::into)
    }

    /// 全量同步 — Prepare（短写锁）→ Seed staging（不持锁）→ Per-target Transfer+Commit → 聚合收口。
    ///
    /// 网络阶段完全不持 Core 锁，
    /// 避免全量同步期间阻塞所有读操作。
    ///
    /// staging seed（磁盘扫描/复制）也移出写锁，
    /// 避免冷启动读取卷章被同步 Prepare 卡住。
    ///
    /// 通用 full-sync 入口不再 `#[cfg(feature = "github-api")]`
    /// 门控。具体 Provider 能否创建由 [`crate::facade::WriterCore::create_sync_provider_for_plan`]
    /// 决定（未启用 github-api feature 时 `github_api` 分支返回 `NotImplemented`）。
    pub fn perform_full_sync(
        &self,
        config: SyncConfigDto,
        force_sync: bool,
        cancellation_token: Option<SyncCancellationToken>,
        progress_sink: Option<SyncProgressSink>,
        target_progress: Option<&crate::sync::full_sync::SyncProgressCallback>,
    ) -> ApiResult<FullSyncResultDto> {
        self.perform_full_sync_internal(
            (config, None),
            force_sync,
            cancellation_token,
            progress_sink,
            target_progress,
            None,
            None,
        )
    }

    pub fn perform_full_sync_with_profile(
        &self,
        profile: SyncRunProfile,
        force_sync: bool,
        cancellation_token: Option<SyncCancellationToken>,
        progress_sink: Option<SyncProgressSink>,
        target_progress: Option<&crate::sync::full_sync::SyncProgressCallback>,
    ) -> ApiResult<FullSyncResultDto> {
        self.perform_full_sync_internal(
            (profile.config, Some(profile.secrets)),
            force_sync,
            cancellation_token,
            progress_sink,
            target_progress,
            None,
            None,
        )
    }

    /// Harmony C ABI entry that has already recorded local preflight stages.
    /// Reuse its operation id so Core's detailed phases join the FFI diagnostics.
    #[cfg(feature = "harmony-ffi")]
    pub(crate) fn perform_full_sync_for_operation_id(
        &self,
        profile: SyncRunProfile,
        force_sync: bool,
        operation_id: String,
        trigger: &str,
    ) -> ApiResult<FullSyncResultDto> {
        self.perform_full_sync_internal(
            (profile.config, Some(profile.secrets)),
            force_sync,
            None,
            None,
            None,
            Some(operation_id),
            Some(trigger.to_string()),
        )
    }

    fn perform_full_sync_internal(
        &self,
        (config, run_secrets): (SyncConfigDto, Option<crate::sync::SyncSecrets>),
        force_sync: bool,
        cancellation_token: Option<SyncCancellationToken>,
        progress_sink: Option<SyncProgressSink>,
        target_progress: Option<&crate::sync::full_sync::SyncProgressCallback>,
        operation_id_override: Option<String>,
        trigger_override: Option<String>,
    ) -> ApiResult<FullSyncResultDto> {
        let operation_id = operation_id_override
            .or_else(|| {
                progress_sink
                    .as_ref()
                    .and_then(SyncProgressSink::operation_id)
                    .map(str::to_string)
            })
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let started_at = Instant::now();
        // Issue #1066：同步前置不再做全工作区恢复扫描。对象事实只由本轮
        // 固定远端 HEAD + 持久对象索引比较得到；正文 journal 的投影由正文层
        // 自己的恢复入口负责。
        // 平台触发原因只决定"是否绕过周期间隔"（force_sync），以及是否走显式
        // 重建；它不再影响本地/远端版本比对，也不影响冲突裁决。
        let trigger_label = progress_sink
            .as_ref()
            .and_then(SyncProgressSink::trigger)
            .or(trigger_override.as_deref())
            .unwrap_or(if force_sync { "manual" } else { "auto" })
            .to_string();
        let run_mode = SyncRunMode::from_trigger(&trigger_label);
        record_sync_diagnostic("sync.run.start", "sync.run", {
            let mut fields = sync_diagnostic_fields(&operation_id, "prepare", None);
            fields.insert(
                "trigger".to_string(),
                serde_json::Value::String(trigger_label.clone()),
            );
            fields.insert(
                "run_mode".to_string(),
                serde_json::Value::String(
                    match run_mode {
                        SyncRunMode::Incremental => "incremental",
                        SyncRunMode::RebuildIndex => "rebuild",
                    }
                    .to_string(),
                ),
            );
            fields
        });
        // Resolve the legacy override only when no paired profile was supplied.
        // An explicitly empty profile stays empty, including on every retry.
        let secrets = run_secrets
            .unwrap_or_else(|| self.secrets_override_snapshot().unwrap_or_default());
        let mut result = self.perform_full_sync_once(
            (config.clone(), &secrets),
            force_sync,
            run_mode,
            cancellation_token.clone(),
            progress_sink.clone(),
            target_progress,
            &operation_id,
        );
        let sync_config: crate::sync::SyncConfig = config.clone().into();
        let mut retried_via_github_api = false;
        let mut replanned_after_precondition = false;

        loop {
            // Issue #990：GitHub 仓库在传输中途才暴露网络不可达时，不能沿用
            // 旧的前置条件和半途结果。标记 Git 不可达后从 Prepare 阶段重新
            // 开始完整同步，由 router 改走 api.github.com。每轮最多一次。
            let cancelled = cancellation_token
                .as_ref()
                .is_some_and(SyncCancellationToken::is_cancelled);
            let retry_via_api = cfg!(feature = "github-api")
                && !retried_via_github_api
                && !cancelled
                && match &result {
                    Err(error) => writer_error_is_retryable_network(error),
                    Ok(output) => full_sync_has_network_failure(output),
                }
                && should_retry_full_sync_via_github_api(&sync_config);
            if retry_via_api {
                crate::sync::provider::router::mark_git_unreachable();
                retried_via_github_api = true;
                let next = self.perform_full_sync_once(
                    (config.clone(), &secrets),
                    true, // 同一轮的重规划，不受上一次尝试刚写下的退避限制。
                    run_mode,
                    cancellation_token.clone(),
                    progress_sink.clone(),
                    target_progress,
                    &operation_id,
                );
                result = finish_replanned_sync(result, next);
                continue;
            }

            // 远端 HEAD 在规划后变化：旧 batch 即使重试也不能提交。重新执行
            // 整轮 Prepare → 固定新 HEAD → 对象比较 → 新 batch，每轮使用新
            // provider 和新远端快照；不能重放旧决议。
            let retry_after_precondition = !replanned_after_precondition
                && !cancelled
                && match &result {
                    Ok(output) => full_sync_has_precondition_failure(output),
                    Err(crate::api::error::WriterError::PreconditionFailed(_)) => true,
                    Err(_) => false,
                };
            if retry_after_precondition {
                log::info!(
                    "[sync] perform_full_sync: remote precondition changed — replanning the full sync"
                );
                replanned_after_precondition = true;
                let next = self.perform_full_sync_once(
                    (config.clone(), &secrets),
                    true,
                    run_mode,
                    cancellation_token.clone(),
                    progress_sink.clone(),
                    target_progress,
                    &operation_id,
                );
                result = finish_replanned_sync(result, next);
                continue;
            }

            break;
        }
        let mut fields = sync_diagnostic_fields(&operation_id, "complete", None);
        let cancelled = cancellation_token
            .as_ref()
            .is_some_and(SyncCancellationToken::is_cancelled);
        fields.insert(
            "trigger".to_string(),
            serde_json::Value::String(
                progress_sink
                    .as_ref()
                    .and_then(SyncProgressSink::trigger)
                    .or(trigger_override.as_deref())
                    .unwrap_or(if force_sync { "manual" } else { "auto" })
                    .to_string(),
            ),
        );
        fields.insert(
            "duration_ms".to_string(),
            serde_json::Value::Number(serde_json::Number::from(
                u64::try_from(started_at.elapsed().as_millis()).unwrap_or(u64::MAX),
            )),
        );
        fields.insert(
            "outcome".to_string(),
            serde_json::Value::String(
                if cancelled {
                    "cancelled"
                } else if result.is_ok() {
                    "returned"
                } else {
                    "error"
                }
                .to_string(),
            ),
        );
        fields.insert(
            "termination_reason".to_string(),
            serde_json::Value::String(if cancelled {
                "cancelled_by_platform".to_string()
            } else if let Ok(output) = &result {
                output.overall_status.clone()
            } else {
                "error".to_string()
            }),
        );
        fields.insert(
            "cancel_requested".to_string(),
            serde_json::Value::Bool(cancelled),
        );
        if let Ok(output) = &result {
            fields.insert(
                "status_code".to_string(),
                serde_json::Value::String(output.overall_status.clone()),
            );
        } else if let Err(error) = &result {
            fields.insert(
                "error_code".to_string(),
                serde_json::Value::String(error.code().to_string()),
            );
            fields.insert(
                "error_category".to_string(),
                serde_json::Value::String(sync_error_category(error).to_string()),
            );
        }
        record_sync_diagnostic("sync.run.end", "sync.run", fields);
        result
    }

    /// 持久化 checkpoint：只记录退避与"已消费的远端 HEAD"。
    ///
    /// 不再保存本地对象指纹/target 版本（Issue #1066）：是否有变化由每轮
    /// 固定 HEAD + 持久对象索引比较得出，checkpoint 不参与裁决。
    ///
    /// - `published_revision`：本轮实际 push 成功的提交，优先作为已消费版本；
    /// - `consumed_remote_revision`：本轮固定快照的 HEAD（没有推送时）。
    #[allow(clippy::too_many_arguments)]
    fn persist_checkpoint(
        &self,
        app_data_root: &std::path::Path,
        repository_identity: Option<&str>,
        previous: Option<&crate::sync::full_sync_state::FullSyncCheckpoint>,
        consumed_remote_revision: Option<&str>,
        published_revision: Option<&str>,
        success: bool,
        operation_id: &str,
    ) {
        let Some(repository_identity) = repository_identity else {
            return;
        };
        let now = chrono::Utc::now().timestamp();
        let mut next =
            previous
                .cloned()
                .unwrap_or(crate::sync::full_sync_state::FullSyncCheckpoint {
                    repository_identity: repository_identity.to_string(),
                    remote_revision: String::new(),
                    local_object_fingerprint: String::new(),
                    target_fingerprints: std::collections::BTreeMap::new(),
                    target_versions: std::collections::BTreeMap::new(),
                    last_attempt_at: 0,
                    next_retry_at: 0,
                    consecutive_failures: 0,
                });
        next.repository_identity = repository_identity.to_string();
        next.record_attempt(now);
        if success {
            next.record_success(now);
            // 远端已消费版本：优先本轮自己的推送，其次本轮固定快照的 HEAD。
            if let Some(revision) = published_revision {
                next.remote_revision = revision.to_string();
            } else if let Some(revision) = consumed_remote_revision {
                next.remote_revision = revision.to_string();
            }
        } else {
            next.record_failure(now);
            // 失败不推进远端消费游标：只有真正落盘的 target 才能宣称消费了
            // 那个 HEAD，否则下一轮会把没处理的远端变化当成已处理（复审 #4）。
            // 已确认的本地事实由账本保留，重试时重新计算差异即可。
            log::info!(
                "[sync] operation {} failed; next auto retry at {} (consecutive={})",
                operation_id,
                next.next_retry_at,
                next.consecutive_failures
            );
        }
        if let Err(error) = next.save(app_data_root) {
            log::warn!("[sync] failed to persist full-sync checkpoint: {error}");
        }
    }

    /// 是否存在尚未随远端提交确认的本地业务变更。
    ///
    /// 只读 mutation 账本，不做网络探测、不扫描磁盘内容：
    /// 平台端用它决定"这一轮只需要轻量探测"还是"有东西要上传"。读不到时按
    /// 保守值 `true` 返回，避免把"不知道"当成"没有变更"。
    pub fn sync_has_pending_mutations(&self) -> bool {
        let (app_data_root, projects_root) = {
            let core = self.core_read();
            (core.app_data_root.clone(), core.projects_root.clone())
        };
        // 只读持久 mutation 账本；不再用 dirty 索引/checkpoint 指纹推断。
        // App 组共享同一份账本：只读一次，再按 group 过滤。
        let ledger = match crate::sync::local_mutations::latest_ledger(&app_data_root) {
            Ok(ledger) => ledger,
            // 账本损坏/读失败：宁可让平台做一次完整探测，也不要误报"无待上传"。
            Err(_) => return true,
        };
        match crate::sync::app_data_group_catalog::discover_local_app_data_groups(&app_data_root) {
            Ok(groups) => {
                for group in groups {
                    let confirmed = match crate::sync::SyncService::load_sync_state_read_only_for_group(
                        &app_data_root,
                        &group,
                        None,
                    ) {
                        Ok(state) => state.confirmed_mutation_seq,
                        // 状态读不到时保守地按"有变更"处理。
                        Err(_) => return true,
                    };
                    let pending = crate::sync::local_mutations::pending_records_in(
                        &ledger,
                        &confirmed,
                        crate::sync::types::SyncScope::App,
                        Some(&group),
                    );
                    match pending {
                        Ok(records) if records.is_empty() => {}
                        Ok(_) => return true,
                        Err(_) => return true,
                    }
                }
            }
            Err(_) => return true,
        }
        match crate::project::list_projects(&projects_root) {
            Ok(projects) => {
                for project in projects {
                    let project_root = projects_root.join(&project.id);
                    match crate::sync::local_mutations::pending_records(
                        &project_root,
                        crate::sync::types::SyncScope::Project,
                        None,
                    ) {
                        Ok(records) if records.is_empty() => {}
                        Ok(_) => return true,
                        Err(_) => return true,
                    }
                }
                false
            }
            Err(_) => true,
        }
    }

    /// 收口一次“无变化”快路径。
    ///
    /// 只有本轮恢复 settled（业务 obligation 全部结算）时，
    /// 聚合结果才允许停在 `NoChanges`/`Success`；否则由 finalize 升级为带
    /// 事务/路径身份的 `RecoverableError`。targets 在 finalize 后清空，保持
    /// 平台对 checkpoint no-op 的既有识别方式。
    fn finalize_fast_path_no_change(
        &self,
        no_change_targets: Vec<crate::sync::types::TargetSyncResult>,
    ) -> FullSyncResultDto {
        let mut result = self
            .core_write()
            .finalize_full_sync(no_change_targets, None, false, &[]);
        result.targets.clear();
        result.into()
    }

    #[allow(clippy::too_many_lines, clippy::cognitive_complexity)]
    fn perform_full_sync_once(
        &self,
        (config, secrets): (SyncConfigDto, &crate::sync::SyncSecrets),
        force_sync: bool,
        run_mode: SyncRunMode,
        cancellation_token: Option<SyncCancellationToken>,
        progress_sink: Option<SyncProgressSink>,
        target_progress: Option<&crate::sync::full_sync::SyncProgressCallback>,
        diagnostic_operation_id: &str,
    ) -> ApiResult<FullSyncResultDto> {
        let sync_config: crate::sync::SyncConfig = config.into();

        // 与 sync disabled 相同的 no-op FullSyncResult。
        // Issue #729：各阶段边界检查取消令牌后复用此闭包返回，避免重复构造。
        let make_noop_result =
            || -> ApiResult<FullSyncResultDto> { Ok(Self::full_sync_noop_result()) };

        // sync disabled → 直接返回 no-op，
        // 不创建 provider、不读 catalog、不建 plan、不进入 run_transfer。
        // 防止 disabled 状态下仍写远端（LiveProject 会发布只有 generation.meta.json
        // 没有 正文/manifest 的空 active generation）。
        if !sync_config.enabled {
            log::debug!("[sync] perform_full_sync: sync disabled — returning no-op");
            return make_noop_result();
        }

        // Issue #729：取消令牌已标记取消时，直接返回 no-op，与 sync disabled 相同逻辑。
        // 平台层切工作区时调用 token.cancel()，此处感知后提前终止，不进入网络阶段。
        if let Some(ref token) = cancellation_token {
            if token.is_cancelled() {
                log::debug!(
                    "[sync] perform_full_sync: cancellation token already cancelled — returning no-op"
                );
                return make_noop_result();
            }
        }

        // 上一轮（同进程内）commit 中断时，先按 durable 决议完成发布，再进入
        // 本轮 Prepare；不能在没有新变化时把待恢复对象一直留在磁盘上。
        // 启动入口 recover_interrupted_full_sync_state 与这里调用同一个幂等实现。
        self.recover_pending_sync_commit_decisions();

        // Phase 1: Prepare — 拆成三段短锁，网络 IO 不持 core 写锁。
        //   load_remote_catalog 是网络 IO，必须在
        // core_write 作用域外执行，不阻塞正文/作品读取（ 拆锁路线）。
        //
        // 1a. 短读锁：只 snapshot 平台路径与 transport factory。
        // provider 构造（transport 初始化、Git 探测、GitHub API 初始化）在锁外执行，
        // 避免手动同步期间长时间占用 Core 锁阻塞设置/正文读取。
        let provider_phase =
            SyncDiagnosticPhase::start(diagnostic_operation_id, "provider_init", None);
        let (app_data_root, sync_transport) = {
            let core = self.core_read();
            (core.app_data_root.clone(), core.sync_transport.clone())
        };
        let repo_identity = repository_identity(&sync_config);
        let checkpoint = crate::sync::full_sync_state::FullSyncCheckpoint::load(&app_data_root)
            .ok()
            .flatten();
        // 自动轮询退避按当前仓库判定，还没到时间就不建连接，也不报同步成功。
        if !force_sync {
            if let Some(checkpoint) = checkpoint.as_ref().filter(|checkpoint| {
                repo_identity.as_deref() == Some(checkpoint.repository_identity.as_str())
                    && !checkpoint.auto_retry_allowed(chrono::Utc::now().timestamp())
            }) {
                log::info!(
                    "[sync] auto sync skipped: retry backoff active until {} (failures={})",
                    checkpoint.next_retry_at,
                    checkpoint.consecutive_failures
                );
                provider_phase.finish("retry_backoff");
                return Ok(Self::full_sync_backoff_result());
            }
        }
        let provider_result = crate::facade::WriterCore::create_sync_provider_unlocked(
            &app_data_root,
            sync_transport.as_ref(),
            &sync_config,
            secrets,
        );
        let provider = match provider_result {
            Ok(provider) => provider,
            Err(error) => {
                provider_phase.finish("error");
                let category = {
                    let category = error.sync_category();
                    if category.is_empty() {
                        "other".to_string()
                    } else {
                        category.to_string()
                    }
                };
                let detail = error.to_string();
                let status = crate::sync::full_sync::error_to_persist_status(&error);
                let status_code = sync_status_to_wire(&status);
                if let Err(state_error) = self.record_full_sync_preflight_failure_typed(
                    status_code,
                    "provider_init".to_string(),
                    category.clone(),
                    "provider_init".to_string(),
                    detail.clone(),
                ) {
                    log::warn!(
                        "[sync] provider_init failed-state write failed: error_code={}",
                        state_error.code()
                    );
                }
                let writer_error = crate::api::error::WriterError::SyncFailure {
                    category,
                    stage: "provider_init".to_string(),
                    detail,
                };
                record_sync_phase_failure(diagnostic_operation_id, "provider_init", &writer_error);
                return Err(writer_error);
            }
        };
        provider.set_operation_id(Some(diagnostic_operation_id));
        provider_phase.finish("success");

        let (app_data_root, projects_root, previous_full_sync_state) = {
            let core = self.core_write();
            (
                core.app_data_root.clone(),
                core.projects_root.clone(),
                core.load_full_sync_state().ok().flatten(),
            )
        };
        let previous_was_converged = previous_full_sync_state.as_ref().is_some_and(|state| {
            crate::sync::full_sync_state::FullSyncState::is_overall_success(&state.overall_status)
                && state.failed_targets.is_empty()
        });
        let checkpoint_applicable = checkpoint.as_ref().is_some_and(|checkpoint| {
            previous_was_converged
                && repo_identity
                    .as_ref()
                    .is_some_and(|identity| checkpoint.repository_identity == *identity)
        });

        // 预检/传输阶段的失败也要写退避：否则自动调度会在每次前台唤醒里
        // 重试同一个坏状态，而 checkpoint 停留在旧版本（复审 #3）。
        let persist_failure_checkpoint = |consumed: Option<&str>| {
            self.persist_checkpoint(
                &app_data_root,
                repo_identity.as_deref(),
                checkpoint.as_ref(),
                consumed,
                None,
                false,
                diagnostic_operation_id,
            );
        };

        // A. 轻量远端探测：只读远端 refs。HEAD 与上次消费的提交一致且本地对象版本
        // 也一致时，本轮不 fetch、不建 plan、不 staging、不发布，直接结束。
        let revision_phase = SyncDiagnosticPhase::start_with_provider(
            diagnostic_operation_id,
            "remote_probe",
            None,
            provider.as_ref(),
        );
        let probed_revision = match provider.probe_remote_revision() {
            Ok(revision) => revision,
            Err(error) => {
                revision_phase.finish_with_provider("error", provider.as_ref());
                let core_error = crate::error::Error::from(error);
                let status = crate::sync::full_sync::error_to_persist_status(&core_error);
                let error_category = core_sync_category(&core_error);
                let writer_error = crate::api::error::WriterError::from(core_error);
                record_sync_phase_failure(diagnostic_operation_id, "remote_probe", &writer_error);
                persist_failure_checkpoint(None);
                log::warn!(
                    "[sync] remote_probe failed: error_code={}",
                    writer_error.code()
                );
                let _ = self.record_full_sync_preflight_failure_typed(
                    sync_status_to_wire(&status),
                    "remote_probe".to_string(),
                    error_category,
                    "remote_probe".to_string(),
                    writer_error.to_string(),
                );
                return Err(writer_error);
            }
        };
        revision_phase.finish_with_provider("success", provider.as_ref());

        // 本轮是否只需轻量探测：只以远端 HEAD 与 checkpoint 相同为准。
        // 对象是否真的未变由逐 target 的统一比较决定（Issue #1066），不再有
        // 本地指纹/脏索引快路径。
        let remote_probed_unchanged = checkpoint_applicable
            && checkpoint.as_ref().is_some_and(|checkpoint| {
                probed_revision.as_deref() == Some(checkpoint.remote_revision.as_str())
            });

        // 远端 HEAD 未变（只是本地有修改）时，用本地缓存的 commit 直接构造固定
        // 快照，不再 fetch；ls-remote 已确认远端仍是那个提交。
        if remote_probed_unchanged {
            if let Some(checkpoint) = checkpoint.as_ref() {
                provider.warm_snapshot_from_cache(&checkpoint.remote_revision);
            }
        }
        let revision_phase = SyncDiagnosticPhase::start_with_provider(
            diagnostic_operation_id,
            "remote_revision",
            None,
            provider.as_ref(),
        );
        let remote_revision_before = match provider.remote_revision() {
            Ok(revision) => revision,
            Err(error) => {
                revision_phase.finish_with_provider("error", provider.as_ref());
                let core_error = crate::error::Error::from(error);
                let status = crate::sync::full_sync::error_to_persist_status(&core_error);
                let error_category = core_sync_category(&core_error);
                let writer_error = crate::api::error::WriterError::from(core_error);
                record_sync_phase_failure(
                    diagnostic_operation_id,
                    "remote_revision",
                    &writer_error,
                );
                persist_failure_checkpoint(None);
                log::warn!(
                    "[sync] remote_revision failed: error_code={}",
                    writer_error.code()
                );
                let _ = self.record_full_sync_preflight_failure_typed(
                    sync_status_to_wire(&status),
                    "remote_revision".to_string(),
                    error_category,
                    "remote_revision".to_string(),
                    writer_error.to_string(),
                );
                return Err(writer_error);
            }
        };
        revision_phase.finish_with_provider("success", provider.as_ref());

        // Issue #1012: create the one-round buffer before bootstrap so the
        // first catalog write is part of the same final commit.
        let round = crate::sync::provider::round::RoundProvider::new(
            provider.as_ref(),
            remote_revision_before
                .clone()
                .map(crate::sync::provider::model::RemoteVersion::new),
        );

        // 写锁已释放。
        // 1b. 无锁：列出远端仍有普通对象的作品（网络 IO，只读目录）。
        // 发现失败结束本次同步，不构造空列表继续 plan——把网络失败当成
        // "远端没有作品"会让下一轮把本机作品当新作品重传。
        let remote_projects_phase = SyncDiagnosticPhase::start_with_provider(
            diagnostic_operation_id,
            "remote_projects",
            None,
            provider.as_ref(),
        );
        let remote_project_ids =
            match crate::sync::full_sync::discovery::discover_remote_project_ids(provider.as_ref()) {
                Ok(ids) => ids,
                Err(e) => {
                    remote_projects_phase.finish_with_provider("error", provider.as_ref());
                    let msg = format!("discover_remote_project_ids failed: {e}");
                    log::warn!("[sync] prepare: {msg}");
                    let status = crate::sync::full_sync::error_to_persist_status(&e);
                    let error_category = core_sync_category(&e);
                    let _ = self.record_full_sync_preflight_failure_typed(
                        sync_status_to_wire(&status),
                        "remote_projects".to_string(),
                        error_category,
                        "remote_projects".to_string(),
                        msg,
                    );
                    persist_failure_checkpoint(None);
                    return Err(crate::api::error::WriterError::from(e));
                }
            };
        remote_projects_phase.finish_with_provider("success", provider.as_ref());

        if let Some(ref token) = cancellation_token {
            if token.is_cancelled() {
                log::info!(
                    "[sync] perform_full_sync: cancellation requested after discover_remote_project_ids — returning no-op"
                );
                return make_noop_result();
            }
        }

        // 1c. 短锁 B：只 persist Syncing + snapshot app_data_root/projects_root。
        //   回退问题：恢复短锁+锁外扫描。
        // 短锁只拿 app_data_root/projects_root/sync_policy/remote snapshot + persist Syncing，
        // 释放锁后 list_projects/pending/device/planner/scan 全部锁外执行，
        // 避免阻塞正文/作品读取。
        self.core_write().persist_full_sync_started();
        // 写锁已释放。锁外构建 plan（list_projects / pending / device / planner / scan）。
        let plan_phase = SyncDiagnosticPhase::start_with_provider(
            diagnostic_operation_id,
            "plan",
            None,
            provider.as_ref(),
        );
        let mut plan = match crate::facade::WriterCore::build_full_sync_plan_unlocked(
            &app_data_root,
            &projects_root,
            &sync_config,
            force_sync,
            &remote_project_ids,
        ) {
            Ok(plan) => plan,
            Err(err) => {
                plan_phase.finish_with_provider("error", provider.as_ref());
                let msg = err.to_string();
                log::warn!("[sync] prepare: build_full_sync_plan_unlocked failed: {msg}");
                let status = crate::sync::full_sync::error_to_persist_status(&err);
                let error_category = core_sync_category(&err);
                let _ = self.record_full_sync_preflight_failure_typed(
                    sync_status_to_wire(&status),
                    "global".to_string(),
                    error_category,
                    "plan".to_string(),
                    msg,
                );
                return Err(crate::api::error::WriterError::from(err));
            }
        };
        plan_phase.finish_with_provider("success", provider.as_ref());

        // Issue #729：build_full_sync_plan_unlocked 返回后检查取消令牌。
        if let Some(ref token) = cancellation_token {
            if token.is_cancelled() {
                log::info!(
                    "[sync] perform_full_sync: cancellation requested after build_full_sync_plan_unlocked — returning no-op"
                );
                // Issue #729 评论 5765306162 问题6：persist_full_sync_started 已写
                // Syncing，取消前持久化取消终态，避免 full_state.local.json 停在 Syncing。
                self.core_write().persist_full_sync_cancelled();
                return make_noop_result();
            }
        }

        // Phase 2: Seed staging（不持锁）— 磁盘扫描/复制，创建隔离 staging 目录。
        // seed 失败直接终止本次同步，不继续拿半成品。
        // prepare_staging_runs 是纯函数，不依赖 WriterCore，无需持锁。
        //
        // seed 失败时必须把 FullSyncState 从 Syncing
        // 改为失败终态，否则下次启动/同步会永久看到上一次遗留的 Syncing。
        //
        //   staging 不再按 active_provider 分 Git/GithubApi
        // backend 走不同 seed 路径；统一调 `seed_from_live`（文件级复制）。
        // workspace 级别的 Git layout 迁移仍由 `prepare_staging_runs` 内部完成，
        // 但不作为某个 remote provider 的 staging 模式。
        // Issue #729：prepare_staging_runs 前检查取消令牌。
        if let Some(ref token) = cancellation_token {
            if token.is_cancelled() {
                log::info!(
                    "[sync] perform_full_sync: cancellation requested before prepare_staging_runs — returning no-op"
                );
                // Issue #729 评论 5765306162 问题6：persist_full_sync_started 已写
                // Syncing，取消前持久化取消终态。
                self.core_write().persist_full_sync_cancelled();
                return make_noop_result();
            }
        }
        let staging_phase = SyncDiagnosticPhase::start_with_provider(
            diagnostic_operation_id,
            "staging",
            None,
            provider.as_ref(),
        );
        // staging 只是本轮下载与裁决的临时目录：不再按对象裁剪 seed，
        // 也不再复制 live 快照（Issue #1066）。
        let mut staging_runs =
            match crate::sync::staging::prepare_staging_runs(&mut plan) {
                Ok(runs) => runs,
                Err(err) => {
                    staging_phase.finish_with_provider("error", provider.as_ref());
                    let status = crate::sync::full_sync::error_to_persist_status(&err);
                    let error_category = core_sync_category(&err);
                    let _ = self.record_full_sync_preflight_failure_typed(
                        sync_status_to_wire(&status),
                        "staging_seed".to_string(),
                        error_category,
                        "staging_seed".to_string(),
                        err.to_string(),
                    );
                    return Err(err.into());
                }
            };
        staging_phase.finish_with_provider("success", provider.as_ref());

        // Issue #729：prepare_staging_runs 返回后检查取消令牌。
        if let Some(ref token) = cancellation_token {
            if token.is_cancelled() {
                log::info!(
                    "[sync] perform_full_sync: cancellation requested after prepare_staging_runs — returning no-op"
                );
                // Issue #729 评论 5765306162 问题6：persist_full_sync_started 已写
                // Syncing，取消前持久化取消终态。
                self.core_write().persist_full_sync_cancelled();
                return make_noop_result();
            }
        }

        // Phase 3+4+5：逐 target Transfer → Commit → progress，整轮结束聚合收口。
        // Issue #779 评论 5854082763：perform_full_sync_with_provider 拿到终态后立即返回。
        // generation GC maintenance 不再在用户同步路径内 spawn，改由平台层通过
        // perform_generation_gc_maintenance 异步调用（独立 maintenance token，
        // 不复用用户同步 token），避免 GC detached thread 和下一轮用户同步同时写
        // 同一 branch 导致 PreconditionFailed。
        let RoundOutcome {
            result,
            published_revision,
            publish_succeeded,
        } = match self.perform_full_sync_with_provider_for_run(
            provider.as_ref(),
            &round,
            &plan,
            staging_runs,
            cancellation_token,
            progress_sink,
            target_progress,
            diagnostic_operation_id,
            remote_revision_before.as_deref(),
        ) {
            Ok(outcome) => outcome,
            Err(error) => {
                // 失败也要落退避与已消费的远端版本：否则自动调度会在每个前台
                // 唤醒里重试同一个坏状态，而 checkpoint 却停留在旧版本
                // （Issue #1065 复审 #3）。已落盘的本地结果不回滚。
                self.persist_checkpoint(
                    &app_data_root,
                    repo_identity.as_deref(),
                    checkpoint.as_ref(),
                    remote_revision_before.as_deref(),
                    None,
                    false,
                    diagnostic_operation_id,
                );
                return Err(error);
            }
        };

        let fully_converged = matches!(
            result.overall_status.as_str(),
            "success" | "no_changes" | "latest_wins_applied"
        ) && result.targets.iter().all(|target| {
            matches!(
                target.result.status.as_str(),
                "success" | "no_changes" | "latest_wins_applied"
            )
        });
        self.persist_checkpoint(
            &app_data_root,
            repo_identity.as_deref(),
            checkpoint.as_ref(),
            remote_revision_before.as_deref(),
            published_revision.as_deref(),
            fully_converged && publish_succeeded,
            diagnostic_operation_id,
        );

        // 同步可能修改磁盘上的星图数据（staging → commit），失效路径依赖索引
        // 确保下次查询从真实数据重建，不持有过期 entry（问题1）。
        // perform_full_sync_with_provider 内部已对每个 target evict 旧 Store 并在循环
        // 结束后统一失效索引（问题2）；此处再失效一次是冗余但安全的兜底，
        // 覆盖 staging seed 等不经过 per-target 循环的磁盘变更路径。
        self.core_write().invalidate_path_dependency_index();

        Ok(result)
    }

    /// 全量同步编排尾部 — 逐 target `Transfer → Commit → progress`，整轮结束聚合收口。
    ///
    /// Issue #762 评论 5828791004：不能同时存在"Transfer 提前写 live"和
    /// "整轮结束后统一 Commit staging"两套权威。每个 target 的顺序固定为
    /// `Transfer（不持锁）→ Commit（短写锁，写 live 终态）→ progress`：
    /// progress 发出时该 target 的 `state.local.json / conflicts.json` 已经是 live
    /// 最终状态，用户在同步进行中立即 resolve，后面其他 target 继续同步也不会再碰
    /// 这个 target 的 staging（commit 后立即 cleanup）。
    ///
    /// 整轮结束只做全局收口：generation GC、aggregate、`FullSyncState`、
    /// search index、lifecycle deletes、workspace history；
    /// **不再第二次提交任何已完成 target 的 staging**。
    ///
    /// 生产路径由 [`Self::perform_full_sync`] 在 Prepare / Seed 之后调用；
    /// 集成测试用 `MemoryProvider` + 手工 `FullSyncPlan` + `prepare_staging_runs`
    /// 驱动同一条编排。
    #[allow(clippy::too_many_lines, clippy::cognitive_complexity)]
    #[allow(clippy::too_many_lines, clippy::cognitive_complexity)]
    fn perform_full_sync_with_provider_for_run(
        &self,
        provider: &dyn crate::sync::provider::SyncProvider,
        round: &crate::sync::provider::round::RoundProvider<'_>,
        plan: &crate::sync::full_sync::FullSyncPlan,
        staging_runs: Vec<crate::sync::staging::StagingRun>,
        cancellation_token: Option<SyncCancellationToken>,
        progress_sink: Option<SyncProgressSink>,
        target_progress: Option<&crate::sync::full_sync::SyncProgressCallback>,
        diagnostic_operation_id: &str,
        remote_revision: Option<&str>,
    ) -> ApiResult<RoundOutcome> {
        struct PendingTargetCommit {
            target_index: usize,
            prepared_failure: bool,
            result: crate::sync::types::TargetSyncResult,
            target_digest: String,
            target_kind: String,
            target_id_digest: Option<String>,
            active_generation: Option<String>,
            started_at: Instant,
        }

        // 本轮实际发布的远端提交（仅当 flush 真正创建了 commit）。checkpoint 用它
        // 记录"自己成功推送后的 HEAD"，不再要求前后 HEAD 相等。
        let mut published_revision: Option<String> = None;
        let mut all_targets: Vec<crate::sync::types::TargetSyncResult> = Vec::new();
        let mut all_committed_paths: Vec<std::path::PathBuf> = Vec::new();
        let mut chapter_changes: Vec<crate::chapter::ChapterChangeReceipt> = Vec::new();
        let mut pending_commits: Vec<PendingTargetCommit> = Vec::new();
        let mut completed_transfer_results: Vec<crate::sync::types::TargetSyncResult> = Vec::new();
        let total_targets = u32::try_from(plan.targets.len()).unwrap_or(u32::MAX);

        for target_index in 0..plan.targets.len() {
            // Issue #729：每个 target 前检查取消令牌。
            if Self::sync_cancelled(cancellation_token.as_ref()) {
                log::info!(
                    "[sync] perform_full_sync: cancellation requested — breaking after {} targets",
                    pending_commits.len()
                );
                break;
            }

            let planned = &plan.targets[target_index];
            let target_digest = sync_target_digest(&planned.target.remote_prefix);
            let target_kind = planned.target_kind.as_target_kind_str().to_string();
            let target_id = planned
                .project_id
                .clone()
                .or_else(|| planned.target.app_group.as_ref().map(|group| group.id()));
            let target_id_digest = target_id.as_deref().map(sync_target_digest);
            // 对象协议不再有 generation 概念；旧字段保留到清理完 checkpoint。
            let active_generation: Option<String> = None;
            let target_started_at = Instant::now();
            let mut target_fields =
                sync_diagnostic_fields(diagnostic_operation_id, "transfer", Some(&target_digest));
            target_fields.insert(
                "target_kind".to_string(),
                serde_json::Value::String(target_kind.clone()),
            );
            target_fields.insert(
                "target_index".to_string(),
                serde_json::Value::Number(serde_json::Number::from(
                    u64::try_from(target_index).unwrap_or(u64::MAX),
                )),
            );
            target_fields.insert(
                "total_targets".to_string(),
                serde_json::Value::Number(serde_json::Number::from(total_targets)),
            );
            if let Some(target_id_digest) = target_id_digest.as_ref() {
                target_fields.insert(
                    "target_id_digest".to_string(),
                    serde_json::Value::String(target_id_digest.clone()),
                );
            }
            if let Some(remote_revision) = remote_revision {
                target_fields.insert(
                    "remote_revision".to_string(),
                    serde_json::Value::String(remote_revision.to_string()),
                );
            }
            if let Some(active_generation) = active_generation.as_deref() {
                target_fields.insert(
                    "remote_generation_digest".to_string(),
                    serde_json::Value::String(sync_target_digest(active_generation)),
                );
            }
            record_sync_diagnostic("sync.target.start", "sync.target", target_fields);

            // 1. sink.update_target_start — 标记开始处理该 target（Transfer 阶段）。
            if let Some(ref sink) = progress_sink {
                let finished = u32::try_from(target_index).unwrap_or(u32::MAX);
                sink.update_target_start(
                    &planned.target.remote_prefix,
                    planned.project_id.as_deref(),
                    "transfer",
                    finished,
                    total_targets,
                );
            }

            // 2. Transfer（不持锁）。
            // #955：Prepare 阶段失败的 target（例如本机统计事件库迁移失败）只让
            // 该组失败，其余独立组继续同步；不进入 Transfer / Commit。
            let prepared_failure = staging_runs
                .get(target_index)
                .and_then(|run| run.prepare_error());
            let transfer_phase = SyncDiagnosticPhase::start_with_provider(
                diagnostic_operation_id,
                "transfer",
                Some(target_digest.clone()),
                provider,
            );
            let transfer_result = if prepared_failure.is_some() {
                Some(crate::sync::full_sync::prepare_failed_target_result(
                    plan,
                    target_index,
                    prepared_failure.unwrap_or_default(),
                ))
            } else {
                crate::sync::full_sync::run_single_target_transfer(
                    round,
                    plan,
                    target_index,
                    cancellation_token.as_ref(),
                    Some(diagnostic_operation_id),
                )
            };
            let Some(target_sync_result) = transfer_result else {
                transfer_phase.finish_with_provider("cancelled", provider);
                let mut fields = sync_diagnostic_fields(
                    diagnostic_operation_id,
                    "cancelled",
                    Some(&target_digest),
                );
                fields.insert(
                    "duration_ms".to_string(),
                    serde_json::Value::Number(serde_json::Number::from(
                        u64::try_from(target_started_at.elapsed().as_millis()).unwrap_or(u64::MAX),
                    )),
                );
                record_sync_diagnostic("sync.target.end", "sync.target", fields);
                // target 未执行（取消或索引越界），跳过。
                continue;
            };
            let transfer_outcome = if prepared_failure.is_some() {
                "prepare_failed".to_string()
            } else {
                crate::api::types::sync_status_to_wire(&target_sync_result.result.status)
            };
            transfer_phase.finish_with_provider(&transfer_outcome, provider);
            for path in &target_sync_result.result.downloaded_files {
                record_sync_object_transfer(
                    diagnostic_operation_id,
                    &target_digest,
                    path,
                    "blob_downloaded",
                );
            }
            for path in &target_sync_result.result.local_deletes {
                record_sync_object_transfer(
                    diagnostic_operation_id,
                    &target_digest,
                    path,
                    "local_delete_planned",
                );
            }
            for path in &target_sync_result.result.remote_deletes {
                record_sync_object_transfer(
                    diagnostic_operation_id,
                    &target_digest,
                    path,
                    "remote_delete_listed",
                );
            }

            // Local live/state commit is delayed until the single remote
            // publication succeeds.  This keeps known_files from advancing for
            // content that was never pushed.
            completed_transfer_results.push(target_sync_result.clone());
            pending_commits.push(PendingTargetCommit {
                target_index,
                prepared_failure: prepared_failure.is_some(),
                result: target_sync_result,
                target_digest,
                target_kind,
                target_id_digest,
                active_generation,
                started_at: target_started_at,
            });
        }

        // Issue #1012: cancellation discards this round's remote writes.  A
        // target error that makes the merged tree incomplete also blocks the
        // final publish instead of pushing a partial round.
        if Self::sync_cancelled(cancellation_token.as_ref()) {
            round.discard();
            for run in &staging_runs {
                run.cleanup();
            }
            log::info!(
                "[sync] perform_full_sync: cancellation requested after per-target loop — discarding buffered remote writes"
            );
            self.core_write().persist_full_sync_cancelled();
            let cancelled_result = Self::full_sync_noop_result();
            return Ok(RoundOutcome {
                result: cancelled_result,
                published_revision: None,
                publish_succeeded: false,
            });
        }
        // 单个 target 失败不冻结整轮发布：失败 target 的远端前缀保持固定
        // 对象索引不变，成功 target 的对象与索引照常发布。
        let mut publish_blocked = false;

        // C 阶段：把下载、合并与冲突记录持久提交到 live。发布失败不回滚这些
        // 已落盘结果；本地未发布对象版本通过 mutation 账本保持未确认，
        // 下一轮继续推进（见 commit_helpers 的 deferred upload 处理）。
        // 本轮已经 durable 落进 live 的对象事实：发布前用它把待发布内容
        // 冻结成刚提交的字节，杜绝推送旧 staging（复审 #2）。
        // 每个 target 的完整发布增量：只在提交成功后生成，包含实际成功的
        // 对象决议与对应远端索引；三者一起进入同一次 Git 提交。
        struct TargetPublishDelta<'p> {
            round: crate::sync::provider::round::RoundProvider<'p>,
            decisions: Vec<(String, crate::sync::decision::DurableObjectDecision)>,
            objects: Vec<crate::sync::staging::PublishObject>,
            delete_mutations: Vec<crate::sync::local_mutations::PublishedMutation>,
            sync_root: std::path::PathBuf,
            sync_target: crate::sync::types::SyncTarget,
            prefix: String,
        }
        let mut target_deltas: Vec<TargetPublishDelta<'_>> = Vec::new();
        for pending in pending_commits {
            let PendingTargetCommit {
                target_index,
                prepared_failure,
                result: target_sync_result,
                target_digest,
                target_kind,
                target_id_digest,
                active_generation,
                started_at,
            } = pending;
            let planned = &plan.targets[target_index];

            if let Some(ref sink) = progress_sink {
                sink.set_target_phase(
                    &planned.target.remote_prefix,
                    planned.project_id.as_deref(),
                    "commit",
                );
            }

            let commit_phase = SyncDiagnosticPhase::start_with_provider(
                diagnostic_operation_id,
                "commit",
                Some(target_digest.clone()),
                provider,
            );
            let (
                mut target_with_conflicts,
                target_committed_paths,
                target_chapter_changes,
                target_decisions,
                target_batch,
            ) = self.commit_transferred_target(
                target_index,
                prepared_failure,
                &staging_runs,
                &target_sync_result,
                diagnostic_operation_id,
            );
            let commit_failed = matches!(
                target_with_conflicts.result.status,
                crate::sync::SyncStatus::RecoverableError(_)
                    | crate::sync::SyncStatus::FatalError(_)
                    | crate::sync::SyncStatus::Error(_)
            );
            // 只有提交成功的 target 才生成完整发布增量：对象决议与最终索引
            // 在本 target 自己的 RoundProvider 里一次生成，成功后整体并入全局
            // 批次；任何一步失败都只丢弃自己的局部批次。
            if !commit_failed {
                if let Some(run) = staging_runs.get(target_index) {
                    if target_batch.manifest.is_some() {
                        let prefix =
                            planned.target.remote_prefix.trim_end_matches('/').to_string();
                        let manifest_rel = planned
                            .target
                            .app_group
                            .as_ref()
                            .map(crate::sync::types::AppDataGroup::local_manifest_path)
                            .unwrap_or_else(|| crate::sync::lww::SYNC_MANIFEST_PATH.to_string());
                        let target_round =
                            crate::sync::provider::round::RoundProvider::new(
                                provider,
                                remote_revision
                                    .map(crate::sync::provider::model::RemoteVersion::new),
                            );
                        let mut mapped = Vec::new();
                        for decision in &target_decisions {
                            let remote_path = match planned.project_id.as_deref() {
                                Some(project_id) => {
                                    format!("projects/{project_id}/{}", decision.identity)
                                }
                                None => format!("{prefix}/{}", decision.identity),
                            };
                            mapped.push((remote_path, decision.clone()));
                        }
                        let outcome = target_round.apply_durable_decisions(&mapped);
                        let mut delta_error = if outcome.missing > 0 {
                            Some(format!(
                                "{} decided object(s) missing before publish",
                                outcome.missing
                            ))
                        } else {
                            None
                        };
                        if delta_error.is_none() {
                            match crate::sync::provider::SyncProvider::list(
                                &target_round,
                                &prefix,
                            ) {
                                Ok(entries) => {
                                    let remote_tree_files: std::collections::HashMap<
                                        String,
                                        String,
                                    > = entries
                                        .into_iter()
                                        .map(|entry| (entry.path, entry.version.0))
                                        .collect();
                                    if let Err(error) =
                                        crate::sync::lww::publish_remote_manifest(
                                            &target_round,
                                            &prefix,
                                            run.target_live_root(),
                                            &manifest_rel,
                                            &remote_tree_files,
                                            cancellation_token.as_ref(),
                                        )
                                    {
                                        delta_error = Some(format!(
                                            "stage object index for {prefix} failed: {error}"
                                        ));
                                    }
                                }
                                Err(error) => {
                                    delta_error = Some(format!(
                                        "list remote tree before manifest publish failed: {error}"
                                    ));
                                }
                            }
                        }
                        if delta_error.is_none()
                            && matches!(
                                planned.target.app_group,
                                Some(crate::sync::types::AppDataGroup::StarmapIndex)
                            )
                        {
                            let legacy_sources =
                                crate::sync::app_data_group_catalog::load_legacy_sources(
                                    &run.staging_root(),
                                )?;
                            if let Err(error) =
                                crate::sync::app_data_group_catalog::stage_legacy_library_cleanup(
                                    &target_round,
                                    provider,
                                    &planned.target,
                                    target_batch
                                        .manifest
                                        .as_ref()
                                        .expect("target batch manifest checked"),
                                    &legacy_sources,
                                )
                            {
                                delta_error = Some(format!(
                                    "stage legacy library cleanup for {prefix} failed: {error}"
                                ));
                            }
                        }
                        let resolved = match (&planned.target.app_group, &planned.project_id) {
                            (Some(group), _) => Some((
                                self.app_data_root.clone(),
                                crate::sync::types::SyncTarget::app_data_group(group.clone()),
                            )),
                            (None, Some(project_id)) => Some((
                                self.projects_root.join(project_id),
                                crate::sync::types::SyncTarget::project(project_id),
                            )),
                            _ => None,
                        };
                        match (delta_error, resolved) {
                            (None, Some((sync_root, sync_target))) => {
                                target_deltas.push(TargetPublishDelta {
                                    round: target_round,
                                    decisions: mapped,
                                    objects: target_batch.objects.clone(),
                                    delete_mutations: target_batch.delete_mutations.clone(),
                                    sync_root,
                                    sync_target,
                                    prefix,
                                });
                            }
                            (error, _) => {
                                // 该 target 的完整 delta 生成失败：只丢弃它，
                                // 其它 target 照常发布；对象与索引不会分离。
                                let message = error
                                    .unwrap_or_else(|| "target sync root unresolved".to_string());
                                target_with_conflicts.result.status =
                                    crate::sync::SyncStatus::RecoverableError(message.clone());
                                target_with_conflicts.result.error = Some(message);
                            }
                        }
                    }
                }
            }
            let commit_outcome =
                crate::api::types::sync_status_to_wire(&target_with_conflicts.result.status);
            commit_phase.finish_with_provider(&commit_outcome, provider);
            if let Some(ref sink) = progress_sink {
                let finished = u32::try_from(target_index + 1).unwrap_or(u32::MAX);
                sink.update_target_finish(
                    &planned.target.remote_prefix,
                    planned.project_id.as_deref(),
                    finished,
                    total_targets,
                );
            }

            if let Some(run) = staging_runs.get(target_index) {
                run.cleanup();
            }

            if let Some(cb) = target_progress {
                let progress_status =
                    crate::api::types::sync_status_to_wire(&target_with_conflicts.result.status);
                let progress_conflict_count =
                    u32::try_from(target_with_conflicts.result.conflicts.len()).unwrap_or(u32::MAX);
                let progress_target_kind =
                    plan.targets[target_index].target_kind.as_target_kind_str();
                cb(crate::sync::full_sync::SyncTargetProgress {
                    project_id: plan.targets[target_index].project_id.clone(),
                    target_kind: progress_target_kind.to_string(),
                    status: progress_status,
                    conflict_count: progress_conflict_count,
                });
            }

            let target_status =
                crate::api::types::sync_status_to_wire(&target_with_conflicts.result.status);
            let mut target_end_fields =
                sync_diagnostic_fields(diagnostic_operation_id, "complete", Some(&target_digest));
            target_end_fields.insert(
                "target_kind".to_string(),
                serde_json::Value::String(target_kind),
            );
            target_end_fields.insert(
                "target_index".to_string(),
                serde_json::Value::Number(serde_json::Number::from(
                    u64::try_from(target_index).unwrap_or(u64::MAX),
                )),
            );
            target_end_fields.insert(
                "total_targets".to_string(),
                serde_json::Value::Number(serde_json::Number::from(total_targets)),
            );
            target_end_fields.insert(
                "status_code".to_string(),
                serde_json::Value::String(target_status),
            );
            target_end_fields.insert(
                "duration_ms".to_string(),
                serde_json::Value::Number(serde_json::Number::from(
                    u64::try_from(started_at.elapsed().as_millis()).unwrap_or(u64::MAX),
                )),
            );
            if let Some(target_id_digest) = target_id_digest {
                target_end_fields.insert(
                    "target_id_digest".to_string(),
                    serde_json::Value::String(target_id_digest),
                );
            }
            if let Some(remote_revision) = remote_revision {
                target_end_fields.insert(
                    "remote_revision".to_string(),
                    serde_json::Value::String(remote_revision.to_string()),
                );
            }
            if let Some(active_generation) = active_generation.as_deref() {
                target_end_fields.insert(
                    "remote_generation_digest".to_string(),
                    serde_json::Value::String(sync_target_digest(active_generation)),
                );
            }
            let sync_result = &target_with_conflicts.result;
            let uploaded = sync_result.uploaded_files.len();
            let downloaded = sync_result.downloaded_files.len();
            let local_deleted = sync_result.local_deletes.len();
            let remote_deleted = sync_result.remote_deletes.len();
            let overwritten = sync_result.overwritten_files.len();
            let ignored = sync_result.ignored_files.len();
            let conflicts = sync_result.conflicts.len();
            for (name, value) in [
                ("uploaded", uploaded),
                ("downloaded", downloaded),
                ("local_deleted", local_deleted),
                ("remote_deleted", remote_deleted),
                ("overwritten", overwritten),
                ("ignored", ignored),
                ("conflicts", conflicts),
            ] {
                target_end_fields.insert(
                    name.to_string(),
                    serde_json::Value::Number(serde_json::Number::from(
                        u64::try_from(value).unwrap_or(u64::MAX),
                    )),
                );
            }
            let decision_summary = if conflicts > 0 {
                "conflict"
            } else if downloaded > 0 || remote_deleted > 0 {
                "remote_change_applied"
            } else if uploaded > 0 || local_deleted > 0 {
                "local_change_published"
            } else if overwritten > 0 {
                "overwritten"
            } else if ignored > 0 {
                "ignored_or_reused"
            } else {
                "unchanged"
            };
            target_end_fields.insert(
                "lww_decision".to_string(),
                serde_json::Value::String(decision_summary.to_string()),
            );
            target_end_fields.insert(
                "state_source".to_string(),
                serde_json::Value::String("live_after_commit".to_string()),
            );
            target_end_fields.insert(
                "commit_modified_live".to_string(),
                serde_json::Value::Bool(!target_committed_paths.is_empty()),
            );
            record_sync_diagnostic("sync.target.end", "sync.target", target_end_fields);
            chapter_changes.extend(target_chapter_changes);
            all_targets.push(target_with_conflicts);
            all_committed_paths.extend(target_committed_paths.into_iter().map(|path| path.path));
        }

        // 冲突/失败是落盘终态，不阻断其它独立对象的发布。
        // 取消只阻止远端发布，已经落盘的本地结果仍要收口。
        let cancelled_after_commit = Self::sync_cancelled(cancellation_token.as_ref());
        if cancelled_after_commit {
            round.discard();
            publish_blocked = true;
            log::info!(
                "[sync] cancellation requested after per-target loop — skipping remote publish, keeping local bookkeeping"
            );
        }

        // 每个 target 的完整 delta 已在自己的局部批次里生成成功；这里只做
        // 内存合并，不会再因为某个 target 的索引失败而丢弃整轮。
        if !publish_blocked {
            for delta in &target_deltas {
                round.absorb(&delta.round);
            }
        }

        let mut publish_succeeded = false;
        let mut publish_error: Option<String> = None;
        let mut publish_error_category: Option<String> = None;
        let mut publish_ack_unsettled = 0usize;

        // 发布批次 = 提交阶段冻结的对象决议 + 本轮最终对象索引存储。
        // 不再按"决议白名单"过滤缓冲：索引文件与业务对象都来自同一次提交，
        // 过滤只会丢掉刚写完的索引。
        if !publish_blocked {
            // Issue #1012：整轮 target 的写入在此合并为一次 Git commit + push。
            // 只有真正改变了 tree/catalog 时才 push；完全相同则直接结束。
            // 该 phase 单独记录耗时与网络请求数，日志可区分“传输慢”和“真实失败”。
            let publish_phase = SyncDiagnosticPhase::start_with_provider(
                diagnostic_operation_id,
                "remote_publish",
                None,
                provider,
            );
            let pending_paths = round.pending_len();
            let publish_started_at = Instant::now();
            match round.flush() {
                Ok(outcome) => {
                    // 结算只认 flush 实际放进远端提交的对象事实（评审 #7214314073
                    // 第 2 项），不再用提交前从缓冲推测的 pending 回执。
                    let publish_receipts = outcome.receipts;
                    publish_succeeded = true;
                    if outcome.committed {
                        published_revision = Some(outcome.result.revision.0.clone());
                    }
                    let outcome = if outcome.committed {
                        "committed"
                    } else {
                        "no_changes"
                    };
                    log::info!(
                        "[sync] full-sync remote publish: outcome={} buffered_paths={} duration_ms={}",
                        outcome,
                        pending_paths,
                        publish_started_at.elapsed().as_millis()
                    );
                    publish_phase.finish_with_provider(outcome, provider);
                    // 远端提交成功：只用本轮实际裁决 + 发布回执结算账本事实，
                    // 不再从 preflight 快照/known_files 二次猜测。
                    let mut receipt_by_path: std::collections::HashMap<
                        &str,
                        &crate::sync::provider::round::PublishReceipt,
                    > = std::collections::HashMap::new();
                    for receipt in &publish_receipts {
                        receipt_by_path.insert(receipt.path.as_str(), receipt);
                    }
                    for delta in &target_deltas {
                        let mut published = Vec::new();
                        let mut unconfirmed = false;
                        for (remote_path, decision) in &delta.decisions {
                            if !decision.is_publishable() {
                                continue;
                            }
                            let prefix = format!("{}/", delta.prefix);
                            let Some(identity) = remote_path.strip_prefix(&prefix) else {
                                continue;
                            };
                            let receipt = receipt_by_path.get(remote_path.as_str());
                            let confirmed = match decision.op {
                                crate::sync::decision::DecisionOp::Upsert => {
                                    receipt.is_some_and(|receipt| {
                                        receipt.op == "upsert"
                                            && receipt.content_digest.as_deref()
                                                == Some(decision.final_hash.as_str())
                                    })
                                }
                                crate::sync::decision::DecisionOp::Delete => {
                                    receipt.is_some_and(|receipt| receipt.op == "delete")
                                }
                            };
                            if !confirmed {
                                unconfirmed = true;
                                continue;
                            }
                            let identity = identity.to_string();
                            let mutation = match decision.op {
                                crate::sync::decision::DecisionOp::Upsert => delta
                                    .objects
                                    .iter()
                                    .find(|object| {
                                        object.rel_path.to_string_lossy().replace('\\', "/")
                                            == identity
                                    })
                                    .map(|object| {
                                        crate::sync::local_mutations::PublishedMutation {
                                            path: identity.clone(),
                                            op: "upsert".to_string(),
                                            content_hash: decision.final_hash.clone(),
                                            seq: object.mutation_seq,
                                            updated_at_ms: object.updated_at_ms,
                                            deleted_at_ms: object.deleted_at_ms,
                                        }
                                    }),
                                crate::sync::decision::DecisionOp::Delete => delta
                                    .delete_mutations
                                    .iter()
                                    .find(|mutation| mutation.path == identity)
                                    .cloned(),
                            };
                            match mutation {
                                Some(mutation) => published.push(mutation),
                                None => unconfirmed = true,
                            }
                        }
                        if unconfirmed {
                            publish_ack_unsettled += 1;
                        }
                        if !published.is_empty()
                            && crate::sync::local_mutations::mark_confirmed(
                                &delta.sync_root,
                                &delta.sync_target,
                                &published,
                                diagnostic_operation_id,
                                published_revision.as_deref(),
                            )
                            .is_err()
                        {
                            publish_ack_unsettled += 1;
                        }
                    }
                }
                Err(error) => {
                    log::warn!(
                        "[sync] full-sync remote publish failed: buffered_paths={} duration_ms={} error={}",
                        pending_paths,
                        publish_started_at.elapsed().as_millis(),
                        error
                    );
                    publish_phase.finish_with_provider("error", provider);
                    for run in &staging_runs {
                        run.cleanup();
                    }
                    // 本地 commit 已经落盘：远端发布失败不回滚、也不提前返回，
                    // 仍然走 finalize/history/索引失效，让平台看到实际变更与
                    // 明确的失败终态（复审 #2、#3）。
                    // 保留 provider 的真实失败类别：前置条件失败要按"远端已变、
                    // 需要重新拉取差异再推"处理，不能一律丢成通用网络失败。
                    publish_error_category = Some(remote_publish_category(&error).to_string());
                    publish_error = Some(format!("remote_publish_failed: {error}"));
                }
            }
        }

        // 每个 target 的 commit 已在同一写锁内完成 Store 协调与索引失效（问题2）。
        // 此处再失效一次是冗余但安全的兜底，覆盖部分 target 成功、后续取消的场景。
        self.core_write().invalidate_path_dependency_index();

        // Issue #779 评论 5853718466：generation GC 不再在用户同步阻塞路径内执行。
        // 原实现在此处同步调 generation GC，GC 失败会被 finalize_full_sync 升级为
        // RecoverableError，且 GC 阻塞 perform_full_sync 返回，导致 Qt 后台线程无法
        // 及时回调 outcome，UI 一直显示 syncing。
        // 现在改为：perform_full_sync 在拿到终态后 spawn 后台线程执行 GC maintenance
        // （fire-and-forget），GC 失败只 log warn，不影响同步终态。

        // Issue #763 评论 5831610228：finalize 前用 set_global_phase("commit") 清掉
        // 单一 current target，表示整轮进入全局 Commit 收口，没有单一 current target。
        if let Some(ref sink) = progress_sink {
            sink.set_global_phase("commit");
        }

        // Phase 5: 聚合 + lifecycle 处理 + FullSyncState 持久化（短写锁）。
        // Issue #779 评论 5853718466：传 None — GC 失败不影响同步终态。
        // 阶段失败（发布失败 / 取消）必须在 finalize 之前汇入持久终态。
        let round_phase_failure = if publish_ack_unsettled > 0 && publish_error.is_none() {
            // 推送成功但确认没有落盘：明确回报未结算，已推送的事实由账本与
            // pending-acks 保留，下一轮重放后再确认（复审 #3）。
            Some(crate::facade::RoundPhaseFailure {
                phase: "publish_ack",
                category: "mutation_ack_unsettled".to_string(),
                message: format!(
                    "remote publish succeeded but {publish_ack_unsettled} target(s) could not be confirmed locally"
                ),
                message_key: None,
            })
        } else if let Some(message) = publish_error.clone() {
            let category = publish_error_category
                .as_deref()
                .unwrap_or("remote_publish_failed");
            Some(crate::facade::RoundPhaseFailure {
                phase: "remote_publish",
                category: category.to_string(),
                message,
                // 前置条件失败不是网络问题：不套 network_failed 文案。
                message_key: if category == "remote_precondition_failed" {
                    None
                } else {
                    Some("sync.result.network_failed".to_string())
                },
            })
        } else if cancelled_after_commit {
            Some(crate::facade::RoundPhaseFailure {
                phase: "cancelled",
                category: "cancelled".to_string(),
                message: "sync cancelled after local commit; remote publish skipped".to_string(),
                message_key: None,
            })
        } else {
            None
        };
        let deletions_confirmed = publish_succeeded && publish_ack_unsettled == 0;
        let local_content_changed = !all_committed_paths.is_empty();
        let result = {
            let core = self.core_write();
            core.finalize_full_sync(
                all_targets,
                round_phase_failure,
                deletions_confirmed,
                &all_committed_paths,
            )
        };

        // 按 commit 返回的 workspace-relative 路径精确 stage，空列表不扫描。
        self.record_workspace_paths_history(&all_committed_paths, "full_sync_commit");

        // 远端发布失败：把失败注入终态，平台与 checkpoint 都按失败处理，
        // 但已提交的本地结果、history 与索引失效照常收口（复审 #2、#3）。
        // 阶段失败已在 finalize 前汇入持久终态（复审 #4）：这里只做 DTO 转换，
        // 不能再事后改内存结果，否则 Core 的 last_success 与 UI 不一致。
        let mut result: FullSyncResultDto = result.into();
        result.local_content_changed = local_content_changed;
        result.chapter_changes = chapter_changes.into_iter().map(Into::into).collect();
        Ok(RoundOutcome {
            result,
            published_revision,
            publish_succeeded,
        })
    }

    /// 取消令牌是否已请求取消。`None`（未提供令牌）永远不取消。
    fn sync_cancelled(token: Option<&SyncCancellationToken>) -> bool {
        token.is_some_and(SyncCancellationToken::is_cancelled)
    }

    /// Commit 已 Transfer 的 target；Prepare 阶段失败的目标跳过 Commit（#955）。
    fn commit_transferred_target(
        &self,
        target_index: usize,
        prepared_failure: bool,
        staging_runs: &[crate::sync::staging::StagingRun],
        target_sync_result: &crate::sync::types::TargetSyncResult,
        operation_id: &str,
    ) -> (
        crate::sync::types::TargetSyncResult,
        Vec<crate::sync::commit_helpers::CommittedPath>,
        Vec<crate::chapter::ChapterChangeReceipt>,
        Vec<crate::sync::decision::DurableObjectDecision>,
        crate::sync::staging::PublishBatch,
    ) {
        if prepared_failure {
            // 迁移失败时 staging 未 seed，本组本次不上传也不 Commit。
            return (
                target_sync_result.clone(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                crate::sync::staging::PublishBatch::default(),
            );
        }
        match staging_runs.get(target_index) {
            Some(run) => {
                self.commit_target_after_transfer(run, target_sync_result, operation_id)
            }
            None => (
                target_sync_result.clone(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                crate::sync::staging::PublishBatch::default(),
            ),
        }
    }

    fn commit_target_after_transfer(
        &self,
        run: &crate::sync::staging::StagingRun,
        target_sync_result: &crate::sync::types::TargetSyncResult,
        operation_id: &str,
    ) -> (
        crate::sync::types::TargetSyncResult,
        Vec<crate::sync::commit_helpers::CommittedPath>,
        Vec<crate::chapter::ChapterChangeReceipt>,
        Vec<crate::sync::decision::DurableObjectDecision>,
        crate::sync::staging::PublishBatch,
    ) {
        // Issue #1039 复核：同步 Commit 与独立 MCP 写事务必须共享应用数据根上的
        // 跨进程工作区锁。锁必须先于 state_lock 获取，并覆盖 live 读取、Store
        // flush、三方 plan、durable commit 决议与逐文件发布、组级 state/manifest
        // 写回与账本压缩；否则 MCP 在 plan 读取 live 后写入的对象会被旧计划覆盖。
        let workspace_lock = match crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)
        {
            Ok(lock) => lock,
            Err(error) => {
                let mut target_with_error = target_sync_result.clone();
                target_with_error.result.status = crate::sync::SyncStatus::RecoverableError(
                    "workspace_write_lock_failed".to_string(),
                );
                target_with_error.result.error = Some(format!(
                    "cannot acquire workspace write lock before sync commit: {error}"
                ));
                return (
                    target_with_error,
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    crate::sync::staging::PublishBatch::default(),
                );
            }
        };

        // Issue #762 评论 5834136935：跨 WriterCoreApi 实例串行化同一 sync root 的
        // state/conflict mutation。整段 Commit（durable 决议 + 章节 journal +
        // 逐文件幂等发布）持有该 project root 的共享锁，防止 UI resolve
        // 在 Commit 过程中写入后被旧 merged state 覆盖。
        crate::sync::state_lock::with_sync_state_lock(run.target_live_root(), || {
            let core = self.core_write();

            let mut target_with_conflicts = target_sync_result.clone();
            let commit = crate::sync::commit_helpers::commit_single_target_staging(
                run,
                target_sync_result,
                operation_id,
                &workspace_lock,
            );
            let crate::sync::commit_helpers::TargetCommitOutcome {
                result: commit_result,
                conflicts: committed_conflicts,
                committed_paths,
                chapter_changes: committed_chapter_changes,
                chapter_receipts: chapter_commit_receipts,
                publish: publish_batch,
            } = commit;

            // 冲突记录是同一份 durable 决议的一部分：只有它真实落盘时才把
            // canonical 列表交给 target；失败/待恢复不能假装冲突已持久化。
            if let Some(conflicts) = committed_conflicts {
                target_with_conflicts.result.conflicts = conflicts;
                if !target_with_conflicts.result.conflicts.is_empty()
                    && matches!(
                        &commit_result,
                        crate::sync::commit_helpers::TargetCommitResult::Ok
                    )
                {
                    target_with_conflicts.result.status = crate::sync::SyncStatus::Conflict;
                }
            }

            // 失败/部分发布都携带真实已发布对象身份；不能把已写盘章节藏进
            // 空 committed_paths。
            match &commit_result {
                crate::sync::commit_helpers::TargetCommitResult::RecoveryPending(message) => {
                    crate::sync::commit_helpers::apply_commit_recovery_pending_to_target(
                        &mut target_with_conflicts,
                        message,
                    );
                }
                crate::sync::commit_helpers::TargetCommitResult::Failed(message) => {
                    crate::sync::commit_helpers::apply_commit_failure_to_target(
                        &mut target_with_conflicts,
                        message,
                    );
                }
                crate::sync::commit_helpers::TargetCommitResult::Ok
                | crate::sync::commit_helpers::TargetCommitResult::Skipped => {}
            }

            if !chapter_commit_receipts.is_empty() {
                // 正文已落盘；立即按回执所属 project root 结算 journal 证明。
                // app target 的 live_root 是 projects 的父目录，不能拿它当
                // 项目根扫描 journal。投影失败只保留 pending，不影响正文提交。
                let target_root = std::path::Path::new(run.target_live_root());
                let mut project_roots = std::collections::HashSet::new();
                for receipt in &chapter_commit_receipts {
                    let project_root = if target_root.join("projects").is_dir() {
                        target_root.join("projects").join(&receipt.key.project_id)
                    } else {
                        target_root.to_path_buf()
                    };
                    project_roots.insert(project_root);
                }
                for project_root in project_roots {
                    if let Err(error) =
                        core.retry_pending_chapter_proof_projections(&project_root)
                    {
                        log::warn!(
                            "pending chapter proof retry failed for {}: {error}",
                            project_root.display()
                        );
                    }
                }
            }

            // 同一写锁持有期内完成 Store 协调与索引失效（问题1+2）：
            // commit 前已 flush Store dirty 到 live，此处只 evict 变化的星图 Store 并失效索引。
            // 协调失败注入 target 错误状态（问题2），不假装成功。
            if let Err(e) = Self::coordinate_stores_after_commit(&core, &committed_paths) {
                // 业务 Store 协调只影响本地派生索引，不改变已提交对象事实，
                // 不能把同步结果改写成失败（那会阻断本可发布的对象）。
                log::warn!("[sync] store coordination after commit failed: {e}");
            }

            // 章节回执完全来自 durable 决议记录的 before/after 版本，不再在
            // 提交后回读 live 猜“哪些章节变了”；失败时也只包含真实已发布章节。
            let chapter_receipts = committed_chapter_changes;
            // 决议完全来自提交阶段冻结的版本事实：内容、基线、最终哈希、
            // mutation 序号和事务身份都随提交计划返回；这里不再回读 live。
            // 只有提交成功时 publish_batch 才非空；失败 target 没有发布事实。
            let decisions = match crate::sync::decision::publish_decisions(
                &publish_batch.objects,
                &publish_batch.deletes,
            ) {
                Ok(decisions) => decisions,
                Err(error) => {
                    target_with_conflicts.result.status =
                        crate::sync::SyncStatus::RecoverableError(format!(
                            "publish_decisions_failed: {error}"
                        ));
                    target_with_conflicts.result.error =
                        Some(format!("publish decisions could not be frozen: {error}"));
                    return (
                        target_with_conflicts,
                        committed_paths,
                        chapter_receipts,
                        Vec::new(),
                        crate::sync::staging::PublishBatch::default(),
                    );
                }
            };
            // Issue #1073：删除计数只报本轮真实发布/真实落盘的对象，不再把
            // transfer 阶段读到的"远端删除事实"直接当成远程删除动作。
            // - remote_deletes：本轮真正删除到远端的对象（publish delete）；
            // - local_deletes：本轮由远端结论在本地真删除的文件（committed_paths）。
            target_with_conflicts.result.uploaded_files.extend(
                decisions
                    .iter()
                    .filter(|decision| decision.op == crate::sync::decision::DecisionOp::Upsert)
                    .map(|decision| decision.identity.clone()),
            );
            target_with_conflicts.result.remote_deletes = decisions
                .iter()
                .filter(|decision| decision.op == crate::sync::decision::DecisionOp::Delete)
                .map(|decision| decision.identity.clone())
                .collect();
            target_with_conflicts.result.local_deletes = committed_paths
                .iter()
                .filter(|path| path.deleted)
                .map(|path| path.path.to_string_lossy().replace('\\', "/"))
                .collect();
            (
                target_with_conflicts,
                committed_paths,
                chapter_receipts,
                decisions,
                publish_batch,
            )
        })
    }

    /// 在已持有 Core 写锁时，按 `committed_paths` 协调 Store 并失效派生索引。
    ///
    /// commit 前已 flush 所有 Store dirty（问题1），此处只需 evict 变化的星图 Store
    ///（移除缓存，下次访问从 live 磁盘重新加载合并后的结果）并失效路径依赖索引。
    /// 返回 Result，失败时传播错误到 target 终态（问题2），不吞成 warn 后假装成功。
    fn coordinate_stores_after_commit(
        core: &crate::facade::WriterCore,
        committed_paths: &[crate::sync::commit_helpers::CommittedPath],
    ) -> crate::error::Result<()> {
        if committed_paths.iter().any(|item| item.path.starts_with("stats/events")) {
            crate::writing_stats::store::invalidate_proof_generation(&core.app_data_root);
        }
        let changed_starmap_ids = starmap_ids_for_committed_paths(
            core,
            committed_paths.iter().map(|path| path.path.as_path()),
        )?;
        let mut shared_instances: std::collections::HashMap<String, Vec<(std::path::PathBuf, bool)>> =
            std::collections::HashMap::new();
        for path in committed_paths {
            if let Some(StarmapCommittedPath::SharedNode(asset_id)) =
                classify_starmap_committed_path(&path.path)
            {
                for instance in crate::starmap::library::instances_for_asset(
                    &core.app_data_root,
                    &asset_id,
                )? {
                    shared_instances
                        .entry(instance.starmap_id.clone())
                        .or_default()
                        .push((
                            crate::starmap::package_storage::node_rel_path(
                                &instance.starmap_id,
                                &instance.instance_id,
                            ),
                            false,
                        ));
                }
            }
        }
        for starmap_id in &changed_starmap_ids {
            let prefix = format!("starmaps/{starmap_id}/");
            let mut paths: Vec<(std::path::PathBuf, bool)> = committed_paths
                .iter()
                .filter(|path| path.path.to_string_lossy().replace('\\', "/").starts_with(&prefix))
                .map(|path| (path.path.clone(), path.deleted))
                .collect();
            if let Some(extra) = shared_instances.get(starmap_id) {
                paths.extend(extra.iter().cloned());
            }
            if !paths.is_empty() {
                core.apply_committed_starmap_paths(starmap_id, &paths)?;
            }
            // 问题1：不再 flush dirty（已在 commit 前 flush），只 evict Store。
            // 问题2：evict 失败传播错误，不 log::warn 后继续。
            core.evict_starmap_store_after_commit(starmap_id)?;
        }
        core.invalidate_path_dependency_index();
        Ok(())
    }

    /// 与 sync disabled 相同的 no-op `FullSyncResult`。
    ///
    /// Issue #729：Prepare / Seed / 编排各阶段边界检查取消令牌后复用，避免重复构造。
    fn full_sync_noop_result() -> FullSyncResultDto {
        crate::sync::types::FullSyncResult {
            overall_status: crate::sync::SyncStatus::Success,
            targets: Vec::new(),
            total_uploaded: 0,
            total_downloaded: 0,
            total_local_deletes: 0,
            total_remote_deletes: 0,
            total_overwritten: 0,
            total_ignored: 0,
            total_conflicts: 0,
            error: None,
            error_category: None,
            message_key: None,
        }
        .into()
    }

    fn full_sync_backoff_result() -> FullSyncResultDto {
        let mut result = Self::full_sync_noop_result();
        result.overall_status = "recoverable_error".to_string();
        result.error_category = Some("retry_backoff".to_string());
        result.failure_stage = Some("retry_backoff".to_string());
        result.message_key = Some("sync.result.retry_backoff".to_string());
        result
    }

    /// 冲突解决：保留本地版本。
    ///
    /// `target_kind` 标识冲突所属的同步 target（`"app"` / `"project"`），
    /// `project_id` 在 `"project"` target 下必填，`"app"` target 下传 `None`。
    pub fn resolve_conflict_keep_local(
        &self,
        target_kind: &str,
        project_id: Option<&str>,
        path: &str,
    ) -> ApiResult<bool> {
        if target_kind.starts_with("peer_") {
            return self.resolve_peer_conflict(target_kind, project_id, path, "keep_local");
        }
        // 与 MCP/自动同步共用应用数据根的跨进程写锁；锁顺序固定为
        // workspace → state，避免与同步提交互相交错。
        let _workspace_lock = crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)
            .map_err(crate::api::error::WriterError::from)?;
        // Issue #762 评论 5834136935：跨 WriterCoreApi 实例串行化同一 target root 的
        // state/conflict mutation。resolve 拿同一把 root lock，与 Commit 互斥：
        // resolve 先拿锁 → Commit 后读 live 时能看到已解决的状态；
        // Commit 先拿锁 → resolve 等 Commit 完成，再基于最终 live 状态解决。
        let lock_root = self.conflict_lock_root(target_kind, project_id)?;
        crate::sync::state_lock::with_sync_state_lock(&lock_root, || {
            self.core_write()
                .resolve_conflict_keep_local(target_kind, project_id, path)
                .map(|_| true)
                .map_err(Into::into)
        })
    }

    /// 冲突解决：采用远端版本。
    ///
    /// 返回 `applied_live` bool：`true` 表示已立即修改 live 正文（snapshot 替换/移入 trash），
    /// 平台层据此触发编辑器重载；`false` 表示仅排队 pending_take_remote（老数据兼容）。
    ///
    /// `target_kind` 标识冲突所属的同步 target（`"app"` / `"project"`），
    /// `project_id` 在 `"project"` target 下必填，`"app"` target 下传 `None`。
    ///
    /// 星图冲突（`path` 以 `starmaps/` 开头）解决后 evict 对应 Store 缓存并失效
    /// 路径依赖索引，避免内存中持有已过期的 Store / 索引（Issue #902 第十九轮问题1）。
    pub fn resolve_conflict_take_remote(
        &self,
        target_kind: &str,
        project_id: Option<&str>,
        path: &str,
    ) -> ApiResult<bool> {
        if target_kind.starts_with("peer_") {
            return self.resolve_peer_conflict(target_kind, project_id, path, "take_remote");
        }
        // 冲突解决会直接替换/删除 live 星图对象，必须与独立 MCP 写事务、
        // 同步提交共用同一把应用数据根写锁，并保持到索引刷新结束。
        let _workspace_lock = crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)
            .inspect_err(|error| {
                crate::sync::conflict::record_resolution_failure(
                    "resolve_conflict_take_remote",
                    "lock_workspace",
                    error,
                );
            })
            .map_err(crate::api::error::WriterError::from)?;

        // 业务 Store 由业务保存入口持久化；这里不再做全局 flush，避免无关
        // 星图保存失败阻断一次普通的“采用远端”操作。

        // Issue #762 评论 5834136935：跨 WriterCoreApi 实例串行化同一 target root 的
        // state/conflict mutation。resolve 拿同一把 root lock，与 Commit 互斥：
        // resolve 先拿锁 → Commit 后读 live 时能看到已解决的状态；
        // Commit 先拿锁 → resolve 等 Commit 完成，再基于最终 live 状态解决。
        let lock_root = self.conflict_lock_root(target_kind, project_id)?;
        let applied = crate::sync::state_lock::with_sync_state_lock(&lock_root, || {
            self.core_write()
                .resolve_conflict_take_remote(target_kind, project_id, path)
                .map_err(crate::api::error::WriterError::from)
        })?;

        // 星图冲突解决后 evict Store + 失效路径依赖索引，与同步 commit 后
        // `coordinate_stores_after_commit` 一致：commit 前已 flush dirty（上面已做），
        // 此处只 evict 变化的星图 Store（移除缓存，下次访问从 live 磁盘重新加载
        // 合并后的结果）并失效路径依赖索引。共享节点定义变更要通过派生引用索引
        // 找出所有受影响的真实画布，不能把 `library` 当成一张星图。
        if applied {
            let conflict_path = std::path::Path::new(path);
            if conflict_path.starts_with("stats/events")
                || classify_starmap_committed_path(conflict_path).is_some()
            {
                let core = self.core_write();
                Self::coordinate_stores_after_commit(
                    &core,
                    &[crate::sync::commit_helpers::CommittedPath {
                        path: conflict_path.to_path_buf(),
                        deleted: !core.app_data_root.join(conflict_path).exists(),
                    }],
                )
                .inspect_err(|error| {
                    crate::sync::conflict::record_resolution_failure(
                        "resolve_conflict_take_remote",
                        "refresh_starmap_after_apply",
                        error,
                    );
                })?;
            }
        }
        Ok(applied)
    }

    /// 冲突解决：标记为已合并。
    ///
    /// `target_kind` 标识冲突所属的同步 target（`"app"` / `"project"`），
    /// `project_id` 在 `"project"` target 下必填，`"app"` target 下传 `None`。
    pub fn resolve_conflict_mark_merged(
        &self,
        target_kind: &str,
        project_id: Option<&str>,
        path: &str,
    ) -> ApiResult<bool> {
        if target_kind.starts_with("peer_") {
            return self.resolve_peer_conflict(target_kind, project_id, path, "mark_merged");
        }
        // 与 MCP/自动同步共用应用数据根写锁；锁顺序固定为 workspace → state。
        let _workspace_lock = crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)
            .map_err(crate::api::error::WriterError::from)?;
        // Issue #762 评论 5834136935：跨 WriterCoreApi 实例串行化同一 target root 的
        // state/conflict mutation。resolve 拿同一把 root lock，与 Commit 互斥：
        // resolve 先拿锁 → Commit 后读 live 时能看到已解决的状态；
        // Commit 先拿锁 → resolve 等 Commit 完成，再基于最终 live 状态解决。
        let lock_root = self.conflict_lock_root(target_kind, project_id)?;
        crate::sync::state_lock::with_sync_state_lock(&lock_root, || {
            self.core_write()
                .resolve_conflict_mark_merged(target_kind, project_id, path)
                .map(|_| true)
                .map_err(Into::into)
        })
    }

    /// 按预览时的冲突和章节版本保存用户合并稿。同步提交、普通保存和其他解决
    /// 动作不能插入校验、正文保存、冲突解决之间。
    pub fn merge_sync_chapter_conflict(
        &self,
        project_id: &str,
        path: &str,
        expected_token: &str,
        content: &str,
    ) -> ApiResult<bool> {
        use crate::api::error::WriterError;
        let (volume_id, chapter_id) = sync_merge_chapter_parts(project_id, path)
            .ok_or_else(|| WriterError::Other("not a chapter body conflict".into()))?;
        let _workspace_lock = crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)
            .map_err(WriterError::from)?;
        let root = self.conflict_lock_root("project", Some(project_id))?;
        crate::sync::state_lock::with_sync_state_lock(&root, || {
            let stale = || WriterError::SyncConflict("merge preview is no longer current".into());
            let conflicts = self.core_read().list_sync_conflicts("project", Some(project_id))?;
            let conflict = conflicts
                .iter()
                .find(|entry| entry.local_path == path)
                .filter(|entry| entry.kind == crate::sync::types::SyncConflictKind::BothChanged)
                .ok_or_else(stale)?;
            let version = self
                .read_chapter_version(project_id, &volume_id, &chapter_id)
                .map_err(|err| match err {
                    WriterError::ChapterNotFound => stale(),
                    other => other,
                })?;
            if expected_token != chapter_conflict_merge_token(&conflict.revision_token(), &version) {
                return Err(stale());
            }
            if content.is_empty() {
                self.clear_chapter_content_versioned(
                    project_id, &volume_id, &chapter_id, Some(version), None,
                )?;
            } else {
                self.save_chapter_content_versioned(
                    project_id, &volume_id, &chapter_id, content, Some(version), None,
                )?;
            }
            self.core_write().resolve_conflict_mark_merged("project", Some(project_id), path)?;
            Ok(true)
        })
    }

    /// 加载冲突预览 — 返回本地/远端内容供平台层展示。
    ///
    /// 平台层只拿此 DTO，不直接读 `conflicts.json`，QML 更不能自己拼磁盘路径。
    ///
    /// `target_kind` 标识冲突所属的同步 target（`"app"` / `"project"`），
    /// `project_id` 在 `"project"` target 下必填，`"app"` target 下传 `None`。
    pub fn load_sync_conflict_preview(
        &self,
        target_kind: &str,
        project_id: Option<&str>,
        path: &str,
    ) -> ApiResult<SyncConflictPreviewDto> {
        if target_kind.starts_with("peer_") {
            let peer_path = self.peer_conflict_path(target_kind, project_id, path)?;
            let preview = crate::sync::peer::preview(
                &self.app_data_root, &self.projects_root, &peer_path)?;
            return Ok(SyncConflictPreviewDto {
                path: preview.path,
                kind: sync_conflict_kind_to_wire(&preview.kind),
                created_at: preview.created_at,
                conflict_revision: preview.conflict_revision,
                merge_token: None,
                local_content: preview.local_content,
                remote_content: preview.remote_content,
                remote_deleted: preview.remote_deleted,
            });
        }
        let (preview, merge_token) =
            if let Some((project_id, (volume_id, chapter_id))) = project_id
                .filter(|_| target_kind == "project")
                .and_then(|id| sync_merge_chapter_parts(id, path).map(|parts| (id, parts)))
            {
                use crate::api::error::WriterError;
                let _workspace_lock =
                    crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)
                        .map_err(WriterError::from)?;
                // 先由章节入口恢复可能未发布完的正文，再读取预览。
                let version = match self.read_chapter_version(project_id, &volume_id, &chapter_id) {
                    Ok(version) => Some(version),
                    Err(WriterError::ChapterNotFound) => None,
                    Err(other) => return Err(other),
                };
                let preview = self.core_read().load_sync_conflict_preview(
                    target_kind, Some(project_id), path,
                )?;
                let merge_token = version
                    .filter(|_| !preview.remote_deleted)
                    .map(|version| chapter_conflict_merge_token(&preview.conflict_revision, &version));
                (preview, merge_token)
            } else {
                (self.core_read().load_sync_conflict_preview(target_kind, project_id, path)?, None)
            };
        Ok(SyncConflictPreviewDto {
            path: preview.path,
            kind: sync_conflict_kind_to_wire(&preview.kind),
            created_at: preview.created_at,
            conflict_revision: preview.conflict_revision,
            merge_token,
            local_content: preview.local_content,
            remote_content: preview.remote_content,
            remote_deleted: preview.remote_deleted,
        })
    }

    /// 列出指定 target 的所有冲突记录。
    ///
    /// `target_kind` 标识同步 target（`"app"` / `"project"`），
    /// `project_id` 在 `"project"` target 下必填，`"app"` target 下传 `None`。
    pub fn list_sync_conflicts(
        &self,
        target_kind: &str,
        project_id: Option<&str>,
    ) -> ApiResult<Vec<SyncConflictDto>> {
        self.core_read()
            .list_sync_conflicts(target_kind, project_id)
            .map(|conflicts| conflicts.into_iter().map(Into::into).collect())
            .map_err(Into::into)
    }

    /// 列出所有 target 的所有冲突（聚合），只返回摘要条目，不含正文/快照。
    ///
    /// 诊断包用（Issue #763）。覆盖 App target 和所有 Project target，
    /// 单 target 读取失败不阻断全局聚合，跳过该 target 继续。
    /// 每个条目带 `target_kind` 标识来源（Issue #902 第十九轮问题1）。
    pub fn list_all_sync_conflicts(&self) -> ApiResult<Vec<AllSyncConflictEntryDto>> {
        self.migrate_legacy_peer_conflicts()?;
        let mut entries = self.core_read().list_all_sync_conflicts()?;
        let projects = self.core_read().list_projects()?;
        for conflict in crate::sync::peer::list_conflicts(&self.app_data_root)? {
            let (target_kind, project_id, project_title, path) =
                if let Some(path) = conflict.path.strip_prefix("app/") {
                    ("peer_app", String::new(), String::new(), path.to_string())
                } else if let Some(rest) = conflict.path.strip_prefix("projects/") {
                    let Some((project_id, path)) = rest.split_once('/') else { continue };
                    let title = projects.iter().find(|p| p.id == project_id)
                        .map(|p| p.title.clone()).unwrap_or_default();
                    ("peer_project", project_id.to_string(), title, path.to_string())
                } else { continue };
            entries.push(AllSyncConflictEntryDto {
                conflict_revision: conflict.revision_token(),
                project_id,
                project_title,
                path,
                kind: sync_conflict_kind_to_wire(&conflict.kind),
                created_at: conflict.created_at,
                target_kind: target_kind.to_string(),
            });
        }
        Ok(entries)
    }

    /// 检查同步能力——综合 config 和 secrets 判断是否可执行全量同步。
    pub fn get_sync_capability(&self) -> ApiResult<SyncCapabilityDto> {
        let config = self.load_sync_config()?;
        let secrets = self.load_sync_secrets()?;

        let mut block_reason_code = None;
        let mut block_message_key = None;
        let message_args = std::collections::HashMap::new();
        let mut can_run = true;

        // 从 provider_config 读 remote_url。
        let remote_url = config
            .provider_config
            .as_ref()
            .map(|pc| match pc {
                crate::api::ProviderConfigDto::GitHttps { remote_url, .. } => remote_url.clone(),
                crate::api::ProviderConfigDto::GitHub { remote_url, .. } => remote_url.clone(),
            })
            .unwrap_or_default();
        // 读取失败仍由 load_sync_secrets 返回；没有凭据对 Git HTTPS 是合法配置。
        let token = secrets
            .provider_secrets
            .as_ref()
            .map(|ps| match ps {
                crate::api::ProviderSecretsDto::GitHttps { secret } => secret.clone(),
                crate::api::ProviderSecretsDto::GitHub { token } => token.clone(),
            })
            .unwrap_or_default();

        if !config.enabled {
            can_run = false;
            block_reason_code = Some("DISABLED".to_string());
            block_message_key = Some("sync.block.disabled".to_string());
        } else if remote_url.trim().is_empty() {
            can_run = false;
            block_reason_code = Some("REMOTE_URL_MISSING".to_string());
            block_message_key = Some("sync.block.remote_url_missing".to_string());
        } else if config.requires_access_token() && token.trim().is_empty() {
            can_run = false;
            block_reason_code = Some("TOKEN_MISSING".to_string());
            block_message_key = Some("sync.block.token_missing".to_string());
        }

        Ok(SyncCapabilityDto {
            can_run,
            block_reason_code,
            block_message_key,
            message_args,
        })
    }

    /// 将冲突页的 Peer target 与相对路径还原为完整对象路径并验证。
    fn peer_conflict_path(
        &self,
        target_kind: &str,
        project_id: Option<&str>,
        path: &str,
    ) -> ApiResult<String> {
        let full = match target_kind {
            "peer_app" => format!("app/{path}"),
            "peer_project" => format!("projects/{}/{path}", project_id.ok_or_else(||
                crate::api::error::WriterError::Other("peer project id required".into()))?),
            _ => return Err(crate::api::error::WriterError::Other(
                "unknown Peer conflict target".into())),
        };
        crate::sync::peer::target_for_path(&self.app_data_root, &self.projects_root, &full)?;
        Ok(full)
    }

    fn resolve_peer_conflict(
        &self,
        target_kind: &str,
        project_id: Option<&str>,
        path: &str,
        decision: &str,
    ) -> ApiResult<bool> {
        self.migrate_legacy_peer_conflicts()?;
        let full = self.peer_conflict_path(target_kind, project_id, path)?;
        let workspace_lock = crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let applied = crate::sync::state_lock::with_sync_state_lock(&self.app_data_root, ||
            crate::sync::peer::resolve(
                &self.app_data_root, &self.projects_root, &full, decision, &workspace_lock))?;
        if applied {
            self.record_workspace_paths_history(&[std::path::PathBuf::from(&full)],
                "peer_conflict_take_remote");
            self.refresh_peer_commit_caches(&full)?;
        }
        Ok(applied)
    }

    /// Core 对单个附近设备对象完成比较、冲突或落盘；传输 ACK 仍由平台确认。
    pub fn commit_peer_object(
        &self,
        request: &crate::sync::peer::PeerCommitRequest,
    ) -> ApiResult<crate::sync::peer::PeerCommitOutcome> {
        let workspace_lock = crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let outcome = crate::sync::state_lock::with_sync_state_lock(&self.app_data_root, ||
            crate::sync::peer::commit_object(&self.app_data_root, &self.projects_root,
                request, &workspace_lock))?;
        if outcome.applied {
            self.record_workspace_paths_history(&[std::path::PathBuf::from(&request.path)],
                "peer_commit_object");
            self.refresh_peer_commit_caches(&request.path)?;
        }
        Ok(outcome)
    }

    fn refresh_peer_commit_caches(&self, path: &str) -> ApiResult<()> {
        let Some(relative) = path.strip_prefix("app/") else {
            return Ok(());
        };
        let path = std::path::Path::new(relative);
        if !path.starts_with("stats/events") && classify_starmap_committed_path(path).is_none() {
            return Ok(());
        }
        let core = self.core_write();
        let committed = crate::sync::commit_helpers::CommittedPath {
            path: path.to_path_buf(),
            deleted: !core.app_data_root.join(path).exists(),
        };
        Self::coordinate_stores_after_commit(&core, &[committed])?;
        Ok(())
    }

    fn migrate_legacy_peer_conflicts(&self) -> ApiResult<()> {
        let _workspace_lock = crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        crate::sync::state_lock::with_sync_state_lock(&self.app_data_root, ||
            crate::sync::peer::migrate_legacy_conflicts(
                &self.app_data_root, &self.projects_root))?;
        Ok(())
    }

    /// ACK 后推进附近设备自己的共同基线，不触碰 Git 同步状态。
    pub fn confirm_peer_agreement(
        &self,
        request: &crate::sync::peer::PeerAgreementRequest,
    ) -> ApiResult<()> {
        let _workspace_lock = crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        crate::sync::state_lock::with_sync_state_lock(&self.app_data_root, ||
            crate::sync::peer::confirm_agreement(
                &self.app_data_root, &self.projects_root, request))?;
        Ok(())
    }

    /// 根据 Git target kind 解析冲突操作的 state lock root。
    /// 锁根与 sync root 同路径，保证 resolve 与同 target 的 Commit 互斥。
    fn conflict_lock_root(
        &self,
        target_kind: &str,
        project_id: Option<&str>,
    ) -> ApiResult<std::path::PathBuf> {
        match target_kind {
            "app" => Ok(self.app_data_root.clone()),
            "project" => {
                let pid = project_id.ok_or_else(|| {
                    crate::api::error::WriterError::Other(
                        "conflict target 'project' requires project_id".into(),
                    )
                })?;
                Ok(self.projects_root.join(pid))
            }
            _ => Err(crate::api::error::WriterError::Other(format!(
                "unknown conflict target kind: {}",
                target_kind
            ))),
        }
    }
}

fn chapter_conflict_merge_token(
    conflict_revision: &str,
    version: &crate::api::ChapterVersionDto,
) -> String {
    crate::chapter::content_sha256(&format!(
        "{:?}",
        (
            conflict_revision,
            &version.object_generation,
            version.revision,
            &version.content_sha256,
        )
    ))
}

fn sync_merge_chapter_parts(project_id: &str, path: &str) -> Option<(String, String)> {
    use crate::sync::path::ValidatedSyncPath;
    let project = ValidatedSyncPath::new(project_id).ok()?;
    let validated_path = ValidatedSyncPath::new(path).ok()?;
    if project.as_str() != project_id || project_id.contains('/') || validated_path.as_str() != path {
        return None;
    }
    crate::sync::SyncService::chapter_sync_path_parts(path)
}

/// workspace-relative 星图路径的语义分类。
///
/// 同步 commit 后要失效 Store，但共享节点定义位于
/// `starmaps/library/nodes/...`，不能再被解析成一张名为 `library` 的画布。
#[derive(Debug, Clone, PartialEq, Eq)]
enum StarmapCommittedPath {
    /// 某张真实画布：`starmaps/{id}.meta.json` 或 `starmaps/{id}/...`
    Canvas(String),
    /// 共享节点定义：`starmaps/library/nodes/{bucket}/{asset_id}.json`
    SharedNode(String),
    /// 素材库索引/派生索引等不属于单张画布的库文件。
    LibraryIndex,
}

/// 从 workspace-relative 路径分类星图变更。
///
/// `starmaps/index.json` 不对应任何画布或共享定义，返回 `None`。
fn classify_starmap_committed_path(path: &std::path::Path) -> Option<StarmapCommittedPath> {
    let rel = path.to_str()?;
    let rest = rel.strip_prefix("starmaps/")?;
    if rest.is_empty() || rest == "index.json" {
        return None;
    }
    if rest == "library" || rest.starts_with("library/") {
        if let Some(asset_path) = rest.strip_prefix("library/nodes/") {
            let mut parts = asset_path.split('/');
            let bucket = parts.next()?;
            let file = parts.next()?;
            if !bucket.is_empty() && parts.next().is_none() {
                if let Some(asset_id) = file.strip_suffix(".json") {
                    if !asset_id.is_empty() {
                        return Some(StarmapCommittedPath::SharedNode(asset_id.to_string()));
                    }
                }
            }
        }
        return Some(StarmapCommittedPath::LibraryIndex);
    }
    // starmaps/{id}.meta.json
    if let Some(id) = rest.strip_suffix(".meta.json") {
        if !id.is_empty() {
            return Some(StarmapCommittedPath::Canvas(id.to_string()));
        }
        return None;
    }
    // starmaps/{id}/...
    if let Some(slash_idx) = rest.find('/') {
        let id = &rest[..slash_idx];
        if !id.is_empty() {
            return Some(StarmapCommittedPath::Canvas(id.to_string()));
        }
    }
    None
}

/// 收集一次 commit / 冲突解决后需要 evict 的真实画布 ID。
///
/// 共享节点定义变更通过同步 commit 后已刷新的派生引用索引定位所有引用画布；
/// 库索引本身不产生画布缓存失效。
fn starmap_ids_for_committed_paths<'a>(
    core: &crate::facade::WriterCore,
    paths: impl IntoIterator<Item = &'a std::path::Path>,
) -> crate::error::Result<std::collections::HashSet<String>> {
    let mut starmap_ids = std::collections::HashSet::new();
    let mut shared_assets = std::collections::HashSet::new();
    for path in paths {
        match classify_starmap_committed_path(path) {
            Some(StarmapCommittedPath::Canvas(starmap_id)) => {
                starmap_ids.insert(starmap_id);
            }
            Some(StarmapCommittedPath::SharedNode(asset_id)) => {
                shared_assets.insert(asset_id);
            }
            Some(StarmapCommittedPath::LibraryIndex) | None => {}
        }
    }
    for asset_id in shared_assets {
        for instance in
            crate::starmap::library::instances_for_asset(&core.app_data_root, &asset_id)?
        {
            starmap_ids.insert(instance.starmap_id);
        }
    }
    Ok(starmap_ids)
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "github-api")]
    use super::*;
    #[cfg(feature = "github-api")]
    use tempfile::tempdir;

    #[test]
    fn publish_timeout_uses_network_retry_but_permissions_do_not() {
        use super::*;
        use crate::sync::provider::ProviderError;
        let mut result = WriterCoreApi::full_sync_noop_result();
        result.error_category = Some(remote_publish_category(&ProviderError::Network {
            reason: "fixture upload timeout".into(),
        }).into());
        assert!(full_sync_has_network_failure(&result));
        assert!(!full_sync_has_precondition_failure(&result));
        result.error_category = Some(remote_publish_category(&ProviderError::PermissionDenied {
            reason: "fixture denied".into(),
        }).into());
        assert!(!full_sync_has_network_failure(&result));
        result.error_category = Some(remote_publish_category(&ProviderError::PreconditionFailed {
            path: "fixture".into(),
            reason: "branch moved".into(),
        }).into());
        assert!(full_sync_has_precondition_failure(&result));
        assert!(!full_sync_has_network_failure(&result));
    }

    #[test]
    fn backed_off_autosync_does_not_construct_provider_or_report_success() {
        use super::*;
        use crate::sync::{full_sync_state::FullSyncCheckpoint, SyncConfig};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let api = WriterCoreApi::new(root, &root.join("projects"));
        let config = SyncConfig {
            enabled: true,
            active_provider: "git_https".into(),
            provider_config: None,
            auto_sync: true,
            sync_interval_seconds: 60,
            has_network_permission: true,
            has_network_state_permission: true,
        };
        // No provider: entering provider creation would fail, rather than return a backoff.
        let checkpoint: FullSyncCheckpoint = serde_json::from_value(serde_json::json!({
            "repository_identity": repository_identity(&config).unwrap(),
            "remote_revision": "fixture-head",
            "next_retry_at": chrono::Utc::now().timestamp() + 600,
            "consecutive_failures": 1,
        })).unwrap();
        checkpoint.save(root).unwrap();
        let result = api.perform_full_sync(config.into(), false, None, None, None).unwrap();
        assert_eq!(result.overall_status, "recoverable_error");
        assert_eq!(result.error_category.as_deref(), Some("retry_backoff"));
        assert_eq!(result.message_key.as_deref(), Some("sync.result.retry_backoff"));
        assert_eq!(FullSyncCheckpoint::load(root).unwrap().unwrap().next_retry_at, checkpoint.next_retry_at);
    }

    #[test]
    fn global_push_failure_is_persisted_without_becoming_a_failed_data_group() {
        use super::WriterCoreApi;
        use crate::sync::{SyncResult, SyncStatus, TargetSyncResult};
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let api = WriterCoreApi::new(root, &root.join("projects"));
        let core = api.core_write();
        let target = || TargetSyncResult {
            target_kind: "app".into(),
            project_id: None,
            remote_prefix: "app".into(),
            group_id: Some("global".into()),
            failure_path: None,
            failure_phase: None,
            result: SyncResult::success(),
        };
        core.finalize_full_sync(vec![target()], None, true, &[]);
        let previous = core.load_full_sync_state().unwrap().unwrap().last_success_time;
        assert!(previous.is_some());
        let result = core.finalize_full_sync(vec![target()], Some(crate::facade::RoundPhaseFailure {
            phase: "remote_publish",
            category: "remote_publish_network".into(),
            message: "fixture upload timed out".into(),
            message_key: Some("sync.result.network_failed".into()),
        }), false, &[]);
        let report = core.load_latest_full_sync_report().unwrap().unwrap();
        assert!(matches!(result.overall_status, SyncStatus::RecoverableError(_)));
        assert_eq!((report.completed_groups, report.failed_groups, report.pending_groups), (1, 0, 0));
        assert_eq!(report.failures.len(), 1);
        assert_eq!(report.failures[0].target_kind, "global");
        assert_eq!(report.failures[0].phase, "remote_publish");
        assert_eq!(report.failures[0].error_category, "remote_publish_network");
        assert_eq!(core.load_full_sync_state().unwrap().unwrap().last_success_time, previous);
    }

    #[test]
    fn replanning_keeps_the_local_changes_of_the_failed_publish_attempt() {
        use super::*;
        let mut first = WriterCoreApi::full_sync_noop_result();
        first.local_content_changed = true;
        first.total_downloaded = 1;
        first.chapter_changes.push(ChapterChangeReceiptDto {
            project_id: "fixture-project".into(),
            volume_id: "fixture-volume".into(),
            chapter_id: "fixture-chapter".into(),
            before: None,
            after: None,
            content_changed: true,
            deleted: true,
            operation_id: "fixture-sync".into(),
        });
        let result = finish_replanned_sync(Ok(first.clone()), Ok(WriterCoreApi::full_sync_noop_result())).unwrap();
        assert!(result.local_content_changed);
        assert_eq!(result.total_downloaded, 1);
        assert_eq!(result.chapter_changes, first.chapter_changes);
        let result = finish_replanned_sync(Ok(first.clone()), Err(crate::api::error::WriterError::PreconditionFailed("fixture".into()))).unwrap();
        assert_eq!(result.chapter_changes, first.chapter_changes);
    }

    #[test]
    fn partial_sync_indexes_committed_star_map_definition() {
        use super::WriterCoreApi;
        use crate::starmap::types::{StarMapNodeDefinition, StarMapNodeInstance, StarMapNodeKind, StarMapPoint};
        use crate::sync::{
            full_sync::{FullSyncPlan, PlannedTarget},
            provider::{memory::MemoryProvider, model::RemoteVersion, round::RoundProvider, SyncProvider},
            types::{AppDataGroup, ManifestFileRecord, PlannedTargetKind, SyncManifest, SyncPolicy, SyncState, SyncTarget},
        };
        fn remote_file(target: &SyncTarget, rel: &str, bytes: Vec<u8>) -> [(String, Vec<u8>); 2] {
            let manifest = SyncManifest {
                files: vec![ManifestFileRecord {
                    path: rel.into(), content_hash: crate::sync::hash::content_md5(&bytes),
                    updated_at_ms: 123, deleted_at_ms: None, device_id: "search-test".into(),
                    op: "upsert".into(), schema_version: 1,
                }],
            };
            [
                (target.remote_path(rel), bytes),
                (target.remote_path(crate::sync::lww::SYNC_MANIFEST_PATH), serde_json::to_vec(&manifest).unwrap()),
            ]
        }

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let api = WriterCoreApi::new(root, &root.join("projects"));
        let owner = api.create_starmap("Fixture", "", None).unwrap().starmap_id;
        let canvas = SyncTarget::app_data_group(AppDataGroup::Starmap(owner.clone()));
        let library = SyncTarget::app_data_group(AppDataGroup::StarmapIndex);
        let mut instance = StarMapNodeInstance {
            instance_id: "node-a".into(), asset_id: "asset-a".into(),
            position: StarMapPoint { x: 1.0, y: 0.0 }, starmap_id: owner.clone(),
            project_id: None, created_at: 1, updated_at: 2,
        };
        let old = serde_json::to_vec_pretty(&instance).unwrap();
        instance.position.x = 2.0;
        let rel = crate::starmap::package_storage::save_node_instance(root, &owner, &instance).unwrap();
        let rel = rel.to_str().unwrap();
        let mut state = SyncState::default();
        state.known_files.insert(rel.into(), crate::sync::hash::content_md5(&old));
        crate::sync::SyncService::save_sync_state_for_target(root, &canvas, &state).unwrap();
        instance.position.x = 3.0;
        let canvas_entries = remote_file(&canvas, rel, serde_json::to_vec_pretty(&instance).unwrap());

        let definition = StarMapNodeDefinition {
            asset_id: "asset-a".into(), title: "Lighthouse".into(), kind: StarMapNodeKind::Note,
            payload: None, content: Default::default(), anchors: Vec::new(), portal: None,
            style: Default::default(), provenance: Default::default(), created_at: 1, updated_at: 2,
        };
        let def_path = crate::starmap::library::node_definition_rel_path(&definition.asset_id);
        let provider = MemoryProvider::with_entries(canvas_entries.into_iter().chain(remote_file(
            &library, def_path.to_str().unwrap(), serde_json::to_vec_pretty(&definition).unwrap(),
        )));
        let sync = |targets: Vec<SyncTarget>| {
            let mut plan = FullSyncPlan {
                sync_policy: SyncPolicy { enabled: true, ..Default::default() },
                force_sync: true,
                app_data_root: root.into(),
                targets: targets.into_iter().map(|target| PlannedTarget {
                    target, local_root: root.into(), staging_root: None,
                    target_kind: PlannedTargetKind::App, project_id: None,
                    target_live_root: root.into(), baseline_root: None,
                }).collect(),
            };
            let runs = crate::sync::staging::prepare_staging_runs(&mut plan).unwrap();
            let revision = provider.remote_revision().unwrap();
            let round = RoundProvider::new(&provider, revision.clone().map(RemoteVersion::new));
            api.perform_full_sync_with_provider_for_run(
                &provider, &round, &plan, runs, None, None, None, "search-test", revision.as_deref(),
            ).unwrap().result
        };
        let search = |query| -> Vec<serde_json::Value> {
            serde_json::from_str(&api.global_search_json(query, "starmapNode", 10, None).unwrap()).unwrap()
        };
        api.rebuild_search_index_json(None).unwrap();
        assert!(search("Lighthouse").is_empty());
        let cache_only = crate::search::SearchTarget {
            starmap_id: Some(owner), node_id: Some("marker".into()), ..Default::default()
        };
        api.enqueue_search_index_update_public(
            "upsert", "cache-only", "starmapNode", "Retainedmarker", "", Some(&cache_only),
        ).unwrap();
        assert_eq!(search("Retainedmarker").len(), 1);
        let unchanged = sync(vec![canvas.clone()]);
        assert_eq!(unchanged.overall_status, "partial_conflict");
        assert_eq!(search("Retainedmarker").len(), 1);
        assert!(!root.join(&def_path).exists());

        let result = sync(vec![canvas, library]);
        assert_eq!(result.overall_status, "partial_conflict");
        assert!(result.local_content_changed);
        assert!(root.join(&def_path).is_file());
        assert_eq!(search("Lighthouse").len(), 1);
    }

    #[test]
    fn proof_device_aliases_sync_independently_and_publish_reset() {
        use crate::sync::{
            full_sync::{FullSyncPlan, PlannedTarget},
            provider::{memory::MemoryProvider, model::RemoteVersion, round::RoundProvider, SyncProvider},
            types::{AppDataGroup, PlannedTargetKind, SyncPolicy, SyncTarget},
        };
        use super::WriterCoreApi;

        fn sync(api: &WriterCoreApi, root: &std::path::Path, provider: &MemoryProvider) {
            let mut plan = FullSyncPlan {
                sync_policy: SyncPolicy { enabled: true, ..Default::default() },
                force_sync: true,
                app_data_root: root.into(),
                targets: vec![PlannedTarget {
                    target: SyncTarget::app_data_group(AppDataGroup::Global),
                    local_root: root.into(),
                    staging_root: None,
                    target_kind: PlannedTargetKind::App,
                    project_id: None,
                    target_live_root: root.into(),
                    baseline_root: None,
                }],
            };
            let runs = crate::sync::staging::prepare_staging_runs(&mut plan).unwrap();
            let revision = provider.remote_revision().unwrap();
            let round = RoundProvider::new(provider, revision.clone().map(RemoteVersion::new));
            let result = api.perform_full_sync_with_provider_for_run(
                provider, &round, &plan, runs, None, None, None, "proof-alias-test", revision.as_deref(),
            ).unwrap();
            assert!(result.publish_succeeded);
        }

        fn aliases(api: &WriterCoreApi) -> serde_json::Value {
            serde_json::from_str(&api.proof_device_aliases_json().unwrap()).unwrap()
        }

        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let api_a = WriterCoreApi::new(a.path(), &a.path().join("projects"));
        let api_b = WriterCoreApi::new(b.path(), &b.path().join("projects"));
        let remote = MemoryProvider::new();

        api_a.set_proof_device_alias("device-a", "书桌").unwrap();
        api_b.set_proof_device_alias("device-b", "手机").unwrap();
        sync(&api_a, a.path(), &remote);
        sync(&api_b, b.path(), &remote);
        sync(&api_a, a.path(), &remote);
        let both = serde_json::json!({"device-a":"书桌", "device-b":"手机"});
        assert_eq!(aliases(&api_a), both);
        assert_eq!(aliases(&api_b), both);

        api_b.set_proof_device_alias("device-a", "   ").unwrap();
        sync(&api_b, b.path(), &remote);
        sync(&api_a, a.path(), &remote);
        let remaining = serde_json::json!({"device-b":"手机"});
        assert_eq!(aliases(&api_a), remaining);
        assert_eq!(aliases(&api_b), remaining);
    }

    #[test]
    fn durable_sync_of_checkpoint_invalidates_an_open_chapter_timeline() {
        use crate::writing_stats::{checkpoint, proof::content_hash_of_text};
        let dir = tempfile::tempdir().unwrap();
        let api = super::WriterCoreApi::new(dir.path(), dir.path().join("projects"));
        let make_checkpoint = |text: &str| {
            checkpoint::ProofCheckpoint::new(
                "chapter", "device-a", 0, "session", 1, text, &content_hash_of_text(text), "", "baseline",
            )
        };
        checkpoint::append_checkpoint(dir.path(), &make_checkpoint("before")).unwrap();
        let request = r#"{"chapterId":"chapter","deviceId":"device-a","targetIndex":0,"autoAdvance":true}"#;
        let current = || -> serde_json::Value {
            serde_json::from_str(&api.replay_chapter_proof_json(request).unwrap()).unwrap()
        };
        assert_eq!(current()["text"], "before");
        let path = checkpoint::checkpoint_path(dir.path(), "device-a", "chapter");
        std::fs::remove_file(&path).unwrap();
        checkpoint::append_checkpoint(dir.path(), &make_checkpoint("after")).unwrap();
        {
            // Qt sync and replay can hold independent Core instances.
            let sync_api = super::WriterCoreApi::new(dir.path(), dir.path().join("projects"));
            let core = sync_api.core_write();
            super::WriterCoreApi::coordinate_stores_after_commit(
                &core,
                &[crate::sync::commit_helpers::CommittedPath {
                    path: path.strip_prefix(dir.path()).unwrap().to_path_buf(),
                    deleted: false,
                }],
            ).unwrap();
        }
        assert_eq!(current()["text"], "after");
    }

    #[test]
    fn proof_device_aliases_are_fresh_checkpoint_replay_presentation() {
        use crate::writing_stats::{checkpoint, proof::content_hash_of_text};
        let dir = tempfile::tempdir().unwrap();
        let api = super::WriterCoreApi::new(dir.path(), &dir.path().join("projects"));
        let text = "临时正文";
        let checkpoint = checkpoint::ProofCheckpoint::new(
            "chapter", "device-a", 0, "session", 1, text, &content_hash_of_text(text), "", "baseline",
        );
        checkpoint::append_checkpoint(dir.path(), &checkpoint).unwrap();
        let request = r#"{"chapterId":"chapter","deviceId":"device-a","targetIndex":0}"#;
        let replay = || -> serde_json::Value {
            serde_json::from_str(&api.replay_chapter_proof_json(request).unwrap()).unwrap()
        };
        let before = replay();
        assert_eq!(before["branches"], serde_json::json!([]));
        assert!(before.get("deviceAliases").is_none());
        api.set_proof_device_alias("device-a", "书桌").unwrap();
        api.set_proof_device_alias("unrelated", "其他设备").unwrap();
        let named = replay();
        assert_eq!(named["deviceAliases"], serde_json::json!({"device-a":"书桌"}));
        let mut named_frame = named;
        named_frame.as_object_mut().unwrap().remove("deviceAliases");
        assert_eq!(named_frame, before);
        api.set_proof_device_alias("device-a", "").unwrap();
        assert_eq!(replay(), before);
    }

    #[test]
    #[cfg(feature = "github-api")]
    fn test_load_sync_secrets_global() {
        let temp_dir = tempdir().unwrap();
        std::fs::create_dir_all(temp_dir.path().join("projects")).unwrap();
        let api = WriterCoreApi::new(temp_dir.path(), temp_dir.path().join("projects"));

        // Test loading when no secrets exist (should return default/empty struct)
        let loaded_empty = api.load_sync_secrets().unwrap();
        assert!(loaded_empty.provider_secrets.is_none());

        // Save some dummy secrets
        let dummy_secrets = SyncSecretsDto {
            provider_secrets: Some(ProviderSecretsDto::GitHub {
                token: "ghp_dummy123".to_string(),
            }),
        };
        api.save_sync_secrets(dummy_secrets.clone()).unwrap();

        // Test loading the saved secrets
        let loaded_secrets = api.load_sync_secrets().unwrap();
        assert_eq!(
            loaded_secrets.provider_secrets,
            dummy_secrets.provider_secrets
        );
    }

    #[test]
    #[cfg(feature = "github-api")]
    fn save_sync_config_returns_true_on_success() {
        let temp_dir = tempdir().unwrap();
        std::fs::create_dir_all(temp_dir.path().join("projects")).unwrap();
        let api = WriterCoreApi::new(temp_dir.path(), temp_dir.path().join("projects"));

        let config = SyncConfigDto {
            enabled: true,
            active_provider: "github_api".to_string(),
            provider_config: Some(ProviderConfigDto::GitHub {
                remote_url: "https://github.com/test/repo.git".to_string(),
                branch: "main".to_string(),
                username: "".to_string(),
                transport: "https_token".to_string(),
            }),
            auto_sync: false,
            sync_interval_seconds: 300,
            has_network_permission: true,
            has_network_state_permission: true,
        };

        let result = api.save_sync_config(config);
        assert!(result.unwrap());
    }

    #[test]
    #[cfg(feature = "github-api")]
    fn sync_profile_preserves_an_unchanged_credential_and_requires_one_for_a_new_origin() {
        let dir = tempdir().unwrap();
        let api = WriterCoreApi::new(dir.path(), dir.path().join("projects"));
        let remote = |url: &str| ProviderConfigDto::GitHttps {
            remote_url: url.to_string(),
            branch: "main".to_string(),
            username: String::new(),
        };
        let update = |url: &str, credential: Option<String>| {
            api.update_sync_profile(
                |config| config.provider_config = Some(remote(url)),
                credential,
            )
        };
        update("https://git.example/first", Some("fixture-token".to_string())).unwrap();

        let path = dir.path().join("app-meta/sync/secrets.local.json");
        let original = serde_json::to_vec(&api.load_sync_secrets().unwrap()).unwrap();
        // Write compact native JSON so any redundant atomic save is observable.
        let native: crate::sync::SyncSecrets = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let compact = serde_json::to_vec(&native).unwrap();
        std::fs::write(&path, &compact).unwrap();
        update("https://git.example/second", None).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), compact);
        assert_eq!(serde_json::to_vec(&api.load_sync_secrets().unwrap()).unwrap(), original);

        assert!(matches!(
            update("https://new.example/repo", None),
            Err(SyncProfileUpdateError::CredentialRequiredForNewOrigin)
        ));
        assert_eq!(api.load_sync_config().unwrap().provider_config, Some(remote("https://git.example/second")));
        update("https://new.example/repo", Some(String::new())).unwrap();
        assert!(api.load_sync_secrets().unwrap().provider_secrets.is_none());
    }

    #[test]
    #[cfg(feature = "github-api")]
    fn sync_profile_does_not_overwrite_an_undecodable_secret() {
        let dir = tempdir().unwrap();
        let api = WriterCoreApi::new(dir.path(), dir.path().join("projects"));
        let path = dir.path().join("app-meta/sync/secrets.local.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let invalid = br#"{"provider_secrets":{"type":"git_https","secret":42}}"#;
        std::fs::write(&path, invalid).unwrap();

        assert!(matches!(
            api.update_sync_profile(|config| config.enabled = true, Some("replacement".to_string())),
            Err(SyncProfileUpdateError::LoadSecrets(_))
        ));
        assert!(!api.load_sync_config().unwrap().enabled);
        assert_eq!(std::fs::read(&path).unwrap().as_slice(), invalid);
    }

    /// `classify_starmap_committed_path` 区分真实画布、共享定义和库索引。
    #[test]
    fn classify_starmap_committed_paths_keeps_library_out_of_canvases() {
        use super::{classify_starmap_committed_path, StarmapCommittedPath};
        use std::path::PathBuf;

        let canvas = |path: &str| classify_starmap_committed_path(&PathBuf::from(path));
        assert_eq!(
            canvas("starmaps/sm_1.meta.json"),
            Some(StarmapCommittedPath::Canvas("sm_1".to_string()))
        );
        assert_eq!(
            canvas("starmaps/sm_1/graph.json"),
            Some(StarmapCommittedPath::Canvas("sm_1".to_string()))
        );
        assert_eq!(
            canvas("starmaps/sm_1/nodes/00/n1.json"),
            Some(StarmapCommittedPath::Canvas("sm_1".to_string()))
        );
        assert_eq!(
            canvas("starmaps/sm_1/edges/e1.json"),
            Some(StarmapCommittedPath::Canvas("sm_1".to_string()))
        );
        assert_eq!(
            canvas("starmaps/library/nodes/af/asset_1.json"),
            Some(StarmapCommittedPath::SharedNode("asset_1".to_string()))
        );
        assert_eq!(
            canvas("starmaps/library/index.json"),
            Some(StarmapCommittedPath::LibraryIndex)
        );
        assert_eq!(
            canvas("starmaps/library/references.json"),
            Some(StarmapCommittedPath::LibraryIndex)
        );
        assert_eq!(canvas("starmaps/index.json"), None);
        assert_eq!(canvas("projects/p1/chapter.json"), None);
        assert_eq!(canvas("starmaps/"), None);
    }
}

#[cfg(test)]
mod shared_definition_path_tests {
    use super::{
        classify_starmap_committed_path, starmap_ids_for_committed_paths, StarmapCommittedPath,
    };
    use crate::facade::WriterCore;
    use crate::starmap::semantic::{StarMapNodeContent, StarMapProvenance};
    use crate::starmap::types::{StarMapNode, StarMapNodeKind, StarMapNodeStyle, StarMapPoint};
    use tempfile::tempdir;

    fn node(id: &str) -> StarMapNode {
        StarMapNode {
            id: id.to_string(),
            asset_id: id.to_string(),
            title: id.to_string(),
            kind: StarMapNodeKind::Note,
            payload: None,
            content: StarMapNodeContent::Empty,
            anchors: vec![],
            portal: None,
            position: StarMapPoint::default(),
            style: StarMapNodeStyle::default(),
            provenance: StarMapProvenance::default(),
            created_at: 0,
            updated_at: 0,
            definition_revision: 0,
        }
    }

    /// 同步共享定义后，所有引用该 asset 的画布都必须进入 evict 集合。
    #[test]
    fn shared_node_definition_path_resolves_all_referencing_canvases() {
        let temp = tempdir().unwrap();
        let projects_root = temp.path().join("projects");
        std::fs::create_dir_all(&projects_root).unwrap();
        let core = WriterCore::new(temp.path(), &projects_root);

        let first = core.create_starmap("画布 A", "", None).unwrap().starmap_id;
        let second = core.create_starmap("画布 B", "", None).unwrap().starmap_id;
        let source = node("n_shared");
        core.add_starmap_node(&first, source, 0.0, 0.0).unwrap();
        core.add_starmap_node_reference(&second, "n_shared", StarMapPoint::default(), None, None)
            .unwrap();

        let definition_path = crate::starmap::library::node_definition_rel_path("n_shared");
        assert_eq!(
            classify_starmap_committed_path(&definition_path),
            Some(StarmapCommittedPath::SharedNode("n_shared".to_string()))
        );

        let affected = starmap_ids_for_committed_paths(&core, [definition_path.as_path()]).unwrap();
        assert!(affected.contains(&first));
        assert!(affected.contains(&second));
    }
}
