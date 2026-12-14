//! 统一诊断导出 — 生成日志清单、manifest、公共运行信息和日志文件 zip 包。
//!
//! 平台特有附件由平台采集器交进来（[`PlatformAttachment`]），本模块不自己再
//! 定义一套诊断包格式。导出流程：
//! 1. flush barrier 确保前序日志落盘
//! 2. 复制日志文件到输出目录的 `logs/` 子目录
//! 3. 写入平台附件到输出目录
//! 4. 生成 `diagnostics_manifest.json`
//! 5. 打 zip 包

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::writer;

/// 平台采集器交进来的附件 — 平台特有数据（logcat、process_exits、jank 等）。
#[derive(Debug, Clone)]
pub struct PlatformAttachment {
    /// 相对输出目录的路径（如 `logcat.txt`、`process_exits.json`）。
    pub relative_path: String,
    /// 附件内容（已由平台采集器脱敏）。
    pub content: Vec<u8>,
}

/// 导出元数据 — 写入 `diagnostics_manifest.json`。
#[derive(Serialize)]
struct DiagnosticsManifest {
    schema_version: u32,
    platform: String,
    build_identity: String,
    exported_at: String,
    collection: CollectionStatus,
}

#[derive(Serialize)]
struct CollectionStatus {
    logs: LogCollectionStatus,
    attachments: Vec<String>,
}

/// 日志收集结果。除总状态外，明确记录本次包内实际包含哪些 build、
/// 覆盖的历史时间范围，以及读取/复制失败的文件名，避免只写一个 `logs=ok`
/// 却无法判断旧版本事故现场是否真的进包。
#[derive(Serialize)]
struct LogCollectionStatus {
    status: String,
    file_count: usize,
    builds: Vec<String>,
    first_log_time: Option<String>,
    last_log_time: Option<String>,
    levels: Vec<String>,
    missing_files: Vec<String>,
}

/// 导出诊断包到 `output_dir`，返回生成的 zip 文件路径。
///
/// 流程：flush → 复制日志 → 写附件 → 写 manifest → 打 zip。
/// 每次调用在输出目录使用独立暂存目录，完整归档才发布为带时间戳和唯一 ID 的 ZIP。
pub fn export_diagnostics(
    output_dir: &Path,
    platform_name: &str,
    build_key: &str,
    attachments: &[PlatformAttachment],
) -> Result<PathBuf, String> {
    // 1. flush barrier 确保前序日志落盘。
    if !writer::flush() {
        return Err("flush barrier failed; logs may be incomplete".to_string());
    }

    // 2. 准备临时目录。
    let timestamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    fs::create_dir_all(output_dir).map_err(|e| format!("create output_dir failed: {e}"))?;
    let temp_dir = tempfile::Builder::new()
        .prefix("sujian-diagnostics-stage-")
        .tempdir_in(output_dir)
        .map_err(|e| format!("create temp_dir failed: {e}"))?;

    // 3. 复制日志文件到 temp_dir/logs/。
    let logs_status = write_logs(temp_dir.path());

    // 4. 写平台附件。
    // Issue #670 评论 5651816143 修改 4：文本附件写入前统一调用 Rust `redact()` 脱敏。
    // Issue #717 评论 5741567193：附件脱敏按文件类型分流 —— .json 走结构化
    // `redact_json`（避免 KV 正则吃掉 JSON 引号），其他 UTF-8 文本走 `redact()`，
    // 非 UTF-8 原样。
    let mut attachment_names = Vec::new();
    let mut seen_paths = HashSet::new();
    for att in attachments {
        let relative = Path::new(&att.relative_path);
        let normalized: PathBuf = relative.components().collect();
        let mut components = relative.components();
        let first = components.next();
        let valid = !att.relative_path.contains('\\')
            && matches!(first, Some(Component::Normal(name)) if name != std::ffi::OsStr::new("logs") && name != std::ffi::OsStr::new("diagnostics_manifest.json"))
            && components.all(|component| matches!(component, Component::Normal(_)))
            && seen_paths.insert(normalized.clone());
        if !valid {
            return Err(format!("invalid attachment path: {}", att.relative_path));
        }
        let dest = temp_dir.path().join(normalized);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("create attachment parent failed: {e}"))?;
        }
        let redacted_content = redact_attachment_content(&att.content, &att.relative_path);
        fs::write(&dest, &redacted_content)
            .map_err(|e| format!("write attachment {} failed: {e}", att.relative_path))?;
        attachment_names.push(att.relative_path.clone());
    }

    // 5. 写 diagnostics_manifest.json。
    let manifest = DiagnosticsManifest {
        schema_version: 1,
        platform: platform_name.to_string(),
        build_identity: build_key.to_string(),
        exported_at: chrono::Utc::now().to_rfc3339(),
        collection: CollectionStatus {
            logs: logs_status,
            attachments: attachment_names,
        },
    };
    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("serialize manifest failed: {e}"))?;
    let manifest_path = temp_dir.path().join("diagnostics_manifest.json");
    fs::write(&manifest_path, manifest_json).map_err(|e| format!("write manifest failed: {e}"))?;

    // 6. 打 zip 包。
    let zip_name = format!(
        "sujian-diagnostics-{timestamp}-{}.zip",
        uuid::Uuid::new_v4()
    );
    let zip_path = output_dir.join(zip_name);
    let mut temporary_zip = tempfile::Builder::new()
        .prefix("sujian-diagnostics-")
        .suffix(".tmp")
        .tempfile_in(output_dir)
        .map_err(|e| format!("create zip temp file failed: {e}"))?;
    zip_directory(temp_dir.path(), temporary_zip.as_file_mut())?;
    temporary_zip
        .as_file()
        .sync_all()
        .map_err(|e| format!("sync zip failed: {e}"))?;
    temporary_zip
        .persist_noclobber(&zip_path)
        .map_err(|e| format!("publish zip failed: {}", e.error))?;

    Ok(zip_path)
}

/// 逐行脱敏 JSONL：合法 JSON 走结构化 `redact_json`，坏行才退回自由文本规则。
/// 以前对整份 JSONL 调 `redact` 会把 `body:` 误当正文键并吃掉字符串结束引号，
/// 产出不可解析的附件；这里保持每行 JSON 合法。
fn redact_jsonl(content: &str) -> String {
    let mut out = String::new();
    for (index, line) in content.lines().enumerate() {
        if index > 0 {
            out.push('\n');
        }
        match serde_json::from_str::<serde_json::Value>(line) {
            Ok(mut value) => {
                super::redact::redact_json(&mut value);
                match serde_json::to_string(&value) {
                    Ok(serialized) => out.push_str(&serialized),
                    Err(_) => out.push_str(&super::redact::redact(line)),
                }
            }
            Err(_) => out.push_str(&super::redact::redact(line)),
        }
    }
    if content.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// 复制 writer 已落盘的日志文件到 `dest_dir/logs/`，对内容做脱敏。
///
/// 收集本机仍保留的所有 build 日志（不只是当前 build），按时间排序复制；
/// 读取或写入失败的文件逐个记入 `missing_files`，不静默变成 `logs=ok`。
fn write_logs(dest_dir: &Path) -> LogCollectionStatus {
    let logs_dir = dest_dir.join("logs");
    if fs::create_dir_all(&logs_dir).is_err() {
        return LogCollectionStatus {
            status: "error".to_string(),
            file_count: 0,
            builds: Vec::new(),
            first_log_time: None,
            last_log_time: None,
            levels: Vec::new(),
            missing_files: vec!["<logs directory>".to_string()],
        };
    }
    let log_files = writer::log_files();
    if log_files.is_empty() {
        return LogCollectionStatus {
            status: "missing".to_string(),
            file_count: 0,
            builds: Vec::new(),
            first_log_time: None,
            last_log_time: None,
            levels: Vec::new(),
            missing_files: Vec::new(),
        };
    }

    let mut copied = 0usize;
    let mut missing_files = Vec::new();
    let mut builds = Vec::new();
    let mut levels = BTreeSet::new();
    let mut first_event_ms: Option<i64> = None;
    let mut last_event_ms: Option<i64> = None;
    for log_file in &log_files {
        let file_name = log_file
            .file_name()
            .unwrap_or_else(|| std::ffi::OsStr::new("unknown"))
            .to_string_lossy()
            .to_string();
        let content = match fs::read_to_string(log_file) {
            Ok(c) => c,
            Err(_) => {
                missing_files.push(file_name);
                continue;
            }
        };
        if let Some(build) = writer::log_file_build_key(log_file) {
            if !builds.iter().any(|existing| existing == &build) {
                builds.push(build);
            }
        }
        for line in content.lines() {
            let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else {
                continue;
            };
            if let Some(level) = event.get("level").and_then(serde_json::Value::as_str) {
                levels.insert(level.to_string());
            }
            if let Some(timestamp_ms) = event.get("ts").and_then(serde_json::Value::as_i64) {
                first_event_ms =
                    Some(first_event_ms.map_or(timestamp_ms, |first| first.min(timestamp_ms)));
                last_event_ms =
                    Some(last_event_ms.map_or(timestamp_ms, |last| last.max(timestamp_ms)));
            }
        }
        let redacted = redact_jsonl(&content);
        let dest = logs_dir.join(&file_name);
        if fs::write(&dest, redacted).is_err() {
            missing_files.push(file_name);
            continue;
        }
        copied += 1;
    }

    let status = if missing_files.is_empty() {
        "ok"
    } else if copied > 0 {
        "partial"
    } else {
        "error"
    };
    let first_time = first_event_ms
        .and_then(chrono::DateTime::<chrono::Utc>::from_timestamp_millis)
        .map(|time| time.to_rfc3339());
    let last_time = last_event_ms
        .and_then(chrono::DateTime::<chrono::Utc>::from_timestamp_millis)
        .map(|time| time.to_rfc3339());
    LogCollectionStatus {
        status: status.to_string(),
        file_count: copied,
        builds,
        first_log_time: first_time,
        last_log_time: last_time,
        levels: levels.into_iter().collect(),
        missing_files,
    }
}

/// 对附件内容做脱敏 — Issue #670 评论 5651816143 修改 4 / Issue #717 评论 5741567193。
///
/// 按文件类型分流：
/// - `.json` 后缀（大小写不敏感）：`serde_json::from_slice` → [`redact_json`] →
///   `to_vec_pretty`，保证脱敏后仍是合法 JSON。解析失败时输出合法的错误 JSON
///   附件，**不**把坏内容拿去跑文本正则后继续冒充 JSON。
/// - 其他 UTF-8 文本附件：走 [`redact::redact`]（现有行为，面向自由文本日志）。
/// - 非 UTF-8（二进制附件，如截图、protobuf）：原样返回。
///
/// `relative_path` 用于判断 `.json` 后缀和生成错误 JSON 中的 `original_filename`。
fn redact_attachment_content(content: &[u8], relative_path: &str) -> Vec<u8> {
    if relative_path.to_ascii_lowercase().ends_with(".json") {
        return redact_json_attachment(content, relative_path);
    }
    match std::str::from_utf8(content) {
        Ok(text) => super::redact::redact(text).into_bytes(),
        Err(_) => content.to_vec(),
    }
}

/// 对 JSON 附件做结构化脱敏 — Issue #717 评论 5741567193。
///
/// 解析成功 → `redact_json` → `to_vec_pretty`；解析失败 → 合法错误 JSON。
fn redact_json_attachment(content: &[u8], relative_path: &str) -> Vec<u8> {
    match serde_json::from_slice::<serde_json::Value>(content) {
        Ok(mut value) => {
            super::redact::redact_json(&mut value);
            serde_json::to_vec_pretty(&value)
                .unwrap_or_else(|_| error_attachment_json(relative_path))
        }
        Err(_) => error_attachment_json(relative_path),
    }
}

/// 生成合法的错误 JSON 附件 — JSON 解析失败时用，确保产出可被 serde_json 解析。
fn error_attachment_json(relative_path: &str) -> Vec<u8> {
    let err = serde_json::json!({
        "error": "diagnostics attachment json parse failed",
        "original_filename": relative_path,
    });
    serde_json::to_vec(&err)
        .unwrap_or_else(|_| b"{\"error\":\"diagnostics attachment json parse failed\"}".to_vec())
}

/// 把目录打 zip 包。使用标准 zip crate 的 Deflate 压缩，
/// 诊断日志是 JSONL/文本，Deflate 对这种重复字段非常有效。
fn zip_directory(source_dir: &Path, file: &mut fs::File) -> Result<(), String> {
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(6));

    let mut entries = collect_entries(source_dir, source_dir)?;
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    for (name, path) in entries {
        let zip_name = name.replace('\\', "/");
        zip.start_file(zip_name, options)
            .map_err(|e| format!("zip start_file failed: {e}"))?;
        let mut source =
            fs::File::open(path).map_err(|e| format!("open zip source failed: {e}"))?;
        std::io::copy(&mut source, &mut zip).map_err(|e| format!("zip write failed: {e}"))?;
    }

    zip.finish()
        .map_err(|e| format!("zip finish failed: {e}"))?;
    Ok(())
}

/// 递归收集目录下所有文件路径。写 ZIP 时逐个流式读取内容。
type CollectResult = Result<Vec<(String, PathBuf)>, String>;

fn collect_entries(base: &Path, dir: &Path) -> CollectResult {
    let mut result = Vec::new();
    let entries = fs::read_dir(dir).map_err(|e| format!("read_dir failed: {e}"))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("read_dir entry failed: {e}"))?;
        let path = entry.path();
        if path.is_file() {
            let rel = path
                .strip_prefix(base)
                .map_err(|e| format!("strip_prefix failed: {e}"))?
                .to_string_lossy()
                .to_string();
            result.push((rel, path));
        } else if path.is_dir() {
            let sub = collect_entries(base, &path)?;
            result.extend(sub);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests;
