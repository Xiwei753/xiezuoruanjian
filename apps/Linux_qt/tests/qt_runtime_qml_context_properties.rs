#![allow(clippy::doc_lazy_continuation)]
#![allow(dead_code)] // 集成测试常量按用例裁剪后可能未用。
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
        assert!(
            backend.agent_runtime_backend_variant_is_agent_runtime_backend(),
            "agentRuntimeBackend 注入用的 QVariant 没能还原成 AgentRuntimeBackend QObject"
        );
        assert!(
            backend.app_backend_object_variant_is_app_backend_object(),
            "appBackend 注入用的 QVariant 没能还原成 AppBackendObject QObject"
        );
        assert!(
            backend.editor_backend_variant_is_editor_backend(),
            "editorBackend 注入用的 QVariant 没能还原成 EditorBackend QObject"
        );
        assert!(
            backend.sync_backend_variant_is_sync_backend(),
            "syncBackend 注入用的 QVariant 没能还原成 SyncBackend QObject"
        );

        // 桥接方法必须真的进 QMetaObject：只在 impl 里实现、漏写进 bridge 的
        // `extern "RustQt"` 时 Rust 编译照样通过，QML 调用才会在运行期报
        // “is not a function”。这里抽查每个已迁移域的 QML 入口。
        let expected: [(&str, *const std::ffi::c_void, &[&str]); 10] = [
            ("searchBackend", backend.search_backend_ptr(), &["search"]),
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
                &[
                    "select_chapter",
                    "get_app_state",
                    "create_project",
                    "reorder_volumes",
                ],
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
                "appBackend",
                backend.app_backend_object_ptr(),
                &[
                    "query_system_color_scheme",
                    "copy_text_to_clipboard",
                    "available_screen_geometry_json",
                    "debug_module_enabled_qml",
                    "log_qml",
                ],
            ),
            (
                "editorBackend",
                backend.editor_backend_ptr(),
                &[
                    "open_chapter",
                    "save_chapter_versioned",
                    "enqueue_chapter_save_versioned",
                    "format_plain_text",
                    "request_correction_chapter",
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
        let surface: [(&str, *const std::ffi::c_void, &[&str], &[&str]); 8] = [
            ("searchBackend", backend.search_backend_ptr(), &[], &[]),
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
            (
                "appBackend",
                backend.app_backend_object_ptr(),
                &["system_color_scheme", "debug_qml_enabled"],
                &["system_color_scheme_changed()"],
            ),
            (
                "editorBackend",
                backend.editor_backend_ptr(),
                &["save_status", "word_count", "error_message"],
                &[
                    "save_status_changed()",
                    "word_count_changed()",
                    "error_occurred()",
                    "clear_editor()",
                    "writing_stats_dashboard_ready(unsigned int,QString)",
                    "correction_edits_applied(unsigned int,QString,QString,qulonglong,bool,QString)",
                ],
            ),
            (
                "syncBackend",
                backend.sync_backend_ptr(),
                &[
                    "sync_enabled",
                    "sync_remote_url",
                    "has_sync_token",
                    "sync_status",
                    "sync_operation_state",
                    "sync_conflict_count",
                ],
                &[
                    "sync_config_changed()",
                    "sync_action_completed()",
                    "sync_status_changed()",
                    "sync_content_applied()",
                    "sync_conflicts_changed()",
                ],
            ),
        ];
        for (object_name, ptr, properties, signals) in surface {
            let missing = context_surface_problems(ptr, &[], properties, signals);
            assert!(
                missing.is_empty(),
                "{object_name} 的 QMetaObject 缺少属性/信号: {missing:?}"
            );
        }

        // E14 后半段：QMetaObject 只证明成员存在；这里再让真实 QQmlEngine
        // 按注入名解析 QML 里实际用到的成员。
        check_real_qml_engine(&backend);
    });
}

/// QML 里 `<ref>.<member>` 的真实调用面（去注释后按前缀扫描）。
fn collect_members(qml_root: &std::path::Path, ref_name: &str) -> Vec<String> {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "qml") {
                out.push(path);
            }
        }
    }

    fn strip_comments(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '/' && chars.peek() == Some(&'/') {
                for next in chars.by_ref() {
                    if next == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            } else if ch == '/' && chars.peek() == Some(&'*') {
                chars.next();
                let mut previous = '\0';
                for next in chars.by_ref() {
                    if previous == '*' && next == '/' {
                        break;
                    }
                    previous = next;
                }
            } else {
                out.push(ch);
            }
        }
        out
    }

    let mut files = Vec::new();
    walk(qml_root, &mut files);
    let pattern = format!("{ref_name}.");
    let mut members = std::collections::BTreeSet::new();
    for file in files {
        let Ok(raw) = std::fs::read_to_string(&file) else {
            continue;
        };
        let text = strip_comments(&raw);
        let mut rest = text.as_str();
        while let Some(position) = rest.find(&pattern) {
            let after = &rest[position + pattern.len()..];
            let name: String = after
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                .collect();
            if !name.is_empty() && !name.starts_with("on") {
                members.insert(name);
            }
            rest = after;
        }
    }
    members.into_iter().collect()
}

/// 在真实 `QQmlEngine` 里按上下文名建组件，逐个读取 QML 真的用到的成员。
///
/// Issue #1072 E14：`QMetaObject::indexOfProperty` 只能证明成员在 metaobject
/// 里；注入名写错、属性名与 QML 用名不一致、方法没进 bridge 时，只有真的
/// 让 QML 引擎解析才会暴露。
///
/// 与注入检查共用同一个 Qt 线程闭包：一个进程里只能有一个 QQmlEngine
/// 生命周期，两个 `#[test]` 并行跑会在 QGuiApplication 上撞车（SIGABRT）。
fn check_real_qml_engine(backend: &BackendRuntime) {
    use sujian_linux_qt::backend::qml_surface_problems;

    // 反向验证：名字解析必须真的落到 QObject 上——成员不存在时 `missing`
    // 必须非空，否则下面的循环即使 QML 完全解析不到成员也会“通过”。
    let probe = qml_surface_problems(
        backend.settings_backend_ptr(),
        "settingsBackend",
        "import QtQuick 2.15\nItem { property string missing: (settingsBackend.definitely_missing_member === undefined) ? \"definitely_missing_member\" : \"\" }",
    );
    assert!(
        !probe.is_empty(),
        "不存在的成员必须被真实引擎报出来，QML 守卫在空转"
    );

    {
        let backend = backend;
        let qml_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("qml");
        let surfaces: [(&str, &str, *const std::ffi::c_void); 14] = [
            (
                "searchBackend",
                "searchBackend",
                backend.search_backend_ptr(),
            ),
            (
                "agentCliBackend",
                "agentCliBackend",
                backend.agent_cli_backend_ptr(),
            ),
            (
                "projectBackend",
                "projectBackend",
                backend.project_backend_ptr(),
            ),
            (
                "annotationBackend",
                "annotationBackend",
                backend.annotation_backend_ptr(),
            ),
            (
                "starmapBackend",
                "starmapBackend",
                backend.starmap_backend_ptr(),
            ),
            (
                "settingsBackend",
                "settingsBackend",
                backend.settings_backend_ptr(),
            ),
            (
                "workspaceBackend",
                "workspaceBackend",
                backend.workspace_backend_ptr(),
            ),
            (
                "themeController",
                "themeController",
                backend.theme_controller_ptr(),
            ),
            (
                "agentRuntimeBackend",
                "agentRuntimeBackend",
                backend.agent_runtime_backend_ptr(),
            ),
            ("syncBackend", "syncBackend", backend.sync_backend_ptr()),
            (
                "projectBackend",
                "projectBackendRef",
                backend.project_backend_ptr(),
            ),
            (
                "starmapGlobalLibraryModel",
                "globalLibraryModelRef",
                backend.starmap_global_library_model_ptr(),
            ),
            (
                "starmapProjectLibraryModel",
                "projectLibraryModelRef",
                backend.starmap_project_library_model_ptr(),
            ),
            (
                "starmapTreeBackend",
                "starmapTreeModel",
                backend.starmap_tree_backend_ptr(),
            ),
        ];
        for (context_name, ref_name, pointer) in surfaces {
            let mut members = collect_members(&qml_root, ref_name);
            for member in collect_members(&qml_root, &format!("{ref_name}Ref")) {
                members.push(member);
            }
            members.sort();
            members.dedup();
            if members.is_empty() {
                continue;
            }
            let checks = members
                .iter()
                .map(|name| format!("({context_name}.{name} === undefined) ? \"{name}\" : \"\""))
                .collect::<Vec<_>>()
                .join(", ");
            let qml = format!(
                "import QtQuick 2.15\nItem {{ property string missing: [{checks}].filter(function (s) {{ return s.length > 0; }}).join(\",\") }}"
            );
            let problems = qml_surface_problems(pointer, context_name, &qml);
            assert!(
                problems.is_empty(),
                "{context_name} 在真实 QML 引擎里报错（成员 {} 个）: {problems:#?}",
                members.len()
            );
        }
    }
}
