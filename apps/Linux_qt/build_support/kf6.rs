//! KF6 ColorScheme 头文件与链接探测（Issue #912）。
//!
//! KF6ColorScheme 不提供 pkg-config 文件，因此这里显式探测头文件目录。

use std::path::{Path, PathBuf};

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
pub(crate) fn configure_kf6_colorscheme(config: &mut cpp_build::Config) {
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
