//! # 构建脚本（Linux_qt UI 层 - Build）
//!
//! Cargo 构建脚本，负责：
//! 1. 声明 QML 文件依赖（rerun-if-changed）
//! 2. 明确探测并配置 Qt6 头文件包含路径
//!
//! ## 使用场景
//! - `cargo build` 时自动执行
//! - QML 文件修改后触发重新编译

#![allow(clippy::excessive_nesting, clippy::too_many_lines)]
use semver::Version;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const QT6_MODULES: &[&str] = &["Core", "Gui", "Qml", "Quick", "QuickControls2"];
const CPP_STANDARD_FLAG: &str = "-std=c++17";

#[derive(Debug)]
struct Qt6BuildInfo {
    source: &'static str,
    version: String,
    include_paths: Vec<PathBuf>,
    library_paths: Vec<PathBuf>,
}

impl Qt6BuildInfo {
    fn apply_to(&self, config: &mut cpp_build::Config) {
        for path in &self.include_paths {
            config.include(path);
        }
        // Emit cargo link search paths so the linker can find Qt6 shared libraries
        for path in &self.library_paths {
            println!("cargo:rustc-link-search=native={}", path.display());
        }
    }
}

/// Recursively collect all files with the given extension under `dir`.
fn walkdir(dir: &str, ext: &str) -> Result<Vec<String>, std::io::Error> {
    let mut result = Vec::new();
    fn visit(path: &Path, ext: &str, result: &mut Vec<String>) -> std::io::Result<()> {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                visit(&path, ext, result)?;
            } else if path.extension().is_some_and(|e| e == ext) {
                result.push(path.to_string_lossy().into_owned());
            }
        }
        Ok(())
    }
    visit(Path::new(dir), ext, &mut result)?;
    Ok(result)
}

fn format_paths(paths: &[PathBuf]) -> String {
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

/// Issue #912: 定位 KF6 ColorScheme 头文件目录（KColorSchemeManager 等）。
///
/// KF6ColorScheme 不提供 pkg-config 文件，因此这里显式探测头文件目录。
/// 优先读取 `KF6_COLORSCHEME_INCLUDE_DIR` 环境变量，其次探测常见安装前缀。
/// 返回值是直接包含 `KColorSchemeManager` 的目录（即 `<prefix>/include/KF6/KColorScheme`）。
fn find_kf6_colorscheme_include_dir() -> Option<PathBuf> {
    println!("cargo:rerun-if-env-changed=KF6_COLORSCHEME_INCLUDE_DIR");
    if let Ok(dir) = std::env::var("KF6_COLORSCHEME_INCLUDE_DIR") {
        if !dir.is_empty() {
            let path = PathBuf::from(dir);
            if path.join("KColorSchemeManager").exists()
                || path.join("kcolorschememanager.h").exists()
            {
                return Some(path);
            }
        }
    }

    let candidates = [
        "/usr/include/KF6/KColorScheme",
        "/usr/local/include/KF6/KColorScheme",
        "/run/host/usr/include/KF6/KColorScheme",
        "/run/host/usr/local/include/KF6/KColorScheme",
    ];
    for candidate in candidates {
        let path = PathBuf::from(candidate);
        if path.join("KColorSchemeManager").exists() || path.join("kcolorschememanager.h").exists()
        {
            return Some(path);
        }
    }
    None
}

/// Issue #912: 把 KF6 ColorScheme 的头文件与链接参数注入 cpp_build 配置。
///
/// 头文件目录来自 [`find_kf6_colorscheme_include_dir`]；链接使用
/// `KF6ColorScheme`。若同级存在 `lib64`/`lib` 目录也会加入搜索路径，
/// 以兼容 `/run/host` 前缀等非默认位置。
fn configure_kf6_colorscheme(config: &mut cpp_build::Config) {
    let Some(include_dir) = find_kf6_colorscheme_include_dir() else {
        panic!(
            "未找到 KF6 ColorScheme 头文件（KColorSchemeManager）。请安装发行版的 \
             `kf6-kcolorscheme-devel`（Fedora）或 `libkf6colorscheme-dev`（Debian/Ubuntu），\
             或通过 KF6_COLORSCHEME_INCLUDE_DIR 指定 KColorScheme 头文件目录。"
        );
    };
    config.include(&include_dir);

    // include_dir 形如 <prefix>/include/KF6/KColorScheme，回推 <prefix> 以探测库目录。
    // ancestors: 0=自身, 1=KF6, 2=include, 3=<prefix>。
    if let Some(prefix) = include_dir.ancestors().nth(3).map(Path::to_path_buf) {
        for lib_name in ["lib64", "lib"] {
            let lib_dir = prefix.join(lib_name);
            if lib_dir.is_dir() {
                println!("cargo:rustc-link-search=native={}", lib_dir.display());
            }
        }
    }
    println!("cargo:rustc-link-lib=KF6ColorScheme");

    // 原生桥源文件与头文件变更时重新编译。
    println!("cargo:rerun-if-changed=src/native/kde_color_scheme_bridge.cpp");
    println!("cargo:rerun-if-changed=src/native/kde_color_scheme_bridge.h");
    config.file("src/native/kde_color_scheme_bridge.cpp");
}

fn find_qt6_qmake() -> Option<PathBuf> {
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

fn select_qt6_build_info() -> Qt6BuildInfo {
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

fn configure_cpp_standard(config: &mut cpp_build::Config) {
    config.flag(CPP_STANDARD_FLAG);
}

/// Find qmetaobject's public-to-its-cpp!-macros shim header for the C++ signal
/// descriptors used by the editor's frame-submission bridge.
fn qmetaobject_include_dir() -> PathBuf {
    const QMETAOBJECT_DIR: &str = "qmetaobject-0.2.10";
    let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    for ancestor in manifest_dir.ancestors() {
        for candidate in [
            ancestor.join("vendor").join(QMETAOBJECT_DIR),
            ancestor.join("vendor").join("qmetaobject"),
        ] {
            if candidate.join("qmetaobject_rust.hpp").is_file() {
                return candidate;
            }
        }
    }

    let mut cargo_homes = Vec::new();
    if let Some(cargo_home) = std::env::var_os("CARGO_HOME") {
        cargo_homes.push(PathBuf::from(cargo_home));
    }
    if let Some(home) = std::env::var_os("HOME") {
        cargo_homes.push(PathBuf::from(home).join(".cargo"));
    }
    for cargo_home in cargo_homes {
        let registry_src = cargo_home.join("registry").join("src");
        let Ok(registries) = fs::read_dir(registry_src) else {
            continue;
        };
        for registry in registries.flatten() {
            let candidate = registry.path().join(QMETAOBJECT_DIR);
            if candidate.join("qmetaobject_rust.hpp").is_file() {
                return candidate;
            }
        }
    }

    panic!(
        "qmetaobject 0.2.10 source header qmetaobject_rust.hpp was not found; \
         install the locked crate in CARGO_HOME or provide it under vendor/"
    );
}

/// Find the Qt6 lrelease tool for compiling .ts → .qm translation files.
fn find_lrelease() -> Option<PathBuf> {
    if let Ok(lrelease) = std::env::var("LRELEASE") {
        let path = PathBuf::from(lrelease);
        if path.exists() {
            return Some(path);
        }
    }

    // Try to find lrelease alongside qmake
    if let Some(qmake) = find_qt6_qmake() {
        if let Some(bin_dir) = qmake.parent() {
            let candidate = bin_dir.join("lrelease");
            if candidate.exists() {
                return Some(candidate);
            }
            // Some distros use lrelease6
            let candidate6 = bin_dir.join("lrelease6");
            if candidate6.exists() {
                return Some(candidate6);
            }
        }
    }

    // Try common names on PATH and /run/host
    let host_candidates = [
        "lrelease6",
        "lrelease-qt6",
        "lrelease",
        "/usr/lib/qt6/bin/lrelease",
        "/usr/lib/qt6/bin/lrelease6",
        "/usr/libexec/qt6/lrelease",
        "/run/host/usr/lib64/qt6/bin/lrelease",
        "/run/host/usr/lib64/qt6/bin/lrelease6",
        "/run/host/usr/bin/lrelease6",
        "/run/host/usr/bin/lrelease-qt6",
    ];
    for name in &host_candidates {
        let path = PathBuf::from(name);
        let mut cmd = Command::new(&path);
        cmd.arg("-version");
        if path.starts_with("/run/host") {
            cmd.env("LD_LIBRARY_PATH", "/run/host/usr/lib64");
        }
        if let Ok(output) = cmd.output() {
            if output.status.success() {
                return Some(path);
            }
        }
    }

    None
}

/// Compile .ts translation files to .qm using lrelease.
/// Returns the list of generated .qm file paths.
fn compile_translations() -> Vec<PathBuf> {
    let i18n_dir = Path::new("i18n");
    let mut qm_files = Vec::new();

    // Ensure the i18n directory exists
    if !i18n_dir.exists() {
        return qm_files;
    }

    // Check if there are .ts files that need compilation
    let has_ts_files = fs::read_dir(i18n_dir)
        .ok()
        .map(|entries| {
            entries
                .flatten()
                .any(|e| e.path().extension().is_some_and(|ext| ext == "ts"))
        })
        .unwrap_or(false);

    if !has_ts_files {
        return qm_files;
    }

    // Find lrelease — required when .ts files exist
    let Some(lrelease) = find_lrelease() else {
        panic!(
            "lrelease not found but .ts translation files exist in i18n/. \
             Install qt6-qttools-devel (or qt6-tools on some distros) or set the LRELEASE env var. \
             The .qm files are required by the embedded qrc resource."
        );
    };

    println!("cargo:warning=Using lrelease: {}", lrelease.display());

    // Compile each .ts file
    if let Ok(entries) = fs::read_dir(i18n_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "ts") {
                let qm_path = path.with_extension("qm");
                println!("cargo:rerun-if-changed={}", path.display());

                let mut cmd = Command::new(&lrelease);
                cmd.arg(&path)
                    .arg("-qm")
                    .arg(&qm_path)
                    .arg("-compress")
                    .arg("-removeidentical");
                // When lrelease lives under /run/host/usr, it needs LD_LIBRARY_PATH
                if lrelease.starts_with("/run/host") {
                    cmd.env("LD_LIBRARY_PATH", "/run/host/usr/lib64");
                }
                let output = cmd.output();

                match output {
                    Ok(out) => {
                        if out.status.success() {
                            println!(
                                "cargo:warning=Compiled {} → {}",
                                path.display(),
                                qm_path.display()
                            );
                            qm_files.push(qm_path);
                        } else {
                            let stderr = String::from_utf8_lossy(&out.stderr);
                            panic!("lrelease failed for {}: {}", path.display(), stderr);
                        }
                    }
                    Err(e) => {
                        panic!("Failed to run lrelease on {}: {}", path.display(), e);
                    }
                }
            }
        }
    }

    qm_files
}

fn main() {
    let qt_info = select_qt6_build_info();

    // Issue #1072：CXX-Qt 生成 QObject 的 C++ 侧（逐域迁移）。每迁移一个域就把
    // 它的源文件加进 files()；尚未迁移的域继续走 qmetaobject，两套绑定可以同时
    // 存在于同一个二进制里。CxxQtBuilder 自动处理 Qt 头文件/链接与 moc。
    // Issue #1072 评论 D11：文件清单只维护在 cxxqt_bridge_files.txt 一份。
    let bridge_files: Vec<String> = include_str!("cxxqt_bridge_files.txt")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| format!("src/{line}"))
        .collect();
    println!("cargo:rerun-if-changed=cxxqt_bridge_files.txt");
    cxx_qt_build::CxxQtBuilder::new()
        .files(&bridge_files)
        .build();

    // Compile .ts → .qm translation files
    let _qm_files = compile_translations();

    // Pages
    println!("cargo:rerun-if-changed=qml/main.qml");
    println!("cargo:rerun-if-changed=qml/SettingsDialog.qml");
    println!("cargo:rerun-if-changed=qml/KdeSettingsPage.qml");
    println!("cargo:rerun-if-changed=qml/ActionRegistryPage.qml");
    println!("cargo:rerun-if-changed=qml/SyncPage.qml");
    println!("cargo:rerun-if-changed=qml/AppController.qml");
    println!("cargo:rerun-if-changed=qml/ProjectController.qml");
    println!("cargo:rerun-if-changed=qml/StarMapController.qml");
    println!("cargo:rerun-if-changed=qml/ProjectHomePage.qml");
    println!("cargo:rerun-if-changed=qml/StatsPreviewPage.qml");
    println!("cargo:rerun-if-changed=qml/MotionDisclosure.qml");
    println!("cargo:rerun-if-changed=qml/StarMapPage.qml");
    println!("cargo:rerun-if-changed=qml/StarMapWorkspace.qml");
    println!("cargo:rerun-if-changed=qml/StarMapBacklinkOverlay.qml");
    // Issue #822: 递归内容容器，替代已删除的 StarMapScene.qml
    println!("cargo:rerun-if-changed=qml/StarMapSceneContent.qml");
    println!("cargo:rerun-if-changed=qml/StarMapCanvas.qml");
    // Issue #929: 独立画布的活动场景
    println!("cargo:rerun-if-changed=qml/StarMapActiveScene.qml");
    // Issue #949: 星图穿越过渡的演出状态（唯一时间线）
    println!("cargo:rerun-if-changed=qml/StarMapViewportMotion.qml");
    // Issue #832: 星图唯一原始输入路由
    println!("cargo:rerun-if-changed=qml/StarMapInputRouter.qml");
    println!("cargo:rerun-if-changed=qml/StarMapGraphController.qml");
    // Issue #984: 普通节点卡片统一度量函数
    println!("cargo:rerun-if-changed=qml/StarMapNodeMetrics.js");
    // Issue #984: 平台文本排版测量组件
    println!("cargo:rerun-if-changed=qml/StarMapNodeMeasurer.qml");
    // Issue #798: 星图鼠标交互状态机
    println!("cargo:rerun-if-changed=qml/StarMapInteractionController.qml");
    // Issue #796 评论 5886483653: 子星图 Embed 组件
    println!("cargo:rerun-if-changed=qml/StarMapEmbed.qml");
    // Issue #822 评论 5972557963: 跨层连线的宿主规划（纯路径算法）
    println!("cargo:rerun-if-changed=qml/StarMapPathPlanner.js");
    println!("cargo:rerun-if-changed=qml/WritingWorkspace.qml");
    println!("cargo:rerun-if-changed=qml/WritingTreeController.qml");
    // Issue #833 复核3：章节导航内容组件，与 WritingWorkspace 同批重编译。
    println!("cargo:rerun-if-changed=qml/WritingChapterNavigation.qml");
    println!("cargo:rerun-if-changed=qml/EditorController.qml");
    // Issue #977：全窗口桌面顶栏，与 main.qml 同批重编译；旧工作台外壳组件已删除。
    println!("cargo:rerun-if-changed=qml/DesktopTopBar.qml");
    println!("cargo:rerun-if-changed=qml/WritingFormatGroup.qml");
    println!("cargo:rerun-if-changed=qml/WritingToolRail.qml");
    println!("cargo:rerun-if-changed=qml/PaneFoldButton.qml");
    // Issue #829：底部状态栏 + 左树分组头
    println!("cargo:rerun-if-changed=qml/WritingStatusBar.qml");
    println!("cargo:rerun-if-changed=qml/WritingTreeGroupHeader.qml");
    // Issue #790 评论 5875963057: 全局顶栏公共入口组件
    println!("cargo:rerun-if-changed=qml/GlobalTopActions.qml");
    println!("cargo:rerun-if-changed=qml/GlobalSearchOverlay.qml");
    println!("cargo:rerun-if-changed=qml/EditorContextMenu.qml");
    println!("cargo:rerun-if-changed=qml/ChapterLinksDialog.qml");
    println!("cargo:rerun-if-changed=qml/TagsPanel.qml");
    println!("cargo:rerun-if-changed=qml/AnnotationLinkPicker.qml");
    println!("cargo:rerun-if-changed=qml/StarMapToolRail.qml");
    println!("cargo:rerun-if-changed=qml/StarMapToolDrawer.qml");
    // Issue #904：编辑区视口层组件，WritingWorkspace 直接实例化，纳入重编译列表。
    println!("cargo:rerun-if-changed=qml/EditorViewport.qml");
    println!("cargo:rerun-if-changed=qml/RightDrawer.qml");
    println!("cargo:rerun-if-changed=qml/AgentCliPicker.qml");
    println!("cargo:rerun-if-changed=qml/AiToolPanel.qml");
    println!("cargo:rerun-if-changed=qml/AiConversationView.qml");
    // Issue #1030：原生星图 QSG 着色器随 qrc 打包，任一 qsb 变化都重新生成资源。
    println!("cargo:rerun-if-changed=src/native/shaders/starmap_edge.vert.qsb");
    println!("cargo:rerun-if-changed=src/native/shaders/starmap_edge.frag.qsb");
    println!("cargo:rerun-if-changed=src/native/shaders/starmap_object.vert.qsb");
    println!("cargo:rerun-if-changed=src/native/shaders/starmap_object.frag.qsb");
    println!("cargo:rerun-if-changed=src/native/shaders/starmap_grid.vert.qsb");
    println!("cargo:rerun-if-changed=src/native/shaders/starmap_grid.frag.qsb");
    println!("cargo:rerun-if-env-changed=QSB");
    emit_qsb_validation();
    println!("cargo:rerun-if-changed=qml/DesktopLayoutState.qml");
    println!("cargo:rerun-if-changed=qml/StarMapNavigationTree.qml");
    println!("cargo:rerun-if-changed=qml/StarMapTreeRow.qml");
    println!("cargo:rerun-if-changed=qml/StarMapLibraryPanel.qml");
    println!("cargo:rerun-if-changed=qml/CorrectionPanel.qml");
    // Issue #757 评论 5818193510 第 5 点：同步冲突解决面板。
    println!("cargo:rerun-if-changed=qml/SyncConflictPanel.qml");
    println!("cargo:rerun-if-changed=qml/HubPageFrame.qml");
    println!("cargo:rerun-if-changed=qml/HubPageHeader.qml");
    println!("cargo:rerun-if-changed=qml/HubContentGrid.qml");
    println!("cargo:rerun-if-changed=qml/CardCollectionPage.qml");
    // Issue #827：作品卡与「+」卡都是作品网格成员，一起纳入重编译列表。
    println!("cargo:rerun-if-changed=qml/ProjectCard.qml");
    println!("cargo:rerun-if-changed=qml/ProjectHomePage.qml");
    println!("cargo:rerun-if-changed=qml/StatCard.qml");
    // Issue #946：统计页 Explorer 主体组件，与 StatsPreviewPage 同批重编译。
    println!("cargo:rerun-if-changed=qml/StatsPeriodCard.qml");
    println!("cargo:rerun-if-changed=qml/StatsRecordPanel.qml");
    // Issue #976：展开区的时间范围热力图（折线趋势组件已移除）。
    println!("cargo:rerun-if-changed=qml/StatsCalendarHeatmap.qml");
    println!("cargo:rerun-if-changed=qml/DashboardGrid.qml");
    println!("cargo:rerun-if-changed=qml/DashboardSection.qml");
    // Components
    // Issue #965：稳定界面的轻量交互动效组件。
    println!("cargo:rerun-if-changed=qml/MotionTokens.qml");
    println!("cargo:rerun-if-changed=qml/MotionToolButton.qml");
    println!("cargo:rerun-if-changed=qml/MotionDialog.qml");
    println!("cargo:rerun-if-changed=qml/MotionMenu.qml");
    println!("cargo:rerun-if-changed=qml/SectionHeader.qml");
    println!("cargo:rerun-if-changed=qml/DesktopWheelScrollHandler.qml");
    println!("cargo:rerun-if-changed=qml/StatusPill.qml");
    println!("cargo:rerun-if-changed=qml");
    println!("cargo:rerun-if-changed=qml/fonts");
    if let Ok(entries) = fs::read_dir("qml") {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "qml") {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }
    println!("cargo:rerun-if-changed=resources/icons/sujian.svg");
    println!("cargo:rerun-if-changed=resources/icons/top-search.svg");
    println!("cargo:rerun-if-changed=resources/icons/top-settings.svg");
    println!("cargo:rerun-if-changed=resources/icons/top-sync.svg");
    println!("cargo:rerun-if-changed=resources/icons/starmap-add.svg");
    println!("cargo:rerun-if-changed=resources/icons/starmap-close.svg");
    println!("cargo:rerun-if-changed=resources/icons/starmap-chevron-left.svg");
    println!("cargo:rerun-if-changed=resources/icons/starmap-chevron-right.svg");
    // i18n translation files
    if let Ok(entries) = fs::read_dir("i18n") {
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .extension()
                .is_some_and(|ext| ext == "ts" || ext == "qm")
            {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }

    // Recursively scan src/**/*.rs for files containing cpp! macros.
    // rust-cpp's build.rs must re-scan these files whenever they change,
    // otherwise the cpp! metadata becomes stale and causes
    // "This cpp! macro is not found in the library's rust-cpp metadata" errors.
    if let Ok(entries) = walkdir("src", "rs") {
        for path in &entries {
            if let Ok(content) = fs::read_to_string(path) {
                if content.contains("cpp!") {
                    println!("cargo:rerun-if-changed={}", path);
                }
            }
        }
    }

    let mut config = cpp_build::Config::new();
    configure_cpp_standard(&mut config);
    // Issue #1072 E14：真实 QQmlEngine 的换行守卫测试需要 QML 头文件。
    // cpp! 的「原样包含」块会被拼进 `namespace rustcpp` 内部，包含后的 Qt
    // 类型会被限定成 rustcpp::QQmlEngine；用编译器 -include 才能落在所有
    // 声明之前的文件作用域。
    for header in [
        "QByteArray",
        "QMessageLogContext",
        "QQmlComponent",
        "QQmlContext",
        "QQmlEngine",
        "QQmlError",
        "QStringList",
        "QUrl",
    ] {
        config.flag("-include");
        config.flag(header);
    }
    println!("cargo:rerun-if-env-changed=CARGO_HOME");
    let qmetaobject_dir = qmetaobject_include_dir();
    println!(
        "cargo:rerun-if-changed={}",
        qmetaobject_dir.join("qmetaobject_rust.hpp").display()
    );
    config.include(qmetaobject_dir);
    config.include("src/sujian_editor_item");
    println!("cargo:rerun-if-changed=src/sujian_editor_item/handwriting_software.hpp");
    qt_info.apply_to(&mut config);
    // Issue #912: KDE 应用配色方案切换桥需要 KF6 ColorScheme 头文件与链接。
    configure_kf6_colorscheme(&mut config);
    println!(
        "cargo:warning=Linux Qt binding selected Qt {} via {}",
        qt_info.version, qt_info.source
    );
    println!("cargo:warning=Linux Qt C++ standard: {CPP_STANDARD_FLAG}");
    println!(
        "cargo:warning=Linux Qt include path: {}",
        format_paths(&qt_info.include_paths)
    );
    println!(
        "cargo:warning=Linux Qt library path: {}",
        format_paths(&qt_info.library_paths)
    );
    // Verify that zh_CN.qm was generated
    let zh_cn_qm = Path::new("i18n/zh_CN.qm");
    if !zh_cn_qm.exists() {
        panic!(
            "i18n/zh_CN.qm not found after build. Ensure lrelease successfully compiled the translation files."
        );
    }

    // ===== 注入编译时环境变量（诊断 manifest 身份信息） =====
    inject_build_env_vars();

    // Issue #707 评论 5723616999: bin+lib 模式 — 只 build lib.rs。
    // lib.rs 声明所有 pub mod（backend/editor/app_main_cpp/...），包含
    // main.rs 的所有 cpp! 块（移到 app_main_cpp 模块）。main.rs 不再有
    // cpp! 宏，只调用 lib 的 pub 函数。这样 cpp_build 只需扫描 lib.rs 一次，
    // 覆盖所有 cpp! 宏，避免两次 build 的 clean_artifacts() 冲突。
    config.build("src/lib.rs");
}

/// 注入编译时环境变量，供源码中 `env!("KEY")` 读取。
///
/// 这些变量构成诊断包的 buildKey 和 manifest 身份信息：
/// - GIT_COMMIT_SHA：优先读 SUJIAN_GIT_COMMIT_SHA 环境变量，dev 构建回退 git rev-parse，失败时 "unknown"
/// - BUILD_PROFILE：debug 或 release，debug 为默认
/// - RUSTC_VERSION：rustc 版本字符串，失败时 "unknown"
/// - PACKAGE_TYPE：rpm/deb/AppImage/dev，默认 "dev"
/// - BUILD_KEY：组合 `${appVersion}-${gitSha}-${packageType}-${buildProfile}` 格式
///
/// Issue #710 评论 5731145076: release 构建身份失败保护。
/// 正式 release 包必须有有效 git sha，否则无法追源码。release 模式下
/// git_sha 仍为 "unknown" 时直接 panic，不生成无法追源的正式包。
/// debug 模式允许 "unknown"（本地无 git 环境的 dev 构建场景）。
fn inject_build_env_vars() {
    println!("cargo:rerun-if-env-changed=SUJIAN_GIT_COMMIT_SHA");
    println!("cargo:rerun-if-env-changed=SUJIAN_PACKAGE_TYPE");

    // 优先读取显式传入的 git SHA（RPM 打包时由 build-rpm.sh 在仓库根目录计算）
    let git_sha = std::env::var("SUJIAN_GIT_COMMIT_SHA")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            // dev 本地构建才允许回退到 git rev-parse
            Command::new("git")
                .args(["rev-parse", "--short", "HEAD"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "unknown".to_string())
        });

    let build_profile = if std::env::var("PROFILE").as_deref() == Ok("release") {
        "release"
    } else {
        "debug"
    };

    // Issue #710 评论 5731145076: release 构建身份失败保护。
    // 正式 release 包必须有有效 git sha，否则无法追源码。release 模式下
    // git_sha 仍为 "unknown" 时直接 panic，不生成无法追源的正式包。
    // debug 模式允许 "unknown"（本地无 git 环境的 dev 构建场景）。
    if git_sha == "unknown" && build_profile == "release" {
        panic!(
            "正式 release 包必须有有效 git sha，但 git_sha 为 \"unknown\"。\
             请在 git 仓库内构建，或通过 SUJIAN_GIT_COMMIT_SHA 环境变量显式传入有效 sha。\
             无法追源码的正式包不允许发布。"
        );
    }

    let rustc_version = Command::new("rustc")
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string());

    let package_type = std::env::var("SUJIAN_PACKAGE_TYPE")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "dev".to_string());

    let app_version = env!("CARGO_PKG_VERSION");

    let build_key = format!(
        "{}-{}-{}-{}",
        app_version, git_sha, package_type, build_profile
    );

    println!("cargo:rustc-env=GIT_COMMIT_SHA={}", git_sha);
    println!("cargo:rustc-env=BUILD_PROFILE={}", build_profile);
    println!("cargo:rustc-env=RUSTC_VERSION={}", rustc_version);
    println!("cargo:rustc-env=PACKAGE_TYPE={}", package_type);
    println!("cargo:rustc-env=BUILD_KEY={}", build_key);
}

/// Issue #1030：用 Qt Shader Tools 的 `qsb -d` 校验实际打包的二进制内容。
/// 工具缺失时安静跳过；诊断中的 shaderBuildToolValidated 保持 false，
/// 不把“资源存在”或“未验证”误报成“shader 已通过 GPU pipeline”。
fn emit_qsb_validation() {
    let Some(qsb) = find_qsb_tool() else { return };
    for (env_prefix, path, expected_stage) in [
        (
            "SUJIAN_EDGE_VERTEX_QSB",
            "src/native/shaders/starmap_edge.vert.qsb",
            "Vertex",
        ),
        (
            "SUJIAN_EDGE_FRAGMENT_QSB",
            "src/native/shaders/starmap_edge.frag.qsb",
            "Fragment",
        ),
        (
            "SUJIAN_OBJECT_VERTEX_QSB",
            "src/native/shaders/starmap_object.vert.qsb",
            "Vertex",
        ),
        (
            "SUJIAN_OBJECT_FRAGMENT_QSB",
            "src/native/shaders/starmap_object.frag.qsb",
            "Fragment",
        ),
        (
            "SUJIAN_GRID_VERTEX_QSB",
            "src/native/shaders/starmap_grid.vert.qsb",
            "Vertex",
        ),
        (
            "SUJIAN_GRID_FRAGMENT_QSB",
            "src/native/shaders/starmap_grid.frag.qsb",
            "Fragment",
        ),
    ] {
        let Some(info) = inspect_qsb(&qsb, path) else {
            println!("cargo:warning=无法用 qsb -d 验证 {path}");
            continue;
        };
        if info.stage != expected_stage {
            println!(
                "cargo:warning={path} 的 stage 是 {}，期望 {expected_stage}",
                info.stage
            );
            continue;
        }
        let ready = qtquick_glsl_ready(&info);
        if !ready {
            println!(
                "cargo:warning={path} 缺少 Qt Quick 所需的 Standard/Batchable GLSL 变体，\
                 请用 qsb -b --qt6 重新生成顶点着色器"
            );
        }
        println!("cargo:rustc-env={env_prefix}_STAGE={}", info.stage);
        println!(
            "cargo:rustc-env={env_prefix}_STANDARD_GLSL={}",
            info.standard_glsl.join(",")
        );
        println!(
            "cargo:rustc-env={env_prefix}_BATCHABLE_GLSL={}",
            info.batchable_glsl.join(",")
        );
        println!(
            "cargo:rustc-env={env_prefix}_SHADERS={}",
            info.shaders.join(";")
        );
        println!(
            "cargo:rustc-env={env_prefix}_QTQUICK_READY={}",
            if ready { "1" } else { "0" }
        );
    }
}

struct QsbInfo {
    stage: String,
    shaders: Vec<String>,
    standard_glsl: Vec<String>,
    batchable_glsl: Vec<String>,
}

fn qtquick_glsl_ready(info: &QsbInfo) -> bool {
    let required = ["100es", "120", "150"];
    match info.stage.as_str() {
        "Vertex" => required.iter().all(|version| {
            info.standard_glsl.iter().any(|item| item == version)
                && info.batchable_glsl.iter().any(|item| item == version)
        }),
        "Fragment" => required
            .iter()
            .all(|version| info.standard_glsl.iter().any(|item| item == version)),
        _ => false,
    }
}

fn find_qsb_tool() -> Option<PathBuf> {
    if let Ok(value) = std::env::var("QSB") {
        let path = PathBuf::from(value.trim());
        if path.is_file() {
            return Some(path);
        }
    }
    for candidate in [
        "qsb-qt6",
        "qsb",
        "/usr/lib64/qt6/bin/qsb",
        "/usr/lib/qt6/bin/qsb",
        "/usr/lib/x86_64-linux-gnu/qt6/bin/qsb",
        "/usr/bin/qsb-qt6",
    ] {
        let path = PathBuf::from(candidate);
        if path.is_file() {
            return Some(path);
        }
        if !candidate.contains('/') {
            if let Ok(output) = Command::new("which").arg(candidate).output() {
                if output.status.success() {
                    let found = String::from_utf8_lossy(&output.stdout).trim().to_string();
                    if !found.is_empty() {
                        return Some(PathBuf::from(found));
                    }
                }
            }
        }
    }
    None
}

fn inspect_qsb(qsb: &Path, path: &str) -> Option<QsbInfo> {
    let output = Command::new(qsb).arg("-d").arg(path).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut info = QsbInfo {
        stage: String::new(),
        shaders: Vec::new(),
        standard_glsl: Vec::new(),
        batchable_glsl: Vec::new(),
    };
    for line in text.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("Stage:") {
            info.stage = value.trim().to_string();
        }
        let Some(rest) = line.strip_prefix("Shader ") else {
            continue;
        };
        let Some((_, description)) = rest.split_once(": ") else {
            continue;
        };
        let description = description.trim();
        if !info.shaders.iter().any(|item| item == description) {
            info.shaders.push(description.to_string());
        }
        let (language_version, variant) =
            if let Some(value) = description.strip_suffix(" [Standard]") {
                (value, "standard")
            } else if let Some(value) = description.strip_suffix(" [Batchable]") {
                (value, "batchable")
            } else {
                continue;
            };
        let Some(glsl) = language_version.strip_prefix("GLSL ") else {
            continue;
        };
        let version = glsl.trim();
        let version = if version.starts_with("100") {
            "100es"
        } else {
            version
        };
        let target = if variant == "standard" {
            &mut info.standard_glsl
        } else {
            &mut info.batchable_glsl
        };
        if !target.iter().any(|item| item == version) {
            target.push(version.to_string());
        }
    }
    if info.stage.is_empty() || info.shaders.is_empty() || info.standard_glsl.is_empty() {
        return None;
    }
    Some(info)
}
