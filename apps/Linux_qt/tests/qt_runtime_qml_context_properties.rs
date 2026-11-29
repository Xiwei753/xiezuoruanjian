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
use sujian_linux_qt::backend::{context_methods_present, context_surface_problems, BackendRuntime};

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
        assert!(
            backend.settings_backend_variant_is_settings_backend(),
            "settingsBackend 注入用的 QVariant 没能还原成 SettingsBackend QObject"
        );
        assert!(
            backend.workspace_backend_variant_is_workspace_backend(),
            "workspaceBackend 注入用的 QVariant 没能还原成 WorkspaceBackend QObject"
        );
        assert!(
            backend.theme_controller_variant_is_theme_controller(),
            "themeController 注入用的 QVariant 没能还原成 LinuxThemeController QObject"
        );

        // 桥接方法必须真的进 QMetaObject：只在 impl 里实现、漏写进 bridge 的
        // `extern "RustQt"` 时 Rust 编译照样通过，QML 调用才会在运行期报
        // “is not a function”。这里抽查每个已迁移域的 QML 入口。
        let expected: [(&str, *const std::ffi::c_void, &[&str]); 8] = [
            (
                "searchBackend",
                backend.search_backend_ptr(),
                &["search"],
            ),
            (
                "agentCliBackend",
                backend.agent_cli_backend_ptr(),
                &[
                    "refresh_inventory",
                    "select_agent",
                    "add_custom_executable",
                    "open_terminal",
                    "open_agent_docs",
                    "open_agent_login",
                ],
            ),
            (
                "projectBackend",
                backend.project_backend_ptr(),
                &["select_chapter", "get_app_state", "create_project", "reorder_volumes"],
            ),
            (
                "annotationBackend",
                backend.annotation_backend_ptr(),
                &[
                    "list_tags_json",
                    "request_chapter_annotations",
                    "queue_annotation_edits",
                    "begin_annotation_document_session",
                ],
            ),
            (
                "starmapBackend",
                backend.starmap_backend_ptr(),
                &[
                    "request_starmap_preview",
                    "finalize_starmap_preview",
                    "invalidate_starmap_preview",
                    "create_starmap_node",
                    "sync_starmap_scene",
                ],
            ),
            (
                "workspaceBackend",
                backend.workspace_backend_ptr(),
                &[
                    "open_existing_workspace",
                    "create_new_workspace",
                    "get_last_navigation_state",
                    "save_chapter_view_state",
                    "close_workspace",
                ],
            ),
            (
                "settingsBackend",
                backend.settings_backend_ptr(),
                &[
                    "load_local_settings",
                    "save_local_settings",
                    "desktop_layout_json",
                    "set_desktop_pane_width",
                    "list_builtin_themes_json",
                ],
            ),
            (
                "themeController",
                backend.theme_controller_ptr(),
                &[
                    "reload",
                    "reload_from_backend_if_changed",
                    "set_appearance_mode",
                    "set_selected_builtin_theme_id",
                    "set_system_is_dark",
                ],
            ),
        ];
        for (object_name, ptr, methods) in expected {
            let missing = context_methods_present(ptr, methods);
            assert!(
                missing.is_empty(),
                "{object_name} 的 QMetaObject 缺少 Q_INVOKABLE: {missing:?}"
            );
        }

        // Issue #1072 评论 E14：QML 不只用方法，属性绑定和 Connections 同样依赖
        // QMetaObject 里真实存在的 Q_PROPERTY / 信号。属性和信号名写错时编译
        // 一样通过，只有 QML 里静默失效，这里按 QMetaObject 逐个点名。
        let surface: [(&str, *const std::ffi::c_void, &[&str], &[&str]); 4] = [
            (
                "agentCliBackend",
                backend.agent_cli_backend_ptr(),
                &[
                    "inventory_json",
                    "scanning",
                    "selected_agent_id",
                    "selected_launch_path",
                    "last_error",
                ],
                &[
                    "inventory_changed()",
                    "scanning_changed()",
                    "selected_agent_changed()",
                    "last_error_changed()",
                ],
            ),
            (
                "workspaceBackend",
                backend.workspace_backend_ptr(),
                &[
                    "workspace_path",
                    "has_workspace",
                    "workspace_generation_value",
                ],
                &[
                    "workspace_opened()",
                    "workspace_content_changed()",
                    "workspace_state_changed()",
                ],
            ),
            (
                "settingsBackend",
                backend.settings_backend_ptr(),
                &["setting_font_size", "setting_line_spacing", "ai_available"],
                &[
                    "settings_changed()",
                    "theme_data_changed()",
                    "save_requested()",
                    "ai_enabled_changed()",
                    "ai_available_changed()",
                ],
            ),
            (
                "themeController",
                backend.theme_controller_ptr(),
                &[
                    "theme_state_json",
                    "resolved_scheme_json",
                    "is_dark",
                    "color_source",
                    "selected_builtin_theme_id",
                    "appearance_mode",
                    "system_is_dark",
                ],
                &["scheme_changed()"],
            ),
        ];
        for (object_name, ptr, properties, signals) in surface {
            let missing = context_surface_problems(ptr, &[], properties, signals);
            assert!(
                missing.is_empty(),
                "{object_name} 的 QMetaObject 缺少属性/信号: {missing:?}"
            );
        }
    });
}
