//! 附近设备冲突：Core 保存远端版本，用户决议只修改 Peer 对象与冲突状态。
//!
//! 传输与 ACK 属于平台；这里不读取传输设备目录，也不写 Git 的
//! `state.local.json:known_files` 或 Git 冲突记录。

use std::path::{Path, PathBuf};

use base64::Engine;
use serde::{Deserialize, Serialize};

use super::path::ValidatedSyncPath;
use super::types::{
    AppDataGroup, ManifestFileRecord, SyncConflictKind, SyncConflictPreview, SyncManifest,
    SyncScope,
};
use super::SyncService;

/// 平台传入已校验的传输对象；Core 重新读取 live 与 Peer 基线后裁决。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerCommitRequest {
    /// 传输会话的对端稳定设备 ID，用于查找共同基线。
    pub peer_device_id: String,
    /// 本机设备 ID，用于拒绝导入本机独占的统计分区。
    pub local_device_id: String,
    /// 包含 `app/` 或 `projects/<id>/` 前缀的对象路径。
    pub path: String,
    /// 远端字节的 MD5 版本摘要。
    pub content_hash: String,
    /// 来源对象的修改时间，普通元数据平局比较使用。
    pub modified_at_ms: i64,
    /// 对象原始写入设备 ID，普通元数据平局比较使用。
    pub owner_device_id: String,
    /// 显式删除事实，不由文件缺失推断。
    pub deleted: bool,
    /// 非删除对象的 base64 字节。
    pub bytes_base64: String,
    /// 星图稳定 ID 合并候选，仅在语义路径使用。
    pub semantic_merge: Option<PeerSemanticMerge>,
}

/// 星图稳定 ID 合并器给出的候选；Core 核对合并所依据的本地哈希。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerSemanticMerge {
    /// 计算候选时读取的本地版本。
    pub local_hash: String,
    /// 计算候选时读取的 Peer 共同基线。
    pub base_hash: Option<String>,
    /// 合并候选的 base64 字节；发生冲突时为空。
    pub bytes_base64: String,
    /// 候选合并是否仍有不能自动裁决的成员。
    pub conflict: bool,
    /// 冲突页展示的原因。
    pub description: String,
}

/// Core 单对象提交的实际结果；只有 `applied` 才能回报落盘版本。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerCommitOutcome {
    /// 本次是否改变 live 对象或墓碑。
    pub applied: bool,
    /// 本次是否保存一条待用户处理的冲突。
    pub conflict: bool,
    /// 实际落盘版本，星图合并时可能不同于收到的摘要。
    pub content_hash: String,
    /// 实际落盘版本是否为删除。
    pub deleted: bool,
}

/// Core 保存一条 Peer 冲突所需的远端材料。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerConflictRequest {
    /// 产生冲突的对端设备 ID。
    pub peer_device_id: String,
    /// 完整 Peer 对象路径。
    pub path: String,
    /// 远端内容摘要或墓碑版本。
    pub content_hash: String,
    /// 远端对象版本时间。
    pub modified_at_ms: i64,
    /// 远端对象原始写入设备。
    pub owner_device_id: String,
    /// 远端是否为显式删除。
    pub deleted: bool,
    /// 远端快照的 base64 字节，删除时为空。
    pub bytes_base64: String,
    /// 给用户看的冲突原因。
    pub description: String,
    /// 迁移旧记录时保留其原始本地版本；新冲突由 Core 读取 live。
    pub expected_local_hash: Option<String>,
}

/// ACK 后确认的 Peer 基线批次。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerAgreementRequest {
    /// 本批次的对端稳定设备 ID。
    pub peer_device_id: String,
    /// 已确认的完整对象版本。
    pub entries: Vec<PeerAgreementEntry>,
}

/// 一条双方已确认的对象版本。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerAgreementEntry {
    /// 完整 Peer 对象路径。
    pub path: String,
    /// 内容摘要或墓碑版本。
    pub content_hash: String,
    /// 该版本是否为删除。
    pub deleted: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PeerAgreementFile {
    version: u32,
    devices: Vec<PeerAgreementDevice>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PeerAgreementDevice {
    device_id: String,
    objects: std::collections::HashMap<String, String>,
    updated_at: i64,
}

/// Core 本地持久化的 Peer 冲突记录。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerConflict {
    /// 发生冲突的对端设备 ID。
    pub peer_device_id: String,
    /// 完整 Peer 对象路径。
    pub path: String,
    /// 记录冲突时本地内容摘要。
    pub local_hash: String,
    /// 远端内容摘要或墓碑版本。
    pub remote_hash: String,
    /// 远端对象版本时间。
    pub modified_at_ms: i64,
    /// 远端对象原始写入设备。
    pub owner_device_id: String,
    /// 冲突记录创建时间，Unix 秒。
    pub created_at: i64,
    /// 给用户看的冲突原因。
    pub description: String,
    /// 双方内容不同或远端删除。
    pub kind: SyncConflictKind,
    /// App 根下保存的远端快照相对路径。
    pub snapshot_path: Option<String>,
}

impl PeerConflict {
    /// 对同一路径的新冲突生成不同的预览版本令牌。
    pub fn revision_token(&self) -> String {
        crate::chapter::content_sha256(&format!(
            "{:?}",
            (
                &self.peer_device_id,
                &self.path,
                &self.local_hash,
                &self.remote_hash,
                self.created_at,
                &self.kind
            )
        ))
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PeerConflictFile {
    conflicts: Vec<PeerConflict>,
}

/// 返回经 Core 路径验证后的同步根、相对路径与完整 Peer 对象路径。
pub fn target_for_path(
    app_data_root: &Path,
    projects_root: &Path,
    raw: &str,
) -> crate::Result<(PathBuf, String, String)> {
    if raw.contains('\\') {
        return Err(crate::Error::Other("peer path contains backslash".into()));
    }
    let validated = ValidatedSyncPath::new(raw)?;
    let path = validated.as_str();
    let (root, relative, scope) = if let Some(relative) = path.strip_prefix("app/") {
        (app_data_root.to_path_buf(), relative, SyncScope::App)
    } else if let Some(rest) = path.strip_prefix("projects/") {
        let (project_id, relative) = rest
            .split_once('/')
            .ok_or_else(|| crate::Error::Other("peer project path requires an object".into()))?;
        if project_id.is_empty()
            || !project_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(crate::Error::Other("invalid peer project id".into()));
        }
        (projects_root.join(project_id), relative, SyncScope::Project)
    } else {
        return Err(crate::Error::Other("unknown peer object root".into()));
    };
    if relative == "app-meta/sync/manifest.sync.json"
        || !SyncService::is_whitelisted_path(relative, scope)
    {
        return Err(crate::Error::Other(format!(
            "peer object not allowed: {path}"
        )));
    }
    if root
        .symlink_metadata()
        .is_ok_and(|meta| meta.file_type().is_symlink())
    {
        return Err(crate::Error::Other("Peer target root is a symlink".into()));
    }
    let mut component_path = root.clone();
    for component in relative.split('/') {
        component_path.push(component);
        match component_path.symlink_metadata() {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(crate::Error::Other(
                    "Peer target path contains a symlink".into(),
                ))
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok((root, relative.to_string(), path.to_string()))
}

fn conflicts_path(app_data_root: &Path) -> PathBuf {
    app_data_root.join("app-meta/peer/conflicts.local.json")
}

fn snapshot_full_path(app_data_root: &Path, raw: &str) -> crate::Result<PathBuf> {
    let path = ValidatedSyncPath::new(raw)?;
    if !path.as_str().starts_with("app-meta/peer/snapshots/") || raw.contains('\\') {
        return Err(crate::Error::Other("invalid Peer snapshot path".into()));
    }
    Ok(path.join_under(app_data_root))
}

fn load_conflicts(app_data_root: &Path) -> crate::Result<PeerConflictFile> {
    let path = conflicts_path(app_data_root);
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| crate::Error::Other(format!("invalid Peer conflicts: {e}"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(PeerConflictFile::default()),
        Err(e) => Err(e.into()),
    }
}

fn save_conflicts(app_data_root: &Path, file: &PeerConflictFile) -> crate::Result<()> {
    let bytes = serde_json::to_vec(file).map_err(|e| crate::Error::Other(e.to_string()))?;
    crate::storage::atomic_write_bytes(&conflicts_path(app_data_root), &bytes)
}

/// Peer 决议沿用接收端现有 V1 清单路径，让下一轮对象枚举看到恢复或墓碑。
fn peer_manifest_path(root: &Path, app: bool, relative: &str) -> PathBuf {
    if app {
        let group = if relative == "starmaps/index.json" {
            AppDataGroup::StarmapIndex
        } else if relative.starts_with("starmaps/library/") {
            AppDataGroup::StarmapIndex
        } else if let Some(rest) = relative.strip_prefix("starmaps/") {
            let segment = rest.split('/').next().unwrap_or_default();
            let id = segment.strip_suffix(".meta.json").unwrap_or(segment);
            AppDataGroup::Starmap(id.to_string())
        } else if let Some(rest) = relative.strip_prefix("stats/events/") {
            AppDataGroup::StatsDevice(rest.split('/').next().unwrap_or_default().to_string())
        } else {
            AppDataGroup::Global
        };
        root.join(group.local_manifest_path())
    } else {
        root.join("app-meta/sync/manifest.sync.json")
    }
}

fn update_peer_manifest(
    root: &Path,
    app: bool,
    relative: &str,
    hash: &str,
    modified_at_ms: i64,
    owner_device_id: &str,
    deleted: bool,
) -> crate::Result<()> {
    let manifest_path = peer_manifest_path(root, app, relative);
    let mut manifest: SyncManifest = match std::fs::read(&manifest_path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| crate::Error::Other(format!("invalid Peer manifest: {e}")))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => SyncManifest::default(),
        Err(e) => return Err(e.into()),
    };
    manifest.files.retain(|item| item.path != relative);
    manifest.files.push(ManifestFileRecord {
        path: relative.to_string(),
        content_hash: hash.to_string(),
        updated_at_ms: modified_at_ms,
        deleted_at_ms: if deleted { Some(modified_at_ms) } else { None },
        device_id: owner_device_id.to_string(),
        op: if deleted { "delete" } else { "upsert" }.into(),
        schema_version: 1,
    });
    let bytes = serde_json::to_vec(&manifest).map_err(|e| crate::Error::Other(e.to_string()))?;
    crate::storage::atomic_write_bytes(&manifest_path, &bytes)
}

/// 收到冲突时保存对端快照；同路径另一设备的未解决冲突不会被覆盖。
pub fn record_conflict(
    app_data_root: &Path,
    projects_root: &Path,
    request: &PeerConflictRequest,
) -> crate::Result<()> {
    if request.peer_device_id.is_empty() {
        return Err(crate::Error::Other("peer device id is required".into()));
    }
    let (root, relative, path) = target_for_path(app_data_root, projects_root, &request.path)?;
    let bytes = if request.deleted {
        Vec::new()
    } else {
        base64::engine::general_purpose::STANDARD
            .decode(&request.bytes_base64)
            .map_err(|e| crate::Error::Other(format!("invalid peer object bytes: {e}")))?
    };
    if !request.deleted && super::hash::content_md5(&bytes) != request.content_hash {
        return Err(crate::Error::Other("peer object hash mismatch".into()));
    }
    let current_local_hash = match std::fs::read(root.join(&relative)) {
        Ok(bytes) => super::hash::content_md5(&bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let local_hash = request
        .expected_local_hash
        .clone()
        .unwrap_or(current_local_hash);
    let mut file = load_conflicts(app_data_root)?;
    if file
        .conflicts
        .iter()
        .any(|c| c.path == path && c.peer_device_id != request.peer_device_id)
    {
        return Err(crate::Error::Other(
            "another peer conflict is pending for this path".into(),
        ));
    }
    let snapshot_path = if request.deleted {
        None
    } else {
        let snapshot_name = crate::chapter::content_sha256(&format!(
            "{}:{}:{}",
            request.peer_device_id, path, request.content_hash
        ));
        let relative_snapshot = format!("app-meta/peer/snapshots/{snapshot_name}.remote");
        crate::storage::atomic_write_bytes(&app_data_root.join(&relative_snapshot), &bytes)?;
        Some(relative_snapshot)
    };
    let record = PeerConflict {
        peer_device_id: request.peer_device_id.clone(),
        path: path.clone(),
        local_hash,
        remote_hash: request.content_hash.clone(),
        modified_at_ms: request.modified_at_ms,
        owner_device_id: request.owner_device_id.clone(),
        created_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64,
        description: request.description.clone(),
        kind: if request.deleted {
            SyncConflictKind::RemoteDeleted
        } else {
            SyncConflictKind::BothChanged
        },
        snapshot_path,
    };
    file.conflicts.retain(|c| c.path != path);
    file.conflicts.push(record);
    save_conflicts(app_data_root, &file)
}

pub fn list_conflicts(app_data_root: &Path) -> crate::Result<Vec<PeerConflict>> {
    Ok(load_conflicts(app_data_root)?.conflicts)
}

/// 将旧鸿蒙误写入 Git 冲突文件的 Peer 条目搬到独立存储。
/// 先写 Peer 记录，再清理旧 canonical 与 state 镜像；重试时按完整路径去重。
pub fn migrate_legacy_conflicts(app_data_root: &Path, projects_root: &Path) -> crate::Result<()> {
    let mut roots = vec![(
        app_data_root.to_path_buf(),
        app_data_root.join("app-meta/sync/conflicts.json"),
    )];
    let groups = app_data_root.join("app-meta/sync/groups");
    if groups.is_dir() {
        for entry in std::fs::read_dir(groups)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                roots.push((
                    app_data_root.to_path_buf(),
                    entry.path().join("conflicts.json"),
                ));
            }
        }
    }
    if projects_root.is_dir() {
        for entry in std::fs::read_dir(projects_root)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                let root = entry.path();
                roots.push((root.clone(), root.join("app-meta/sync/conflicts.json")));
            }
        }
    }
    for (root, canonical) in roots {
        let bytes = match std::fs::read(&canonical) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        let conflicts: Vec<super::types::SyncConflict> = serde_json::from_slice(&bytes)
            .map_err(|e| crate::Error::Other(format!("invalid legacy conflicts: {e}")))?;
        let mut kept = Vec::new();
        let mut moved_paths = Vec::new();
        for conflict in conflicts {
            let legacy_peer = (conflict.description.starts_with("附近设备同步：")
                || conflict
                    .remote_snapshot_path
                    .as_deref()
                    .and_then(|path| Path::new(path).file_name())
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("peer-")))
                && (conflict.remote_path.starts_with("app/")
                    || conflict.remote_path.starts_with("projects/"));
            if !legacy_peer {
                kept.push(conflict);
                continue;
            }
            let (target_root, relative, full) =
                target_for_path(app_data_root, projects_root, &conflict.remote_path)?;
            if target_root != root || relative != conflict.local_path {
                return Err(crate::Error::Other(
                    "legacy Peer conflict target mismatch".into(),
                ));
            }
            if !load_conflicts(app_data_root)?
                .conflicts
                .iter()
                .any(|item| item.path == full)
            {
                let snapshot = match &conflict.remote_snapshot_path {
                    Some(raw) => {
                        let rel = ValidatedSyncPath::new(raw)?;
                        if !rel.as_str().starts_with("app-meta/sync/") {
                            return Err(crate::Error::Other("invalid legacy Peer snapshot".into()));
                        }
                        std::fs::read(rel.join_under(&root))?
                    }
                    None if conflict.kind == SyncConflictKind::RemoteDeleted => Vec::new(),
                    None => return Err(crate::Error::Other("legacy Peer snapshot missing".into())),
                };
                let request = PeerConflictRequest {
                    peer_device_id: "legacy-unknown".into(),
                    path: full,
                    content_hash: conflict.remote_hash.clone(),
                    modified_at_ms: conflict.created_at.saturating_mul(1000),
                    owner_device_id: "legacy-unknown".into(),
                    deleted: conflict.kind == SyncConflictKind::RemoteDeleted,
                    bytes_base64: base64::engine::general_purpose::STANDARD.encode(snapshot),
                    description: conflict.description.clone(),
                    expected_local_hash: Some(conflict.local_hash.clone()),
                };
                record_conflict(app_data_root, projects_root, &request)?;
            }
            moved_paths.push(relative);
        }
        if moved_paths.is_empty() {
            continue;
        }
        let bytes = serde_json::to_vec(&kept).map_err(|e| crate::Error::Other(e.to_string()))?;
        crate::storage::atomic_write_bytes(&canonical, &bytes)?;
        let clear_from_state: Vec<&String> = moved_paths
            .iter()
            .filter(|path| !kept.iter().any(|conflict| &conflict.local_path == *path))
            .collect();
        let state_path = canonical.with_file_name("state.local.json");
        if let Ok(state_bytes) = std::fs::read(&state_path) {
            let mut state: serde_json::Value = serde_json::from_slice(&state_bytes)
                .map_err(|e| crate::Error::Other(format!("invalid legacy Peer state: {e}")))?;
            if let Some(items) = state
                .get_mut("conflicts")
                .and_then(|value| value.as_array_mut())
            {
                items.retain(|item| {
                    item.get("local_path")
                        .and_then(|v| v.as_str())
                        .is_none_or(|path| {
                            !clear_from_state.iter().any(|moved| moved.as_str() == path)
                        })
                });
            }
            if let Some(items) = state
                .get_mut("conflicted_files")
                .and_then(|value| value.as_array_mut())
            {
                items.retain(|item| {
                    item.as_str().is_none_or(|path| {
                        !clear_from_state.iter().any(|moved| moved.as_str() == path)
                    })
                });
            }
            let bytes =
                serde_json::to_vec(&state).map_err(|e| crate::Error::Other(e.to_string()))?;
            crate::storage::atomic_write_bytes(&state_path, &bytes)?;
        }
    }
    Ok(())
}

pub fn preview(
    app_data_root: &Path,
    projects_root: &Path,
    path: &str,
) -> crate::Result<SyncConflictPreview> {
    let (root, relative, path) = target_for_path(app_data_root, projects_root, path)?;
    let record = load_conflicts(app_data_root)?
        .conflicts
        .into_iter()
        .find(|c| c.path == path)
        .ok_or_else(|| crate::Error::Other("peer conflict not found".into()))?;
    let local_content = match std::fs::read_to_string(root.join(relative)) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let remote_content = record
        .snapshot_path
        .as_ref()
        .map(|p| {
            snapshot_full_path(app_data_root, p)
                .and_then(|full| std::fs::read_to_string(full).map_err(Into::into))
        })
        .transpose()?;
    Ok(SyncConflictPreview {
        path: path
            .strip_prefix("app/")
            .map(str::to_string)
            .or_else(|| {
                path.strip_prefix("projects/")
                    .and_then(|r| r.split_once('/'))
                    .map(|(_, p)| p.to_string())
            })
            .unwrap_or(path),
        kind: record.kind.clone(),
        created_at: record.created_at,
        conflict_revision: record.revision_token(),
        local_content,
        remote_content,
        remote_deleted: record.kind == SyncConflictKind::RemoteDeleted,
    })
}

/// 决议前重读本地版本；用户编辑后的内容绝不被旧远端快照覆盖。
pub fn resolve(
    app_data_root: &Path,
    projects_root: &Path,
    path: &str,
    decision: &str,
    guard: &crate::storage::WorkspaceWriteLock,
) -> crate::Result<bool> {
    let (root, relative, path) = target_for_path(app_data_root, projects_root, path)?;
    let mut file = load_conflicts(app_data_root)?;
    let record = file
        .conflicts
        .iter()
        .find(|c| c.path == path)
        .cloned()
        .ok_or_else(|| crate::Error::Other("peer conflict not found".into()))?;
    let local_path = root.join(&relative);
    if let Some((volume, chapter)) = SyncService::chapter_sync_path_parts(&relative) {
        if local_path.is_file() {
            let _ = crate::chapter::commit::read_chapter_state_recovering(
                &root, guard, &volume, &chapter,
            )?;
        }
    }
    let current = match std::fs::read(&local_path) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let current_hash = current
        .as_ref()
        .map(|bytes| super::hash::content_md5(bytes));
    let already_applied = match record.kind {
        SyncConflictKind::RemoteDeleted => current.is_none(),
        SyncConflictKind::BothChanged => {
            current_hash.as_deref() == Some(record.remote_hash.as_str())
        }
    };
    if decision == "take_remote"
        && !already_applied
        && current_hash.as_deref() != Some(record.local_hash.as_str())
    {
        return Err(crate::Error::Other(
            "local object changed since Peer conflict; reload before resolving".into(),
        ));
    }
    let applied = match decision {
        "take_remote" if already_applied => true,
        "take_remote" if record.kind == SyncConflictKind::RemoteDeleted => {
            if let Some((volume_id, chapter_id)) =
                crate::sync::SyncService::chapter_sync_path_parts(&relative)
            {
                crate::chapter::delete_chapter(&root, &volume_id, &chapter_id, app_data_root)?;
            } else {
                crate::sync::lww::move_to_trash(&root, &[relative.clone()])?;
            }
            true
        }
        "take_remote" => {
            let snapshot = record
                .snapshot_path
                .as_ref()
                .ok_or_else(|| crate::Error::Other("peer remote snapshot missing".into()))?;
            let bytes = std::fs::read(snapshot_full_path(app_data_root, snapshot)?)?;
            if super::hash::content_md5(&bytes) != record.remote_hash {
                return Err(crate::Error::Other(
                    "peer remote snapshot hash mismatch".into(),
                ));
            }
            if let Some((volume_id, chapter_id)) =
                crate::sync::SyncService::chapter_sync_path_parts(&relative)
            {
                let project_id = root
                    .file_name()
                    .and_then(|name| name.to_str())
                    .ok_or_else(|| crate::Error::Other("Peer chapter project id missing".into()))?;
                let remote_text = String::from_utf8(bytes)
                    .map_err(|e| crate::Error::Other(format!("Peer chapter is not UTF-8: {e}")))?;
                let (_, local_content, expected) =
                    crate::chapter::commit::read_chapter_state_recovering(
                        &root,
                        guard,
                        &volume_id,
                        &chapter_id,
                    )?;
                let mut request = crate::chapter::ChapterCommitRequest::new(
                    crate::chapter::ChapterKey::new(project_id.to_string(), volume_id, chapter_id),
                    remote_text,
                );
                request.expected = Some(expected);
                request.base_content = Some(local_content);
                request.mutation = crate::chapter::ChapterMutationKind::Restore;
                request.source = crate::chapter::ChapterCommitSource::Restore;
                request.allow_empty_overwrite = request.content.is_empty();
                match crate::chapter::commit::commit_chapter_with_guard(
                    &root,
                    Some(guard),
                    request,
                )? {
                    crate::chapter::ChapterCommitOutcome::Committed(_) => {}
                    crate::chapter::ChapterCommitOutcome::Conflict(_) => {
                        return Err(crate::Error::Other(
                            "Peer chapter changed during restore".into(),
                        ))
                    }
                }
            } else {
                crate::storage::atomic_write_bytes(&local_path, &bytes)?;
            }
            true
        }
        "keep_local" | "mark_merged" => false,
        _ => return Err(crate::Error::Other("unknown Peer conflict decision".into())),
    };
    if decision == "take_remote" {
        update_peer_manifest(
            &root,
            path.starts_with("app/"),
            &relative,
            &record.remote_hash,
            record.modified_at_ms,
            &record.owner_device_id,
            record.kind == SyncConflictKind::RemoteDeleted,
        )?;
    }
    file.conflicts.retain(|c| c.path != path);
    save_conflicts(app_data_root, &file)?;
    if let Some(snapshot) = record.snapshot_path {
        if let Ok(full) = snapshot_full_path(app_data_root, &snapshot) {
            let _ = std::fs::remove_file(full);
        }
    }
    Ok(applied)
}

/// 只在传输 ACK 后确认 Peer 基线，兼容旧版 `objects: path -> hash` 存储。
pub fn confirm_agreement(
    app_data_root: &Path,
    projects_root: &Path,
    request: &PeerAgreementRequest,
) -> crate::Result<()> {
    if request.peer_device_id.is_empty() || request.entries.is_empty() {
        return Ok(());
    }
    let path = app_data_root.join("app-meta/peer/agreements.local.json");
    let mut file: PeerAgreementFile = match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| crate::Error::Other(format!("invalid Peer agreements: {e}")))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => PeerAgreementFile {
            version: 1,
            devices: Vec::new(),
        },
        Err(e) => return Err(e.into()),
    };
    if !file
        .devices
        .iter()
        .any(|d| d.device_id == request.peer_device_id)
    {
        file.devices.push(PeerAgreementDevice {
            device_id: request.peer_device_id.clone(),
            objects: std::collections::HashMap::new(),
            updated_at: 0,
        });
    }
    file.version = 2;
    let device = file
        .devices
        .iter_mut()
        .find(|d| d.device_id == request.peer_device_id)
        .ok_or_else(|| crate::Error::Other("Peer agreement device missing".into()))?;
    for entry in &request.entries {
        let (_, _, path) = target_for_path(app_data_root, projects_root, &entry.path)?;
        if entry.content_hash.is_empty() {
            return Err(crate::Error::Other("Peer agreement hash is empty".into()));
        }
        let value = if entry.deleted {
            format!("!deleted:{}", entry.content_hash)
        } else {
            entry.content_hash.clone()
        };
        device.objects.insert(path, value);
    }
    device.updated_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;
    let bytes = serde_json::to_vec(&file).map_err(|e| crate::Error::Other(e.to_string()))?;
    crate::storage::atomic_write_bytes(&path, &bytes)
}

fn agreed_side(
    app_data_root: &Path,
    peer_device_id: &str,
    path: &str,
) -> crate::Result<super::object_compare::ObjectSide> {
    use super::object_compare::ObjectSide;
    let agreements = app_data_root.join("app-meta/peer/agreements.local.json");
    let bytes = match std::fs::read(agreements) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(ObjectSide::Absent),
        Err(e) => return Err(e.into()),
    };
    let file: PeerAgreementFile = serde_json::from_slice(&bytes)
        .map_err(|e| crate::Error::Other(format!("invalid Peer agreements: {e}")))?;
    let value = file
        .devices
        .iter()
        .find(|device| device.device_id == peer_device_id)
        .and_then(|device| device.objects.get(path));
    Ok(match value {
        Some(value) if value.starts_with("!deleted:") => ObjectSide::Deleted,
        Some(value) if !value.is_empty() => ObjectSide::Present(value.clone()),
        _ => ObjectSide::Absent,
    })
}

fn apply_peer_object(
    root: &Path,
    relative: &str,
    bytes: Option<&[u8]>,
    app_data_root: &Path,
    guard: &crate::storage::WorkspaceWriteLock,
) -> crate::Result<()> {
    let target = root.join(relative);
    match bytes {
        None => {
            if let Some((volume, chapter)) = SyncService::chapter_sync_path_parts(relative) {
                crate::chapter::delete_chapter(root, &volume, &chapter, app_data_root)?;
            } else {
                crate::sync::lww::move_to_trash(root, &[relative.to_string()])?;
            }
        }
        Some(content) => {
            if let Some((volume, chapter)) = SyncService::chapter_sync_path_parts(relative) {
                if target.exists() {
                    let project =
                        root.file_name()
                            .and_then(|name| name.to_str())
                            .ok_or_else(|| {
                                crate::Error::Other("Peer chapter project id missing".into())
                            })?;
                    let remote = String::from_utf8(content.to_vec()).map_err(|e| {
                        crate::Error::Other(format!("Peer chapter is not UTF-8: {e}"))
                    })?;
                    let (_, local, expected) =
                        crate::chapter::commit::read_chapter_state_recovering(
                            root, guard, &volume, &chapter,
                        )?;
                    let mut request = crate::chapter::ChapterCommitRequest::new(
                        crate::chapter::ChapterKey::new(project.to_string(), volume, chapter),
                        remote,
                    );
                    request.expected = Some(expected);
                    request.base_content = Some(local);
                    request.mutation = crate::chapter::ChapterMutationKind::Restore;
                    request.source = crate::chapter::ChapterCommitSource::Restore;
                    request.allow_empty_overwrite = request.content.is_empty();
                    match crate::chapter::commit::commit_chapter_with_guard(
                        root,
                        Some(guard),
                        request,
                    )? {
                        crate::chapter::ChapterCommitOutcome::Committed(_) => {}
                        crate::chapter::ChapterCommitOutcome::Conflict(_) => {
                            return Err(crate::Error::Other(
                                "Peer chapter changed during apply".into(),
                            ))
                        }
                    }
                } else {
                    crate::storage::atomic_write_bytes(&target, content)?;
                }
            } else {
                crate::storage::atomic_write_bytes(&target, content)?;
            }
        }
    }
    Ok(())
}

/// Core 对单个已暂存对象完成版本比较、冲突保存与 live/清单落盘。
pub fn commit_object(
    app_data_root: &Path,
    projects_root: &Path,
    request: &PeerCommitRequest,
    guard: &crate::storage::WorkspaceWriteLock,
) -> crate::Result<PeerCommitOutcome> {
    use super::object_compare::{compare_object, ObjectSide, ObjectVerdict};
    if request.peer_device_id.is_empty() || request.owner_device_id.is_empty() {
        return Err(crate::Error::Other("Peer device id is required".into()));
    }
    let (root, relative, path) = target_for_path(app_data_root, projects_root, &request.path)?;
    if let Some((volume, chapter)) = SyncService::chapter_sync_path_parts(&relative) {
        if root.join(&relative).is_file() {
            let _ = crate::chapter::commit::read_chapter_state_recovering(
                &root, guard, &volume, &chapter,
            )?;
        }
    }
    if let Some(device) = path
        .strip_prefix("app/stats/events/")
        .and_then(|rest| rest.split('/').next())
    {
        if device == request.local_device_id {
            return Ok(PeerCommitOutcome {
                applied: false,
                conflict: false,
                content_hash: request.content_hash.clone(),
                deleted: request.deleted,
            });
        }
    }
    let remote_bytes = if request.deleted {
        None
    } else {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&request.bytes_base64)
            .map_err(|e| crate::Error::Other(format!("invalid Peer bytes: {e}")))?;
        if super::hash::content_md5(&bytes) != request.content_hash {
            return Err(crate::Error::Other("Peer object hash mismatch".into()));
        }
        Some(bytes)
    };
    let local_bytes = match std::fs::read(root.join(&relative)) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let local_hash = local_bytes
        .as_ref()
        .map(|bytes| super::hash::content_md5(bytes));
    let manifest_path = peer_manifest_path(&root, path.starts_with("app/"), &relative);
    let manifest: SyncManifest = match std::fs::read(manifest_path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| crate::Error::Other(format!("invalid Peer manifest: {e}")))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => SyncManifest::default(),
        Err(e) => return Err(e.into()),
    };
    let local_record = manifest.files.iter().find(|entry| entry.path == relative);
    let base = agreed_side(app_data_root, &request.peer_device_id, &path)?;
    let local = match (&local_hash, local_record) {
        (Some(hash), _) => ObjectSide::Present(hash.clone()),
        (None, Some(record)) if record.op == "delete" => ObjectSide::Deleted,
        _ => ObjectSide::Absent,
    };
    let remote = if request.deleted {
        ObjectSide::Deleted
    } else {
        ObjectSide::Present(request.content_hash.clone())
    };
    let manifest_matches_remote = local_record.is_some_and(|record| {
        record.content_hash == request.content_hash
            && record.op == (if request.deleted { "delete" } else { "upsert" })
    });
    if local == remote && !manifest_matches_remote {
        update_peer_manifest(
            &root,
            path.starts_with("app/"),
            &relative,
            &request.content_hash,
            request.modified_at_ms,
            &request.owner_device_id,
            request.deleted,
        )?;
        return Ok(PeerCommitOutcome {
            applied: true,
            conflict: false,
            content_hash: request.content_hash.clone(),
            deleted: request.deleted,
        });
    }
    let protected = path.ends_with("/chapter.md")
        || SyncService::is_annotation_record_path(&relative)
        || path.starts_with("app/starmaps/");
    let semantic = path == "app/starmaps/index.json"
        || (path.starts_with("app/starmaps/") && path.ends_with("/graph.json"));
    let verdict = compare_object(&base, &local, &remote);
    let local_mtime = match (&local_hash, local_record) {
        (Some(hash), Some(record)) if record.op == "upsert" && &record.content_hash == hash => {
            record.updated_at_ms
        }
        (Some(_), _) => std::fs::metadata(root.join(&relative))?
            .modified()?
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64,
        (None, record) => record
            .map(|record| record.deleted_at_ms.unwrap_or(record.updated_at_ms))
            .unwrap_or(0),
    };
    let mut applied_bytes = remote_bytes.as_deref();
    let mut effective_hash = request.content_hash.clone();
    let should_conflict = if semantic
        && local_bytes.is_some()
        && !matches!(
            verdict,
            ObjectVerdict::PublishUpsert | ObjectVerdict::PublishDelete
        )
        && local_hash.as_deref() != Some(request.content_hash.as_str())
    {
        match &request.semantic_merge {
            Some(merge) if local_hash.as_deref() == Some(merge.local_hash.as_str()) => {
                let base_matches = match (&base, &merge.base_hash) {
                    (ObjectSide::Absent, None) => true,
                    (ObjectSide::Present(actual), Some(proposed)) => actual == proposed,
                    _ => false,
                };
                if !base_matches {
                    return Err(crate::Error::Other(
                        "Peer baseline changed during semantic merge".into(),
                    ));
                }
                if merge.conflict {
                    true
                } else {
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(&merge.bytes_base64)
                        .map_err(|e| crate::Error::Other(format!("invalid semantic merge: {e}")))?;
                    effective_hash = super::hash::content_md5(&bytes);
                    // 候选内容下文单独应用，不能借用临时 Vec。
                    return commit_semantic_candidate(
                        app_data_root,
                        &root,
                        &relative,
                        &path,
                        request,
                        guard,
                        &bytes,
                        &effective_hash,
                    );
                }
            }
            _ => true,
        }
    } else if protected {
        matches!(verdict, ObjectVerdict::Conflict(_))
            || (matches!(base, ObjectSide::Absent) && local_bytes.is_some() && request.deleted)
    } else if request.deleted && local_bytes.is_some() && (local_record.is_none() || local != base)
    {
        request.modified_at_ms >= local_mtime
    } else {
        false
    };
    if should_conflict {
        let description = request
            .semantic_merge
            .as_ref()
            .filter(|merge| merge.conflict)
            .map(|merge| merge.description.clone())
            .unwrap_or_else(|| format!("附近设备同步：对象 {} 存在双方变更", relative));
        record_conflict(
            app_data_root,
            projects_root,
            &PeerConflictRequest {
                peer_device_id: request.peer_device_id.clone(),
                path,
                content_hash: request.content_hash.clone(),
                modified_at_ms: request.modified_at_ms,
                owner_device_id: request.owner_device_id.clone(),
                deleted: request.deleted,
                bytes_base64: request.bytes_base64.clone(),
                description,
                expected_local_hash: None,
            },
        )?;
        return Ok(PeerCommitOutcome {
            applied: false,
            conflict: true,
            content_hash: effective_hash,
            deleted: request.deleted,
        });
    }
    let should_apply = if local == remote {
        false
    } else if protected {
        matches!(
            verdict,
            ObjectVerdict::ApplyRemoteUpsert | ObjectVerdict::ApplyRemoteDelete
        ) || matches!(local, ObjectSide::Absent) && !request.deleted
    } else if local_bytes.is_none() {
        true
    } else if matches!(base, ObjectSide::Present(ref hash)
            if local_hash.as_deref() == Some(hash.as_str()))
    {
        true
    } else if request.modified_at_ms != local_mtime {
        request.modified_at_ms > local_mtime
    } else {
        request.owner_device_id >= request.local_device_id
    };
    if !should_apply {
        return Ok(PeerCommitOutcome {
            applied: false,
            conflict: false,
            content_hash: effective_hash,
            deleted: request.deleted,
        });
    }
    apply_peer_object(&root, &relative, applied_bytes.take(), app_data_root, guard)?;
    update_peer_manifest(
        &root,
        request.path.starts_with("app/"),
        &relative,
        &effective_hash,
        request.modified_at_ms,
        &request.owner_device_id,
        request.deleted,
    )?;
    Ok(PeerCommitOutcome {
        applied: true,
        conflict: false,
        content_hash: effective_hash,
        deleted: request.deleted,
    })
}

fn commit_semantic_candidate(
    app_data_root: &Path,
    root: &Path,
    relative: &str,
    path: &str,
    request: &PeerCommitRequest,
    guard: &crate::storage::WorkspaceWriteLock,
    bytes: &[u8],
    hash: &str,
) -> crate::Result<PeerCommitOutcome> {
    if hash == super::hash::content_md5(&std::fs::read(root.join(relative))?) {
        return Ok(PeerCommitOutcome {
            applied: false,
            conflict: false,
            content_hash: hash.to_string(),
            deleted: false,
        });
    }
    apply_peer_object(root, relative, Some(bytes), app_data_root, guard)?;
    update_peer_manifest(
        root,
        path.starts_with("app/"),
        relative,
        hash,
        request.modified_at_ms,
        &request.owner_device_id,
        false,
    )?;
    Ok(PeerCommitOutcome {
        applied: true,
        conflict: false,
        content_hash: hash.to_string(),
        deleted: false,
    })
}
