//! Issue #707 评论 5723616999: main.rs 的 cpp! 块和调用移到本 lib 模块。
//!
//! `cpp_build` 的 `Config::build()` 会 `clean_artifacts()`，两次 build 会
//! 冲突。把 main.rs 的所有 cpp! 块和调用移到本 lib 模块后，build.rs 只需
//! build `src/lib.rs` 一次，就能覆盖所有 cpp! 宏（lib 模块 + app_main_cpp）。
//!
//! main.rs 通过 `use sujian_linux_qt::app_main_cpp::*` 调用这些 pub 函数。

use cpp::cpp;
use qmetaobject::QString;
use std::ffi::CStr;
use std::os::raw::c_char;

use crate::backend::app_backend::debug_log_static;
use crate::backend::diagnostics;

cpp! {{
    #include <cstdio>
    #include <QByteArray>
    #include <QCoreApplication>
    #include <QWindow>
    #include <QTimer>
    #include <QScreen>
    #include <QDebug>
    #include <QFile>
    #include <QFileInfo>
    #include <QGuiApplication>
    #include <QIcon>
    #include <QStyleHints>
    #include <QStringList>
    #include <QSysInfo>
    #include <QTranslator>
    #include <QtGlobal>
    #include <QtQuick/QQuickWindow>
    #include <QtQuick/QSGRendererInterface>
    #include <QJsonDocument>
    #include <QJsonObject>

    // Issue #1029：真实场景图后端采样，供诊断包读取；不根据 QPA 平台推断。
    static QString g_sujian_graphics_runtime_info;
}}

pub fn qt_runtime_version() -> String {
    let version_ptr = cpp!(unsafe [] -> *const c_char as "const char *" {
        return qVersion();
    });
    if version_ptr.is_null() {
        return "unknown".to_string();
    }
    // SAFETY: version_ptr was returned by Qt's qVersion() which returns a valid C string pointer; null check is above.
    unsafe { CStr::from_ptr(version_ptr).to_string_lossy().into_owned() }
}

pub fn qt_build_version() -> String {
    let version_ptr = cpp!(unsafe [] -> *const c_char as "const char *" {
        return QT_VERSION_STR;
    });
    if version_ptr.is_null() {
        return "unknown".to_string();
    }
    // SAFETY: version_ptr is QT_VERSION_STR macro which is always a valid C string; null check is above.
    unsafe { CStr::from_ptr(version_ptr).to_string_lossy().into_owned() }
}

pub fn qrc_resource_exists(path: &str) -> bool {
    let qpath: QString = path.into();
    cpp!(unsafe [qpath as "QString"] -> bool as "bool" {
        return QFile::exists(qpath);
    })
}

pub fn set_application_icon() {
    // SAFETY: QGuiApplication::setWindowIcon requires a QGuiApplication instance
    // (QmlEngine creates a QApplication, which is one); called after engine creation in main.
    cpp!(unsafe [] {
        QGuiApplication::setWindowIcon(QIcon(":/icons/sujian.svg"));
    });
}

pub fn qt_library_paths_joined() -> String {
    let qt_library_paths = cpp!(unsafe [] -> QString as "QString" {
        return QCoreApplication::libraryPaths().join(QStringLiteral(";"));
    });
    qt_library_paths.to_string()
}

pub fn fcitx_plugins_joined() -> String {
    let fcitx_plugins = cpp!(unsafe [] -> QString as "QString" {
        QStringList matches;
        const QString relative = QStringLiteral("/platforminputcontexts/libfcitx5platforminputcontextplugin.so");
        for (const QString& base : QCoreApplication::libraryPaths()) {
            const QString candidate = base + relative;
            if (QFileInfo::exists(candidate)) {
                matches << candidate;
            }
        }
        return matches.join(QStringLiteral(";"));
    });
    fcitx_plugins.to_string()
}

pub fn log_input_method_diagnostics() {
    let qt_im_module = std::env::var("QT_IM_MODULE").unwrap_or_else(|_| "<unset>".to_string());
    let xmodifiers = std::env::var("XMODIFIERS").unwrap_or_else(|_| "<unset>".to_string());
    let xdg_session_type =
        std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "<unset>".to_string());
    let qt_library_paths = qt_library_paths_joined();
    let fcitx_plugins = fcitx_plugins_joined();

    if std::env::var("SUJIAN_EDITOR_DEBUG").is_ok() {
        eprintln!(
            "[QtInputMethodDiagnostics] QT_IM_MODULE={} XMODIFIERS={} XDG_SESSION_TYPE={} qt_library_paths={} fcitx5_qt6_plugins={}",
            qt_im_module,
            xmodifiers,
            xdg_session_type,
            qt_library_paths,
            fcitx_plugins
        );
    }
}

pub fn qt_platform_name() -> String {
    let platform_name = cpp!(unsafe [] -> QString as "QString" {
        return QGuiApplication::platformName();
    });
    platform_name.to_string()
}

/// 在 Qt 事件循环真正开始后延迟采样顶层窗口状态。
///
/// 输出走 Qt 默认 stderr，RPM launcher 会把它镜像进 startup/latest.log。
/// 这样“QML 已加载但没有窗口”的情况能区分：窗口根本没创建、创建但不可见、
/// 已 visible 但没有 exposed、或者窗口几何/屏幕异常。
pub fn install_window_state_probe() {
    cpp!(unsafe [] {
        auto probe = [] {
            const QWindowList windows = QGuiApplication::topLevelWindows();
            QStringList states;
            for (int i = 0; i < windows.size(); ++i) {
                QWindow* w = windows.at(i);
                if (!w) {
                    continue;
                }
                const QRect g = w->geometry();
                const QString screenName =
                    w->screen() ? w->screen()->name() : QStringLiteral("<none>");
                states << QStringLiteral(
                    "index=%1 visible=%2 exposed=%3 active=%4 geometry=%5,%6,%7x%8 screen=%9"
                )
                    .arg(i)
                    .arg(w->isVisible() ? QStringLiteral("true") : QStringLiteral("false"))
                    .arg(w->isExposed() ? QStringLiteral("true") : QStringLiteral("false"))
                    .arg(w->isActive() ? QStringLiteral("true") : QStringLiteral("false"))
                    .arg(g.x())
                    .arg(g.y())
                    .arg(g.width())
                    .arg(g.height())
                    .arg(screenName);
            }
            const QByteArray stateBytes =
                states.join(QStringLiteral(" | ")).toUtf8();
            std::fprintf(
                stderr,
                "[SujianWindowProbe] topLevelCount=%d %s\n",
                windows.size(),
                stateBytes.constData()
            );
            std::fflush(stderr);
        };
        // 0ms 用来确认事件循环至少开始处理事件；750ms 再确认窗口是否真正 exposed。
        QTimer::singleShot(0, probe);
        QTimer::singleShot(750, probe);
    });
}

/// Issue #1029：场景图初始化后记录真实渲染后端，不根据 QPA 平台猜 GPU。
///
/// 只在 QQuickWindow::sceneGraphInitialized 或延迟采样时写入；`graphicsApi`
/// 直接来自 Qt，`softwareRenderer` 只在 Qt 明确返回 Software 时为 true。
pub fn install_graphics_runtime_probe() {
    cpp!(unsafe [] {
        auto capture = [](QQuickWindow *window) {
            if (!window || !window->isSceneGraphInitialized())
                return;
            const auto api = QQuickWindow::graphicsApi();
            QString api_name = QStringLiteral("unknown");
            switch (api) {
            case QSGRendererInterface::Software: api_name = QStringLiteral("software"); break;
            case QSGRendererInterface::OpenVG: api_name = QStringLiteral("openvg"); break;
            case QSGRendererInterface::OpenGL: api_name = QStringLiteral("opengl"); break;
            case QSGRendererInterface::Direct3D11: api_name = QStringLiteral("d3d11"); break;
            case QSGRendererInterface::Direct3D12: api_name = QStringLiteral("d3d12"); break;
            case QSGRendererInterface::Vulkan: api_name = QStringLiteral("vulkan"); break;
            case QSGRendererInterface::Metal: api_name = QStringLiteral("metal"); break;
            case QSGRendererInterface::Null: api_name = QStringLiteral("null"); break;
            default: break;
            }
            QJsonObject info;
            info.insert(QStringLiteral("graphicsApi"), api_name);
            info.insert(QStringLiteral("graphicsApiEnum"), int(api));
            info.insert(QStringLiteral("sceneGraphBackend"), QQuickWindow::sceneGraphBackend());
            info.insert(QStringLiteral("softwareRenderer"),
                        api == QSGRendererInterface::Software);
            info.insert(QStringLiteral("sceneGraphInitialized"), true);
            info.insert(QStringLiteral("sampleWidth"), window->width());
            info.insert(QStringLiteral("sampleHeight"), window->height());
            info.insert(QStringLiteral("devicePixelRatio"), window->effectiveDevicePixelRatio());
            g_sujian_graphics_runtime_info =
                QString::fromUtf8(QJsonDocument(info).toJson(QJsonDocument::Compact));
            std::fprintf(stderr, "[SujianGraphicsProbe] %s\n",
                         g_sujian_graphics_runtime_info.toUtf8().constData());
            std::fflush(stderr);
        };
        const QWindowList windows = QGuiApplication::topLevelWindows();
        for (QWindow *window : windows) {
            auto *quick = qobject_cast<QQuickWindow *>(window);
            if (!quick)
                continue;
            QObject::connect(quick, &QQuickWindow::sceneGraphInitialized, quick,
                             [quick, capture] { capture(quick); });
            QTimer::singleShot(0, quick, [quick, capture] { capture(quick); });
            QTimer::singleShot(1000, quick, [quick, capture] { capture(quick); });
        }
    });
}

/// 返回最近一次真实场景图后端采样（JSON）；尚未初始化时返回 `{}`。
pub fn graphics_runtime_info() -> String {
    let info = cpp!(unsafe [] -> QString as "QString" {
        return g_sujian_graphics_runtime_info;
    });
    info.to_string()
}

pub fn collect_system_info() -> diagnostics::SystemInfo {
    let product_type = cpp!(unsafe [] -> QString as "QString" {
        return QSysInfo::productType();
    })
    .to_string();
    let product_version = cpp!(unsafe [] -> QString as "QString" {
        return QSysInfo::productVersion();
    })
    .to_string();
    let pretty_product_name = cpp!(unsafe [] -> QString as "QString" {
        return QSysInfo::prettyProductName();
    })
    .to_string();
    let kernel_type = cpp!(unsafe [] -> QString as "QString" {
        return QSysInfo::kernelType();
    })
    .to_string();
    let kernel_version = cpp!(unsafe [] -> QString as "QString" {
        return QSysInfo::kernelVersion();
    })
    .to_string();
    let current_cpu_arch = cpp!(unsafe [] -> QString as "QString" {
        return QSysInfo::currentCpuArchitecture();
    })
    .to_string();
    let build_abi = cpp!(unsafe [] -> QString as "QString" {
        return QSysInfo::buildAbi();
    })
    .to_string();
    let xdg_current_desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let xdg_session_type = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();

    diagnostics::SystemInfo {
        product_type,
        product_version,
        pretty_product_name,
        kernel_type,
        kernel_version,
        current_cpu_arch,
        build_abi,
        xdg_current_desktop,
        xdg_session_type,
    }
}

pub fn install_translator() {
    // Install QTranslator for i18n support.
    // Loads the compiled .qm file from the embedded qrc resource.
    // The .qm file is generated by lrelease from .ts during build.
    let loaded = cpp!(unsafe [] -> bool as "bool" {
        QTranslator *translator = new QTranslator(QCoreApplication::instance());
        // Try loading from qrc embedded resource first
        bool ok = translator->load(QStringLiteral(":/i18n/zh_CN.qm"));
        if (!ok) {
            // Fallback: try from filesystem relative to executable
            ok = translator->load(QStringLiteral("zh_CN"),
                                   QCoreApplication::applicationDirPath() + QStringLiteral("/i18n"));
        }
        if (ok) {
            QCoreApplication::installTranslator(translator);
            return true;
        } else {
            delete translator;
            return false;
        }
    });
    if loaded {
        debug_log_static("app", "i18n", "QTranslator loaded successfully (zh_CN)");
    } else {
        debug_log_static(
            "app",
            "i18n",
            "QTranslator not loaded; running with source strings",
        );
    }
}

/// OS hostname for the synced, human-readable device label.
pub fn machine_host_name() -> String {
    // SAFETY: QSysInfo returns an owned QString and does not read Rust pointers.
    let name = cpp!(unsafe [] -> QString as "QString" {
        return QSysInfo::machineHostName();
    });
    name.to_string()
}
