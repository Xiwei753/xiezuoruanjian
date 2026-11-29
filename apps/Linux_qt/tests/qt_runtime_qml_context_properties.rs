//! Issue #1072 — CXX-Qt 迁移后的后端注入 QML 时必须仍是 QObject。
//!
//! 编译通过只证明 Rust↔C++ 绑定一致；`QVariant::fromValue(QObject*)` 写错
//! （或指针生命周期没接上）时程序照样编译，QML 却只拿到 null。本测试构造
//! 真实 `BackendRuntime` 与 `QmlEngine`：
//! - `register_context_properties` 走完整注入路径（cpp! 闭包 + QVariant）；
//! - 注入用的 QVariant 反查回 QObject 后，类名必须仍是 SearchBackend /
//!   AgentCliBackend，而不是空指针或别的类型。

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/qt_runtime.rs"]
mod qt_runtime;

use qt_runtime::run_on_qt_thread;
use sujian_linux_qt::backend::BackendRuntime;

#[test]
fn cxx_qt_backends_stay_qobjects_after_context_property_injection() {
    run_on_qt_thread(|| {
        let mut engine = qmetaobject::QmlEngine::new();
        let backend = BackendRuntime::new();
        backend.register_context_properties(&mut engine);

        assert!(
            backend.search_backend_variant_is_search_backend(),
            "searchBackend 注入用的 QVariant 没能还原成 SearchBackend QObject"
        );
        assert!(
            backend.agent_cli_backend_variant_is_agent_cli_backend(),
            "agentCliBackend 注入用的 QVariant 没能还原成 AgentCliBackend QObject"
        );
        assert!(
            backend.project_backend_variant_is_project_backend(),
            "projectBackend 注入用的 QVariant 没能还原成 ProjectBackend QObject"
        );
        assert!(
            backend.annotation_backend_variant_is_annotation_backend(),
            "annotationBackend 注入用的 QVariant 没能还原成 AnnotationBackend QObject"
        );
        assert!(
            backend.starmap_backend_variant_is_starmap_backend(),
            "starmapBackend 注入用的 QVariant 没能还原成 StarMapBackend QObject"
        );
    });
}
