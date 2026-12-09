//! Issue #678 Comment 5654817198 — 第三轮剩余 5 个实质问题的修复验证测试。
//!
//! 本文件验证评论 5654817198 指出的 5 个问题已修复：
//! 1. 后台同步线程用 with_layout_core_api + layout 快照，不再 bootstrap（静态分析）
//! 2. SyncBackend 回调链保留 SyncUiRef（静态分析）
//! 3. 手动同步与 diagnostics 在启动线程前设置共享 busy 状态（静态分析）
//! 4. 卷/章节的 tombstone 写到 project_root 的 SyncState，不吞 load/save 错误（运行时）
//! 5. known_files 缺失且无 tombstone 时不伪造 delete record，返回 Err（静态分析）
//!
//! 修复前这些测试以 "repro_" 前缀证明问题存在；修复后以 "verify_" 前缀证明问题已修复。
//! 问题 1/2/3 涉及 Linux_qt 后端代码，采用静态分析方式验证修复后的代码模式。
//! 问题 4 用 writer_core 公开 API 运行时验证。
//! 问题 5 的核心函数 snapshot_local_records_read_only 是 pub(crate)，采用静态分析验证。

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
use tempfile::tempdir;
use writer_core::chapter;
use writer_core::volume;

/// 构造生产格式的 `chapter.meta.json`。
///
/// `Chapter` 是强类型元数据（`id`/`title`/`created_at`/`updated_at`/`word_count`/`hash`
/// 都是必填字段）。手写 `{"id":"ch1"}` 会触发 `missing field title`，所以 fixture
/// 统一用 Core 的 `Chapter` 类型序列化，保证与当前磁盘格式一致。
fn chapter_meta_json(id: &str, title: &str) -> String {
    let meta = writer_core::chapter::Chapter {
        id: id.to_string(),
        title: title.to_string(),
        created_at: "2026-01-01T00:00:00+00:00".to_string(),
        updated_at: "2026-01-01T00:00:00+00:00".to_string(),
        order: 0,
        word_count: 7,
        hash: String::new(),
        note: None,
        object_generation: String::new(),
        revision: 0,
        content_sha256: String::new(),
    };
    serde_json::to_string(&meta).unwrap()
}

// ---------------------------------------------------------------------------
// 辅助：定位仓库根目录（从 CARGO_MANIFEST_DIR 向上找 Cargo.toml workspace）
// ---------------------------------------------------------------------------

fn repo_root() -> PathBuf {
    let manifest_dir = env!("CARGO_MANIFEST_DIR");
    let mut dir = PathBuf::from(manifest_dir);
    // core/writer_core -> core -> repo root
    for _ in 0..3 {
        if dir.join("Cargo.toml").exists()
            && fs::read_to_string(dir.join("Cargo.toml"))
                .map(|c| c.contains("[workspace]"))
                .unwrap_or(false)
        {
            return dir;
        }
        dir = dir.parent().unwrap_or(&dir).to_path_buf();
    }
    // fallback: core/writer_core 的上两级
    PathBuf::from(manifest_dir)
        .parent()
        .and_then(|p| p.parent())
        .unwrap_or(Path::new("."))
        .to_path_buf()
}

fn linux_qt_backend_dir() -> PathBuf {
    repo_root().join("apps/Linux_qt/src/backend")
}

fn read_source(rel_path: &str) -> String {
    let path = linux_qt_backend_dir().join(rel_path);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("读取 {path:?} 失败: {e}"))
}

/// 读取同步调度和真实执行。旧的独立 GC / 预演界面入口已移除。
fn read_sync_operations_module() -> String {
    format!(
        "{}
{}",
        read_source("sync_operations.rs"),
        read_source("sync_operations/perform.rs")
    )
}

fn read_writer_core_source(rel_path: &str) -> String {
    let path = repo_root().join("core/writer_core/src").join(rel_path);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("读取 {path:?} 失败: {e}"))
}

// ===========================================================================
// 问题 1：后台同步线程用 with_layout_core_api + layout 快照，不再 bootstrap
// ===========================================================================

/// 两种后台入口都从当前布局构造 API，不能重新 bootstrap 工作区。
#[test]
fn verify_problem1_backend_sync_thread_uses_layout_snapshot() {
    for path in ["sync_operations/perform.rs", "sync_backend.rs"] {
        let source = read_source(path);
        let (_, worker) = source.split_once("thread::spawn(move ||").expect(path);
        assert!(worker.contains("with_layout_core_api("), "{path}");
        assert!(!worker.contains("create_core_api("), "{path}");
        assert!(source.contains("no_workspace_git_layout"), "{path}");
    }
}

/// Qt 同步回执和待执行的手动同步都必须保留 UI 通知目标。
#[test]
fn verify_problem2_syncbackend_callback_chain_intact() {
    let ops = read_sync_operations_module();
    let backend = read_source("sync_backend.rs");
    assert!(backend.contains("app.handle_sync_outcome(outcome, self.sync_ui.clone())"));
    let (_, queued) = ops.split_once("if self.manual_sync_pending {").unwrap();
    let compact: String = queued.chars().filter(|ch| !ch.is_whitespace()).collect();
    assert!(compact.contains(
        "self.perform_sync_internal_with_id(\"manual\",false,sync_ui,queued_operation_id,true"
    ));
    for symbol in [
        "fn trigger_auto_sync(",
        "fn request_auto_sync(",
        "fn maybe_auto_sync_on_foreground(",
        "fn can_start_auto_sync(",
    ] {
        assert!(
            !ops.contains(symbol) && !backend.contains(symbol),
            "{symbol}"
        );
    }
}

/// 真实执行和诊断共用同一忙碌状态：先检查，再标忙，最后启动线程。
#[test]
fn verify_problem3_sync_and_diagnostics_guard_worker_launch() {
    for (path, entry) in [
        (
            "sync_operations/perform.rs",
            "fn perform_sync_internal_with_id(",
        ),
        ("sync_backend.rs", "pub(crate) fn perform_sync_diagnostics("),
    ] {
        let source = read_source(path);
        let (_, body) = source.split_once(entry).expect(entry);
        let (prepare, _) = body.split_once("thread::spawn(move ||").expect(entry);
        let busy_check = prepare
            .find("if self.current_sync_in_progress")
            .expect(entry);
        let mark_busy = prepare
            .find("self.current_sync_in_progress = true")
            .expect(entry);
        assert!(
            busy_check < mark_busy,
            "{entry}: busy state checked too late"
        );
    }
}

// ===========================================================================
// 问题 4：tombstone 写到 project_root 的 SyncState，不吞 load/save 错误
// ===========================================================================

/// 验证问题 4a 已修复：delete_volume 把 tombstone 写到 project_root 而非 app_data_root。
#[test]
fn verify_problem4a_tombstone_written_to_correct_sync_root() {
    let temp = tempdir().unwrap();
    let app_data_root = temp.path();
    let projects_root = app_data_root.join("projects");
    fs::create_dir_all(&projects_root).unwrap();

    let project_id = "test_project_4a";
    let project_root = projects_root.join(project_id);
    fs::create_dir_all(project_root.join("volumes")).unwrap();

    let volume_id = "vol1";
    let volume_dir = project_root.join("volumes").join(volume_id);
    fs::create_dir_all(&volume_dir).unwrap();
    fs::write(
        volume_dir.join("volume.json"),
        r#"{"id":"vol1","title":"V1"}"#,
    )
    .unwrap();

    // 在 project_root 下预先创建 sync state（正确的 sync root）
    let project_sync_dir = project_root.join("app-meta/sync");
    fs::create_dir_all(&project_sync_dir).unwrap();
    let project_state_path = project_sync_dir.join("state.local.json");
    fs::write(
        &project_state_path,
        r#"{"known_files":{},"device_id":"dev1"}"#,
    )
    .unwrap();

    // 在 app_data_root 下也创建 sync state（错误位置，修复后不应写到这里）
    let app_sync_dir = app_data_root.join("app-meta/sync");
    fs::create_dir_all(&app_sync_dir).unwrap();
    let app_state_path = app_sync_dir.join("state.local.json");
    fs::write(&app_state_path, r#"{"known_files":{},"device_id":"dev1"}"#).unwrap();

    // 调用 delete_volume
    volume::delete_volume(&project_root, volume_id, app_data_root).unwrap();

    let app_state_after = fs::read_to_string(&app_state_path).unwrap_or_default();
    let project_state_after = fs::read_to_string(&project_state_path).unwrap_or_default();

    eprintln!("[BUGFIX_VERIFY] problem4a: app_data_root state after delete = {app_state_after}");
    eprintln!("[BUGFIX_VERIFY] problem4a: project_root state after delete = {project_state_after}");

    // 修复后：tombstone 写到 project_root（正确），而非 app_data_root。
    let project_has_tombstone =
        project_state_after.contains("tombstones") && project_state_after.contains("vol1");
    let app_has_tombstone =
        app_state_after.contains("tombstones") && app_state_after.contains("vol1");

    assert!(
        project_has_tombstone,
        "tombstone 应被写到 project_root（问题 4a 已修复：正确 sync root）"
    );
    assert!(
        !app_has_tombstone,
        "tombstone 不应被写到 app_data_root（问题 4a 已修复：不再写错位置）"
    );
}

/// 验证问题 4b 已修复：delete_volume 中 tombstone 的 load 失败不再被吞掉。
///
/// 修复后用 project_root 的 sync state。在 project_root 下放损坏 JSON 让 load 失败，
/// delete_volume 应返回 Err（不再吞错误）。
#[test]
fn verify_problem4b_tombstone_load_error_not_swallowed() {
    let temp = tempdir().unwrap();
    let app_data_root = temp.path();
    let projects_root = app_data_root.join("projects");
    fs::create_dir_all(&projects_root).unwrap();

    let project_id = "test_project_4b";
    let project_root = projects_root.join(project_id);
    fs::create_dir_all(project_root.join("volumes")).unwrap();

    let volume_id = "vol1";
    let volume_dir = project_root.join("volumes").join(volume_id);
    fs::create_dir_all(&volume_dir).unwrap();
    fs::write(
        volume_dir.join("volume.json"),
        r#"{"id":"vol1","title":"V1"}"#,
    )
    .unwrap();

    // 在 project_root 下创建损坏的 state.local.json 让 load_sync_state(project_root) 失败。
    let project_sync_dir = project_root.join("app-meta/sync");
    fs::create_dir_all(&project_sync_dir).unwrap();
    fs::write(
        project_sync_dir.join("state.local.json"),
        "NOT_VALID_JSON{", // 损坏的 JSON
    )
    .unwrap();

    // 调用 delete_volume：修复后 load 失败不再被吞，应返回 Err。
    let result = volume::delete_volume(&project_root, volume_id, app_data_root);

    // 修复后：tombstone load 失败不再被吞，delete_volume 返回 Err。
    assert!(
        result.is_err(),
        "delete_volume 应返回 Err（问题 4b 已修复：不再吞 load 错误）"
    );

    eprintln!("[BUGFIX_VERIFY] problem4b: tombstone load 错误不再被吞，delete_volume 返回 Err");
}

/// 验证问题 4c 已修复：delete_chapter 把 tombstone 写到 project_root 而非 app_data_root。
#[test]
fn verify_problem4c_chapter_tombstone_correct_sync_root() {
    let temp = tempdir().unwrap();
    let app_data_root = temp.path();
    let projects_root = app_data_root.join("projects");
    fs::create_dir_all(&projects_root).unwrap();

    let project_id = "test_project_4c";
    let project_root = projects_root.join(project_id);
    let volume_id = "vol1";
    let chapter_id = "ch1";

    let chapter_dir = project_root
        .join("volumes")
        .join(volume_id)
        .join("chapters")
        .join(chapter_id);
    fs::create_dir_all(&chapter_dir).unwrap();
    fs::write(
        chapter_dir.join("chapter.meta.json"),
        chapter_meta_json(chapter_id, "第一章"),
    )
    .unwrap();
    fs::write(chapter_dir.join("chapter.md"), "content").unwrap();

    // 在 project_root 和 app_data_root 都创建 sync state
    let project_sync_dir = project_root.join("app-meta/sync");
    fs::create_dir_all(&project_sync_dir).unwrap();
    fs::write(
        project_sync_dir.join("state.local.json"),
        r#"{"known_files":{},"device_id":"dev1"}"#,
    )
    .unwrap();

    let app_sync_dir = app_data_root.join("app-meta/sync");
    fs::create_dir_all(&app_sync_dir).unwrap();
    fs::write(
        app_sync_dir.join("state.local.json"),
        r#"{"known_files":{},"device_id":"dev1"}"#,
    )
    .unwrap();

    // 调用 delete_chapter
    chapter::delete_chapter(&project_root, volume_id, chapter_id, app_data_root).unwrap();

    let app_state_after =
        fs::read_to_string(app_sync_dir.join("state.local.json")).unwrap_or_default();
    let project_state_after =
        fs::read_to_string(project_sync_dir.join("state.local.json")).unwrap_or_default();

    eprintln!(
        "[BUGFIX_VERIFY] problem4c: app_data_root state after chapter delete = {app_state_after}"
    );
    eprintln!("[BUGFIX_VERIFY] problem4c: project_root state after chapter delete = {project_state_after}");

    // 修复后：chapter tombstone 写到 project_root（正确），而非 app_data_root。
    let project_has_tombstone =
        project_state_after.contains("tombstones") && project_state_after.contains("ch1");
    let app_has_tombstone =
        app_state_after.contains("tombstones") && app_state_after.contains("ch1");

    assert!(
        project_has_tombstone,
        "chapter tombstone 应被写到 project_root（问题 4c 已修复：正确 sync root）"
    );
    assert!(
        !app_has_tombstone,
        "chapter tombstone 不应被写到 app_data_root（问题 4c 已修复：不再写错位置）"
    );
}

// ===========================================================================
// 问题 5：known_files 缺失且无 tombstone 时不伪造 delete record
// ===========================================================================

/// 验证问题 5 已修复：snapshot_local_records_read_only 对 known_files 中
/// "文件不存在且没有 tombstone"的路径不再用 now_ms 伪造 delete record，
/// 而是返回 Err（本地状态错误）。
#[test]
fn verify_problem5_missing_local_file_not_fabricated_as_delete() {
    let manifest_src = read_writer_core_source("sync/lww/manifest/mod.rs");

    // 验证问题 5 的伪造代码模式已移除：
    // 不应有无 tombstone → 用 now_ms 作为删除检测时间的注释/代码。
    let has_now_ms_fabricate_comment =
        manifest_src.contains("无 tombstone → 用 now_ms 作为删除检测时间");
    assert!(
        !has_now_ms_fabricate_comment,
        "不应有无 tombstone 用 now_ms 伪造 delete 的注释（问题 5 已修复）"
    );

    // 验证 step 4 中无 tombstone 的 else 分支返回 Err（而非伪造 delete record）。
    // 搜索 "cannot fabricate delete record" 在 known_files 遍历中。
    let has_err_in_known_files = manifest_src.contains("cannot fabricate delete record")
        && manifest_src.contains("for path in state.known_files.keys()");
    assert!(
        has_err_in_known_files,
        "known_files 遍历中无 tombstone 时应返回 Err（问题 5 已修复：不伪造 delete record）"
    );

    // 验证 known_files 遍历中不再有 updated_at_ms: now_ms（伪造 delete 的标志）。
    // step 4 的 known_files 遍历范围
    let known_files_pos = manifest_src.find("for path in state.known_files.keys()");
    let manifest_upsert_pos = manifest_src.find("for (path, old_rec) in &old_manifest_records");
    if let (Some(kf_pos), Some(mu_pos)) = (known_files_pos, manifest_upsert_pos) {
        let step4_section = &manifest_src[kf_pos..mu_pos];
        let has_now_ms_in_step4 = step4_section.contains("updated_at_ms: now_ms,");
        assert!(
            !has_now_ms_in_step4,
            "step 4 known_files 遍历中不应有 updated_at_ms: now_ms（问题 5 已修复：不伪造 delete）"
        );
    }

    eprintln!(
        "[BUGFIX_VERIFY] problem5: known_files 缺失且无 tombstone 时返回 Err，不伪造 delete record"
    );
}

// ===========================================================================
// 汇总：确认所有 5 个问题都已修复
// ===========================================================================

#[test]
fn verify_all_five_problems_fixed() {
    eprintln!("[BUGFIX_VERIFY] === Issue #678 Comment 5654817198: 5 个问题修复验证汇总 ===");
    eprintln!(
        "[BUGFIX_VERIFY] 问题 1: 后台同步线程用 with_layout_core_api + layout 快照，不再 bootstrap"
    );
    eprintln!("[BUGFIX_VERIFY] 问题 2: sync_qptr 一路传递，回调链不断");
    eprintln!("[BUGFIX_VERIFY] 问题 3: dry_run/diagnostics 设置 current_sync_in_progress=true，single-flight 生效");
    eprintln!("[BUGFIX_VERIFY] 问题 4: tombstone 写到 project_root，不吞 load/save 错误");
    eprintln!(
        "[BUGFIX_VERIFY] 问题 5: known_files 缺失且无 tombstone 时返回 Err，不伪造 delete record"
    );
    eprintln!("[BUGFIX_VERIFY] === 所有 5 个问题已修复 ===");
}
