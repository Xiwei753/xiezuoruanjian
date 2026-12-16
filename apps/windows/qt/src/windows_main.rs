//! Windows Qt 客户端启动入口。
//!
//! 复用 Linux Qt 的 QML 资源清单、QObject 后端和星图渲染实现；Windows 只负责
//! 自己的进程生命周期、平台服务、QPA/IME 环境和 RHI 诊断。

use qmetaobject::log::{install_message_handler, QMessageLogContext, QtMsgType};
use qmetaobject::prelude::*;
use qmetaobject::QString;
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::app_main_cpp;
use crate::backend;
use crate::native::starmap_circle_clip::StarMapCircleClip;
use crate::native::starmap_edge_layer::StarMapEdgeLayer;
use crate::native::starmap_grid_item::StarMapGridItem;
use crate::native::starmap_object_layer::StarMapObjectLayer;
use crate::platform::linux_qt::runtime_environment;
use crate::sujian_editor_item;

use backend::app_backend::{debug_error_static, debug_log_static, debug_warn_static};
use backend::diagnostics;
use backend::BackendRuntime;

#[path = "windows_delete_probe.rs"]
mod delete_probe;

include!(concat!(env!("OUT_DIR"), "/qrc_resources.rs"));

static QML_LOAD_FAILED: AtomicBool = AtomicBool::new(false);
/// Issue #1073：常驻 handler 只在启动加载期做启动失败判断。
static QML_LOAD_PHASE: AtomicBool = AtomicBool::new(false);
static QML_LAST_LOAD_ERROR: OnceLock<Mutex<String>> = OnceLock::new();
static STARTUP_DIAG: OnceLock<writer_platform_linux::StartupDiagnostics> = OnceLock::new();
static APP_LIFECYCLE_MARKER: OnceLock<PathBuf> = OnceLock::new();

fn startup_mark(stage: &str, message: &str) {
    if let Some(diag) = STARTUP_DIAG.get() {
        diag.mark(stage, message);
    }
}

fn startup_mark_exit(code: i32) {
    finish_app_lifecycle(code);
    if let Some(diag) = STARTUP_DIAG.get() {
        diag.mark_exit(code);
    }
}

fn process_is_running(pid: u32) -> bool {
    use std::ffi::c_void;

    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;

    extern "system" {
        fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> *mut c_void;
        fn GetExitCodeProcess(hProcess: *mut c_void, lpExitCode: *mut u32) -> i32;
        fn CloseHandle(hObject: *mut c_void) -> i32;
    }

    // SAFETY: 指针/句柄由调用方保证有效，块内按 Win32/Qt 契约使用，并在离开作用域前释放临时资源。
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut exit_code = 0u32;
        let result = GetExitCodeProcess(handle, &mut exit_code);
        CloseHandle(handle);
        result != 0 && exit_code == STILL_ACTIVE
    }
}

fn begin_app_lifecycle(log_dir: &std::path::Path, session_id: &str) {
    let mut previous_run_unclean = false;
    if std::fs::create_dir_all(log_dir).is_ok() {
        if let Ok(entries) = std::fs::read_dir(log_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                    continue;
                };
                let Some(pid) = name
                    .strip_prefix("app-running-")
                    .and_then(|name| name.strip_suffix(".marker"))
                    .and_then(|pid| pid.parse::<u32>().ok())
                else {
                    continue;
                };
                if !process_is_running(pid) {
                    previous_run_unclean = true;
                    let _ = std::fs::remove_file(path);
                }
            }
        }
    }

    let marker = log_dir.join(format!("app-running-{}.marker", std::process::id()));
    let _ = APP_LIFECYCLE_MARKER.set(marker.clone());
    let _ = std::fs::write(&marker, session_id.as_bytes());

    let fields = std::collections::BTreeMap::from([
        (
            "previous_run_unclean".to_string(),
            serde_json::Value::Bool(previous_run_unclean),
        ),
        (
            "pid".to_string(),
            serde_json::Value::Number(serde_json::Number::from(std::process::id())),
        ),
    ]);
    writer_diagnostics::record_event(writer_diagnostics::DiagnosticEvent {
        timestamp_ms: chrono::Utc::now().timestamp_millis(),
        sequence: 0,
        session_id: String::new(),
        level: writer_diagnostics::DiagnosticLevel::Info,
        origin: writer_diagnostics::DiagnosticOrigin::App,
        event: "app.lifecycle.start".to_string(),
        target: "app.lifecycle".to_string(),
        message: None,
        fields,
    });
}

fn finish_app_lifecycle(code: i32) {
    if code == 0 {
        writer_diagnostics::record_event(writer_diagnostics::DiagnosticEvent {
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
            sequence: 0,
            session_id: String::new(),
            level: writer_diagnostics::DiagnosticLevel::Info,
            origin: writer_diagnostics::DiagnosticOrigin::App,
            event: "app.lifecycle.exit".to_string(),
            target: "app.lifecycle".to_string(),
            message: None,
            fields: std::collections::BTreeMap::from([(
                "outcome".to_string(),
                serde_json::Value::String("normal".to_string()),
            )]),
        });
    }
    if writer_diagnostics::flush() {
        if let Some(marker) = APP_LIFECYCLE_MARKER.get() {
            let _ = std::fs::remove_file(marker);
        }
    }
}

fn remember_qml_load_error(message: &str) {
    let lock = QML_LAST_LOAD_ERROR.get_or_init(|| Mutex::new(String::new()));
    if let Ok(mut last) = lock.lock() {
        *last = message.to_string();
    }
}

fn last_qml_load_error() -> String {
    QML_LAST_LOAD_ERROR
        .get_or_init(|| Mutex::new(String::new()))
        .lock()
        .map(|last| last.clone())
        .unwrap_or_default()
}

extern "C" fn qt_message_handler(msg_type: QtMsgType, context: &QMessageLogContext, msg: &QString) {
    let message = format!("{}", msg);
    // Issue #1073：与 Linux 入口一致，常驻 handler 记录运行期 QML 错误，
    // 只有启动加载期才写启动诊断/判启动失败。
    let mut location = String::new();
    if !context.file().is_empty() {
        location = format!("{}:{}", context.file(), context.line());
    }
    if !context.function().is_empty() {
        location.push_str(&format!(" in {}", context.function()));
    }
    let detail = if location.is_empty() {
        message.clone()
    } else {
        format!("{message} ({location})")
    };
    let load_phase = QML_LOAD_PHASE.load(Ordering::SeqCst);
    if matches!(msg_type, QtMsgType::QtWarningMsg | QtMsgType::QtCriticalMsg) {
        eprintln!("[Qt WARNING] {message}");
        debug_warn_static("app", "qml_warning_critical", &detail);
        record_qt_event(
            writer_diagnostics::DiagnosticLevel::Warn,
            "qml_warning_critical",
            &detail,
        );
        if load_phase {
            startup_mark("qt_warning_critical", &detail);
            if message.contains("qrc:/main.qml")
                || message.contains("QQmlApplicationEngine failed")
                || message.contains("failed to load component")
                || message.contains("is not installed")
                || message.contains("import requires")
            {
                remember_qml_load_error(&message);
                QML_LOAD_FAILED.store(true, Ordering::SeqCst);
            }
        }
    } else {
        eprintln!("[Qt DEBUG] {message}");
        debug_log_static("app", "qml_debug", &detail);
        record_qt_event(
            writer_diagnostics::DiagnosticLevel::Debug,
            "qml_debug",
            &detail,
        );
    }
}

fn record_qt_event(level: writer_diagnostics::DiagnosticLevel, event: &str, message: &str) {
    use std::collections::BTreeMap;
    writer_diagnostics::record_event(writer_diagnostics::DiagnosticEvent {
        timestamp_ms: chrono::Utc::now().timestamp_millis(),
        sequence: 0,
        session_id: String::new(),
        level,
        origin: writer_diagnostics::DiagnosticOrigin::System,
        event: event.to_string(),
        target: "qt".to_string(),
        message: Some(message.to_string()),
        fields: BTreeMap::new(),
    });
}

fn fail_if_not_qt6() {
    let version = app_main_cpp::qt_runtime_version();
    if std::env::var("SUJIAN_EDITOR_DEBUG").is_ok()
        || std::env::var("WRITER_DEBUG").is_ok()
        || !version.starts_with("6.")
    {
        eprintln!("[QtDiagnostics] linked Qt runtime version: {version}");
    }
    if !version.starts_with("6.") {
        eprintln!("Windows binary requires Qt6, got {version}");
        startup_mark("qt_runtime_probe_failed", "Qt6 required");
        startup_mark_exit(1);
        std::process::exit(1);
    }
}

fn set_application_icon() {
    app_main_cpp::set_application_icon();
}

fn log_input_method_diagnostics() {
    app_main_cpp::log_input_method_diagnostics();
}

const QRC_RESOURCE_REVISION: &str = concat!(env!("CARGO_PKG_VERSION"), ":windows_qml_resources_v2");

extern "C" {
    // 由 src/windows_overrides/windows_appearance.cpp 提供。
    fn sujian_windows_icon_theme_init(app_dir: *const std::os::raw::c_char);
}

/// 让 Kirigami.Icon / KIconThemes 在无系统 KDE 安装的 Windows 机器上
/// 找到便携包随带的 Breeze 图标主题。
fn init_bundled_icon_theme() {
    let Some(app_dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    else {
        return;
    };
    let Ok(dir) = CString::new(app_dir.to_string_lossy().as_bytes()) else {
        return;
    };
    // SAFETY: dir 是以 NUL 结尾的有效 C 字符串，仅在本调用期间被读取。
    unsafe { sujian_windows_icon_theme_init(dir.as_ptr()) };
}

struct DesktopRuntimeProfile {
    runtime_profile: String,
    qt_runtime_version: String,
    qt_build_version: String,
    qml_entry: String,
    qml_import_path: String,
    qt_plugin_path: String,
    qrc_revision: String,
    platform_name: String,
    input_method_module: String,
    bundled_qt: bool,
}

impl DesktopRuntimeProfile {
    fn collect(qt_version: &str, qml_entry: &str) -> Self {
        let pkg_type = diagnostics::effective_package_type();
        let runtime_profile = if cfg!(target_env = "msvc") {
            "windows-msvc"
        } else {
            "windows-gnu"
        };
        let _ = pkg_type;
        Self {
            runtime_profile: runtime_profile.to_string(),
            qt_runtime_version: qt_version.to_string(),
            qt_build_version: app_main_cpp::qt_build_version(),
            qml_entry: qml_entry.to_string(),
            qml_import_path: std::env::var("QML2_IMPORT_PATH")
                .or_else(|_| std::env::var("QML_IMPORT_PATH"))
                .unwrap_or_else(|_| "<unset>".to_string()),
            qt_plugin_path: std::env::var("QT_PLUGIN_PATH")
                .unwrap_or_else(|_| "<unset>".to_string()),
            qrc_revision: QRC_RESOURCE_REVISION.to_string(),
            platform_name: app_main_cpp::qt_platform_name(),
            input_method_module: std::env::var("QT_IM_MODULE")
                .or_else(|_| std::env::var("QT_IM_MODULES"))
                .unwrap_or_else(|_| "<windows-tsf>".to_string()),
            bundled_qt: false,
        }
    }

    fn summary(&self) -> String {
        format!(
            "runtimeProfile={} qtRuntimeVersion={} qtBuildVersion={} qmlEntry={} qmlImportPath={} qtPluginPath={} qrcRevision={} platformName={} inputMethodModule={} bundledQt={}",
            self.runtime_profile,
            self.qt_runtime_version,
            self.qt_build_version,
            self.qml_entry,
            self.qml_import_path,
            self.qt_plugin_path,
            self.qrc_revision,
            self.platform_name,
            self.input_method_module,
            self.bundled_qt
        )
    }
}

fn log_desktop_runtime_profile(qt_version: &str, qml_entry: &str) {
    let profile = DesktopRuntimeProfile::collect(qt_version, qml_entry);
    let summary = profile.summary();
    debug_log_static("app", "desktop_runtime_profile", &summary);
    log::info!(target: "app", "desktop_runtime_profile: {}", summary);
    diagnostics::set_runtime_info(diagnostics::RuntimeInfo {
        qt_runtime_version: profile.qt_runtime_version.clone(),
        qt_build_version: profile.qt_build_version.clone(),
        qpa_platform: profile.platform_name.clone(),
        input_method_module: profile.input_method_module.clone(),
        bundled_qt: profile.bundled_qt,
        package_type: diagnostics::effective_package_type().to_string(),
        rustc_version: env!("RUSTC_VERSION").to_string(),
    });
    diagnostics::set_system_info(app_main_cpp::collect_system_info());
}

fn install_translator() {
    app_main_cpp::install_translator();
}

/// Resolve bundled resources relative to the executable, independent of the
/// current working directory. Respect explicit user/developer overrides.
fn configure_bundled_correction_assets() {
    let Ok(executable) = std::env::current_exe() else {
        return;
    };
    let Some(app_dir) = executable.parent() else {
        return;
    };
    let model_dir = app_dir.join("models").join("macbert4csc");
    if std::env::var_os("SUJIAN_CORRECTION_MODEL_DIR").is_none()
        && model_dir.join("model.onnx").is_file()
        && model_dir.join("vocab.txt").is_file()
        && model_dir.join("tokenizer.json").is_file()
    {
        std::env::set_var("SUJIAN_CORRECTION_MODEL_DIR", model_dir);
    }

    let runtime = app_dir.join("onnxruntime.dll");
    if std::env::var_os("SUJIAN_ONNXRUNTIME_LIB").is_none() && runtime.is_file() {
        std::env::set_var("SUJIAN_ONNXRUNTIME_LIB", runtime);
    }
}

pub fn run() {
    configure_bundled_correction_assets();
    // Windows 上 Qt Quick Controls 默认选择 windows style；与 Linux KDE/Plasma
    // 一致地强制使用随包部署的 org.kde.desktop（qqc2-desktop-style），
    // 控件形状、间距和配色因此由同一份 KDE 样式与共享 QML 主题决定。
    std::env::set_var("QT_QUICK_CONTROLS_STYLE", "org.kde.desktop");
    init_bundled_icon_theme();
    diagnostics::init_build_identity();
    let app_version = env!("CARGO_PKG_VERSION");
    let build_key = diagnostics::effective_build_key().to_string();
    let package_type = diagnostics::effective_package_type().to_string();
    let startup_diag =
        writer_platform_linux::begin_startup_diagnostics(app_version, &build_key, &package_type);
    startup_diag.mark("process_enter", "entered Windows Rust main");
    let _ = STARTUP_DIAG.set(startup_diag);

    startup_mark("runtime_env_begin", "configure Windows Qt runtime");
    let runtime_env_config = runtime_environment::configure_qpa_and_input_method();
    eprintln!("[RuntimeEnv] {}", runtime_env_config.summary());
    startup_mark("runtime_env_ready", &runtime_env_config.summary());

    startup_mark("platform_store_begin", "init default config store");
    writer_platform_linux::init_default_config_store();

    let platform_init = match writer_platform_linux::create_platform_services() {
        Ok(services) => {
            backend::app_backend::set_desktop_platform_init(services.init.clone());
            if let Some(factory) = services.sync_transport_factory {
                backend::app_backend::set_linux_sync_transport_factory(factory);
            }
            if let Some(secure_storage) = services.secure_storage {
                backend::app_backend::set_linux_secure_storage(std::sync::Arc::from(
                    secure_storage,
                ));
            }
            startup_mark("platform_services_ready", "platform services initialized");
            services.init
        }
        Err(e) => {
            startup_mark(
                "platform_services_failed",
                &format!("create_platform_services failed: {e}"),
            );
            eprintln!("FATAL: create_platform_services failed: {e}");
            std::process::exit(1);
        }
    };

    std::thread::Builder::new()
        .name("net-monitor".into())
        .spawn(|| loop {
            std::thread::sleep(std::time::Duration::from_secs(30));
            writer_platform_linux::refresh_network_state();
        })
        .ok();

    let session_id = uuid::Uuid::new_v4().to_string();
    writer_platform_linux::init_diagnostics(
        &platform_init,
        diagnostics::effective_build_key().to_string(),
        session_id.clone(),
        true,
        true,
    );
    begin_app_lifecycle(&platform_init.log_dir, &session_id);
    startup_mark("shared_diagnostics_ready", "writer_diagnostics initialized");

    debug_log_static(
        "app",
        "app_startup",
        "Sujian Windows application starting...",
    );
    log::info!(target: "app", "app_startup: Sujian Windows application starting...");

    let qt_ver = app_main_cpp::qt_runtime_version();
    diagnostics::set_qt_version(&qt_ver);
    debug_log_static(
        "app",
        "qt_version",
        &format!("Qt runtime version: {qt_ver}"),
    );

    fail_if_not_qt6();
    qml_resources();
    sujian_editor_item::register_handwriting_preferences();
    qmetaobject::qml_register_type::<sujian_editor_item::SujianEditorItem>(
        c"Sujian",
        1,
        0,
        c"SujianEditorItem",
    );
    qmetaobject::qml_register_type::<StarMapCircleClip>(c"Sujian", 1, 0, c"StarMapCircleClip");
    qmetaobject::qml_register_type::<StarMapEdgeLayer>(c"Sujian", 1, 0, c"StarMapEdgeLayer");
    qmetaobject::qml_register_type::<StarMapObjectLayer>(c"Sujian", 1, 0, c"StarMapObjectLayer");
    qmetaobject::qml_register_type::<StarMapGridItem>(c"Sujian", 1, 0, c"StarMapGridItem");
    startup_mark("qt_runtime_probe_ready", "Qt runtime probed");

    let qml_path = "qrc:/main.qml";
    QML_LOAD_FAILED.store(false, Ordering::SeqCst);
    remember_qml_load_error("");

    let _previous_handler = install_message_handler(Some(qt_message_handler));
    let mut engine = QmlEngine::new();
    // org.kde.kirigami / kirigamiaddons / qqc2-desktop style 不再以手写 QRC
    // 替身承载：开发机由 Qt 安装目录（QT_INSTALL_QML，Craft 的 qml/）提供，
    // 便携包由 exe 旁的 qml/ 目录提供（qt.conf QmlImports = qml）。
    engine.add_import_path("qrc:/".into());

    // Check actual registered resource paths, not just whether the source QML
    // files exist in the repository. They must be visible to this Qt process.
    // KDE QML 模块来自外部文件系统，缺失会在 QML 加载阶段以
    // "is not installed" 捕获并退出。
    for path in [":/main.qml", ":/i18n/zh_CN.qm"] {
        let exists = app_main_cpp::qrc_resource_exists(path);
        eprintln!("[WindowsQmlResource] {path}: exists={exists}");
        if !exists {
            startup_mark("qml_resource_missing", path);
            startup_mark_exit(1);
            std::process::exit(1);
        }
    }

    log_desktop_runtime_profile(&qt_ver, qml_path);
    log_input_method_diagnostics();
    set_application_icon();
    install_translator();

    let backend_runtime = BackendRuntime::new();
    backend_runtime.register_context_properties(&mut engine);
    startup_mark("qml_engine_ready", "QML engine created");

    QML_LOAD_PHASE.store(true, Ordering::SeqCst);
    engine.load_file(qml_path.into());
    QML_LOAD_PHASE.store(false, Ordering::SeqCst);

    if QML_LOAD_FAILED.load(Ordering::SeqCst) {
        let last_error = last_qml_load_error();
        eprintln!("QML load failed for {qml_path}");
        if !last_error.is_empty() {
            eprintln!("Last QML error: {last_error}");
        }
        debug_error_static(
            "app",
            "qml_load_failed",
            &format!("QML load failed for {qml_path}: {last_error}"),
        );
        startup_mark("qml_load_failed", &format!("QML load failed: {last_error}"));
        startup_mark_exit(1);
        std::process::exit(1);
    }
    startup_mark("qml_load_ready", "QML loaded");
    if let Some(root) = std::env::var_os("SUJIAN_CI_DELETE_FIXTURE") {
        match delete_probe::run(Path::new(&root)) {
            Ok(()) => eprintln!("SUJIAN_WINDOWS_DELETE_OK"),
            Err(error) => {
                eprintln!("SUJIAN_WINDOWS_DELETE_FAILED: {error}");
                startup_mark_exit(1);
                std::process::exit(1);
            }
        }
    }
    if std::env::var_os("SUJIAN_QML_PROBE").is_some() {
        eprintln!("SUJIAN_QML_PROBE_OK");
        startup_mark_exit(0);
        std::process::exit(0);
    }

    app_main_cpp::install_window_state_probe();
    app_main_cpp::install_graphics_runtime_probe();
    startup_mark("event_loop_enter", "entering Qt event loop");
    engine.exec();
    startup_mark_exit(0);
    std::process::exit(0);
}
