//! Qt 6.10+ 开发包探测：pkg-config、qmake、环境变量三条来源。
//!
//! 从 `build.rs` 按职责拆分：本模块只负责版本判定、头文件/库目录发现与
//! `/run/host` 路径重映射，构建流程本身留在父文件。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use semver::Version;

const QT6_MODULES: &[&str] = &["Core", "Gui", "Qml", "Quick", "QuickControls2"];

#[derive(Debug)]
pub(crate) struct Qt6BuildInfo {
    pub(crate) source: &'static str,
    pub(crate) version: String,
    pub(crate) include_paths: Vec<PathBuf>,
    pub(crate) library_paths: Vec<PathBuf>,
}

impl Qt6BuildInfo {
    pub(crate) fn apply_to(&self, config: &mut cpp_build::Config) {
        for path in &self.include_paths {
            config.include(path);
        }
        // Emit cargo link search paths so the linker can find Qt6 shared libraries
        for path in &self.library_paths {
            println!("cargo:rustc-link-search=native={}", path.display());
        }
    }
}

pub(crate) fn format_paths(paths: &[PathBuf]) -> String {
    if paths.is_empty() {
        return "not detected".to_string();
    }
    paths
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(":")
}

fn qmake_query(qmake: &Path, key: &str) -> Option<String> {
    let mut cmd = Command::new(qmake);
    cmd.args(["-query", key]);
    // When qmake lives under /run/host/usr, it needs LD_LIBRARY_PATH to find libQt6Core.so.6
    if qmake.starts_with("/run/host") {
        cmd.env("LD_LIBRARY_PATH", "/run/host/usr/lib64");
    }
    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

/// Check whether a Qt version string meets the minimum required version (6.10.0).
///
/// QSGTextNode 从 Qt 6.7 起提供公开 API；本仓库的 Linux 与 Windows
/// 客户端统一使用 Qt 6.10 作为最低版本。
/// The version string may be a short form (`"6.10"`) or carry a pre-release/build
/// suffix (e.g. `"6.11.2-fedora"`); only the leading numeric dotted prefix is
/// parsed, and missing components are padded with `0`.
fn qt_version_meets_minimum(version: &str) -> bool {
    // Strip any pre-release / build metadata suffix (e.g. "6.11.2-fedora" -> "6.11.2").
    let numeric = version.split(['-', '+']).next().unwrap_or(version);
    let mut parts = numeric.split('.');
    let major: u64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let minor: u64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let patch: u64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    Version::new(major, minor, patch) >= Version::new(6, 10, 0)
}

pub(crate) fn find_qt6_qmake() -> Option<PathBuf> {
    if let Ok(qmake) = std::env::var("QMAKE") {
        let path = PathBuf::from(qmake);
        if qmake_query(&path, "QT_VERSION").is_some_and(|v| qt_version_meets_minimum(&v)) {
            return Some(path);
        }
    }

    let candidates = [
        "qmake6",
        "qmake-qt6",
        "/run/host/usr/lib64/qt6/bin/qmake",
        "/run/host/usr/lib64/qt6/bin/qmake6",
        "/run/host/usr/bin/qmake6",
        "/run/host/usr/bin/qmake-qt6",
        "/usr/lib64/qt6/bin/qmake",
        "/usr/lib64/qt6/bin/qmake6",
        "/usr/bin/qmake6",
        "/usr/bin/qmake-qt6",
    ];
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|path| qmake_query(path, "QT_VERSION").is_some_and(|v| qt_version_meets_minimum(&v)))
}

fn detect_qt6_from_pkg_config() -> Option<Qt6BuildInfo> {
    let mut found_all = true;
    let mut version = None;
    let mut include_paths = Vec::new();
    let mut library_paths = Vec::new();
    for module in QT6_MODULES {
        let lib = format!("Qt6{}", module);
        match pkg_config::Config::new()
            .atleast_version("6.10")
            .probe(&lib)
        {
            Ok(library) => {
                version.get_or_insert(library.version);
                for path in library.include_paths {
                    if !include_paths.contains(&path) {
                        include_paths.push(path);
                    }
                }
                for path in library.link_paths {
                    if !library_paths.contains(&path) {
                        library_paths.push(path);
                    }
                }
            }
            Err(err) => {
                println!("cargo:warning=Could not find {lib} via pkg-config: {err}");
                found_all = false;
            }
        }
    }
    found_all.then_some(Qt6BuildInfo {
        source: "pkg-config",
        version: version.unwrap_or_else(|| "6.10".to_string()),
        include_paths,
        library_paths,
    })
}

/// When qmake is located under /run/host, the paths it returns (e.g. /usr/include/qt6)
/// need to be remapped to /run/host/usr/include/qt6 so they are accessible inside the container.
fn remap_host_path(path: &Path, qmake: &Path) -> PathBuf {
    if qmake.starts_with("/run/host") && path.starts_with("/usr") {
        PathBuf::from("/run/host").join(path.strip_prefix("/").unwrap_or(path))
    } else {
        path.to_path_buf()
    }
}

fn detect_qt6_from_qmake() -> Option<Qt6BuildInfo> {
    let qmake = find_qt6_qmake()?;
    let version = qmake_query(&qmake, "QT_VERSION")?;
    let headers = qmake_query(&qmake, "QT_INSTALL_HEADERS")?;
    let header_root = remap_host_path(&PathBuf::from(&headers), &qmake);
    let mut include_paths = vec![header_root.clone()];
    for module in QT6_MODULES {
        include_paths.push(header_root.join(format!("Qt{}", module)));
    }
    let library_paths = qmake_query(&qmake, "QT_INSTALL_LIBS")
        .map(|libs| remap_host_path(&PathBuf::from(&libs), &qmake))
        .into_iter()
        .collect();
    Some(Qt6BuildInfo {
        source: "qmake",
        version,
        include_paths,
        library_paths,
    })
}

fn detect_qt6_from_env() -> Option<Qt6BuildInfo> {
    let Ok(include_path) = std::env::var("QT_INCLUDE_PATH").map(|v| v.trim().to_string()) else {
        return None;
    };
    if include_path.is_empty() {
        return None;
    }
    let version = match qt_version_from_include_path(&include_path) {
        Some(version) => version,
        None => {
            println!(
                "cargo:warning=QT_INCLUDE_PATH={include_path} does not contain a readable Qt6 QtCore/qtcoreversion.h; trying other Qt6 probes"
            );
            return None;
        }
    };
    let parsed = version
        .parse::<Version>()
        .unwrap_or_else(|_| panic!("Unable to parse Qt version from QT_INCLUDE_PATH: {version}"));
    if parsed < Version::new(6, 10, 0) {
        panic!(
            "Linux Qt binary requires Qt 6.10 or later (Issue #1072). \
             QT_INCLUDE_PATH points to Qt {version}."
        );
    }
    let header_root = PathBuf::from(include_path);
    let mut include_paths = vec![header_root.clone()];
    for module in QT6_MODULES {
        include_paths.push(header_root.join(format!("Qt{}", module)));
    }
    let library_paths = std::env::var("QT_LIBRARY_PATH")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .into_iter()
        .collect();
    Some(Qt6BuildInfo {
        source: "QT_INCLUDE_PATH",
        version,
        include_paths,
        library_paths,
    })
}

fn qt_version_from_include_path(path: &str) -> Option<String> {
    let header = Path::new(path).join("QtCore").join("qtcoreversion.h");
    let content = fs::read_to_string(header).ok()?;
    content.lines().find_map(|line| {
        if !line.contains("QTCORE_VERSION_STR") {
            return None;
        }
        line.split('"').nth(1).map(str::to_string)
    })
}

pub(crate) fn select_qt6_build_info() -> Qt6BuildInfo {
    println!("cargo:rerun-if-env-changed=QMAKE");
    println!("cargo:rerun-if-env-changed=QT_INCLUDE_PATH");
    println!("cargo:rerun-if-env-changed=QT_LIBRARY_PATH");
    println!("cargo:rerun-if-env-changed=PKG_CONFIG_PATH");
    println!("cargo:rerun-if-env-changed=CXX");
    println!("cargo:rerun-if-env-changed=CXXFLAGS");

    if std::env::var("QMAKE").is_ok() {
        if let Some(info) = detect_qt6_from_qmake() {
            return info;
        }
    }

    if let Some(info) = detect_qt6_from_pkg_config() {
        return info;
    }

    if let Some(info) = detect_qt6_from_qmake() {
        return info;
    }

    if let Some(info) = detect_qt6_from_env() {
        return info;
    }

    panic!(
        "Qt 6.10+ development files were not found (Issue #1072). \
         Install qt6-qtbase-devel qt6-qtdeclarative-devel qt6-qttools-devel \
         and gcc-c++ on Fedora."
    );
}
