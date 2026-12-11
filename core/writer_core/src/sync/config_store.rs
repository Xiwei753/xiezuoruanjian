//! 同步路径过滤与状态持久化。
//!
//! ## 黑白名单契约
//!
//! `is_blacklisted_path` 和 `is_whitelisted_path` 构成同步路径过滤的两层模型：
//! 1. 黑名单排除不应同步的本地状态文件（设备专属配置、缓存、日志、临时文件等）
//! 2. 白名单包含应参与同步的作品内容（project.json、volumes、characters 等）
//!
//! 黑名单优先：白名单检查前先排除黑名单路径，保证本地状态文件不会意外同步。
//!
//! ## 路径格式约定
//!
//! 所有路径为相对于作品目录（同步根）的正斜杠分隔路径（与 Git/远程一致）。
//! Windows 反斜杠在 `normalize_rel_path` 中统一转换为正斜杠。
//!
//! ## 状态持久化
//!
//! 同步状态存储在 `app-meta/sync/state.local.json`，使用 atomic write（写临时文件后 rename）
//! 防止写入中断导致文件损坏。旧格式 `sync_state.json` 在首次加载时自动迁移并删除。

use crate::sync::types::{
    is_agent_conversation_path, AppDataGroup, SyncScope, SyncState, SyncTarget,
};
use std::path::Path;

/// Normalize a relative path to use forward slashes.
///
/// On Windows, local paths may contain backslashes. All sync path matching
/// logic expects forward-slash-separated paths (matching the remote/Git convention).
/// This function ensures consistent comparison regardless of platform.
fn normalize_rel_path(rel_path: &str) -> std::borrow::Cow<'_, str> {
    if rel_path.contains('\\') {
        std::borrow::Cow::Owned(rel_path.replace('\\', "/"))
    } else {
        std::borrow::Cow::Borrowed(rel_path)
    }
}

/// Resolve an App data-group owner for one local relative path.
///
/// `AppDataGroup::owns_path` remains the ownership check; parsing only extracts
/// the StarMap id / stats source device id needed to construct its candidate group.
pub(crate) fn app_data_group_for_path(rel_path: &str) -> Option<AppDataGroup> {
    let rel_path = normalize_rel_path(rel_path);
    for group in [AppDataGroup::Global, AppDataGroup::StarmapIndex] {
        if group.owns_path(&rel_path) {
            return Some(group);
        }
    }

    if let Some(device_id) = super::types::stats_device_id_for_event_path(&rel_path) {
        let group = AppDataGroup::StatsDevice(device_id.to_string());
        return group.owns_path(&rel_path).then_some(group);
    }

    let suffix = rel_path.strip_prefix("starmaps/")?;
    let starmap_id = if let Some((directory_id, _)) = suffix.split_once('/') {
        directory_id
    } else {
        suffix.strip_suffix(".meta.json")?
    };
    if starmap_id.is_empty() {
        return None;
    }
    let group = AppDataGroup::Starmap(starmap_id.to_string());
    group.owns_path(&rel_path).then_some(group)
}

impl crate::sync::SyncService {
    /// 判断路径是否在同步黑名单中。
    ///
    /// 黑名单排除设备专属或临时性文件，这些文件不应参与跨设备同步：
    /// - `state.local.json` / `sync_state.json`：本地同步状态（设备专属）
    /// - `config.local.json` / `conflicts.json`：本地同步配置与冲突记录（设备专属）
    /// - `secrets*`：同步凭证（设备专属）
    /// - `.git/`：Git 内部目录
    /// - `.tmp` / `.lock` 后缀：临时和锁文件
    /// - `app-meta/logs`：日志（设备专属）
    /// - `sqlite_cache` / `tmp` / `cache` / `backups`：缓存与备份（可重建）
    ///
    /// 同步根是单个作品目录：设置、凭证、统计、最近编辑、
    /// 设备信息、星图、日志等应用级数据位于 `app_data_root`，不在任何作品
    /// 仓库内，因此不需要（也不可能）出现在黑名单中。
    pub fn is_blacklisted_path(rel_path: &str, scope: SyncScope) -> bool {
        let rel_path = normalize_rel_path(rel_path);

        // 通用排除：.git / .tmp / .lock
        if rel_path == ".git" || rel_path.starts_with(".git/") {
            return true;
        }
        if rel_path.ends_with(".tmp") || rel_path.ends_with(".lock") {
            return true;
        }
        // 清单分片是同步自身的权威存储，不是业务对象；不能进入扫描结果或
        // 再次被写进清单，否则清单会包含自身的分片而形成递归。
        if crate::sync::lww::is_manifest_storage_path(&rel_path) {
            return true;
        }

        match scope {
            SyncScope::Project => Self::is_project_blacklisted_path(&rel_path),
            SyncScope::App => Self::is_app_blacklisted_path(&rel_path),
        }
    }

    /// 作品级黑名单：排除作品仓库内的本地状态/临时文件。
    fn is_project_blacklisted_path(rel_path: &str) -> bool {
        let ignored_patterns = [
            "app-meta/sync/state.local.json",
            "app-meta/sync/sync_state.json",
            "app-meta/sync/config.local.json",
            "app-meta/sync/conflicts.json",
            "app-meta/sync/gc_maintenance.local.json",
            "app-meta/sync/local-mutations.jsonl",
            "sqlite_cache",
            "tmp",
            "cache",
            "backups",
        ];

        if rel_path.starts_with("app-meta/logs") || rel_path.contains("/logs/") {
            return true;
        }

        // 同步凭证前缀排除：覆盖 secrets.local.json、secrets_g1.local.json 等。
        // 用 starts_with 而非 contains：sync_secrets.local.json 不以此前缀开头，
        // 保持与 test_sync_secrets_blacklisted 断言一致（该路径不被黑名单）。
        if rel_path.starts_with("app-meta/sync/secrets") {
            return true;
        }

        for pattern in ignored_patterns {
            if rel_path.contains(pattern) {
                return true;
            }
        }

        false
    }

    /// 应用级黑名单：排除不应跨设备同步的本地状态/作品/临时数据。
    /// 作品目录（`作品/`、`projects/`）整体忽略——每个作品是独立 Git 仓库。
    fn is_app_blacklisted_path(rel_path: &str) -> bool {
        // 作品目录整体忽略（每个作品是独立 Git 仓库）
        if rel_path == "作品" || rel_path.starts_with("作品/") {
            return true;
        }
        if rel_path == "projects" || rel_path.starts_with("projects/") {
            return true;
        }

        // 日志/导出/备份
        if rel_path.starts_with("日志/") || rel_path.contains("/日志/") {
            return true;
        }
        if rel_path.starts_with("log/") || rel_path.contains("/log/") {
            return true;
        }
        if rel_path.starts_with("导出/") || rel_path.contains("/导出/") {
            return true;
        }
        if rel_path.starts_with("exports/") || rel_path.contains("/exports/") {
            return true;
        }
        if rel_path.starts_with("备份/") || rel_path.contains("/备份/") {
            return true;
        }
        if rel_path.starts_with("backups/") || rel_path.contains("/backups/") {
            return true;
        }

        // 本地设置/最近编辑聚合视图（设备专属；设备分区在 recent_edits/devices/ 同步）
        if rel_path == "settings.local.json" || rel_path.ends_with("/settings.local.json") {
            return true;
        }
        if rel_path == "recent_edits.json" || rel_path.ends_with("/recent_edits.json") {
            return true;
        }

        // 含 secret 的路径
        if rel_path.contains("secret") {
            return true;
        }

        // 设备信息
        if rel_path.starts_with("device/") || rel_path.contains("/device/") {
            return true;
        }

        // 统计本地状态
        if rel_path.starts_with("app-meta/stats/") || rel_path.contains("/app-meta/stats/") {
            return true;
        }
        // 本机多进程工作区变更通知，不属于可同步业务数据。
        if rel_path.starts_with("app-meta/workspace-events") {
            return true;
        }
        if rel_path.starts_with("app-meta/transactions/")
            || rel_path.contains("/app-meta/transactions/")
        {
            return true;
        }

        // 应用级同步自身的本地状态、配置与冲突记录
        if rel_path == "app-meta/sync/state.local.json"
            || rel_path == "app-meta/sync/sync_state.json"
            || rel_path == "app-meta/sync/config.local.json"
            || rel_path == "app-meta/sync/conflicts.json"
            || rel_path == "app-meta/sync/gc_maintenance.local.json"
            || rel_path == "app-meta/sync/last_report.local.json"
            || rel_path == "app-meta/sync/local-mutations.jsonl"
            || rel_path.starts_with("app-meta/sync/groups/")
            || rel_path.starts_with("app-meta/sync/secrets")
        {
            return true;
        }

        // 日志目录
        if rel_path.starts_with("app-meta/logs") || rel_path.contains("/logs/") {
            return true;
        }

        // 缓存/临时
        if rel_path.contains("sqlite_cache")
            || rel_path.contains("cache")
            || rel_path == "tmp"
            || rel_path.contains("/tmp")
        {
            return true;
        }

        false
    }
}

impl crate::sync::SyncService {
    /// 判断路径是否在同步白名单中。
    ///
    /// 同步根是单个作品目录，`rel_path` 相对 `project_root`。
    /// 黑名单优先——先排除黑名单再检查白名单。
    ///
    /// 白名单包含：
    /// - `chapter.md`：章节正文
    /// - `project.json` / `volume.json` / `chapter.meta.json`：结构化元数据
    /// - `characters/`：角色数据
    /// - `correction/results/<chapter_id>/<record_key>.json`：作品级校对结果记录
    /// - `annotations/{tags,bindings,entries,anchors,links}/<id>.json`：独立注释对象
    /// - `app-meta/sync/manifest.sync.json`：同步清单
    ///
    /// 应用级数据（设置、同步配置与凭证、统计、最近编辑、设备信息、星图、
    /// 日志、回收站）位于 `app_data_root`，不在任何作品仓库内，不参与作品同步。
    pub fn is_whitelisted_path(rel_path: &str, scope: SyncScope) -> bool {
        let rel_path = normalize_rel_path(rel_path);
        if Self::is_blacklisted_path(&rel_path, scope) {
            return false;
        }

        match scope {
            SyncScope::Project => Self::is_project_whitelisted_path(&rel_path),
            SyncScope::App => Self::is_app_whitelisted_path(&rel_path),
        }
    }

    /// 判断路径是否属于某个可同步 App group。
    pub fn is_whitelisted_app_group_path(rel_path: &str, group: &AppDataGroup) -> bool {
        let rel_path = normalize_rel_path(rel_path);
        Self::is_whitelisted_path(&rel_path, SyncScope::App) && group.owns_path(&rel_path)
    }

    /// 按 target 的组范围检查同步白名单。
    pub fn is_whitelisted_target_path(rel_path: &str, target: &SyncTarget) -> bool {
        match &target.app_group {
            Some(group) => Self::is_whitelisted_app_group_path(rel_path, group),
            None => Self::is_whitelisted_path(rel_path, target.scope),
        }
    }

    /// 作品级白名单：作品正文/元数据/角色/校对结果/同步清单。
    fn is_project_whitelisted_path(rel_path: &str) -> bool {
        // 作品自身内容
        if rel_path == "project.json" {
            return true;
        }
        if rel_path.starts_with("volumes/") {
            if rel_path.ends_with("/volume.json")
                || rel_path.ends_with("/chapter.md")
                || rel_path.ends_with("/chapter.meta.json")
            {
                return true;
            }
            return false;
        }
        if rel_path.starts_with("characters/") {
            return true;
        }
        // 校对结果是独立对象；此处只判断路径是否准入。
        if crate::correction::is_synced_result_path(rel_path) {
            return true;
        }
        if Self::is_annotation_record_path(rel_path) {
            return true;
        }

        // 作品自己的同步元数据
        if rel_path == "app-meta/sync/manifest.sync.json" {
            return true;
        }

        false
    }

    /// Annotation records are independent sync objects. Only the five record
    /// collections are admitted; a project-wide `annotations.json` is never
    /// used as a merge unit.
    pub(crate) fn is_annotation_record_path(rel_path: &str) -> bool {
        let Some(rest) = rel_path.strip_prefix("annotations/") else {
            return false;
        };
        let mut parts = rest.split('/');
        let (Some(collection), Some(filename), None) = (parts.next(), parts.next(), parts.next())
        else {
            return false;
        };
        if !matches!(
            collection,
            "tags" | "bindings" | "entries" | "anchors" | "links"
        ) {
            return false;
        }
        let Some(id) = filename.strip_suffix(".json") else {
            return false;
        };
        !id.is_empty()
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    }

    /// 应用级白名单：全局注解/星图/统计事件分区/应用级同步清单。
    ///
    /// 设置不参与同步：字号、外观和主题都按设备各自保存。
    fn is_app_whitelisted_path(rel_path: &str) -> bool {
        if crate::settings::proof_device_aliases::is_record_path(rel_path) {
            return true;
        }

        // Agent 会话历史（Core 持久化，Global 数据组）
        if is_agent_conversation_path(rel_path) {
            return true;
        }

        // 最近编辑按设备分区同步；本机聚合 recent_edits.json 仍不同步。
        if crate::sync::types::is_recent_edits_device_path(rel_path) {
            return true;
        }

        // 全局注解与作品注解共用五种独立记录的路径契约。
        if Self::is_annotation_record_path(rel_path) {
            return true;
        }

        // 全局星图
        if rel_path.starts_with("starmaps/") {
            return true;
        }

        // 写作统计分区（仅认可 <device>/YYYY-MM-DD.events.jsonl、
        // <device>/YYYY-MM-DD.sessions.jsonl、<device>/YYYY-MM-DD.objects.jsonl
        // 与 <device>/YYYY-MM-DD.ai.jsonl 结构；该设备的 group 归属由
        // is_whitelisted_app_group_path 再校验）。
        if super::types::stats_device_id_for_event_path(rel_path).is_some() {
            return true;
        }

        // 应用级同步清单
        if rel_path == "app-meta/sync/manifest.sync.json" {
            return true;
        }

        false
    }
}

impl crate::sync::SyncService {
    /// 加载同步状态，支持从旧格式自动迁移。
    ///
    /// 查找顺序：`state.local.json` → 旧格式 `sync_state.json`（自动迁移后删除）→ 创建默认状态。
    /// 迁移时若 `device_id` 为空则生成新 UUID，保证每台设备有唯一标识。
    /// `device_id` 用于标记同步记录的写入来源。
    pub fn load_sync_state(sync_root: &Path) -> crate::Result<SyncState> {
        Self::load_sync_state_with_preferred_device_id(sync_root, None)
    }

    ///   只读加载同步状态 — 不写文件、不删旧文件。
    ///
    /// 与 [`load_sync_state_with_preferred_device_id`] 的关键区别：
    /// - 旧格式 `sync_state.json` 迁移只在内存做，**不** `save_sync_state` 也**不** `remove_file`；
    /// - `device_id` 补写只在内存做，**不** `save_sync_state`。
    #[allow(clippy::excessive_nesting)]
    ///
    /// 供 planner / dry-run / `snapshot_local_records_read_only` 使用，
    /// 保证 dry-run 和 plan 阶段绝不落盘。正式同步仍用
    /// [`load_sync_state_with_preferred_device_id`]（迁移落盘只放正式写路径）。
    pub fn load_sync_state_read_only(
        sync_root: &Path,
        preferred_device_id: Option<&str>,
    ) -> crate::Result<SyncState> {
        let resolve_device_id = |existing: &str| -> String {
            if !existing.is_empty() {
                return existing.to_string();
            }
            if let Some(id) = preferred_device_id {
                if !id.is_empty() {
                    return id.to_string();
                }
            }
            uuid::Uuid::new_v4().to_string()
        };

        let state_path = sync_root.join("app-meta/sync/state.local.json");
        if !state_path.exists() {
            // 旧格式迁移：只读不写。
            let old_path = sync_root.join("app-meta/sync/sync_state.json");
            if old_path.exists() {
                // 旧 sync_state.json 存在但读失败/JSON
                // 损坏 → 返回 Err，不再回退 Default 把旧 state 损坏解释成"首次同步"，
                // 丢 known_files / tombstones / conflicted_files / device_id。
                let content = std::fs::read_to_string(&old_path).map_err(|e| {
                    crate::Error::Io(std::io::Error::other(format!(
                        "load_sync_state_read_only: legacy sync_state.json read failed at {}: {e}",
                        old_path.display()
                    )))
                })?;
                let mut state: SyncState = serde_json::from_str(&content).map_err(|e| {
                    crate::Error::Io(std::io::Error::other(format!(
                        "load_sync_state_read_only: legacy sync_state.json parse failed at {}: {e}",
                        old_path.display()
                    )))
                })?;
                state.device_id = resolve_device_id(&state.device_id);
                //   read-only — 不 save、不 remove_file。
                return Ok(state);
            }
            let default_state = SyncState {
                device_id: resolve_device_id(""),
                ..Default::default()
            };
            return Ok(default_state);
        }

        let content = std::fs::read_to_string(state_path)?;
        // 文件存在但解析失败 → 返回 Err，
        // 不再 unwrap_or_default() 把损坏的 state.local.json 当成"首次同步"。
        // 文件不存在的分支在上面已处理（返回 Default，正常首次同步）。
        let mut state: SyncState = serde_json::from_str(&content).map_err(|e| {
            crate::Error::Io(std::io::Error::other(format!(
                "load_sync_state: parse state.local.json failed: {e}"
            )))
        })?;
        let new_device_id = resolve_device_id(&state.device_id);
        if new_device_id != state.device_id {
            //   read-only — 只在内存补 device_id，不 save。
            state.device_id = new_device_id;
        }
        Ok(state)
    }

    /// 加载同步状态，优先使用平台注入的 device_id。
    ///
    /// 当 `preferred_device_id` 为 `Some` 且 state 中 device_id 为空时，
    /// 使用平台注入值而非随机生成。这保证同一设备在不同数据根下使用相同的 device_id。
    #[allow(
        clippy::too_many_lines,
        clippy::cognitive_complexity,
        clippy::excessive_nesting,
        clippy::too_many_arguments,
        clippy::type_complexity
    )]
    pub fn load_sync_state_with_preferred_device_id(
        sync_root: &Path,
        preferred_device_id: Option<&str>,
    ) -> crate::Result<SyncState> {
        let resolve_device_id = |existing: &str| -> String {
            if !existing.is_empty() {
                return existing.to_string();
            }
            if let Some(id) = preferred_device_id {
                if !id.is_empty() {
                    return id.to_string();
                }
            }
            uuid::Uuid::new_v4().to_string()
        };

        let state_path = sync_root.join("app-meta/sync/state.local.json");
        if !state_path.exists() {
            let old_path = sync_root.join("app-meta/sync/sync_state.json");
            if old_path.exists() {
                // 严格迁移 —
                // - old 存在 + read fail -> Err
                // - old 存在 + parse fail -> Err
                // - old 合法 -> save new 必须成功
                // - save new 成功 -> 才 remove old
                // - remove 失败 -> Err
                // 不再用 `let _ =` 静默吞掉 save/remove 错误，避免旧 state 被删但新 state
                // 没写成功导致 known_files/tombstones 永久丢失。
                let content = std::fs::read_to_string(&old_path).map_err(|e| {
                    crate::Error::Io(std::io::Error::other(format!(
                        "load_sync_state: legacy sync_state.json read failed at {}: {e}",
                        old_path.display()
                    )))
                })?;
                let mut state: SyncState = serde_json::from_str(&content).map_err(|e| {
                    crate::Error::Io(std::io::Error::other(format!(
                        "load_sync_state: legacy sync_state.json parse failed at {}: {e}",
                        old_path.display()
                    )))
                })?;
                state.device_id = resolve_device_id(&state.device_id);
                Self::save_sync_state(sync_root, &state)?;
                std::fs::remove_file(&old_path).map_err(|e| {
                    crate::Error::Io(std::io::Error::other(format!(
                        "load_sync_state: remove legacy sync_state.json failed at {}: {e}",
                        old_path.display()
                    )))
                })?;
                return Ok(state);
            }

            let default_state = SyncState {
                device_id: resolve_device_id(""),
                ..Default::default()
            };
            return Ok(default_state);
        }

        let content = std::fs::read_to_string(state_path)?;
        // 文件存在但解析失败 → 返回 Err，
        // 不再 unwrap_or_default() 把损坏的 state.local.json 当成"首次同步"。
        // 文件不存在的分支在上面已处理（返回 Default，正常首次同步）。
        let mut state: SyncState = serde_json::from_str(&content).map_err(|e| {
            crate::Error::Io(std::io::Error::other(format!(
                "load_sync_state: parse state.local.json failed: {e}"
            )))
        })?;
        let new_device_id = resolve_device_id(&state.device_id);
        if new_device_id != state.device_id {
            state.device_id = new_device_id;
            // 正式同步路径不能在 device identity
            // 持久化失败时继续跑。原先 `let _ =` 吞掉 save_sync_state 的 Err，
            // 磁盘写失败时返回 Ok(state)，调用方拿到一个只存在内存里的 device_id，
            // 下次进程重启可能分配另一个 UUID，导致同一设备的来源身份漂移。
            // 现在用 `?` 让错误向上传播，调用方必须处理持久化失败。
            Self::save_sync_state(sync_root, &state)?;
        }
        Ok(state)
    }
}

impl crate::sync::SyncService {
    /// 保存同步状态，使用 atomic write 防止写入中断导致文件损坏。
    ///
    /// 写入流程：序列化 → 写入 `.tmp` 临时文件 → rename 为最终文件。
    /// rename 在同一文件系统上是原子操作，保证读端不会看到部分写入的状态。
    pub fn save_sync_state(sync_root: &Path, state: &SyncState) -> crate::Result<()> {
        let state_path = sync_root.join("app-meta/sync/state.local.json");
        if let Some(parent) = state_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let content = serde_json::to_string_pretty(state)
            .map_err(|e| crate::Error::Io(std::io::Error::other(e.to_string())))?;

        crate::storage::transaction::atomic_write_string(&state_path, &content)?;

        Ok(())
    }

    /// Load state for one target. App data groups keep independent known-file and
    /// conflict baselines so one group's staging commit cannot replace another's.
    pub fn load_sync_state_for_target(
        sync_root: &Path,
        target: &SyncTarget,
    ) -> crate::Result<SyncState> {
        let Some(group) = &target.app_group else {
            return Self::load_sync_state(sync_root);
        };
        let path = sync_root.join(group.local_state_path());
        if path.exists() {
            let (state, changed) =
                merge_legacy_tombstones_for_group(sync_root, group, read_state_file(&path)?)?;
            if changed {
                save_state_at_path(&path, &state)?;
            }
            return Ok(state);
        }
        let legacy = Self::load_sync_state_read_only(sync_root, None)?;
        let state = filter_state_for_app_group(legacy, group);
        save_state_at_path(&path, &state)?;
        Ok(state)
    }

    /// Read-only counterpart used by the manifest planner/merge path.
    pub fn load_sync_state_read_only_for_group(
        sync_root: &Path,
        group: &AppDataGroup,
        preferred_device_id: Option<&str>,
    ) -> crate::Result<SyncState> {
        let path = sync_root.join(group.local_state_path());
        if path.exists() {
            let mut state = read_state_file(&path)?;
            state = merge_legacy_tombstones_for_group(sync_root, group, state)?.0;
            if state.device_id.is_empty() {
                if let Some(id) = preferred_device_id.filter(|id| !id.is_empty()) {
                    state.device_id = id.to_string();
                }
            }
            return Ok(state);
        }
        Ok(filter_state_for_app_group(
            Self::load_sync_state_read_only(sync_root, preferred_device_id)?,
            group,
        ))
    }

    /// Save state to the target-specific path.
    pub fn save_sync_state_for_target(
        sync_root: &Path,
        target: &SyncTarget,
        state: &SyncState,
    ) -> crate::Result<()> {
        let Some(group) = &target.app_group else {
            return Self::save_sync_state(sync_root, state);
        };
        let path = sync_root.join(group.local_state_path());
        let (state, _) = merge_legacy_tombstones_for_group(sync_root, group, state.clone())?;
        save_state_at_path(&path, &state)
    }
}

/// Import tombstones left in the old flat App state. The old queue may still
/// write flat state after a group state was created, so repeat this idempotent
/// merge on every group load/save. Existing group baselines remain authoritative;
/// only missing path/trash identities are copied, preserving each fact's
/// original timestamp, device, and trash path.
fn merge_legacy_tombstones_for_group(
    sync_root: &Path,
    group: &AppDataGroup,
    mut state: SyncState,
) -> crate::Result<(SyncState, bool)> {
    let legacy_state = crate::sync::SyncService::load_sync_state_read_only(sync_root, None)?;
    let now = chrono::Utc::now().timestamp();
    let mut changed = false;
    for tombstone in legacy_state.tombstones.into_iter().filter(|tombstone| {
        tombstone.purge_after > now && group.owns_path(&tombstone.original_path)
    }) {
        if state
            .tombstones
            .iter()
            .any(|current| current.original_path == tombstone.original_path)
        {
            continue;
        }
        state.tombstones.push(tombstone);
        changed = true;
    }

    Ok((state, changed))
}

fn read_state_file(path: &Path) -> crate::Result<SyncState> {
    let content = std::fs::read_to_string(path)?;
    serde_json::from_str(&content).map_err(|e| {
        crate::Error::Io(std::io::Error::other(format!(
            "load_sync_state_for_target: parse {}: {e}",
            path.display()
        )))
    })
}

fn save_state_at_path(path: &Path, state: &SyncState) -> crate::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let content = serde_json::to_string_pretty(state)
        .map_err(|e| crate::Error::Io(std::io::Error::other(e.to_string())))?;
    crate::storage::transaction::atomic_write_string(path, &content)?;
    Ok(())
}

fn filter_state_for_app_group(mut state: SyncState, group: &AppDataGroup) -> SyncState {
    state.known_files.retain(|path, _| group.owns_path(path));
    state
        .known_files_updated_at
        .retain(|path, _| group.owns_path(path));
    state
        .tombstones
        .retain(|t| group.owns_path(&t.original_path));
    state.deleted_files.retain(|path| group.owns_path(path));
    state.conflicted_files.retain(|path| group.owns_path(path));
    state
        .conflicts
        .retain(|conflict| group.owns_path(&conflict.local_path));
    state
        .pending_take_remote
        .retain(|path| group.owns_path(path));
    state
        .confirmed_mutation_seq
        .retain(|path, _| group.owns_path(path));
    state
}

impl crate::sync::SyncService {
    pub fn get_sync_ignored_paths(
        sync_root: &Path,
        scope: crate::sync::types::SyncScope,
    ) -> crate::Result<Vec<String>> {
        let plan = Self::build_sync_plan(sync_root, scope)?;
        Ok(plan.ignored_files)
    }
}
