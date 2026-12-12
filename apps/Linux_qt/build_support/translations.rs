//! `lrelease` 定位与 `.ts` → `.qm` 编译。
//!
//! 从 `build.rs` 按职责拆分：父文件只调用 [`compile_translations`]。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::qt_probe::find_qt6_qmake;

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
pub(crate) fn compile_translations() -> Vec<PathBuf> {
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
