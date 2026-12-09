//! # 项目管理（Core 层）
//!
//! 负责作品（Project）的 CRUD、统计、排序、重命名、删除。
//!
//! ## 职责边界
//!
//! - **做**：项目创建/列表/重命名/删除/排序/统计
//! - **不做**：卷和章节管理（由 `volume.rs` / `chapter.rs` 负责）
//! - **删除安全**：所有删除操作经过 `delete_guard` 验证，删除后移入 trash 目录并记录 tombstone
//!
//! ## 目录结构
//!
//! ```text
//! projects/
//!   {project_id}/
//!     project.json          # 项目元数据（id、title、order、时间戳）
//!     volumes/              # 所有卷
//!     characters/           # 角色数据（预留）
//! ```
//!
//!  ：一个工作区一个 Git 仓库。作品目录不再各自初始化 `.git/`，
//! Git 仓库由 workspace 级别统一管理（见 `sync::staging`）。

use crate::error::Result;
use chrono::{DateTime, FixedOffset, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// 项目元数据结构体。
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Project {
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub order: i32,
}

pub fn list_projects(projects_root: &Path) -> Result<Vec<Project>> {
    list_projects_inner(projects_root)
}

/// 读取一个作品目录的 `project.json`。
///
/// - 文件真实不存在 → `Ok(None)`：该目录不是作品，按现有含义略过；
/// - 权限/IO 失败或 JSON 损坏 → `Err`，消息带真实路径，不把坏作品当成不存在。
fn read_project_meta(path: &Path) -> Result<Option<Project>> {
    let content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(crate::error::Error::Other(format!(
                "failed to read project meta {}: {error}",
                path.display()
            )))
        }
    };
    serde_json::from_str(&content).map(Some).map_err(|error| {
        crate::error::Error::Other(format!(
            "project meta {} is corrupt: {error}",
            path.display()
        ))
    })
}

/// 纯读取项目元数据，不调用 `workspace_git::ensure_workspace_repo`。
///
///   冷启动/同步不能把 Core 卡住——列表/摘要不能顺手迁移
/// 所有旧作品。迁移职责移到 `sync::staging::prepare_staging_runs`（已释放 Core 写锁之后）。
/// 作品目录不再各自养 Git 仓库，list 永远只读 `project.json`。
fn list_projects_inner(projects_root: &Path) -> Result<Vec<Project>> {
    let projects_dir = projects_root;
    let entries = match fs::read_dir(projects_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(crate::error::Error::Other(format!(
                "failed to read projects directory {}: {error}",
                projects_dir.display()
            )))
        }
    };

    let mut projects = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| {
            crate::error::Error::Other(format!(
                "failed to read an entry under {}: {error}",
                projects_dir.display()
            ))
        })?;
        let path = entry.path();
        let ft = entry.file_type().map_err(|error| {
            crate::error::Error::Other(format!("failed to inspect {}: {error}", path.display()))
        })?;
        let is_dir = ft.is_dir() || (ft.is_symlink() && path.is_dir());
        if !is_dir {
            continue;
        }
        let meta_path = path.join("project.json");
        match read_project_meta(&meta_path)? {
            Some(project) => {
                //   纯读取，不触发迁移。
                // 旧作品（无 .git/）的 Git 迁移由 `sync::staging::prepare_staging_runs`
                // 在已释放 Core 写锁之后执行，不堵住冷启动卷章读取。
                // 作品不再各自养 Git 仓库，list 永远只读元数据。
                projects.push(project);
            }
            // 没有 project.json 的目录不是作品，按现有含义略过。
            None => {}
        }
    }
    projects.sort_by_key(|p| p.order);
    Ok(projects)
}

/// 读取单个作品的元数据；作品目录或 `project.json` 缺失时报 `ProjectNotFound`。
///
/// 与 [`list_projects`] 的宽容读取不同：按 ID 明确查询单个作品时，不存在
/// 必须报 NotFound，不能让调用方拿到「0 字空作品」冒充真实作品。
pub fn get_project(projects_root: &Path, project_id: &str) -> Result<Project> {
    let meta_path = projects_root.join(project_id).join("project.json");
    read_project_meta(&meta_path)?.ok_or(crate::error::Error::ProjectNotFound)
}

/// 项目统计摘要。
///
/// `total_word_count` 为所有章节字数之和，`volume_count`/`chapter_count` 为直接子项计数。
/// 计算需要遍历所有卷和章节目录，对大型项目有一定 I/O 开销。
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ProjectStats {
    pub total_word_count: u32,
    pub volume_count: u32,
    pub chapter_count: u32,
}

/// 项目摘要 — 元数据 统计一次性返回。
///
/// 作品卡片要显示字数，需要在列表时一次拿到所有项目的 summary，
/// 避免端侧逐卡跨 FFI 调 `get_project_stats`（N 次 FFI + N 次遍历）。
/// `total_word_count`/`volume_count`/`chapter_count` 复用 `get_project_stats` 逻辑。
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ProjectSummary {
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    pub total_word_count: u32,
    pub volume_count: u32,
    pub chapter_count: u32,
}

#[derive(Deserialize)]
struct ChapterSummaryFields {
    #[serde(default)]
    word_count: u32,
    #[serde(default)]
    updated_at: String,
}

pub fn get_project_stats(project_root: &Path) -> Result<ProjectStats> {
    read_project_chapter_summary(project_root).map(|(stats, _)| stats)
}

#[allow(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    clippy::excessive_nesting,
    clippy::too_many_arguments,
    clippy::type_complexity
)]
fn read_project_chapter_summary(
    project_root: &Path,
) -> Result<(ProjectStats, Option<DateTime<FixedOffset>>)> {
    let mut stats = ProjectStats {
        total_word_count: 0,
        volume_count: 0,
        chapter_count: 0,
    };
    let mut last_edited_at: Option<DateTime<FixedOffset>> = None;

    let volumes_dir = project_root.join("volumes");

    if !volumes_dir.exists() {
        return Ok((stats, last_edited_at));
    }

    for vol_entry in fs::read_dir(&volumes_dir)? {
        let vol_entry = vol_entry?;

        if !vol_entry.file_type()?.is_dir() {
            continue;
        }

        let vol_path = vol_entry.path();
        if vol_path.join("volume.json").exists() {
            stats.volume_count += 1;

            let chapters_dir = vol_path.join("chapters");
            if let Ok(chap_iter) = fs::read_dir(&chapters_dir) {
                for chap_entry in chap_iter {
                    let chap_entry = chap_entry?;

                    if !chap_entry.file_type()?.is_dir() {
                        continue;
                    }

                    let meta_path = chap_entry.path().join("chapter.meta.json");
                    if let Ok(content) = fs::read(&meta_path) {
                        stats.chapter_count += 1;
                        if let Ok(meta) = serde_json::from_slice::<ChapterSummaryFields>(&content) {
                            stats.total_word_count += meta.word_count;
                            if let Ok(edited_at) = DateTime::parse_from_rfc3339(&meta.updated_at) {
                                if last_edited_at.as_ref().is_none_or(|last| &edited_at > last) {
                                    last_edited_at = Some(edited_at);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok((stats, last_edited_at))
}

/// 列出所有项目摘要（元数据 统计）， 新增批量 API。
///
/// 复用 `list_projects_inner`（纯读取元数据 + 排序）和 `get_project_stats`（字数累加），
/// 一次遍历返回带 `total_word_count`/`volume_count`/`chapter_count` 的列表。
/// 不破坏现有 `list_projects` 4 字段契约。
///
/// 错误处理：磁盘/IO 错误显式向上传播，不用 unwrap/expect。
///
/// 作品最后编辑时间与字数在同一次章节元数据遍历中聚合。
pub fn list_project_summaries(projects_root: &Path) -> Result<Vec<ProjectSummary>> {
    let projects = list_projects_inner(projects_root)?;
    let mut summaries = Vec::with_capacity(projects.len());
    for project in projects {
        let project_dir = projects_root.join(&project.id);
        let (stats, last_edited_at) = read_project_chapter_summary(&project_dir)?;
        summaries.push(ProjectSummary {
            id: project.id,
            title: project.title,
            created_at: project.created_at,
            updated_at: last_edited_at
                .map(|time| time.to_rfc3339())
                .unwrap_or_default(),
            total_word_count: stats.total_word_count,
            volume_count: stats.volume_count,
            chapter_count: stats.chapter_count,
        });
    }
    Ok(summaries)
}

/// 创建项目并自动创建"第一卷"。
///
/// `order` 字段取现有项目最大 order + 1，保证新项目排在最后。
/// 自动调用 `volume::create_volume` 创建默认卷，保持产品一致性。
///
/// 一个工作区一个 Git 仓库。`create_project` 只创建作品目录、
/// `project.json`、`volumes/`、`characters/` 和默认卷，**不再初始化作品级 `.git/`**。
/// Git 仓库由 workspace 级别统一管理（见 `sync::staging`）。
pub fn create_project(projects_root: &Path, title: &str) -> Result<Project> {
    let projects = list_projects_inner(projects_root)?;
    let order = projects
        .iter()
        .map(|p| p.order)
        .max()
        .map(|m| m + 1)
        .unwrap_or(0);

    create_project_with_id_and_order(projects_root, title, None, order)
}

/// 恢复/导入项目——使用 manifest 中的稳定 ID、标题和 order。
///
/// 用于镜像恢复、导入等场景，调用方传入 manifest 中保存的稳定 ID。
/// 不自动创建"第一卷"（卷信息在 manifest 中已包含，由调用方逐卷恢复）。
///
/// Core 在私有真相源里按原 ID 重建，
/// Android Restorer 只把 manifest 转成 DTO 调此入口。
pub fn create_project_with_id(
    projects_root: &Path,
    id: &str,
    title: &str,
    order: i32,
) -> Result<Project> {
    create_project_with_id_and_order(projects_root, title, Some(id), order)
}

/// 内部共享实现：带可选 ID 的项目创建。
/// `id` 为 `None` 时自动生成 UUID；为 `Some(id)` 时使用传入的稳定 ID。
fn create_project_with_id_and_order(
    projects_root: &Path,
    title: &str,
    id_opt: Option<&str>,
    order: i32,
) -> Result<Project> {
    let id = id_opt
        .map(|s| s.to_string())
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    // 验证 ID 格式：必须是合法 UUID 字符串，避免磁盘路径注入
    if Uuid::parse_str(&id).is_err() {
        return Err(crate::error::Error::Other(format!(
            "Invalid project ID format: {id}"
        )));
    }

    let now = Utc::now().to_rfc3339();
    let project = Project {
        id: id.clone(),
        title: title.to_string(),
        created_at: now.clone(),
        updated_at: now,
        order,
    };

    let project_dir = projects_root.join(&id);
    fs::create_dir_all(&project_dir)?;
    // 一个工作区一个 Git 仓库。作品目录不再各自初始化 `.git/`，
    // Git 仓库由 workspace 级别统一管理（见 `sync::staging`）。
    fs::create_dir_all(project_dir.join("volumes"))?;
    fs::create_dir_all(project_dir.join("characters"))?;

    // 恢复/导入场景不自动创建"第一卷"——卷信息在 manifest 中已包含，由调用方逐卷恢复
    if id_opt.is_none() {
        // 新建作品时一次性安装普通可编辑预设标签。读取/打开作品不补回被用户删除的标签。
        crate::annotations::store::AnnotationStore::new(&project_dir, &id)
            .initialize_default_tags()?;
        // 普通新建场景：自动创建默认卷保持产品一致性。失败直接返回，不吞成
        // "没有卷的成功作品"。
        crate::volume::create_volume(&project_dir, "第一卷")?;
    }

    // project.json 是作品进入列表/搜索的持久提交点：只有目录、默认标签和
    // 默认卷都成功后才写出；前面任何一步失败都不会留下被当作真实作品的半成品。
    let meta_path = project_dir.join("project.json");
    let content = serde_json::to_string_pretty(&project)?;
    crate::storage::atomic_write_string(&meta_path, &content)?;

    Ok(project)
}

/// 重命名项目。
///
/// 同一作品根下不允许重名（title 唯一性检查）。
/// 如果新标题已被其他项目使用，返回 `Error::Other`。
///
/// 重命名只改 `project.json`，不涉及 Git 仓库。
pub fn rename_project(projects_root: &Path, project_id: &str, new_title: &str) -> Result<()> {
    let projects = list_projects_inner(projects_root)?;
    if projects
        .iter()
        .any(|p| p.title == new_title && p.id != project_id)
    {
        return Err(crate::error::Error::Other(
            "Project title already exists".to_string(),
        ));
    }

    let project_dir = projects_root.join(project_id);
    let meta_path = project_dir.join("project.json");

    let mut meta = read_project_meta(&meta_path)?.ok_or(crate::error::Error::ProjectNotFound)?;

    meta.title = new_title.to_string();
    meta.updated_at = Utc::now().to_rfc3339();

    let updated_meta_str = serde_json::to_string_pretty(&meta)?;
    crate::storage::atomic_write_string(&meta_path, &updated_meta_str)?;

    Ok(())
}

///   Project 本地删除的发起来源。
///
/// `delete_project_with_changes` 共同执行 move worktree / unbind starmaps /
/// WorkspaceChangeSet / workspace history。区别在后续是否生成 `PendingDeletedTarget`：
/// - `User`：用户主动删除 → 后续 ack 推进到 `RemoteDeleteQueued` → 落盘
///   `PendingDeletedTarget` → 下次同步清理远端；
/// - `RemoteLifecycle`：远端 delete 胜出，Commit 阶段执行本地删除 → **不**生成
///   `PendingDeletedTarget`（远端已删，不反向再要求删远端）。
///
/// `delete_project_with_changes` 本身只做到 `StarMapsUnbound` phase，
/// `PendingDeletedTarget` 落盘由 ack 控制（`RemoteLifecycle` 调用方不调 ack）。
///
/// `origin` 必须进入 durable journal，
/// `ack_project_delete_history` 和 `recover_single_journal` 按 origin 分流：
/// - `User` → 推进到 `RemoteDeleteQueued`（写 PendingDeletedTarget）；
/// - `RemoteLifecycle` → 跳过 `RemoteDeleteQueued`，直接 `Completed`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProjectDeleteOrigin {
    /// 用户主动删除。
    #[default]
    User,
    /// 远端 lifecycle delete 胜出，Commit 阶段执行本地删除。
    RemoteLifecycle,
}

/// 删除作品的业务结果。
///
/// `delete_project_with_changes` 返回此结构，把删除产生的变更集、被解绑的
/// starmap ids 和 journal token 显式交给调用方：
/// - `changes`：供 API 层调 `record_workspace_change_set` 记本地 history。
/// - `unbound_starmap_ids`：供 API 层刷搜索索引（不再二次枚举）。
/// - `journal_token`：供 API 层调 `ack_project_delete_history` 推进 journal
///   到 `HistoryRecorded` → `Completed` 并清 journal。
///
/// journal 保留在 `StarMapsUnbound` phase，**不**在 core 内 complete/cleanup——
/// 让 history 失败时 journal 保留，下次启动 recover 补记。
#[derive(Debug, Clone)]
pub struct ProjectDeleteOutcome {
    /// 删除产生的 workspace 变更集（DeleteTree + 解绑 starmap 的 Upsert）。
    pub changes: crate::storage::workspace_git::WorkspaceChangeSet,
    /// 本次被解绑的 starmap ids（journal 里记录的唯一事实来源）。
    pub unbound_starmap_ids: Vec<String>,
    /// 本次删除的 journal token（用于 ack 推进 journal）。
    pub journal_token: String,
}

/// 从子章节聚合获取 volume 的最近更新时间。
///
/// 遍历该 volume 下所有 chapter.meta.json，取最大的 updated_at。
/// 如果没有子章节，返回 volume.json 的 created_at 作为 fallback。
pub fn get_volume_updated_at_aggregated(project_root: &Path, volume_id: &str) -> Result<String> {
    let chapters = crate::chapter::list_chapters(project_root, volume_id)?;

    if let Some(max_updated) = chapters.iter().map(|c| c.updated_at.as_str()).max() {
        return Ok(max_updated.to_string());
    }

    // Fallback: no chapters, use volume.json created_at
    let volume_dir = project_root.join("volumes").join(volume_id);
    let meta_path = volume_dir.join("volume.json");
    if meta_path.exists() {
        let raw = fs::read_to_string(&meta_path)?;
        if let Ok(vol) = serde_json::from_str::<crate::volume::Volume>(&raw) {
            return Ok(vol.created_at);
        }
    }

    Ok(Utc::now().to_rfc3339())
}

/// 从子章节聚合获取 project 的最近更新时间。
///
/// 遍历该 project 下所有 volume 下所有 chapter.meta.json，取最大的 updated_at。
/// 如果没有子章节，返回 project.json 的 created_at 作为 fallback。
pub fn get_project_updated_at_aggregated(project_root: &Path) -> Result<String> {
    let volumes = crate::volume::list_volumes(project_root)?;

    let mut max_updated: Option<String> = None;

    for vol in &volumes {
        let chapters = crate::chapter::list_chapters(project_root, &vol.id)?;
        for ch in &chapters {
            match &max_updated {
                Some(current) if ch.updated_at.as_str() > current.as_str() => {
                    max_updated = Some(ch.updated_at.clone());
                }
                None => {
                    max_updated = Some(ch.updated_at.clone());
                }
                _ => {}
            }
        }
    }

    if let Some(updated) = max_updated {
        return Ok(updated);
    }

    // Fallback: no chapters in any volume, use project.json created_at
    let project_dir = project_root;
    let meta_path = project_dir.join("project.json");
    if meta_path.exists() {
        let raw = fs::read_to_string(&meta_path)?;
        if let Ok(proj) = serde_json::from_str::<Project>(&raw) {
            return Ok(proj.created_at);
        }
    }

    Ok(Utc::now().to_rfc3339())
}

/// 重排只改各 `project.json` 的 `order` 字段，不涉及 Git 仓库。
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
pub fn reorder_projects(projects_root: &Path, ordered_ids: &[String]) -> Result<()> {
    let mut projects = list_projects_inner(projects_root)?;
    let mut projects_map = std::collections::HashMap::new();
    for p in projects.drain(..) {
        projects_map.insert(p.id.clone(), p);
    }

    let existing_ids: std::collections::HashSet<_> = projects_map.keys().cloned().collect();
    let new_ids: std::collections::HashSet<_> = ordered_ids.iter().cloned().collect();

    if existing_ids.len() != new_ids.len()
        || existing_ids != new_ids
        || ordered_ids.len() != new_ids.len()
    {
        return Err(crate::error::Error::Other(
            "Invalid ordered_ids for reorder".to_string(),
        ));
    }

    let now = Utc::now().to_rfc3339();

    for (index, id) in ordered_ids.iter().enumerate() {
        if let Some(meta) = projects_map.get_mut(id) {
            if meta.order != index as i32 {
                meta.order = index as i32;
                meta.updated_at = now.clone();
                let project_dir = projects_root.join(id);
                let meta_path = project_dir.join("project.json");
                let updated_meta_str = serde_json::to_string_pretty(&meta)?;
                crate::storage::atomic_write_string(&meta_path, &updated_meta_str)?;
            }
        } else {
            return Err(crate::error::Error::ProjectNotFound);
        }
    }
    Ok(())
}

///   create_project 的变更集版本。
///
/// 返回 `(Project, WorkspaceChangeSet)`，变更集包含
/// `Upsert(projects/{project_id}/project.json) + Upsert(projects/{project_id}/volumes/{volume_id}/volume.json)`。
pub fn create_project_with_changes(
    projects_root: &Path,
    title: &str,
) -> Result<(Project, crate::storage::workspace_git::WorkspaceChangeSet)> {
    let project = create_project(projects_root, title)?;
    let project_id = project.id.clone();

    // 构造 project.json 的路径
    let project_json_path = PathBuf::from("projects")
        .join(&project_id)
        .join("project.json");

    // 获取默认卷的路径
    let volumes = crate::volume::list_volumes(&projects_root.join(&project_id))?;
    let mut change_set =
        crate::storage::workspace_git::WorkspaceChangeSet::new().add_upsert(project_json_path);

    // 添加默认卷的 volume.json 到变更集
    if let Some(volume) = volumes.first() {
        let volume_json_path = PathBuf::from("projects")
            .join(&project_id)
            .join("volumes")
            .join(&volume.id)
            .join("volume.json");
        change_set = change_set.add_upsert(volume_json_path);
    }

    Ok((project, change_set))
}

///   rename_project 的变更集版本。
///
/// 返回 `(Project, WorkspaceChangeSet)`，变更集包含
/// `Upsert(projects/{project_id}/project.json)`。
pub fn rename_project_with_changes(
    projects_root: &Path,
    project_id: &str,
    new_title: &str,
) -> Result<(Project, crate::storage::workspace_git::WorkspaceChangeSet)> {
    rename_project(projects_root, project_id, new_title)?;

    // 重新读取项目以获取最新的元数据
    let projects = list_projects_inner(projects_root)?;
    let project = projects
        .into_iter()
        .find(|p| p.id == project_id)
        .ok_or(crate::error::Error::ProjectNotFound)?;

    let project_json_path = PathBuf::from("projects")
        .join(project_id)
        .join("project.json");
    let change_set =
        crate::storage::workspace_git::WorkspaceChangeSet::new().add_upsert(project_json_path);

    Ok((project, change_set))
}

///   delete_project 的变更集版本。
///
/// 返回 [`ProjectDeleteOutcome`]，包含：
/// - `changes`：`DeleteTree(projects/{project_id})` + 每个被解绑 starmap 的
///   `Upsert(starmaps/{id}.meta.json)` + `Upsert(starmaps/index.json)`
/// - `unbound_starmap_ids`：被解绑的 starmap ids（journal 里记录的唯一事实来源）
/// - `journal_token`：用于 ack 推进 journal
///
/// 使用 DeleteTree 而不是 Delete，因为要移除整个作品目录。
///
///   把 starmap 解绑收进 durable delete transaction，
/// 执行顺序：prepare → move_worktree → write_tombstone → unbind_starmaps。
/// journal 保留在 `StarMapsUnbound`，由调用方记 history 后调
/// `ack_project_delete_history` 推进到 `HistoryRecorded` → `Completed` 并清 journal。
///
/// 不再用 `unwrap_or_default()` 吞掉
/// `list_starmaps_bound_to_project` 的错误——index.json 损坏等情况下删除返回 Err，
/// 绑定的 starmap 不会被悄悄漏解绑。
#[allow(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    clippy::excessive_nesting,
    clippy::too_many_arguments,
    clippy::type_complexity
)]
pub fn delete_project_with_changes(
    projects_root: &Path,
    project_id: &str,
    app_data_root: &Path,
    device_id: &str,
    origin: ProjectDeleteOrigin,
) -> Result<ProjectDeleteOutcome> {
    //   记录删除发起来源。
    // origin 影响后续是否生成 PendingDeletedTarget：
    // - User → 调用方调 ack_project_delete_history → 落盘 PendingDeletedTarget；
    // - RemoteLifecycle → 调用方不调 ack → 不落盘 PendingDeletedTarget（远端已删）。
    log::info!(
        "[project] delete_project_with_changes: project_id={} origin={:?}",
        project_id,
        origin
    );
    let project_id = crate::delete_guard::validate_id_segment(project_id)?;
    let project_dir = projects_root.join(project_id);
    let target_canon =
        crate::delete_guard::validate_delete_target(projects_root, &project_dir, "project.json")?;

    // 不再用 unwrap_or_default 吞掉枚举错误。
    // index.json 损坏等情况下 list_starmaps_bound_to_project 返回 Err，
    // 删除直接返回 Err，避免绑定的 starmap 被悄悄漏解绑。
    // journal 里记录的 starmap_ids 是唯一事实来源，API 层不再二次枚举。
    let bound_starmaps = crate::starmap::list_starmaps_bound_to_project(app_data_root, project_id)?;
    let starmap_ids: Vec<String> = bound_starmaps
        .iter()
        .map(|m| m.starmap_id.clone())
        .collect();

    //   只传 trash root，token 在事务内部生成。
    let worktree_trash_root = app_data_root.join("sync/trash");

    // workspace 共享 git_dir 不因删除单个作品而移动。
    // 创建 durable delete transaction，不传 private git_dir。
    // 把 origin 写进 durable journal。
    let mut tx = crate::storage::journal::project_delete::ProjectDeleteTransaction::new(
        project_id,
        &target_canon,
        &worktree_trash_root,
        None,
        None,
        projects_root,
        app_data_root,
        starmap_ids,
        device_id,
        origin,
    );

    // 1. 准备阶段：写 journal 到 app_meta/delete-journals/。
    tx.prepare()?;

    // 2. 移动 worktree 到 trash。
    tx.move_worktree()?;

    // 3.   生成 tombstone（收进事务，错误直接返回不吞）。
    // write_tombstone 成功后推进到 TombstoneWritten。
    tx.write_tombstone()?;

    // 4.   解除该作品所有 StarMap 绑定（收进事务）。
    tx.unbind_starmaps()?;

    // 不在 core 内 complete/cleanup journal。
    // journal 保留在 StarMapsUnbound，由调用方记 history 后调
    // ack_project_delete_history 推进到 HistoryRecorded → RemoteDeleteQueued →
    // Completed 并清 journal。
    //
    // 不在 core 内调 record_pending_deleted_target。
    // PendingDeletedTarget 的落盘收进 delete journal durable 生命周期，由
    // ack_project_delete_history 在推进到 HistoryRecorded 后幂等写，写失败
    // journal 保留在 HistoryRecorded，下次启动 recover 补写——不让 pending target 丢失。
    let unbound_starmap_ids: Vec<String> = tx.starmap_ids().to_vec();
    let journal_token: String = tx.token().to_string();

    // 构造 change-set（与 recover 路径共用 build_project_delete_change_set）。
    let changes = crate::storage::journal::project_delete::build_project_delete_change_set(
        project_id,
        &unbound_starmap_ids,
    );

    Ok(ProjectDeleteOutcome {
        changes,
        unbound_starmap_ids,
        journal_token,
    })
}

///   reorder_projects 的变更集版本。
///
/// 返回 `WorkspaceChangeSet`，变更集包含所有被改 order 的 project.json 的 Upsert 路径。
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
pub fn reorder_projects_with_changes(
    projects_root: &Path,
    ordered_ids: &[String],
) -> Result<crate::storage::workspace_git::WorkspaceChangeSet> {
    // 先获取当前所有项目的 order，用于判断哪些被修改了
    let projects_before = list_projects_inner(projects_root)?;
    let mut orders_before = std::collections::HashMap::new();
    for p in &projects_before {
        orders_before.insert(p.id.clone(), p.order);
    }

    // 执行重排
    reorder_projects(projects_root, ordered_ids)?;

    // 构造变更集：只包含 order 实际发生变化的 project.json
    let mut change_set = crate::storage::workspace_git::WorkspaceChangeSet::new();
    for (index, id) in ordered_ids.iter().enumerate() {
        let new_order = index as i32;
        if let Some(&old_order) = orders_before.get(id) {
            if old_order != new_order {
                let project_json_path = PathBuf::from("projects").join(id).join("project.json");
                change_set = change_set.add_upsert(project_json_path);
            }
        }
    }

    Ok(change_set)
}

#[cfg(test)]
mod inline_tests {
    use super::*;
    use tempfile::tempdir;

    /// 验证聚合查询：有子章节时返回最大的 chapter updated_at。
    #[test]
    fn test_aggregated_volume_updated_at_with_chapters() {
        let temp_dir = tempdir().unwrap();
        let data_root = temp_dir.path();

        std::fs::create_dir_all(data_root.join("projects")).unwrap();
        let project =
            crate::project::create_project(&data_root.join("projects"), "TestProject").unwrap();
        let volumes =
            crate::volume::list_volumes(&data_root.join("projects").join(&project.id)).unwrap();
        let volume = &volumes[0];

        // Create two chapters
        let ch1 = crate::chapter::create_chapter(
            &data_root.join("projects").join(&project.id),
            &volume.id,
            "Ch1",
        )
        .unwrap();
        let _ch2 = crate::chapter::create_chapter(
            &data_root.join("projects").join(&project.id),
            &volume.id,
            "Ch2",
        )
        .unwrap();

        // Save ch1 with content (updates its updated_at)
        crate::chapter::save_chapter_verified(
            &data_root.join("projects").join(&project.id),
            &volume.id,
            &ch1.id,
            "Some content",
        )
        .unwrap();

        // The aggregated updated_at should be the max of all chapter updated_at values
        let aggregated = get_volume_updated_at_aggregated(
            &data_root.join("projects").join(&project.id),
            &volume.id,
        )
        .unwrap();
        assert!(
            !aggregated.is_empty(),
            "aggregated updated_at should not be empty"
        );

        // Verify it matches the latest chapter's updated_at
        let chapters = crate::chapter::list_chapters(
            &data_root.join("projects").join(&project.id),
            &volume.id,
        )
        .unwrap();
        let max_updated = chapters
            .iter()
            .map(|c| c.updated_at.as_str())
            .max()
            .unwrap();
        assert_eq!(aggregated, max_updated);
    }

    /// 验证聚合查询：无子章节时 fallback 到 volume.json 的 created_at。
    #[test]
    fn test_aggregated_volume_updated_at_no_chapters() {
        let temp_dir = tempdir().unwrap();
        let data_root = temp_dir.path();

        std::fs::create_dir_all(data_root.join("projects")).unwrap();
        let project =
            crate::project::create_project(&data_root.join("projects"), "TestProject").unwrap();
        let volumes =
            crate::volume::list_volumes(&data_root.join("projects").join(&project.id)).unwrap();
        let volume = &volumes[0];

        // No chapters created — should fallback to volume's created_at
        let aggregated = get_volume_updated_at_aggregated(
            &data_root.join("projects").join(&project.id),
            &volume.id,
        )
        .unwrap();
        assert_eq!(aggregated, volume.created_at);
    }

    /// 验证聚合查询：project 级别，有子章节时返回最大的 chapter updated_at。
    #[test]
    fn test_aggregated_project_updated_at_with_chapters() {
        let temp_dir = tempdir().unwrap();
        let data_root = temp_dir.path();

        std::fs::create_dir_all(data_root.join("projects")).unwrap();
        let project =
            crate::project::create_project(&data_root.join("projects"), "TestProject").unwrap();
        let volumes =
            crate::volume::list_volumes(&data_root.join("projects").join(&project.id)).unwrap();
        let volume = &volumes[0];

        let ch1 = crate::chapter::create_chapter(
            &data_root.join("projects").join(&project.id),
            &volume.id,
            "Ch1",
        )
        .unwrap();
        crate::chapter::save_chapter_verified(
            &data_root.join("projects").join(&project.id),
            &volume.id,
            &ch1.id,
            "Project level content",
        )
        .unwrap();

        let aggregated =
            get_project_updated_at_aggregated(&data_root.join("projects").join(&project.id))
                .unwrap();
        assert!(!aggregated.is_empty());

        // Verify it matches the latest chapter's updated_at across all volumes
        let chapters = crate::chapter::list_chapters(
            &data_root.join("projects").join(&project.id),
            &volume.id,
        )
        .unwrap();
        let max_updated = chapters
            .iter()
            .map(|c| c.updated_at.as_str())
            .max()
            .unwrap();
        assert_eq!(aggregated, max_updated);
    }

    /// 验证聚合查询：project 级别，无子章节时 fallback 到 project.json 的 created_at。
    #[test]
    fn test_aggregated_project_updated_at_no_chapters() {
        let temp_dir = tempdir().unwrap();
        let data_root = temp_dir.path();

        std::fs::create_dir_all(data_root.join("projects")).unwrap();
        let project =
            crate::project::create_project(&data_root.join("projects"), "TestProject").unwrap();

        // No chapters — should fallback to project's created_at
        let aggregated =
            get_project_updated_at_aggregated(&data_root.join("projects").join(&project.id))
                .unwrap();
        assert_eq!(aggregated, project.created_at);
    }

    #[test]
    fn test_delete_project_success() {
        let temp_dir = tempdir().unwrap();
        let data_root = temp_dir.path();

        std::fs::create_dir_all(data_root.join("projects")).unwrap();
        let project =
            crate::project::create_project(&data_root.join("projects"), "TestProjectToDelete")
                .unwrap();

        let project_dir = data_root.join("projects").join(&project.id);
        assert!(project_dir.exists());

        let outcome = delete_project_with_changes(
            &data_root.join("projects"),
            &project.id,
            data_root,
            "test-device",
            ProjectDeleteOrigin::User,
        );
        assert!(outcome.is_ok());
        crate::storage::journal::project_delete::ack_project_delete_history(
            data_root,
            &outcome.unwrap().journal_token,
        )
        .unwrap();

        assert!(!project_dir.exists());

        let trash_dir = data_root.join("sync/trash");
        assert!(trash_dir.exists());

        // Trash should have something
        let trash_contents: Vec<_> = std::fs::read_dir(&trash_dir).unwrap().collect();
        assert!(!trash_contents.is_empty());

        // Verify we can't find it
        let list_res = list_projects(&data_root.join("projects")).unwrap();
        assert!(list_res.iter().find(|p| p.id == project.id).is_none());
    }

    #[test]
    fn test_delete_project_not_found() {
        let temp_dir = tempdir().unwrap();
        let data_root = temp_dir.path();
        std::fs::create_dir_all(data_root.join("projects")).unwrap();

        let result = delete_project_with_changes(
            &data_root.join("projects"),
            "non_existent_id",
            data_root,
            "test-device",
            ProjectDeleteOrigin::User,
        );
        assert!(result.is_err());
        match result {
            Err(crate::error::Error::InvalidDeleteTarget(_)) => {}
            _ => panic!("Expected InvalidDeleteTarget error for non-existent project"),
        }
    }

    /// 空目录返回空 summary 列表。
    #[test]
    fn test_list_project_summaries_empty_dir() {
        let temp_dir = tempdir().unwrap();
        let data_root = temp_dir.path();
        std::fs::create_dir_all(data_root.join("projects")).unwrap();

        let summaries = list_project_summaries(&data_root.join("projects")).unwrap();
        assert!(summaries.is_empty());
    }

    /// 有项目时返回正确 summary，含 total_word_count/volume_count/chapter_count。
    #[test]
    fn test_list_project_summaries_with_stats() {
        let temp_dir = tempdir().unwrap();
        let data_root = temp_dir.path();
        let projects_root = data_root.join("projects");
        std::fs::create_dir_all(&projects_root).unwrap();

        // 项目 1：自动创建"第一卷"，再加一个章节并写入正文。
        let project1 = create_project(&projects_root, "ProjectOne").unwrap();
        let volumes1 = crate::volume::list_volumes(&projects_root.join(&project1.id)).unwrap();
        assert_eq!(volumes1.len(), 1);
        let volume1 = &volumes1[0];
        let ch1 =
            crate::chapter::create_chapter(&projects_root.join(&project1.id), &volume1.id, "Ch1")
                .unwrap();
        // "Hello World" 非空白字符数 = 10（calculate_word_count 按非空白字符计）。
        let save = crate::chapter::save_chapter_verified(
            &projects_root.join(&project1.id),
            &volume1.id,
            &ch1.id,
            "Hello World",
        )
        .unwrap();
        // 新建空章节不会盖掉作品实际写作时间。
        crate::chapter::create_chapter(&projects_root.join(&project1.id), &volume1.id, "Blank")
            .unwrap();

        // 项目 2：只有自动创建的"第一卷"，无章节。
        let project2 = create_project(&projects_root, "ProjectTwo").unwrap();

        let summaries = list_project_summaries(&projects_root).unwrap();
        assert_eq!(summaries.len(), 2);

        // 按 order 排序，project1 先创建（order=0），project2 后创建（order=1）。
        let s1 = &summaries[0];
        let s2 = &summaries[1];
        assert_eq!(s1.id, project1.id);
        assert_eq!(s1.title, "ProjectOne");
        assert_eq!(s1.volume_count, 1);
        assert_eq!(s1.chapter_count, 2);
        assert_eq!(s1.total_word_count, 10);

        assert_eq!(s2.id, project2.id);
        assert_eq!(s2.title, "ProjectTwo");
        assert_eq!(s2.volume_count, 1);
        assert_eq!(s2.chapter_count, 0);
        assert_eq!(s2.total_word_count, 0);

        // 作品卡片只显示所属章节的最后正文编辑时间。
        assert_eq!(s1.created_at, project1.created_at);
        assert_eq!(s1.updated_at, save.updated_at);
        assert!(s2.updated_at.is_empty());
    }

    /// list_project_summaries 与 list_projects 排序一致（按 order）。
    #[test]
    fn test_list_project_summaries_order_consistent_with_list_projects() {
        let temp_dir = tempdir().unwrap();
        let data_root = temp_dir.path();
        let projects_root = data_root.join("projects");
        std::fs::create_dir_all(&projects_root).unwrap();

        let p1 = create_project(&projects_root, "P1").unwrap();
        let p2 = create_project(&projects_root, "P2").unwrap();
        let p3 = create_project(&projects_root, "P3").unwrap();

        let projects = list_projects(&projects_root).unwrap();
        let summaries = list_project_summaries(&projects_root).unwrap();

        assert_eq!(projects.len(), summaries.len());
        for (p, s) in projects.iter().zip(summaries.iter()) {
            assert_eq!(p.id, s.id);
            assert_eq!(p.title, s.title);
        }
        // 顺序应一致。
        assert_eq!(summaries[0].id, p1.id);
        assert_eq!(summaries[1].id, p2.id);
        assert_eq!(summaries[2].id, p3.id);
    }
}

#[cfg(test)]
mod tests;
