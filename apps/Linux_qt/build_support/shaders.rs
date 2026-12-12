//! Qt Shader Tools 的 `qsb -d` 入包校验（Issue #1030）。
//!
//! 从 `build.rs` 按职责拆分：本模块只做工具定位与 `.qsb` 内容解析，
//! 构建流程在父文件里决定何时调用。

use std::path::{Path, PathBuf};
use std::process::Command;

/// Issue #1030：用 Qt Shader Tools 的 `qsb -d` 校验实际打包的二进制内容。
/// 工具缺失时安静跳过；诊断中的 shaderBuildToolValidated 保持 false，
/// 不把“资源存在”或“未验证”误报成“shader 已通过 GPU pipeline”。
pub(crate) fn emit_qsb_validation() {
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
