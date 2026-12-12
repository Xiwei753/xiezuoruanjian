//! 同步预检事件与失败诊断。

use super::*;

pub(crate) fn record_sync_preflight_event(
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

pub(crate) fn perform_full_sync_with_preflight_diagnostics(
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

