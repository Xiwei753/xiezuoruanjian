//! 工作区本地维护：Git 对象库整理与过期同步临时目录清理。
//!
//! 每轮 full sync 终态后在同步线程内调用一次 [`maintain_workspace`]。是否重新
//! 打包由 **loose object 数量**决定，与 `git gc --auto` 的 `gc.auto` 同一思路，
//! 不按时间拍 cadence：
//!
//! - 每轮只做便宜的目录计数（`objects/` 下 256 个散列目录的 readdir），不读对象；
//! - 某个仓库的 loose object 达到阈值才整库重新打包；
//! - 两次重新打包之间至少间隔 `MIN_REPACK_INTERVAL_SECS`，避免一次大批量导入
//!   把连续几轮同步都拖进重打包；
//! - `full-sync-staging/<run_id>` 里超过 `STAGING_MAX_AGE` 的遗留 run 每轮都清。
//!
//! 因此仓库体积的上界是"阈值个 loose object"，而不是"多少天没整理"。整理对象：
//!
//! - 工作区本地历史仓库（`GitRepoLayout::worktree_root`，Android 可能是外置目录）；
//! - `app-meta/sync/git-cache/<url 哈希>` 下的同步缓存仓库（每个远端地址一个）；
//! - `full-sync-staging/<run_id>` 遗留 run 目录。
//!
//! 前两项由 [`crate::storage::git_gc`] 只删除已被新 pack 覆盖的旧 pack 与
//! loose 副本；第三项只删除同步临时目录。两者都不触碰作品正文、用户设置和
//! 本地历史提交。维护失败只记日志，不影响同步结果。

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
/// 两次重新打包之间的最小间隔：重打包是整库重写，连续触发没有意义。
const MIN_REPACK_INTERVAL_SECS: i64 = 60 * 60;
/// 遗留 staging run 的保留时长：进行中的 run 存活以秒计，留足余量。
const STAGING_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// 工作区历史仓库的整理阈值。
///
/// 每次保存都会提交一个 commit，loose object 因此线性增长；8192 个对象约合
/// 一万五千次保存/几天写作量，达到后才整库重新打包。
fn workspace_gc_policy() -> GitGcPolicy {
    GitGcPolicy::new(8192, 64 * 1024 * 1024)
}

/// 同步缓存仓库的整理阈值：缓存本身可重建，可以更积极。
fn cache_gc_policy() -> GitGcPolicy {
    GitGcPolicy::new(4096, 32 * 1024 * 1024)
}

/// 强制整理时绕开阈值：手动清理入口要求"有多少收多少"。
fn forced_gc_policy() -> GitGcPolicy {
    GitGcPolicy::new(0, 0)
}

/// 一次维护的结果，供日志与诊断入口读取。
#[derive(Debug, Clone, Default)]
pub struct MaintenanceReport {
    /// 是否真正做了事（清理了 staging 或重新打包了仓库）。
    pub ran: bool,
    /// 什么都没做时的原因（`repack_interval` / `nothing_to_repack`）。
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
    /// 上次实际重新打包的时间（Unix 秒）。`0` 表示从未整理。
    #[serde(default)]
    last_success_at: i64,
    /// 上次整理释放的字节数，仅用于诊断。
    #[serde(default)]
    last_freed_bytes: u64,
}

/// 在 `app_data_root` 上执行一次维护。
///
/// `workspace_layout` 是该工作区本地历史仓库的布局（Android 可能把 git_dir
/// 放在外置目录）。`force` 为 `true` 时跳过计数阈值与最小间隔，供以后的显式
/// 清理入口使用。
pub fn maintain_workspace(
    app_data_root: &Path,
    workspace_layout: &GitRepoLayout,
    force: bool,
) -> crate::Result<MaintenanceReport> {
    let started = Instant::now();
    let state_path = app_data_root.join(MAINTENANCE_STATE_REL_PATH);
    let state = load_state(&state_path);
    let now = chrono::Utc::now().timestamp();
    let mut report = MaintenanceReport::default();

    // 1) 遗留的 full sync staging run：崩溃、取消或旧版本留下的临时目录。
    //    每轮都清，成本只有几次 readdir。
    let (runs_removed, staging_bytes) =
        prune_stale_staging_runs(&app_data_root.join(STAGING_REL_DIR), STAGING_MAX_AGE);
    report.staging_runs_removed = runs_removed;
    report.staging_bytes_freed = staging_bytes;
    report.freed_bytes += staging_bytes;

    // 2) Git 对象库：先数 loose object，达到阈值才整库重新打包。
    let repack_allowed =
        force || !within_interval(state.last_success_at, now, MIN_REPACK_INTERVAL_SECS);
    let mut repacked = false;
    if repack_allowed {
        repacked |= repack_if_needed(
            &mut report,
            &workspace_layout.worktree_root,
            workspace_gc_policy(),
            force,
        );
        for cache_dir in cache_repo_dirs(app_data_root) {
            repacked |= repack_if_needed(&mut report, &cache_dir, cache_gc_policy(), force);
        }
    }

    report.ran = repacked || report.staging_runs_removed > 0;
    if !report.ran {
        report.skipped_reason = Some(if repack_allowed {
            "nothing_to_repack"
        } else {
            "repack_interval"
        });
    }
    report.duration_ms = started.elapsed().as_millis();

    // 只有真的重新打包过才更新状态：否则最小间隔会把下一次真正的整理挡在门外。
    if repacked {
        if let Err(error) = save_state(&state_path, now, report.freed_bytes) {
            log::warn!("[maintenance] persist gc maintenance state failed: {error}");
        }
        log::info!(
            "[maintenance] workspace maintenance done: freed_bytes={} staging_runs_removed={} repos={} duration_ms={}",
            report.freed_bytes,
            report.staging_runs_removed,
            report.repos.len(),
            report.duration_ms,
        );
    }
    Ok(report)
}

/// 数 loose object；达到阈值（或强制）才调用 [`git_gc::collect_garbage`]。
/// 返回是否真的重新打包过。
fn repack_if_needed(
    report: &mut MaintenanceReport,
    repo: &Path,
    policy: GitGcPolicy,
    force: bool,
) -> bool {
    let policy = if force { forced_gc_policy() } else { policy };
    if !force {
        match git_gc::loose_object_count(repo) {
            Ok(count) if count < policy.min_loose_objects => return false,
            Ok(_) => {}
            Err(error) => {
                log::debug!(
                    "[maintenance] loose object count {} unavailable: {error}",
                    repo.display(),
                );
                return false;
            }
        }
    }
    match git_gc::collect_garbage(repo, &policy) {
        Ok(outcome) => {
            let repacked = outcome.skipped.is_none();
            report.record_repo(outcome);
            repacked
        }
        Err(error) => {
            log::warn!("[maintenance] git_gc {} failed: {error}", repo.display());
            false
        }
    }
}

/// 距上次整理是否还在最小间隔内。时钟回拨导致 `last` 在未来时视为可执行。
fn within_interval(last: i64, now: i64, interval_secs: i64) -> bool {
    if last <= 0 || last > now {
        return false;
    }
    now.saturating_sub(last) < interval_secs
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
                path.display(),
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
#[path = "maintenance_tests.rs"]
mod tests;
