//! 同步相关 FFI 函数 — 全量同步统一入口。
//!
//! 一个全局 `SyncConfig` + 一份全局凭据。旧的"作品同步 + 应用数据同步"两套
//! C ABI 已删除，新增 `writer_core_perform_full_sync` 等全量同步入口。
//!
//! ## 线程安全契约
//!
//! `with_app_service` 从全局入口借用 `WriterAppService`；它不串行化各次同步。
//! 同步使用一次读取的配置和凭据，不以全局 override 在调用间传递凭据。
//!
//! ## JSON 传递语义
//!
//! 所有复杂数据通过 JSON C string 传递，格式为 `ResultEnvelope`。
//! 调用方必须用 `writer_core_free_string` 释放返回的 C string。

use std::os::raw::c_char;

use super::{c_str_to_rust, err_json, ok_json, patch_dto, with_app_service};
use crate::api::envelope::ResultEnvelope;
use crate::api::error::WriterError;
use crate::api::{
    sync_api::{SyncProfileReadError, SyncProfileUpdateError},
    ProviderConfigDto, SyncConfigDto,
};
use crate::app_service::WriterAppService;

use crate::sync::{cancellation_token::SyncPhaseProgressDto, SyncProgressSink};
use std::sync::Mutex;

// Only observation: the existing sync lock remains responsible for execution.
static ACTIVE_SYNC_PROGRESS: Mutex<Option<SyncProgressSink>> = Mutex::new(None);

struct ActiveSyncProgress(SyncProgressSink);

impl ActiveSyncProgress {
    fn observe(sink: SyncProgressSink) -> Self {
        let mut active = ACTIVE_SYNC_PROGRESS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if active.is_none() {
            *active = Some(sink.clone());
        }
        Self(sink)
    }
}

impl Drop for ActiveSyncProgress {
    fn drop(&mut self) {
        let mut active = ACTIVE_SYNC_PROGRESS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if active.as_ref() == Some(&self.0) {
            *active = None;
        }
    }
}

/// Read live sync progress without touching any workspace data or performing I/O.
#[no_mangle]
pub extern "C" fn writer_core_sync_phase_progress() -> *mut c_char {
    let progress: SyncPhaseProgressDto = ACTIVE_SYNC_PROGRESS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(SyncProgressSink::presentation_snapshot)
        .unwrap_or_default();
    ok_json(progress)
}

struct SyncFailureContext {
    operation_id: String,
    stage: String,
    category: String,
}

struct SyncOperationFailure {
    error: WriterError,
    context: SyncFailureContext,
}

fn sync_failure_category(error: &WriterError, stage: &str) -> String {
    match error {
        WriterError::Io(detail) => {
            let subtype = [
                ("sync_config_file_read", "config_file_read"),
                ("sync_config_file_decode", "config_file_decode"),
                ("sync_config_migration_write", "config_migration_write"),
                ("sync_secure_storage_read", "secure_storage_read"),
                ("sync_secure_storage_decode", "secure_storage_decode"),
                ("sync_credentials_file_read", "credentials_file_read"),
                ("sync_credentials_file_decode", "credentials_file_decode"),
                ("sync_credential_migration_", "credential_migration_io"),
            ]
            .iter()
            .find(|(marker, _)| detail.contains(marker))
            .map(|(_, category)| *category);
            subtype
                .unwrap_or(if stage == "config_load" {
                    "config_local_io"
                } else {
                    "credentials_local_io"
                })
                .to_string()
        }
        WriterError::Json(_) => "local_decode_error".to_string(),
        WriterError::RetryableIo(_) => "local_io_error".to_string(),
        WriterError::RetryableNetwork(_) => "network_error".to_string(),
        WriterError::Authentication(_) => "authentication_error".to_string(),
        WriterError::SyncFailure { category, .. } if !category.trim().is_empty() => {
            category.clone()
        }
        _ if matches!(stage, "core_enter" | "app_service_entry") => "sync_core_error".to_string(),
        _ => "sync_error".to_string(),
    }
}

/// 全量同步聚合终态是否属于失败终态（成功信封仍需携带类型化失败字段）。
fn full_sync_terminal_failure_status(status: &str) -> bool {
    matches!(
        status,
        "recoverable_error" | "fatal_error" | "error" | "conflict" | "partial_conflict"
    )
}

/// 失败终态的分类回退：保留 Core 已有 `error_category`，缺失时用稳定分类。
fn full_sync_failure_category(data: &crate::api::FullSyncResultDto) -> String {
    data.error_category
        .as_deref()
        .map(str::trim)
        .filter(|category| !category.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if matches!(
                data.overall_status.as_str(),
                "conflict" | "partial_conflict"
            ) {
                "conflict".to_string()
            } else {
                "sync_error".to_string()
            }
        })
}

fn sync_config_has_remote_url(config: &SyncConfigDto) -> bool {
    config
        .provider_config
        .as_ref()
        .is_some_and(|provider| match provider {
            crate::api::ProviderConfigDto::GitHttps { remote_url, .. }
            | crate::api::ProviderConfigDto::GitHub { remote_url, .. } => {
                !remote_url.trim().is_empty()
            }
        })
}

fn record_sync_preflight_event(
    operation_id: &str,
    stage: &str,
    outcome: &str,
    error: Option<&WriterError>,
    error_category: Option<&str>,
) {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(
        "operation_id".to_string(),
        serde_json::Value::String(operation_id.to_string()),
    );
    fields.insert(
        "phase".to_string(),
        serde_json::Value::String(stage.to_string()),
    );
    fields.insert(
        "outcome".to_string(),
        serde_json::Value::String(outcome.to_string()),
    );
    if let Some(error) = error {
        fields.insert(
            "error_code".to_string(),
            serde_json::Value::String(error.code().to_string()),
        );
    }
    if let Some(category) = error_category {
        fields.insert(
            "error_category".to_string(),
            serde_json::Value::String(category.to_string()),
        );
    }
    let level = if outcome == "error" {
        writer_diagnostics::DiagnosticLevel::Error
    } else {
        writer_diagnostics::DiagnosticLevel::Info
    };
    writer_diagnostics::record_event(writer_diagnostics::DiagnosticEvent {
        timestamp_ms: chrono::Utc::now().timestamp_millis(),
        sequence: 0,
        session_id: String::new(),
        level,
        origin: writer_diagnostics::DiagnosticOrigin::App,
        event: if outcome == "started" {
            "sync.preflight.start".to_string()
        } else {
            "sync.preflight.end".to_string()
        },
        target: "sync.preflight".to_string(),
        message: None,
        fields,
    });
}

fn persist_sync_preflight_failure(svc: &WriterAppService, stage: &str, category: &str) {
    if let Err(error) = svc.record_full_sync_preflight_failure_typed(
        "recoverable_error".to_string(),
        "preflight".to_string(),
        category.to_string(),
        stage.to_string(),
        stage.to_string(),
    ) {
        log::warn!(
            "[sync] preflight state write failed: stage={} error_code={}",
            stage,
            error.code()
        );
    }
}

fn perform_full_sync_with_preflight_diagnostics(
    svc: &WriterAppService,
    operation_id: &str,
    force_sync: bool,
    progress: SyncProgressSink,
) -> Result<crate::api::FullSyncResultDto, SyncOperationFailure> {
    record_sync_preflight_event(operation_id, "config_load", "started", None, None);
    // Both reads happen under the same short workspace guard. Report their
    // stage-specific outcomes after releasing that guard.
    let profile = match svc.load_sync_run_profile() {
        Ok(profile) => {
            record_sync_preflight_event(operation_id, "config_load", "success", None, None);
            record_sync_preflight_event(operation_id, "secrets_load", "started", None, None);
            record_sync_preflight_event(operation_id, "secrets_load", "success", None, None);
            profile
        }
        Err(error) => {
            let (stage, error) = match error {
                SyncProfileReadError::Config(error) => ("config_load", error),
                SyncProfileReadError::Credentials(error) => {
                    record_sync_preflight_event(operation_id, "config_load", "success", None, None);
                    record_sync_preflight_event(
                        operation_id,
                        "secrets_load",
                        "started",
                        None,
                        None,
                    );
                    ("secrets_load", error)
                }
            };
            let category = sync_failure_category(&error, stage);
            record_sync_preflight_event(
                operation_id,
                stage,
                "error",
                Some(&error),
                Some(&category),
            );
            persist_sync_preflight_failure(svc, stage, &category);
            return Err(SyncOperationFailure {
                error,
                context: SyncFailureContext {
                    operation_id: operation_id.to_string(),
                    stage: stage.to_string(),
                    category,
                },
            });
        }
    };

    let repository_unconfigured =
        profile.config().enabled && !sync_config_has_remote_url(profile.config());
    record_sync_preflight_event(operation_id, "core_enter", "started", None, None);
    let result = svc.perform_full_sync_after_preflight(profile, force_sync, progress);
    match result {
        Ok(result) => {
            record_sync_preflight_event(operation_id, "core_enter", "success", None, None);
            Ok(result)
        }
        Err(error) => {
            let category = if repository_unconfigured {
                "repository_unconfigured".to_string()
            } else {
                sync_failure_category(&error, "core_enter")
            };
            let stage = match &error {
                WriterError::SyncFailure { stage, .. } if !stage.trim().is_empty() => stage.clone(),
                _ => "core_enter".to_string(),
            };
            record_sync_preflight_event(
                operation_id,
                &stage,
                "error",
                Some(&error),
                Some(&category),
            );
            Err(SyncOperationFailure {
                error,
                context: SyncFailureContext {
                    operation_id: operation_id.to_string(),
                    stage,
                    category,
                },
            })
        }
    }
}

fn sync_error_envelope_json(error: WriterError, context: SyncFailureContext) -> String {
    let mut envelope = ResultEnvelope::<()>::error(error);
    envelope.diagnostic_operation_id = Some(context.operation_id);
    envelope.failure_stage = Some(context.stage.to_string());
    envelope.failure_category = Some(context.category);
    envelope.to_json_string()
}

/// # Safety
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_load_sync_config() -> *mut c_char {
    match with_app_service(|svc| {
        let dto: crate::api::SyncConfigDto =
            svc.load_sync_config().map_err(|e| format!("{}", e))?;
        Ok(dto)
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("SETTINGS_NOT_FOUND", &e),
    }
}

/// A complete config and optional credential edit sent by the settings page.
/// Null preserves the stored credential, and an empty string removes it.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyncProfileSaveRequest {
    config: SyncConfigDto,
    credential_update: Option<String>,
}

fn save_sync_profile_response(request: SyncProfileSaveRequest) -> *mut c_char {
    use SyncProfileUpdateError::*;
    let remote_url = request
        .config
        .provider_config
        .as_ref()
        .map(|provider| match provider {
            ProviderConfigDto::GitHttps { remote_url, .. }
            | ProviderConfigDto::GitHub { remote_url, .. } => remote_url.as_str(),
        });
    let has_userinfo = remote_url
        .and_then(|url| url.split_once("://"))
        .and_then(|(_, rest)| rest.split(['/', '?', '#']).next())
        .is_some_and(|authority| authority.contains('@'));
    if has_userinfo {
        return err_json(
            "SYNC_PROFILE_URL_CONTAINS_CREDENTIAL",
            "Enter the repository URL without credentials and use the separate username or token fields.",
        );
    }
    match with_app_service(|svc| {
        Ok(svc.save_sync_profile(request.config, request.credential_update))
    }) {
        Ok(Ok(())) => ok_json(true),
        Ok(Err(CredentialRequiredForNewOrigin)) => err_json(
            "SYNC_CREDENTIAL_REQUIRED_FOR_NEW_ORIGIN",
            "Enter a credential for the new server or explicitly clear the old credential.",
        ),
        Ok(Err(LoadConfig(_))) => err_json(
            "SYNC_PROFILE_CONFIG_READ_FAILED",
            "Could not read the saved sync settings.",
        ),
        Ok(Err(LoadSecrets(_))) => err_json(
            "SYNC_PROFILE_CREDENTIAL_READ_FAILED",
            "Could not read the saved sync credential.",
        ),
        Ok(Err(SaveConfig(_))) => err_json(
            "SYNC_PROFILE_CONFIG_WRITE_FAILED",
            "Could not save sync settings.",
        ),
        Ok(Err(SaveSecrets(_))) => err_json(
            "SYNC_PROFILE_CREDENTIAL_WRITE_FAILED",
            "Could not save the sync credential.",
        ),
        Ok(Err(RestoreSecretsAfterConfigError { .. })) => err_json(
            "SYNC_PROFILE_CREDENTIAL_RESTORE_FAILED",
            "Could not restore the previous sync credential. Review the sync settings before retrying.",
        ),
        Err(e) => err_json("SETTINGS_INVALID", &e),
    }
}

/// 兼容旧的平铺配置 patch；设置页通过 `{config, credentialUpdate}` 一次提交。
///
/// # Safety
/// `config_json` must be a valid null-terminated UTF-8 C string containing valid JSON.
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_save_sync_config(config_json: *const c_char) -> *mut c_char {
    let json_str = match c_str_to_rust(config_json) {
        Ok(s) => s,
        Err(e) => {
            return err_json(
                "INVALID_ARGUMENT",
                &format!("Invalid config_json: error {}", e),
            )
        }
    };
    let payload: serde_json::Value = match serde_json::from_str(&json_str) {
        Ok(payload) => payload,
        Err(_) => return err_json("SETTINGS_INVALID", "Invalid sync settings JSON."),
    };
    if payload.get("config").is_some() {
        return match serde_json::from_value(payload) {
            Ok(request) => save_sync_profile_response(request),
            Err(_) => err_json("SETTINGS_INVALID", "Invalid sync profile."),
        };
    }
    match with_app_service(|svc| {
        patch_dto(
            || svc.load_sync_config().map_err(|e| format!("{e}")),
            |next| svc.save_sync_config(next).map_err(|e| format!("{e}")),
            &json_str,
        )
    }) {
        Ok(()) => ok_json(true),
        Err(e) => err_json("SETTINGS_INVALID", &e),
    }
}

/// # Safety
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_load_sync_secrets() -> *mut c_char {
    match with_app_service(|svc| {
        let dto: crate::api::SyncSecretsDto =
            svc.load_sync_secrets().map_err(|e| format!("{}", e))?;
        Ok(dto)
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("SETTINGS_NOT_FOUND", &e),
    }
}

/// 全量同步 dry-run C ABI。
///
///   改走 `with_app_service` 唯一 pipeline，
/// 经 `WriterAppService::perform_full_sync_dry_run` →
/// `WriterCoreApi::perform_full_sync_dry_run` →
/// `WriterCore::perform_full_sync_dry_run`。旧 facade `with_core` 路径
/// 不加载 pending deleted targets，已删除作品的远端前缀不会被清理。
///
/// # Safety
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_full_sync_dry_run() -> *mut c_char {
    let inner_result = with_app_service(|svc| Ok(svc.perform_saved_full_sync_dry_run()));
    match inner_result {
        Ok(Ok(data)) => ok_json(data),
        Ok(Err(e)) => {
            let envelope = ResultEnvelope::<()>::from_api_result(Err(e));
            let s = envelope.to_json_string();
            std::ffi::CString::new(s).unwrap_or_default().into_raw()
        }
        Err(e) => {
            let envelope = ResultEnvelope::<()>::from_api_result(Err(WriterError::Other(e)));
            let s = envelope.to_json_string();
            std::ffi::CString::new(s).unwrap_or_default().into_raw()
        }
    }
}

/// 全量同步诊断 C ABI— 只测一次仓库、分支、token。
///
///   改走 `with_app_service` 唯一 pipeline。
///
/// # Safety
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_full_sync_diagnostics() -> *mut c_char {
    let inner_result = with_app_service(|svc| Ok(svc.perform_saved_full_sync_diagnostics()));
    match inner_result {
        Ok(Ok(data)) => ok_json(data),
        Ok(Err(e)) => {
            let envelope = ResultEnvelope::<()>::from_api_result(Err(e));
            let s = envelope.to_json_string();
            std::ffi::CString::new(s).unwrap_or_default().into_raw()
        }
        Err(e) => {
            let envelope = ResultEnvelope::<()>::from_api_result(Err(WriterError::Other(e)));
            let s = envelope.to_json_string();
            std::ffi::CString::new(s).unwrap_or_default().into_raw()
        }
    }
}

/// 全量同步 C ABI— 先 App target，再所有 Project target。
///
///   改走 `with_app_service` 唯一 pipeline，
/// 经 `WriterAppService::perform_full_sync` →
/// `WriterCoreApi::perform_full_sync`（Prepare → Seed → Transfer → Commit）。
/// 旧 facade `with_app_service(|svc| svc.perform_full_sync(...))` 不加载
/// pending deleted targets，已删除作品的远端前缀不会被清理；且不走
/// 三段式 staging + workspace history，是第二套并行 pipeline。删除。
///
/// # Safety
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_perform_full_sync() -> *mut c_char {
    perform_full_sync_entry(false, "manual")
}

/// 全量同步 C ABI（带触发原因与周期防抖旁路）。
///
/// `trigger` 是调用方报告的触发原因（`manual` / `auto_timer` / `startup` /
/// `foreground_handoff` / `background_handoff` 等），只进入同步诊断字段，
/// 不改变冲突裁决；为空、非法 UTF-8 或空白时回退为 `manual`。
/// `force_sync` 只跳过 Core 的周期防抖（`max(60, sync_interval_seconds)`），
/// 不改变对象级 LWW 与正文三路比较。
///
/// # Safety
/// `trigger` must be null or a valid null-terminated UTF-8 C string.
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_perform_full_sync_with_options(
    trigger: *const c_char,
    force_sync: bool,
) -> *mut c_char {
    // `c_str_to_rust` 自行处理 null/非法 UTF-8，这里只做诊断字段的长度与空值约束。
    let trigger = c_str_to_rust(trigger)
        .ok()
        .map(|value| value.trim().chars().take(32).collect::<String>())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "manual".to_string());
    perform_full_sync_entry(force_sync, &trigger)
}

fn perform_full_sync_entry(force_sync: bool, trigger: &str) -> *mut c_char {
    let operation_id = uuid::Uuid::new_v4().to_string();
    let progress = SyncProgressSink::new_for_operation_with_trigger(0, &operation_id, trigger);
    progress.set_global_phase("prepare");
    let _active_progress = ActiveSyncProgress::observe(progress.clone());
    record_sync_preflight_event(&operation_id, "operation", "started", None, None);
    let inner_result = with_app_service(|svc| {
        Ok(perform_full_sync_with_preflight_diagnostics(
            svc,
            &operation_id,
            force_sync,
            progress,
        ))
    });
    match inner_result {
        Ok(Ok(data)) => {
            let terminal_failure = full_sync_terminal_failure_status(&data.overall_status);
            let failure_stage = if terminal_failure {
                Some(
                    data.failure_stage
                        .clone()
                        .unwrap_or_else(|| "core_sync".to_string()),
                )
            } else {
                None
            };
            let failure_category = if terminal_failure {
                Some(full_sync_failure_category(&data))
            } else {
                None
            };
            if terminal_failure {
                record_sync_preflight_event(
                    &operation_id,
                    failure_stage.as_deref().unwrap_or("core_sync"),
                    "error",
                    None,
                    failure_category.as_deref(),
                );
                record_sync_preflight_event(
                    &operation_id,
                    "operation",
                    "error",
                    None,
                    failure_category.as_deref(),
                );
            } else {
                record_sync_preflight_event(&operation_id, "operation", "success", None, None);
            }
            let mut envelope = ResultEnvelope::success(data);
            envelope.diagnostic_operation_id = Some(operation_id);
            envelope.failure_stage = failure_stage;
            envelope.failure_category = failure_category;
            std::ffi::CString::new(envelope.to_json_string())
                .unwrap_or_default()
                .into_raw()
        }
        Ok(Err(SyncOperationFailure { error, context })) => {
            record_sync_preflight_event(
                &operation_id,
                "operation",
                "error",
                Some(&error),
                Some(&context.category),
            );
            std::ffi::CString::new(sync_error_envelope_json(error, context))
                .unwrap_or_default()
                .into_raw()
        }
        Err(e) => {
            let error = WriterError::Other(e);
            let category = sync_failure_category(&error, "app_service_entry");
            let context = SyncFailureContext {
                operation_id: operation_id.clone(),
                stage: "app_service_entry".to_string(),
                category: category.clone(),
            };
            record_sync_preflight_event(
                &operation_id,
                "app_service_entry",
                "error",
                Some(&error),
                Some(&category),
            );
            record_sync_preflight_event(
                &operation_id,
                "operation",
                "error",
                Some(&error),
                Some(&category),
            );
            std::ffi::CString::new(sync_error_envelope_json(error, context))
                .unwrap_or_default()
                .into_raw()
        }
    }
}

/// 加载 App target 同步状态。返回 JSON 形式的 `SyncState`。
///
/// # Safety
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_load_app_sync_state() -> *mut c_char {
    match with_app_service(|svc| {
        let state = svc.load_app_sync_state().map_err(|e| format!("{}", e))?;
        Ok(state)
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("SYNC_STATE_ERROR", &e),
    }
}

/// 保存 App target 同步状态。`state_json` 为 JSON 形式的 `SyncState`。
///
/// # Safety
/// `state_json` must be a valid null-terminated UTF-8 C string containing valid JSON.
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_save_app_sync_state(state_json: *const c_char) -> *mut c_char {
    let json_str = match c_str_to_rust(state_json) {
        Ok(s) => s,
        Err(e) => {
            return err_json(
                "INVALID_ARGUMENT",
                &format!("Invalid state_json: error {}", e),
            )
        }
    };
    match with_app_service(|svc| {
        let state: crate::api::SyncStateDto =
            serde_json::from_str(&json_str).map_err(|e| format!("JSON parse error: {}", e))?;
        svc.save_app_sync_state(state)
            .map_err(|e| format!("{}", e))?;
        Ok(true)
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("SYNC_STATE_ERROR", &e),
    }
}

/// 加载全量同步持久状态（`<app_data_root>/app-meta/sync/full_state.local.json`）。
///
/// 与 per-target `state.local.json` 分层：这里只返回"最近一次全量同步事务"的
/// 总体结果。Core 尚未写入任何结果时 `data` 为 `null` —— 这是"从未成功同步"，
/// 不是查询失败，平台端不得把两者混为一谈。
///
/// # Safety
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_load_full_sync_state() -> *mut c_char {
    match with_app_service(|svc| {
        let state = svc.load_full_sync_state().map_err(|e| format!("{}", e))?;
        Ok(state)
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("SYNC_STATE_ERROR", &e),
    }
}

/// 是否还有尚未随远端提交确认的本地业务变更（Issue #1065）。
///
/// 只读 mutation 账本，不触网、不扫描磁盘：平台端用它把"空闲只做轻量探测"
/// 与"有待上传，需要先保存再发布"区分开。读不到时按 `true` 返回，避免把
/// 未知当成没有变更。
///
/// # Safety
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_sync_has_pending_mutations() -> *mut c_char {
    match with_app_service(|svc| Ok(svc.sync_has_pending_mutations())) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("SYNC_STATE_ERROR", &e),
    }
}

/// 加载最近一次完整同步报告（失败组、路径、阶段和脱敏后的类型化原因）。
///
/// Core 尚未持久化报告时 `data` 为 `null`，不是查询失败。
///
/// # Safety
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_load_latest_full_sync_report() -> *mut c_char {
    match with_app_service(|svc| {
        let report = svc
            .load_latest_full_sync_report()
            .map_err(|e| format!("{}", e))?;
        Ok(report)
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("SYNC_STATE_ERROR", &e),
    }
}

/// 列出 App target + 所有 Project target 的未解决冲突摘要。
///
/// 只返回 `AllSyncConflictEntryDto` 摘要（不含正文/快照），让平台端展示冲突
/// 总览；单条内容用 `writer_core_load_sync_conflict_preview` 获取。
///
/// # Safety
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_list_all_sync_conflicts() -> *mut c_char {
    match with_app_service(|svc| {
        let entries = svc
            .list_all_sync_conflicts()
            .map_err(|e| format!("{}", e))?;
        Ok(entries)
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("SYNC_CONFLICT", &e),
    }
}

/// 提交单个附近设备对象；Core 完成版本判断、冲突保存及 live 落盘。
///
/// # Safety
/// `request_json` 必须指向以 NUL 结尾的 UTF-8 字符串；返回字符串由调用方释放。
#[no_mangle]
pub unsafe extern "C" fn writer_core_commit_peer_object_json(
    request_json: *const c_char,
) -> *mut c_char {
    let raw = match required_c_str_arg(request_json, "request_json") {
        Ok(s) => s,
        Err(e) => return err_json("INVALID_ARGUMENT", &e),
    };
    let request: crate::sync::peer::PeerCommitRequest = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => return err_json("INVALID_ARGUMENT", &e.to_string()),
    };
    match with_app_service(|svc| svc.commit_peer_object(&request).map_err(|e| e.to_string())) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("PEER_COMMIT", &e),
    }
}

/// ACK 后更新附近设备共同基线。不会修改 Git 同步的 `known_files`。
///
/// # Safety
/// `request_json` 必须指向以 NUL 结尾的 UTF-8 字符串；返回字符串由调用方释放。
#[no_mangle]
pub unsafe extern "C" fn writer_core_confirm_peer_agreement_json(
    request_json: *const c_char,
) -> *mut c_char {
    let raw = match required_c_str_arg(request_json, "request_json") {
        Ok(s) => s,
        Err(e) => return err_json("INVALID_ARGUMENT", &e),
    };
    let request: crate::sync::peer::PeerAgreementRequest = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => return err_json("INVALID_ARGUMENT", &e.to_string()),
    };
    match with_app_service(|svc| {
        svc.confirm_peer_agreement(&request)
            .map_err(|e| e.to_string())?;
        Ok(true)
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("PEER_AGREEMENT", &e),
    }
}

/// 读取必填的 UTF-8 C 字符串参数；null 或空串都视为缺失。
fn required_c_str_arg(value: *const c_char, name: &str) -> Result<String, String> {
    match c_str_to_rust(value) {
        Ok(s) if !s.is_empty() => Ok(s),
        Ok(_) => Err(format!("{name} must not be empty")),
        Err(code) => Err(format!("Invalid {name}: error {code}")),
    }
}

/// 读取可选的 UTF-8 C 字符串参数；null 或空串都映射为 `None`。
///
/// App target 的冲突不属于任何作品，平台端传 null / "" 均可。
fn optional_c_str_arg(value: *const c_char, name: &str) -> Result<Option<String>, String> {
    if value.is_null() {
        return Ok(None);
    }
    match c_str_to_rust(value) {
        Ok(s) if s.is_empty() => Ok(None),
        Ok(s) => Ok(Some(s)),
        Err(code) => Err(format!("Invalid {name}: error {code}")),
    }
}

/// 加载一条冲突的本地/远端内容预览。
///
/// `target_kind` 为 `"app"` / `"project"`；`project_id` 允许 null 或空串。
/// `remote_deleted == true` 时 `remote_content` 为 `None`，不伪造空字符串。
///
/// # Safety
/// All string arguments must be valid null-terminated UTF-8 C strings.
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_load_sync_conflict_preview(
    target_kind: *const c_char,
    project_id: *const c_char,
    path: *const c_char,
) -> *mut c_char {
    let target_kind_str = match required_c_str_arg(target_kind, "target_kind") {
        Ok(s) => s,
        Err(e) => return err_json("INVALID_ARGUMENT", &e),
    };
    let project_id_str = match optional_c_str_arg(project_id, "project_id") {
        Ok(v) => v,
        Err(e) => return err_json("INVALID_ARGUMENT", &e),
    };
    let path_str = match required_c_str_arg(path, "path") {
        Ok(s) => s,
        Err(e) => return err_json("INVALID_ARGUMENT", &e),
    };
    match with_app_service(|svc| {
        svc.load_sync_conflict_preview(target_kind_str, project_id_str, path_str)
            .map_err(|e| format!("{}", e))
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("SYNC_CONFLICT", &e),
    }
}

/// 冲突解决动作 — `decision` 字符串到现有 Core API 的映射。
///
/// FFI 只做映射，不实现合并策略：三种动作分别转发到
/// `WriterAppService::resolve_conflict_keep_local / _take_remote / _mark_merged`。
enum SyncConflictDecision {
    KeepLocal,
    TakeRemote,
    MarkMerged,
}

/// 按用户决定解决一条同步冲突。
///
/// `decision` 只接受 `"keep_local"` / `"take_remote"` / `"mark_merged"`；
/// `target_kind == "project"` 时 `project_id` 必填。返回值透传 Core：
/// `take_remote` 的 `false` 表示仅排队 pending（未立即替换 live 正文），
/// 平台端据此决定是否重载编辑器。
///
/// # Safety
/// All string arguments must be valid null-terminated UTF-8 C strings.
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_resolve_sync_conflict(
    target_kind: *const c_char,
    project_id: *const c_char,
    path: *const c_char,
    decision: *const c_char,
) -> *mut c_char {
    let target_kind_str = match required_c_str_arg(target_kind, "target_kind") {
        Ok(s) => s,
        Err(e) => return err_json("INVALID_ARGUMENT", &e),
    };
    let project_id_str = match optional_c_str_arg(project_id, "project_id") {
        Ok(v) => v,
        Err(e) => return err_json("INVALID_ARGUMENT", &e),
    };
    let path_str = match required_c_str_arg(path, "path") {
        Ok(s) => s,
        Err(e) => return err_json("INVALID_ARGUMENT", &e),
    };
    let decision_str = match required_c_str_arg(decision, "decision") {
        Ok(s) => s,
        Err(e) => return err_json("INVALID_ARGUMENT", &e),
    };
    if target_kind_str == "project" && project_id_str.is_none() {
        return err_json(
            "INVALID_ARGUMENT",
            "project_id is required for target_kind \"project\"",
        );
    }
    // 鸿蒙面板的章节合并决议复用同一个字符串参数（不改变 C ABI）。
    if decision_str.starts_with('{') {
        #[derive(serde::Deserialize)]
        #[serde(tag = "kind")]
        enum MergeDecision {
            #[serde(rename = "merge_chapter")]
            Chapter {
                #[serde(rename = "mergeToken")]
                merge_token: String,
                content: String,
            },
        }
        let (
            Ok(MergeDecision::Chapter {
                merge_token,
                content,
            }),
            "project",
            Some(project_id),
        ) = (
            serde_json::from_str(&decision_str),
            target_kind_str.as_str(),
            project_id_str.as_deref(),
        )
        else {
            return err_json("INVALID_ARGUMENT", "invalid chapter merge decision");
        };
        return match with_app_service(|svc| {
            Ok(svc.merge_sync_chapter_conflict(project_id, &path_str, &merge_token, &content))
        }) {
            Ok(Ok(applied)) => ok_json(applied),
            Ok(Err(e)) => err_json(e.code(), "could not save chapter merge"),
            Err(e) => err_json("SYNC_CONFLICT", &e),
        };
    }
    let decision_kind = match decision_str.as_str() {
        "keep_local" => SyncConflictDecision::KeepLocal,
        "take_remote" => SyncConflictDecision::TakeRemote,
        "mark_merged" => SyncConflictDecision::MarkMerged,
        _ => return err_json("INVALID_ARGUMENT", "invalid conflict decision"),
    };
    match with_app_service(|svc| {
        Ok(match decision_kind {
            SyncConflictDecision::KeepLocal => {
                svc.resolve_conflict_keep_local(target_kind_str, project_id_str, path_str)
            }
            SyncConflictDecision::TakeRemote => {
                svc.resolve_conflict_take_remote(target_kind_str, project_id_str, path_str)
            }
            SyncConflictDecision::MarkMerged => {
                svc.resolve_conflict_mark_merged(target_kind_str, project_id_str, path_str)
            }
        })
    }) {
        Ok(Ok(data)) => ok_json(data),
        // Keep the Core category; internal detail belongs in the Core diagnostics.
        Ok(Err(error)) => err_json(error.code(), "could not resolve sync conflict"),
        Err(_) => err_json("NOT_INITIALIZED", "app service not initialized"),
    }
}

/// # Safety
/// `platform` and `device_class` must be valid null-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn writer_core_load_device_info() -> *mut c_char {
    match with_app_service(|svc| {
        let info = svc.load_device_info().map_err(|e| format!("{}", e))?;
        Ok(info)
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("DEVICE_INFO_ERROR", &e),
    }
}

/// # Safety
/// `device_info_json` must be a valid null-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn writer_core_save_device_info(
    device_info_json: *const c_char,
) -> *mut c_char {
    let json_str = match c_str_to_rust(device_info_json) {
        Ok(s) => s,
        Err(e) => {
            return err_json(
                "INVALID_ARGUMENT",
                &format!("Invalid device_info_json: error {}", e),
            )
        }
    };
    match with_app_service(|svc| {
        patch_dto(
            || svc.load_device_info().map_err(|e| format!("{e}")),
            |next| {
                svc.save_device_info_raw(&next)
                    .map(|()| true)
                    .map_err(|e| format!("{e}"))
            },
            &json_str,
        )
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("DEVICE_INFO_ERROR", &e),
    }
}

/// # Safety
/// `platform` and `device_class` must be valid null-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn writer_core_ensure_device_info(
    platform: *const c_char,
    device_class: *const c_char,
) -> *mut c_char {
    let platform_str = match c_str_to_rust(platform) {
        Ok(s) => {
            if s.len() > 64
                || !s
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return err_json("INVALID_ARGUMENT", "Invalid platform format");
            }
            s
        }
        Err(e) => {
            return err_json(
                "INVALID_ARGUMENT",
                &format!("Invalid platform: error {}", e),
            )
        }
    };
    let device_class_str = match c_str_to_rust(device_class) {
        Ok(s) => {
            if s.len() > 64
                || !s
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return err_json("INVALID_ARGUMENT", "Invalid device_class format");
            }
            s
        }
        Err(e) => {
            return err_json(
                "INVALID_ARGUMENT",
                &format!("Invalid device_class: error {}", e),
            )
        }
    };
    match with_app_service(|svc| {
        svc.ensure_device_info(platform_str, device_class_str)
            .map_err(|e| format!("{}", e))?;
        let info = svc.load_device_info().map_err(|e| format!("{}", e))?;
        Ok(info)
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("DEVICE_INFO_ERROR", &e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{ProviderSecretsDto, SyncSecretsDto};

    #[test]
    fn harmony_profile_uses_saved_credentials_not_the_legacy_override() {
        let dir = tempfile::TempDir::new().unwrap();
        let svc = WriterAppService::new(
            dir.path().to_string_lossy().to_string(),
            dir.path().join("projects").to_string_lossy().to_string(),
        );
        let mut config = svc.load_sync_config().unwrap();
        config.provider_config = Some(ProviderConfigDto::GitHttps {
            remote_url: "https://forge.example.test/workspace.git".into(),
            branch: "main".into(),
            username: String::new(),
        });
        svc.save_sync_profile(config.clone(), Some("saved-test-credential".into()))
            .unwrap();
        let legacy_override = SyncSecretsDto {
            provider_secrets: Some(ProviderSecretsDto::GitHttps {
                secret: "legacy-test-override".into(),
            }),
        };
        svc.set_sync_secrets_override(legacy_override.clone())
            .unwrap();

        let first = svc.load_sync_run_profile().unwrap();
        svc.save_sync_profile(config.clone(), Some(String::new()))
            .unwrap();
        let (first_config, first_secrets) = first.into_settings();
        assert_eq!(first_config.provider_config, config.provider_config);
        assert_eq!(
            first_secrets.provider_secrets,
            Some(ProviderSecretsDto::GitHttps {
                secret: "saved-test-credential".into()
            })
        );
        let (_, cleared_secrets) = svc.load_sync_run_profile().unwrap().into_settings();
        assert!(cleared_secrets.provider_secrets.is_none());
        assert_eq!(svc.load_sync_secrets().unwrap(), legacy_override);
    }
}

#[cfg(test)]
mod progress_tests {
    use super::*;
    use std::ffi::{CStr, CString};

    fn read_progress() -> serde_json::Value {
        let ptr = writer_core_sync_phase_progress();
        // The FFI above returns a valid owned CString on every path.
        let json = unsafe {
            let result = serde_json::from_slice(CStr::from_ptr(ptr).to_bytes()).unwrap();
            drop(CString::from_raw(ptr));
            result
        };
        json
    }

    #[test]
    fn harmony_progress_observes_one_run_without_exposing_identifiers() {
        assert_eq!(read_progress()["data"]["phase"], serde_json::Value::Null);
        let sink = SyncProgressSink::new_for_operation_with_trigger(0, "private-id", "manual");
        let guard = ActiveSyncProgress::observe(sink.clone());
        sink.set_global_phase("provider_init");
        assert_eq!(read_progress()["data"]["phase"], "provider_init");
        let duplicate = ActiveSyncProgress::observe(SyncProgressSink::default());
        drop(duplicate);

        sink.update_target_start("private/path", Some("private-project"), "transfer", 1, 3);
        assert_eq!(
            read_progress()["data"],
            serde_json::json!({
                "phase": "transfer", "finished_targets": 1, "total_targets": 3
            })
        );
        drop(guard);
        assert_eq!(read_progress()["data"]["phase"], serde_json::Value::Null);
    }
}
