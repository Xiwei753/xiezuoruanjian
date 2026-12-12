#![allow(clippy::doc_lazy_continuation)]
#![allow(dead_code)] // 集成测试常量按用例裁剪后可能未用。
#![allow(clippy::unwrap_used, clippy::expect_used)] // 集成测试夹具。
//! Issue #948: Qt 的当前同步与 Core 持久历史分开。
//!
//! 此处只核对 CXX-Qt 属性/信号、同步入口和诊断导出的接线。
//! 结果优先级、报告是否属于本轮、缺报告及失败文案的行为由 QtTest 覆盖。

use std::path::PathBuf;

const BACKEND: &str = "src/backend/sync_backend.rs";
const SETTINGS: &str = "src/backend/settings_backend.rs";
const SYNC_PAGE: &str = "qml/SyncPage.qml";

fn read_src(rel: &str) -> String {
    let root = PathBuf::from(
        std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR must be set by cargo"),
    );
    std::fs::read_to_string(root.join(rel)).unwrap_or_else(|err| panic!("{rel}: {err}"))
}

fn section<'a>(src: &'a str, start: &str, next: &str) -> &'a str {
    let (_, body) = src
        .split_once(start)
        .unwrap_or_else(|| panic!("找不到 {start}"));
    body.split_once(next)
        .unwrap_or_else(|| panic!("找不到 {next}"))
        .0
}

#[test]
fn history_properties_are_readonly_and_notify_qml() {
    let src = read_src(BACKEND);
    for name in ["last_sync_report", "last_full_sync_state"] {
        let property = src
            .lines()
            .find(|line| {
                line.trim_start()
                    .starts_with(&format!("#[qproperty(QString, {name},"))
            })
            .unwrap_or_else(|| panic!("缺少 QML 历史属性 {name}"));
        assert!(property.contains(&format!("READ = {name}")), "{property}");
        assert!(
            property.contains("NOTIFY = sync_status_changed"),
            "{property}"
        );
        assert!(!property.contains("WRITE"), "持久历史必须只读：{property}");

        let getter = section(&src, &format!("fn {name}(&self) -> QString {{"), "\n    }");
        assert!(
            getter.contains(&format!("with_app(|app| app.{name}_json())")),
            "{getter}"
        );
        let qobject_getter = section(
            &src,
            &format!("fn {name}(&self) -> qobject::QString {{"),
            "\n    }",
        );
        assert!(
            qobject_getter.contains(&format!("self.rust().{name}()")),
            "{qobject_getter}"
        );
    }
}

#[test]
fn history_getters_read_core_facts() {
    let src = read_src(BACKEND);
    let state = section(&src, "fn last_full_sync_state_json(&self)", "\n    }");
    assert!(state.contains("api.load_full_sync_state()"), "{state}");
    assert!(state.contains("serde_json::to_string(&state)"), "{state}");
    assert!(
        state.contains("Ok(None) | Err(_) => QString::from(\"\")"),
        "{state}"
    );
    assert!(!state.contains("load_app_sync_state"), "{state}");

    let report = section(&src, "fn last_sync_report_json(&self)", "\n    }");
    assert!(
        report.contains("api.load_full_sync_report_for_latest_state()"),
        "{report}"
    );
    assert!(
        report.contains("serde_json::to_string(&report)"),
        "{report}"
    );
}

#[test]
fn completion_delivers_history_refresh_and_logs_report_gap() {
    let src = read_src(BACKEND);
    let handle = section(&src, "fn handle_outcome(", "\n    }");
    assert!(
        handle.contains("self.sync_status_changed_pending.set(true)"),
        "{handle}"
    );
    assert!(
        handle.contains("self.log_full_sync_report_gap("),
        "{handle}"
    );

    let callback = section(
        &src,
        "fn outcome(&self, outcome: SyncTaskOutcome)",
        "\n    }",
    );
    let after_outcome = callback
        .split_once(".handle_outcome(outcome)")
        .expect("终态必须回投到 Qt 对象")
        .1;
    assert!(after_outcome.contains(".flush_pending()"), "{callback}");

    let flush = section(&src, "fn flush_pending(", "\n    }");
    assert!(
        flush.contains("sync_status_changed_pending.replace(false)"),
        "{flush}"
    );
    assert!(flush.contains(".sync_status_changed()"), "{flush}");

    let log = section(&src, "fn log_full_sync_report_gap(", "\n    }");
    assert!(log.contains("full_sync_report_missing_after_sync"), "{log}");
    assert!(
        log.contains("api.load_full_sync_report_for_latest_state()"),
        "{log}"
    );
    assert!(log.contains(".map(mask_sync_error)"), "{log}");
    for field in [
        "operation_id=",
        "status=",
        "phase=",
        "failed_targets=",
        "raw_error=",
    ] {
        assert!(log.contains(field), "报告缺失日志必须包含 {field}");
    }
}

#[test]
fn sync_page_refresh_reads_the_qobject_history() {
    let src = read_src(SYNC_PAGE);
    let refresh = section(&src, "function refreshLocalSyncState()", "\n    }");
    for name in ["last_full_sync_state", "last_sync_report"] {
        assert!(
            refresh.contains(&format!("root.syncBackendRef.{name}")),
            "{refresh}"
        );
    }
    assert!(refresh.contains("root.updateSyncResultText()"), "{refresh}");
    assert!(!src.contains("full_sync_state.json") && !src.contains("last_sync_report.json"));
}

#[test]
fn sync_and_diagnostics_actions_record_distinct_operation_keys() {
    let src = read_src(SYNC_PAGE);
    let sync = section(&src, "text: qsTr(\"执行同步\")", "\n        }");
    assert!(
        sync.contains("window.requestManualSync(\"settings\")"),
        "{sync}"
    );
    assert!(sync.contains("root.activeOperationId = opId"), "{sync}");
    assert!(
        sync.contains("root.activeOperationKind = opId ? \"sync\" : \"\""),
        "{sync}"
    );

    let diagnose = section(&src, "text: qsTr(\"运行诊断\")", "\n        }");
    assert!(
        diagnose.contains("root.syncBackendRef.perform_sync_diagnostics()"),
        "{diagnose}"
    );
    assert!(
        diagnose.contains("root.activeOperationId = opId"),
        "{diagnose}"
    );
    assert!(
        diagnose.contains("root.activeOperationKind = \"diagnose\""),
        "{diagnose}"
    );

    let backend = read_src(BACKEND);
    let diagnose = section(
        &backend,
        "pub(crate) fn perform_sync_diagnostics(",
        "\n    }",
    );
    assert!(
        diagnose.contains("operation_kind: \"diagnose\""),
        "{diagnose}"
    );
}

#[test]
fn diagnostic_export_preserves_raw_core_history() {
    let src = read_src(SETTINGS);
    let attachments = section(
        &src,
        "fn build_export_attachments(",
        "\nfn device_info_json(",
    );
    for (getter, filename) in [
        ("api.load_full_sync_state()", "full_sync_state.json"),
        (
            "api.load_latest_full_sync_report()",
            "last_sync_report.json",
        ),
    ] {
        assert!(
            attachments.contains(getter),
            "诊断导出缺少 Core 原始记录：{getter}"
        );
        assert!(
            attachments.contains(&format!("relative_path: \"{filename}\"")),
            "诊断导出缺少附件：{filename}"
        );
    }
}
