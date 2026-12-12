//! 编译期环境变量注入：诊断 manifest 的 buildKey 与构建身份信息。
//!
//! 从 `build.rs` 按职责拆分，调用方仍是构建流程入口。

use std::process::Command;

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
pub(crate) fn inject_build_env_vars() {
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
