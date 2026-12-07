//! # 星图模块 (StarMap Module)
//!
//! 本模块实现了星图（StarMap）功能，用于可视化管理写作项目中的世界观元素、
//! 角色关系、情节线索等创作要素。星图是一种结构化的知识图谱工具，
//! 帮助作者组织和展示复杂的故事元素之间的关系。
//!
//! ## 主要功能
//! - **星图元数据管理**：创建、读取、更新、删除星图的基本信息
//! - **星图索引管理**：维护数据根中所有星图的索引，支持快速查询
//! - **项目关联**：将星图绑定到特定项目，支持设置项目主星图
//!
//! 显示/交互/渲染职责（字体、像素命中、运动策略、视口）由平台端管理。
//! 各端可共用 `edge_routing` 的无状态画布坐标几何；路由结果不参与持久化。

pub mod connections;
pub mod edge_routing;
pub mod graph;
pub mod library;
pub mod migration;
pub mod navigation;
pub mod package_storage;
pub mod semantic;
pub mod store;
pub mod types;

use crate::error::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// 星图元数据。
///
/// `starmaps/{id}.meta.json` 是标题、描述、project_id、accent_color、
/// created_at、updated_at 的唯一事实源。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarMapMeta {
    pub starmap_id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    pub created_at: u64,
    pub updated_at: u64,
}

fn default_accent_color() -> String {
    "#7B8CDE".to_string()
}

/// 星图全局索引记录。
///
/// 存储于 `app-meta/starmaps/index.json`，保存全部 starmap_ids、
/// 一级（根）星图 id 列表和 main_starmap_by_project 映射。
/// 各星图的详细元数据从独立的 meta 文件读取。
///
/// `root_starmap_ids` 是"星图身份"的唯一事实来源：普通新建星图同时登记进
/// starmap_ids 与 root_starmap_ids；嵌套子星图只登记进 starmap_ids。
/// 一级列表直接读这个集合，不再事后扫描全部 graph 的 Embed 反推根身份。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarMapIndexRecord {
    pub schema_version: u32,
    pub starmap_ids: Vec<String>,
    #[serde(default)]
    pub root_starmap_ids: Vec<String>,
    pub main_starmap_by_project: std::collections::HashMap<String, String>,
    pub updated_at: u64,
}

#[allow(clippy::cast_possible_truncation)]
pub(crate) fn now_epoch() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn starmaps_dir(app_data_root: &Path) -> std::path::PathBuf {
    app_data_root.join("starmaps")
}

fn index_path(app_data_root: &Path) -> std::path::PathBuf {
    starmaps_dir(app_data_root).join("index.json")
}

fn starmap_meta_path(app_data_root: &Path, starmap_id: &str) -> std::path::PathBuf {
    starmaps_dir(app_data_root).join(format!("{}.meta.json", starmap_id))
}

///   starmap meta 的 workspace-relative 路径。
fn starmap_meta_rel_path(starmap_id: &str) -> std::path::PathBuf {
    std::path::PathBuf::from("starmaps").join(format!("{}.meta.json", starmap_id))
}

///   starmaps/index.json 的 workspace-relative 路径。
fn starmaps_index_rel_path() -> std::path::PathBuf {
    std::path::PathBuf::from("starmaps").join("index.json")
}

///   构造单个 starmap meta index 的变更集。
fn change_set_for_meta_and_index(
    starmap_id: &str,
) -> crate::storage::workspace_git::WorkspaceChangeSet {
    crate::storage::workspace_git::WorkspaceChangeSet::new()
        .add_upsert(starmap_meta_rel_path(starmap_id))
        .add_upsert(starmaps_index_rel_path())
}

pub(crate) fn load_index(app_data_root: &Path) -> Result<StarMapIndexRecord> {
    // 在读取 index 之前先做一次旧格式迁移（schema 1/2/3 -> 4）。
    // 迁移是幂等的：已经是新格式则跳过；未知版本 fail-closed 返回 Err。
    migration::migrate_index(app_data_root)?;

    let path = index_path(app_data_root);
    // 只有索引真实不存在才返回空索引；读取/权限失败必须返回，不能把
    // “读不到”伪装成“没有星图”。
    let content = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            library::ensure_library_index(app_data_root)?;
            return Ok(StarMapIndexRecord {
                schema_version: migration::NEW_INDEX_SCHEMA_VERSION,
                starmap_ids: vec![],
                root_starmap_ids: vec![],
                main_starmap_by_project: std::collections::HashMap::new(),
                updated_at: now_epoch(),
            });
        }
        Err(error) => {
            return Err(crate::error::Error::Other(format!(
                "failed to read starmap index {}: {error}",
                path.display()
            )))
        }
    };
    let idx: StarMapIndexRecord = serde_json::from_str(&content).map_err(|error| {
        crate::error::Error::Other(format!(
            "corrupt starmap index {}: {error}",
            path.display()
        ))
    })?;
    // 双重保险：迁移入口可能被别的调用方式绕开，反序列化后再断言一次版本。
    if idx.schema_version != migration::NEW_INDEX_SCHEMA_VERSION {
        return Err(crate::error::Error::UnsupportedVersion {
            version: idx.schema_version.to_string(),
        });
    }
    // 素材库目录同样在首次读取星图索引时完成一次性迁移；迁移只读文件，
    // 不回调 load_index，避免递归。
    library::ensure_library_index(app_data_root)?;
    Ok(idx)
}

pub(crate) fn save_index(app_data_root: &Path, idx: &StarMapIndexRecord) -> Result<()> {
    let dir = starmaps_dir(app_data_root);
    fs::create_dir_all(&dir)?;
    let content = serde_json::to_string_pretty(idx)?;
    crate::storage::atomic_write_string(&index_path(app_data_root), &content)
}

fn save_starmap_meta(app_data_root: &Path, meta: &StarMapMeta) -> Result<()> {
    let dir = starmaps_dir(app_data_root);
    fs::create_dir_all(&dir)?;
    let content = serde_json::to_string_pretty(meta)?;
    crate::storage::atomic_write_string(
        &starmap_meta_path(app_data_root, &meta.starmap_id),
        &content,
    )
}

fn load_starmap_meta(app_data_root: &Path, starmap_id: &str) -> Result<StarMapMeta> {
    let path = starmap_meta_path(app_data_root, starmap_id);
    if !path.exists() {
        return Err(crate::error::Error::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("StarMap not found: {}", starmap_id),
        )));
    }
    let content = fs::read_to_string(&path)?;
    let meta: StarMapMeta = serde_json::from_str(&content)?;
    Ok(meta)
}

pub fn list_starmaps(app_data_root: &Path) -> Result<Vec<StarMapMeta>> {
    let idx = load_index(app_data_root)?;
    let mut metas = Vec::new();
    for id in &idx.starmap_ids {
        metas.push(load_starmap_meta(app_data_root, id)?);
    }
    Ok(metas)
}

pub fn list_starmaps_bound_to_project(
    app_data_root: &Path,
    project_id: &str,
) -> Result<Vec<StarMapMeta>> {
    let all = list_starmaps(app_data_root)?;
    Ok(all
        .into_iter()
        .filter(|m| m.project_id.as_deref() == Some(project_id))
        .collect())
}

pub fn get_starmap(app_data_root: &Path, starmap_id: &str) -> Result<StarMapMeta> {
    load_starmap_meta(app_data_root, starmap_id)
}

/// 用预先生成的 starmap_id 创建**一级（根）星图**。
///
/// 与 `create_starmap()` 不同，此函数接受一个已经生成的 `starmap_id`，
/// 而不是内部生成 UUID。供 journal 事务在创建文件之前就知道 child ID 的场景使用。
///
/// 创建 meta 文件和 index 记录：id 同时写进 `starmap_ids` 与 `root_starmap_ids`。
/// 嵌套子星图走 `create_nested_starmap_with_id()`，不能登记成一级星图再靠
/// Embed 关系过滤。
pub fn create_starmap_with_id(
    app_data_root: &Path,
    starmap_id: &str,
    title: &str,
    description: &str,
    accent_color: Option<&str>,
) -> Result<StarMapMeta> {
    create_starmap_entry(
        app_data_root,
        starmap_id,
        title,
        description,
        accent_color,
        true,
        None,
    )
}

/// 用预先生成的 starmap_id 创建**嵌套子星图**（embed 的 child entry）。
///
/// 只写进 `starmap_ids`，不写 `root_starmap_ids`：嵌套身份在创建入口就确定，
/// 一级列表永远不需要事后扫描 Embed 反推。
pub fn create_nested_starmap_with_id(
    app_data_root: &Path,
    starmap_id: &str,
    title: &str,
    description: &str,
    accent_color: Option<&str>,
) -> Result<StarMapMeta> {
    create_nested_starmap_with_asset_entry(
        app_data_root,
        starmap_id,
        title,
        description,
        accent_color,
        None,
    )
}

pub(crate) fn create_nested_starmap_with_asset_entry(
    app_data_root: &Path,
    starmap_id: &str,
    title: &str,
    description: &str,
    accent_color: Option<&str>,
    library_entry_id: Option<&str>,
) -> Result<StarMapMeta> {
    create_starmap_entry(
        app_data_root,
        starmap_id,
        title,
        description,
        accent_color,
        false,
        library_entry_id,
    )
}

fn create_starmap_entry(
    app_data_root: &Path,
    starmap_id: &str,
    title: &str,
    description: &str,
    accent_color: Option<&str>,
    is_root: bool,
    library_entry_id: Option<&str>,
) -> Result<StarMapMeta> {
    let now = now_epoch();
    let meta = StarMapMeta {
        starmap_id: starmap_id.to_string(),
        title: title.to_string(),
        description: description.to_string(),
        project_id: None,
        accent_color: accent_color.unwrap_or(&default_accent_color()).to_string(),
        created_at: now,
        updated_at: now,
    };
    save_starmap_meta(app_data_root, &meta)?;
    let mut idx = load_index(app_data_root)?;
    if !idx.starmap_ids.iter().any(|id| id == &meta.starmap_id) {
        idx.starmap_ids.push(meta.starmap_id.clone());
    }
    if is_root && !idx.root_starmap_ids.iter().any(|id| id == &meta.starmap_id) {
        idx.root_starmap_ids.push(meta.starmap_id.clone());
    }
    idx.updated_at = now;
    save_index(app_data_root, &idx)?;
    // 星图本身也是库中的一类素材。库归属与 meta.project_id 独立，
    // 这里只负责让新星图出现在默认库目录中，不反向决定星图身份。
    library::ensure_starmap_asset_with_entry_id(app_data_root, &meta, library_entry_id)?;
    Ok(meta)
}

pub fn create_starmap(
    app_data_root: &Path,
    title: &str,
    description: &str,
    accent_color: Option<&str>,
) -> Result<StarMapMeta> {
    let starmap_id = format!("sm_{}", uuid::Uuid::new_v4());
    create_starmap_with_id(app_data_root, &starmap_id, title, description, accent_color)
}

///   create_starmap_with_id 的变更集版本。
///
/// 返回 `(StarMapMeta, WorkspaceChangeSet)`，变更集包含
/// `Upsert(starmaps/{id}.meta.json) + Upsert(starmaps/index.json)`。
pub fn create_starmap_with_id_with_changes(
    app_data_root: &Path,
    starmap_id: &str,
    title: &str,
    description: &str,
    accent_color: Option<&str>,
) -> Result<(
    StarMapMeta,
    crate::storage::workspace_git::WorkspaceChangeSet,
)> {
    let meta = create_starmap_with_id(app_data_root, starmap_id, title, description, accent_color)?;
    let change_set = change_set_for_meta_and_index(&meta.starmap_id);
    Ok((meta, change_set))
}

///   create_starmap 的变更集版本。
///
/// 返回 `(StarMapMeta, WorkspaceChangeSet)`，变更集包含
/// `Upsert(starmaps/{id}.meta.json) + Upsert(starmaps/index.json)`。
pub fn create_starmap_with_changes(
    app_data_root: &Path,
    title: &str,
    description: &str,
    accent_color: Option<&str>,
) -> Result<(
    StarMapMeta,
    crate::storage::workspace_git::WorkspaceChangeSet,
)> {
    let meta = create_starmap(app_data_root, title, description, accent_color)?;
    let change_set = change_set_for_meta_and_index(&meta.starmap_id);
    Ok((meta, change_set))
}

pub fn rename_starmap(
    app_data_root: &Path,
    starmap_id: &str,
    new_title: &str,
) -> Result<StarMapMeta> {
    let mut meta = load_starmap_meta(app_data_root, starmap_id)?;
    if meta.title == new_title {
        return Ok(meta);
    }
    meta.title = new_title.to_string();
    meta.updated_at = now_epoch();
    save_starmap_meta(app_data_root, &meta)?;
    // rename 不重写 index：title 只在 meta 文件里，index 不持久化 title，
    // 不为了更新 index.updated_at 形成无意义双写。
    Ok(meta)
}

///   rename_starmap 的变更集版本。
///
/// 变更集：`Upsert(starmaps/{id}.meta.json)`。rename 不再写 index。
pub fn rename_starmap_with_changes(
    app_data_root: &Path,
    starmap_id: &str,
    new_title: &str,
) -> Result<(
    StarMapMeta,
    crate::storage::workspace_git::WorkspaceChangeSet,
)> {
    let meta = rename_starmap(app_data_root, starmap_id, new_title)?;
    Ok((
        meta,
        crate::storage::workspace_git::WorkspaceChangeSet::new()
            .add_upsert(starmap_meta_rel_path(starmap_id)),
    ))
}

/// 把星图绑定到项目。
///
/// 先清旧 main index，再写 meta：如果 meta 写失败，最多变成"这个 project
/// 暂时没有 main"，不会留下"main 指向不属于这个 project 的星图"。
///
/// 返回 `index_changed`：index 是否真的被改过。`_with_changes` 版本据此
/// 组装真实写入路径的 change set。
pub fn bind_starmap_to_project(
    app_data_root: &Path,
    starmap_id: &str,
    project_id: &str,
) -> Result<bool> {
    let mut meta = load_starmap_meta(app_data_root, starmap_id)?;
    let old_project_id = meta.project_id.clone();

    // 维护不变量：main_starmap_by_project[pid] 指向的星图其 meta.project_id 必须等于 pid。
    // 先清旧 main 映射（如果存在且不同），确保 save_index 成功落盘后再写 meta。
    let mut index_changed = false;
    if let Some(old_pid) = &old_project_id {
        if old_pid != project_id {
            let mut idx = load_index(app_data_root)?;
            if idx.main_starmap_by_project.get(old_pid) == Some(&starmap_id.to_string()) {
                idx.main_starmap_by_project.remove(old_pid);
                idx.updated_at = now_epoch();
                save_index(app_data_root, &idx)?;
                index_changed = true;
            }
        }
    }

    meta.project_id = Some(project_id.to_string());
    meta.updated_at = now_epoch();
    save_starmap_meta(app_data_root, &meta)?;

    Ok(index_changed)
}

///   bind_starmap_to_project 的变更集版本。
///
/// 根据 `bind_starmap_to_project` 返回的 `index_changed` 组装真实写入路径的
/// change set：index 没有变化时只含 meta，否则含 meta + index。
pub fn bind_starmap_to_project_with_changes(
    app_data_root: &Path,
    starmap_id: &str,
    project_id: &str,
) -> Result<crate::storage::workspace_git::WorkspaceChangeSet> {
    let index_changed = bind_starmap_to_project(app_data_root, starmap_id, project_id)?;
    let mut change_set = crate::storage::workspace_git::WorkspaceChangeSet::new()
        .add_upsert(starmap_meta_rel_path(starmap_id));
    if index_changed {
        change_set = change_set.add_upsert(starmaps_index_rel_path());
    }
    Ok(change_set)
}

/// 设置项目的主星图。
///
/// 先校验目标星图已绑定到该 project（`meta.project_id == Some(project_id)`），
/// 校验通过后只修改 `main_starmap_by_project` 映射，不再顺带改写目标 meta。
/// "设为主星图"与"绑定到作品"是两个独立的关系，不能混在一起。
///
/// 维护不变量：`main_starmap_by_project[project_id]` 指向的星图，
/// 其 `meta.project_id` 必须等于这个 `project_id`。
///
/// 返回 `index_changed`：index 是否真的被改过。映射本来就相同时返回 `Ok(false)`。
pub fn set_main_starmap_for_project(
    app_data_root: &Path,
    starmap_id: &str,
    project_id: &str,
) -> Result<bool> {
    // 先读目标 meta，确认星图存在。
    let meta = load_starmap_meta(app_data_root, starmap_id)?;
    // 要设成某个 project 的 main，目标必须已经 meta.project_id == Some(project_id)，
    // 否则直接 Err。
    if meta.project_id.as_deref() != Some(project_id) {
        return Err(crate::error::Error::Other(format!(
            "starmap '{}' is not bound to project '{}' (current project_id: {:?}); \
             bind it first before setting as main",
            starmap_id, project_id, meta.project_id
        )));
    }

    // 校验完成以后只修改 main_starmap_by_project。
    // 只有在 main 映射真的变化时才写 index，不为了 index.updated_at 形成无意义双写。
    let mut idx = load_index(app_data_root)?;
    if idx.main_starmap_by_project.get(project_id) == Some(&starmap_id.to_string()) {
        return Ok(false);
    }
    idx.main_starmap_by_project
        .insert(project_id.to_string(), starmap_id.to_string());
    idx.updated_at = now_epoch();
    save_index(app_data_root, &idx)?;
    Ok(true)
}

///   set_main_starmap_for_project 的变更集版本。
///
/// 根据 `set_main_starmap_for_project` 返回的 `index_changed` 组装真实写入路径的
/// change set：index 没有变化时返回空 change set，否则含 `Upsert(starmaps/index.json)`。
pub fn set_main_starmap_for_project_with_changes(
    app_data_root: &Path,
    starmap_id: &str,
    project_id: &str,
) -> Result<crate::storage::workspace_git::WorkspaceChangeSet> {
    let index_changed = set_main_starmap_for_project(app_data_root, starmap_id, project_id)?;

    let change_set = if index_changed {
        crate::storage::workspace_git::WorkspaceChangeSet::new()
            .add_upsert(starmaps_index_rel_path())
    } else {
        crate::storage::workspace_git::WorkspaceChangeSet::new()
    };
    Ok(change_set)
}

pub fn get_main_starmap_for_project(
    app_data_root: &Path,
    project_id: &str,
) -> Result<Option<StarMapMeta>> {
    let idx = load_index(app_data_root)?;
    if let Some(starmap_id) = idx.main_starmap_by_project.get(project_id) {
        return Ok(Some(load_starmap_meta(app_data_root, starmap_id)?));
    }
    Ok(None)
}

/// 把星图从项目解绑。
///
/// 先清 main index，再写 meta：如果 meta 写失败，最多变成"这个 project
/// 暂时没有 main"，不会留下"main 指向不属于这个 project 的星图"。
///
/// 返回 `index_changed`：index 是否真的被改过。
pub fn unbind_starmap_from_project(app_data_root: &Path, starmap_id: &str) -> Result<bool> {
    let mut meta = load_starmap_meta(app_data_root, starmap_id)?;
    let old_project_id = meta.project_id.clone();

    // 先清 main 映射（如果它是 main），确保 save_index 成功落盘后再写 meta。
    let mut index_changed = false;
    if let Some(pid) = &old_project_id {
        let mut idx = load_index(app_data_root)?;
        if idx.main_starmap_by_project.get(pid) == Some(&starmap_id.to_string()) {
            idx.main_starmap_by_project.remove(pid);
            idx.updated_at = now_epoch();
            save_index(app_data_root, &idx)?;
            index_changed = true;
        }
    }

    meta.project_id = None;
    meta.updated_at = now_epoch();
    save_starmap_meta(app_data_root, &meta)?;

    Ok(index_changed)
}

///   unbind_starmap_from_project 的变更集版本。
///
/// 根据 `unbind_starmap_from_project` 返回的 `index_changed` 组装真实写入路径的
/// change set：index 没有变化时只含 meta，否则含 meta + index。
pub fn unbind_starmap_from_project_with_changes(
    app_data_root: &Path,
    starmap_id: &str,
) -> Result<crate::storage::workspace_git::WorkspaceChangeSet> {
    let index_changed = unbind_starmap_from_project(app_data_root, starmap_id)?;
    let mut change_set = crate::storage::workspace_git::WorkspaceChangeSet::new()
        .add_upsert(starmap_meta_rel_path(starmap_id));
    if index_changed {
        change_set = change_set.add_upsert(starmaps_index_rel_path());
    }
    Ok(change_set)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StarMapReference {
    pub host_starmap_id: String,
    pub host_title: String,
    pub ref_type: String, // "embed", "link", "portal", "edge"
    pub ref_id: String,
    pub target_starmap_id: String,
}

/// 判断路径是否穿越或落在 `target_starmap_id`。
///
/// 引用范围由起点和实际穿越的画布决定，不需要读取终点节点或锚点。
/// 一旦无法读取必要的 Embed/Portal 路径段，扫描仍需拒绝删除。
/// 引用扫描场景已 flush，传空 overlays 的 context（从磁盘读取）。
fn target_path_references_starmap(
    context: &crate::starmap::graph::resolve::GraphResolverContext,
    path: &crate::starmap::types::reference::StarMapTargetPath,
    target_starmap_id: &str,
) -> Result<bool> {
    if path.starmap_id == target_starmap_id {
        return Ok(true);
    }
    if path.segments.is_empty() {
        return Ok(false);
    }
    let canvas_path = crate::starmap::types::reference::StarMapTargetPath {
        starmap_id: path.starmap_id.clone(),
        segments: path.segments.clone(),
        target: crate::starmap::semantic::StarMapTargetDetail::Starmap,
    };
    match crate::starmap::graph::resolve::resolve_target(context, &canvas_path) {
        Ok(resolved) => Ok(resolved
            .traversed_starmap_ids
            .iter()
            .any(|id| id == target_starmap_id)),
        Err(status) => Err(crate::error::Error::Io(std::io::Error::other(format!(
            "StarMap resolver failed during reference scan: {status:?}"
        )))),
    }
}

#[allow(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    clippy::excessive_nesting,
    clippy::too_many_arguments,
    clippy::type_complexity
)]
pub fn find_starmap_references(
    app_data_root: &Path,
    target_starmap_id: &str,
) -> Result<Vec<StarMapReference>> {
    let mut refs = Vec::new();
    let idx = load_index(app_data_root)?;

    // 引用扫描场景已 flush，传空 overlays 的 context（从磁盘读取）。
    let context =
        crate::starmap::graph::resolve::GraphResolverContext::new_disk_only(app_data_root);

    let mut node_bindings = None;
    for id in &idx.starmap_ids {
        let scan_error = |endpoint: &str, object_id: &str, error: crate::error::Error| {
            log::warn!(
                "StarMap reference scan failed: target={target_starmap_id}, owner={id}, endpoint={endpoint}, object={object_id}: {error}"
            );
            crate::error::Error::Other(
                "有一处星图引用无法读取，暂时无法确认删除是否会影响其他星图。".to_owned(),
            )
        };
        let host_meta = load_starmap_meta(app_data_root, id)
            .map_err(|error| scan_error("map.meta", id, error))?;
        let mut store = crate::starmap::store::StarMapStore::new(app_data_root, id);
        // 声明的对象读取失败仍会拒绝删除；这次扫描不重复生成 UI 诊断。
        store
            .load_for_reference_scan(&mut node_bindings)
            .map_err(|error| scan_error("map.graph", id, error))?;
        let references_target = |endpoint: &str,
                                 object_id: &str,
                                 path: &types::reference::StarMapTargetPath| {
            target_path_references_starmap(&context, path, target_starmap_id)
                .map_err(|error| scan_error(endpoint, object_id, error))
        };
        // 1. Check embeds — target_starmap_id 和 host_path 都可能引用目标星图
        for embed in store.all_embeds() {
            if embed.target_starmap_id == target_starmap_id {
                refs.push(StarMapReference {
                    host_starmap_id: id.clone(),
                    host_title: host_meta.title.clone(),
                    ref_type: "embed".to_string(),
                    ref_id: embed.instance_id.clone(),
                    target_starmap_id: target_starmap_id.to_string(),
                });
            }
            // Embed 的 host_path 也可能穿越或落在目标星图
            if references_target("embed.hostPath", &embed.instance_id, &embed.host_path)? {
                refs.push(StarMapReference {
                    host_starmap_id: id.clone(),
                    host_title: host_meta.title.clone(),
                    ref_type: "embed".to_string(),
                    ref_id: embed.instance_id.clone(),
                    target_starmap_id: target_starmap_id.to_string(),
                });
            }
        }

        // 2. Check links — source 和 target 都可能引用目标星图
        for link in store.all_links() {
            if references_target("link.source", &link.link_id, &link.source)? {
                refs.push(StarMapReference {
                    host_starmap_id: id.clone(),
                    host_title: host_meta.title.clone(),
                    ref_type: "link".to_string(),
                    ref_id: link.link_id.clone(),
                    target_starmap_id: target_starmap_id.to_string(),
                });
            }
            if references_target("link.target", &link.link_id, &link.target)? {
                refs.push(StarMapReference {
                    host_starmap_id: id.clone(),
                    host_title: host_meta.title.clone(),
                    ref_type: "link".to_string(),
                    ref_id: link.link_id.clone(),
                    target_starmap_id: target_starmap_id.to_string(),
                });
            }
        }

        // 3. Check edges
        for edge in store.all_edges() {
            let matches = references_target("edge.from", &edge.id, &edge.from)?
                || references_target("edge.to", &edge.id, &edge.to)?;

            if matches {
                refs.push(StarMapReference {
                    host_starmap_id: id.clone(),
                    host_title: host_meta.title.clone(),
                    ref_type: "edge".to_string(),
                    ref_id: edge.id.clone(),
                    target_starmap_id: target_starmap_id.to_string(),
                });
            }
        }

        // 4. Check portals
        for node in store.all_nodes() {
            if let Some(portal) = &node.portal {
                if portal.destination_starmap_id == target_starmap_id {
                    refs.push(StarMapReference {
                        host_starmap_id: id.clone(),
                        host_title: host_meta.title.clone(),
                        ref_type: "portal".to_string(),
                        ref_id: node.id.clone(),
                        target_starmap_id: target_starmap_id.to_string(),
                    });
                }
            }
        }
    }

    Ok(refs)
}

/// 从全部星图 meta 与图数据推导一级（根）星图集合的纯函数。
///
/// **只供 index schema 迁移使用**：老 index 没有显式 `root_starmap_ids` 时，
/// 用当时的 Embed / legacy portal 关系做一次身份迁移，结果持久化后，正常运行
/// 不再调用这里，也不再为了列一级页扫描全部 graph。
///
/// 判断依据：
/// 1. 扫描所有星图的 `graph.embeds[].target_starmap_id`，这些目标不进入一级列表。
/// 2. 兼容旧版"伪子星图"：旧实现用 Note 节点 + portal（destination_target=null）
///    来模拟子星图嵌入。旧生成签名里 `portal.destination_starmap_id` 直接指向被嵌入
///    的子星图 id，因此按 `portal.destination_starmap_id` 判断该子星图应被排除。
///    根/子身份只看稳定 id 关系，节点改名不能把子星图"改成根图"。
pub(crate) fn filter_root_starmaps(
    all_starmaps: Vec<StarMapMeta>,
    graphs: &[crate::starmap::types::StarMapGraph],
) -> Vec<StarMapMeta> {
    // 已知星图 id 集合：用于判断 portal 目标是否指向当前存在的星图。
    let known_ids: std::collections::HashSet<String> = all_starmaps
        .iter()
        .map(|sm| sm.starmap_id.clone())
        .collect();

    // 收集所有应从一级列表排除的 starmap_id（embed 目标 + legacy child）。
    let mut excluded: std::collections::HashSet<String> = std::collections::HashSet::new();

    for graph in graphs {
        // 正式 Embed：target_starmap_id 是子星图，排除。
        for embed in &graph.embeds {
            excluded.insert(embed.target_starmap_id.clone());
        }

        // Legacy child：Note + portal 非空 + destination_target 为 null
        // + portal.destination_starmap_id 指向当前已知星图集合
        // → 该目标星图是旧实现的伪子星图，排除。
        // 不比较节点标题与目标星图标题：根/子身份只看稳定 id 关系。
        for node in &graph.nodes {
            if node.kind != crate::starmap::types::StarMapNodeKind::Note {
                continue;
            }
            let Some(portal) = &node.portal else {
                continue;
            };
            let target_id = &portal.destination_starmap_id;
            let is_legacy_child =
                portal.destination_target.is_none() && known_ids.contains(target_id);
            if is_legacy_child {
                excluded.insert(target_id.clone());
            }
        }
    }

    all_starmaps
        .into_iter()
        .filter(|sm| !excluded.contains(&sm.starmap_id))
        .collect()
}

/// 列出一级（根）星图。
///
/// 直接读 index 里显式持久化的 `root_starmap_ids`，再取对应 meta；
/// 不再加载全部 `StarMapStore` 扫描 Embed 反推根身份。
///
/// 根/嵌套身份在创建入口写定：普通新建星图同时进 starmap_ids 与
/// root_starmap_ids，嵌套子星图只进 starmap_ids。
pub fn list_root_starmaps(app_data_root: &Path) -> Result<Vec<StarMapMeta>> {
    let idx = load_index(app_data_root)?;
    let mut metas = Vec::with_capacity(idx.root_starmap_ids.len());
    for id in &idx.root_starmap_ids {
        metas.push(load_starmap_meta(app_data_root, id)?);
    }
    Ok(metas)
}

/// 受控修改一张星图的“一级/嵌套”身份。
///
/// 根身份只改变 `root_starmap_ids`，不删除 `starmap_ids` 中的真实星图，
/// 也不触碰星图内容。返回是否实际发生改变。
pub(crate) fn set_starmap_root(
    app_data_root: &Path,
    starmap_id: &str,
    is_root: bool,
) -> Result<bool> {
    let mut idx = load_index(app_data_root)?;
    if !idx.starmap_ids.iter().any(|id| id == starmap_id) {
        return Err(crate::error::Error::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("StarMap not found: {}", starmap_id),
        )));
    }
    let was_root = idx.root_starmap_ids.iter().any(|id| id == starmap_id);
    if was_root == is_root {
        return Ok(false);
    }
    if is_root {
        idx.root_starmap_ids.push(starmap_id.to_string());
    } else {
        idx.root_starmap_ids.retain(|id| id != starmap_id);
    }
    idx.updated_at = now_epoch();
    save_index(app_data_root, &idx)?;
    Ok(true)
}

#[cfg(test)]
mod tests;
