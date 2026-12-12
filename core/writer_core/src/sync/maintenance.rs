//! 工作区本地维护：Git 对象库整理与过期同步临时目录清理。
//!
//! 一次 full sync 结束（无论成功、普通失败还是取消）后在同步线程内调用一次
//! [`maintain_workspace`]。上次成功整理时间记在
//! `app-meta/sync/gc_maintenance.local.json`，默认 7 天内最多整理一次：
//! 平时只做一次目录扫描，到期才重新打包，既让长期运行的工作区保持有界，
//! 又不会在每轮同步后重复写一遍对象库。
//!
//! 整理对象：
//!
//! - 工作区本地历史仓库（`GitRepoLayout::worktree_root`，Android 可能是外置目录）；
//! - `app-meta/sync/git-cache/<url 哈希>` 下的同步缓存仓库；
//! - `full-sync-staging/<run_id>` 里超过 24 小时的遗留 run 目录。
//!
//! 前两项由 [`crate::storage::git_gc`] 只删除已被新 pack 覆盖的旧 pack 与
//! loose 副本；第三项只删除同步临时目录，两者都不触碰作品正文与用户设置。
//! 维护失败只记日志，不影响同步结果，也不把同步结果改成失败。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};

use crate::storage::git_gc::{self, GitGcPolicy, GitGcReport};
use crate::storage::git_repo_layout::GitRepoLayout;

/// 维护状态文件（相对应用数据根）。属于本机同步运行态，不参与同步与本地历史。
pub const MAINTENANCE_STATE_REL_PATH: &str = "app-meta/sync/gc_maintenance.local.json";
/// 同步缓存仓库目录（相对应用数据根），按远端 URL 哈希分隔。
const GIT_CACHE_REL_DIR: &str = "app-meta/sync/git-cache";
/// full sync 隔离 run 目录（相对应用数据根）。
const STAGING_REL_DIR: &str = "full-sync-staging";
/// 两次自动整理之间的最小间隔。整理是整库重新打包，不适合每轮同步都做。
const MAINTENANCE_INTERVAL_SECS: i64 = 7 * 24 * 60 * 60;
/// 遗留 staging run 的保留时长：进行中的 run 存活以秒计，留足余量。
const STAGING_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// 工作区历史仓库的整理阈值。
///
/// 每次保存都会提交一个 commit，loose object 因此线性增长；8192 个对象约合
/// 一周的写作量，一次整理能把它们压进一个 pack。
fn workspace_gc_policy() -> GitGcPolicy {
    GitGcPolicy::new(8192, 64 * 1024 * 1024)
}

/// 同步缓存仓库的整理阈值：缓存本身可重建，可以更积极。
fn cache_gc_policy() -> GitGcPolicy {
    GitGcPolicy::new(4096, 32 * 1024 * 1024)
}

/// 一次维护的结果，供日志与诊断入口读取。
#[derive(Debug, Clone, Default)]
pub struct MaintenanceReport {
    /// 是否真正执行了维护；`false` 表示被节流或提前退出。
    pub ran: bool,
    /// 跳过原因（`throttled`）。
    pub skipped_reason: Option<&'static str>,
    /// 删除的遗留 staging run 数。
    pub staging_runs_removed: usize,
    /// 遗留 staging 释放的字节数。
    pub staging_bytes_freed: u64,
    /// 各仓库的整理结果（含跳过项）。
    pub repos: Vec<GitGcReport>,
    /// 本轮合计释放的字节数。
    pub freed_bytes: u64,
    /// 维护耗时（毫秒）。
    pub duration_ms: u128,
}

impl MaintenanceReport {
    /// 记录本次整理的仓库结果，并累计释放字节数。
    fn record_repo(&mut self, outcome: GitGcReport) {
        self.freed_bytes += outcome.freed_bytes;
        log::info!("[maintenance] git_gc {}", outcome.summary());
        self.repos.push(outcome);
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct MaintenanceState {
    /// 上次成功整理时间（Unix 秒）。`0` 表示从未整理。
    #[serde(default)]
    last_success_at: i64,
    /// 上次整理释放的字节数，仅用于诊断。
    #[serde(default)]
    last_freed_bytes: u64,
}

/// 在 `app_data_root` 上执行一次维护。
///
/// `workspace_layout` 是该工作区本地历史仓库的布局（Android 可能把 git_dir
/// 放在外置目录）。`force` 为 `true` 时跳过 7 天节流，供以后的显式清理入口
/// 使用。
pub fn maintain_workspace(
    app_data_root: &Path,
    workspace_layout: &GitRepoLayout,
    force: bool,
) -> crate::Result<MaintenanceReport> {
    let started = Instant::now();
    let state_path = app_data_root.join(MAINTENANCE_STATE_REL_PATH);
    let state = load_state(&state_path);
    let now = chrono::Utc::now().timestamp();
    if !force && is_throttled(&state, now) {
        return Ok(MaintenanceReport {
            skipped_reason: Some("throttled"),
            ..MaintenanceReport::default()
        });
    }

    let mut report = MaintenanceReport {
        ran: true,
        ..MaintenanceReport::default()
    };

    // 1) 遗留的 full sync staging run：崩溃、取消或旧版本留下的临时目录。
    let (runs_removed, staging_bytes) =
        prune_stale_staging_runs(&app_data_root.join(STAGING_REL_DIR), STAGING_MAX_AGE);
    report.staging_runs_removed = runs_removed;
    report.staging_bytes_freed = staging_bytes;
    report.freed_bytes += staging_bytes;

    // 2) 工作区本地历史仓库。
    run_repo_gc(
        &mut report,
        &workspace_layout.worktree_root,
        workspace_gc_policy(),
    );

    // 3) 每个远端缓存仓库。
    for cache_dir in cache_repo_dirs(app_data_root) {
        run_repo_gc(&mut report, &cache_dir, cache_gc_policy());
    }

    report.duration_ms = started.elapsed().as_millis();
    if let Err(error) = save_state(&state_path, now, report.freed_bytes) {
        log::warn!("[maintenance] persist gc maintenance state failed: {error}");
    }
    log::info!(
        "[maintenance] workspace maintenance done: freed_bytes={} staging_runs_removed={} repos={} duration_ms={}",
        report.freed_bytes,
        report.staging_runs_removed,
        report.repos.len(),
        report.duration_ms
    );
    Ok(report)
}

fn run_repo_gc(report: &mut MaintenanceReport, repo: &Path, policy: GitGcPolicy) {
    match git_gc::collect_garbage(repo, &policy) {
        Ok(outcome) => report.record_repo(outcome),
        Err(error) => log::warn!("[maintenance] git_gc {} failed: {error}", repo.display()),
    }
}

/// 是否仍在节流窗口内。时钟回拨导致 `last_success_at` 在未来时视为可执行。
fn is_throttled(state: &MaintenanceState, now: i64) -> bool {
    if state.last_success_at <= 0 || state.last_success_at > now {
        return false;
    }
    now.saturating_sub(state.last_success_at) < MAINTENANCE_INTERVAL_SECS
}

fn load_state(path: &Path) -> MaintenanceState {
    let Ok(bytes) = fs::read(path) else {
        return MaintenanceState::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

fn save_state(path: &Path, now: i64, freed_bytes: u64) -> crate::Result<()> {
    let state = MaintenanceState {
        last_success_at: now,
        last_freed_bytes: freed_bytes,
    };
    let bytes = serde_json::to_vec_pretty(&state)?;
    crate::storage::transaction::atomic_write_bytes(path, &bytes)
}

/// 列出所有缓存仓库目录。目录名是远端 URL 的哈希，SHA-256 仓库另带 `.sha256`。
fn cache_repo_dirs(app_data_root: &Path) -> Vec<PathBuf> {
    let dir = app_data_root.join(GIT_CACHE_REL_DIR);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            dirs.push(entry.path());
        }
    }
    dirs.sort();
    dirs
}

/// 删除超过 `max_age` 未更新的 staging run 目录，返回（数量, 字节数）。
fn prune_stale_staging_runs(dir: &Path, max_age: Duration) -> (usize, u64) {
    let now = SystemTime::now();
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 0);
    };
    let mut removed = 0usize;
    let mut freed = 0u64;
    for entry in entries.flatten() {
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_dir() {
            continue;
        }
        let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let age = now.duration_since(modified).unwrap_or(Duration::ZERO);
        if age < max_age {
            continue;
        }
        let path = entry.path();
        let size = directory_size(&path);
        match fs::remove_dir_all(&path) {
            Ok(()) => {
                removed += 1;
                freed += size;
            }
            Err(error) => log::warn!(
                "[maintenance] remove stale staging run {} failed: {error}",
                path.display()
            ),
        }
    }
    (removed, freed)
}

fn directory_size(path: &Path) -> u64 {
    walkdir::WalkDir::new(path)
        .into_iter()
        .filter_map(Result::ok)
        .filter_map(|entry| entry.metadata().ok())
        .filter(|metadata| metadata.is_file())
        .map(|metadata| metadata.len())
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "writer-core-maintenance-{name}-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn throttles_when_last_success_is_recent() {
        let root = temp_root("throttle");
        let state_path = root.join(MAINTENANCE_STATE_REL_PATH);
        fs::create_dir_all(state_path.parent().unwrap()).unwrap();
        let state = MaintenanceState {
            last_success_at: chrono::Utc::now().timestamp(),
            last_freed_bytes: 0,
        };
        fs::write(&state_path, serde_json::to_vec(&state).unwrap()).unwrap();

        let report =
            maintain_workspace(&root, &GitRepoLayout::new(root.clone()), false).unwrap();
        assert!(!report.ran);
        assert_eq!(report.skipped_reason, Some("throttled"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn future_last_success_does_not_block_maintenance() {
        let root = temp_root("future");
        let state_path = root.join(MAINTENANCE_STATE_REL_PATH);
        fs::create_dir_all(state_path.parent().unwrap()).unwrap();
        let state = MaintenanceState {
            last_success_at: chrono::Utc::now().timestamp() + 3600,
            last_freed_bytes: 0,
        };
        fs::write(&state_path, serde_json::to_vec(&state).unwrap()).unwrap();

        let report =
            maintain_workspace(&root, &GitRepoLayout::new(root.clone()), false).unwrap();
        assert!(report.ran);
        // 成功执行后状态文件被重写为当前时间。
        let saved = load_state(&state_path);
        assert!(saved.last_success_at <= chrono::Utc::now().timestamp());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn prunes_stale_staging_runs() {
        let root = temp_root("staging");
        let staging = root.join(STAGING_REL_DIR);
        let run = staging.join("run-1").join("staging");
        fs::create_dir_all(&run).unwrap();
        fs::write(run.join("chapter.md"), b"body").unwrap();

        // `max_age = 0` 时任何已完成写入的 run 都算过期。
        let (removed, freed) = prune_stale_staging_runs(&staging, Duration::ZERO);
        assert_eq!(removed, 1);
        assert!(freed >= 4);
        assert!(!staging.join("run-1").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn keeps_fresh_staging_runs() {
        let root = temp_root("fresh");
        let staging = root.join(STAGING_REL_DIR);
        fs::create_dir_all(staging.join("run-1")).unwrap();
        let (removed, _) = prune_stale_staging_runs(&staging, STAGING_MAX_AGE);
        assert_eq!(removed, 0);
        assert!(staging.join("run-1").exists());
        let _ = fs::remove_dir_all(&root);
    }
}
