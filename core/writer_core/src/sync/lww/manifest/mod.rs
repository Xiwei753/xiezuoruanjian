//! 本地与远端同步清单、记录投影及版本化存储。
//!
//! 只读的本地投影供同步规划使用：保留既有记录的版本来源，只在明确的
//! durable delete 或 tombstone 有证据时产生删除记录。增量同步的固定输入、
//! 缺失内容恢复和发布由独立的 `sync::staging` 处理。

use crate::sync::path::ValidatedSyncPath;
use crate::sync::provider::SyncProvider;
use crate::sync::types::{ManifestFileRecord, SyncManifest, SyncScope};
use crate::sync::SyncService;
use std::collections::HashMap;
use std::path::Path;

mod index;
mod objects;
mod remote;
mod root;
mod store;

pub(crate) use index::{namespace_for_path, validate_namespace, ManifestIndex};
pub(crate) use objects::{is_sha256_hex, object_key, sha256_hex, ManifestObject};
pub(crate) use remote::{
    fetch_remote_manifest as fetch_remote_manifest_v2, fetch_remote_manifest_at,
    fetch_remote_manifest_for_paths, fetch_remote_root_identity, fetch_remote_root_state,
    local_manifest_storage, local_manifest_storage_for_delta,
    local_manifest_storage_for_delta_with_base, local_manifest_storage_with_published_base,
    publish_remote_manifest, remote_rel_for, ManifestStorageKind,
};
pub(crate) use root::{ManifestRoot, MANIFEST_SCHEMA_VERSION};
pub(crate) use store::{
    is_manifest_rel_path, is_manifest_storage_path, ManifestStore, ManifestWritePlan,
};

/// 同步清单文件路径——旧单文件清单（v1）。记录本地所有文件的哈希、操作
/// 类型和时间戳。
///
/// #1062 评论 #7219676521 第 2 项起，权威存储改为同目录的
/// `manifest/root.json` + `manifest/index/<ns>/<sha256>.json` +
/// `manifest/objects/<sha256>.json`（见 [`ManifestStore`]）；本路径保留为
/// 旧格式迁移来源与扫描排除项。
pub const SYNC_MANIFEST_PATH: &str = "app-meta/sync/manifest.sync.json";

/// 清单分片目录（旧 v1 分片格式，相对同步根）。保留常量供旧迁移/排除使用。
pub const SYNC_MANIFEST_SHARDS_DIR: &str = "app-meta/sync/manifest-shards";

/// 获取 LWW 比较时间戳。
///
/// 对于 delete 操作，优先使用 `deleted_at_ms`（精确的删除时间），
/// 回退到 `updated_at_ms`（删除操作记录的更新时间）。
/// 对于 upsert 操作，直接使用 `updated_at_ms`。
pub(super) fn lww_record_time(record: &ManifestFileRecord) -> i64 {
    crate::sync::content_class::lww_effective_time(
        &record.op,
        record.updated_at_ms,
        record.deleted_at_ms,
    )
}

/// 本地投影与第一条无法证明删除的缺失路径。
struct LocalSnapshot {
    records: HashMap<String, ManifestFileRecord>,
    first_missing: Option<MissingKnownFile>,
}

struct MissingKnownFile {
    path: String,
    cause: MissingCause,
}

enum MissingCause {
    KnownFile,
    OldManifestUpsert,
}

/// 只读的本地记录投影。
///
/// 读 old manifest + read-only SyncState → scan 当前文件，产出完整 LWW 投影：
///
/// - 当前 hash 与 old manifest record hash 相同 → 直接 clone old manifest record，
///   保留原 `updated_at` / `deleted_at` / `device_id` / `op`（**不**丢 winner device_id）；
/// - 当前 hash 改了或是新文件 → 用当前文件 mtime + 当前真实 device_id 生成新 upsert；
/// - known file 消失且有真实 tombstone → 用 tombstone 的 `deleted_at` + `deleted_by`/device_id
///   生成 delete record；
/// - known file 消失且无 tombstone → 返回 `Err`（本地状态错误），让同步停在非破坏性
///   状态。不再用 `now_ms` 伪造 delete record——本地缺文件可能是未下载完整、工作区
///   损坏、人工移动，不应直接变成远端删除命令。调用方据此返回 Retry。
///
/// 这个 helper 是真正只读的：用 [`SyncService::load_sync_state_read_only`] 加载 state，
/// 不写文件、不删旧文件。
///
/// 返回 `HashMap<path, ManifestFileRecord>`，供 `build_sync_plan`（plan/dry-run 路径）使用。
pub fn snapshot_local_records_read_only(
    sync_root: &Path,
    scope: SyncScope,
    preferred_device_id: &str,
) -> crate::error::Result<HashMap<String, ManifestFileRecord>> {
    let snapshot = build_local_snapshot(sync_root, scope, preferred_device_id, None)?;
    if let Some(missing) = snapshot.first_missing {
        let message = match missing.cause {
            MissingCause::KnownFile => format!(
                "snapshot_local_records_read_only: known file {} missing on disk \
                 without tombstone — cannot fabricate delete record; local state may be \
                 incomplete or corrupted, retry sync after restoring local state",
                missing.path
            ),
            MissingCause::OldManifestUpsert => format!(
                "snapshot_local_records_read_only: old manifest upsert for {} but file missing \
                 without tombstone — cannot fabricate current local fact",
                missing.path
            ),
        };
        return Err(crate::Error::Io(std::io::Error::other(message)));
    }
    Ok(snapshot.records)
}

/// Strict read-only projection for one App group.
pub fn snapshot_app_group_records_read_only(
    sync_root: &Path,
    group: &crate::sync::types::AppDataGroup,
    preferred_device_id: &str,
) -> crate::error::Result<HashMap<String, ManifestFileRecord>> {
    let snapshot = build_local_snapshot(sync_root, SyncScope::App, preferred_device_id, Some(group))?;
    if let Some(missing) = snapshot.first_missing {
        return Err(crate::Error::Io(std::io::Error::other(format!(
            "snapshot_app_group_records_read_only: local file {} missing without tombstone",
            missing.path
        ))));
    }
    Ok(snapshot.records)
}

/// 项目与 App 分组共用的只读投影。
#[allow(
    clippy::too_many_lines,
    clippy::excessive_nesting,
    clippy::cognitive_complexity
)]
fn build_local_snapshot(
    sync_root: &Path,
    scope: SyncScope,
    preferred_device_id: &str,
    app_group: Option<&crate::sync::types::AppDataGroup>,
) -> crate::error::Result<LocalSnapshot> {
    // 1. 读权威清单（root.json + 两级索引）→ HashMap<path, ManifestFileRecord>。
    //   manifest 存在但损坏 → 返回 Err（不静默 fallback）。
    // 调用方（compute_local_project_lifecycle_candidate）据此返回 Retry，
    // 避免在无可靠本地 LWW 证据时做破坏性 DeleteLocalProject 决策。
    // manifest 不存在 → 空 HashMap（首次同步，正常）。
    let manifest_rel_path = app_group
        .map(crate::sync::types::AppDataGroup::local_manifest_path)
        .unwrap_or_else(|| SYNC_MANIFEST_PATH.to_string());
    // root.json 存在即权威；root 不存在时走一次性迁移（旧单文件 → 旧分片目录）。
    // App group 还没有自己的旧清单时，仍允许只读回退聚合旧单文件（v1 迁移输入）。
    // 损坏必须返回 Err，不能当作"没有清单"。
    let store = crate::sync::lww::ManifestStore::new(sync_root, &manifest_rel_path);
    let old_manifest = match store.load_root()? {
        Some(_) => store.load_all()?,
        None if app_group.is_some() && !store.has_legacy_source() => {
            read_legacy_single_manifest(&sync_root.join(SYNC_MANIFEST_PATH)).map_err(|e| {
                crate::Error::Io(std::io::Error::other(format!(
                    "snapshot_local_records_read_only: aggregate manifest read failed: {e}"
                )))
            })?
        }
        None => Some(store.load_or_legacy()?),
    };
    let old_manifest_records: HashMap<String, ManifestFileRecord> = old_manifest
        .map(|manifest| {
            manifest
                .files
                .into_iter()
                .filter(|record| app_group.map_or(true, |group| group.owns_path(&record.path)))
                .map(|r| (r.path.clone(), r))
                .collect()
        })
        .unwrap_or_default();

    // 2. 读 SyncState（read-only，不写文件）。
    let preferred = if preferred_device_id.is_empty() {
        None
    } else {
        Some(preferred_device_id)
    };
    let state = match app_group {
        Some(group) => {
            SyncService::load_sync_state_read_only_for_group(sync_root, group, preferred)?
        }
        None => SyncService::load_sync_state_read_only(sync_root, preferred)?,
    };

    // Core 成功事务留下的对象级变更事实。账本只在本机有效；当前真实 hash
    // 与事实一致时才采用其提交时间/设备，避免外部手工改文件后冒用旧时间。
    let local_mutations = crate::sync::local_mutations::load_latest(sync_root)?;

    // 3. 扫描当前文件。
    let local_entries = match app_group {
        Some(group) => crate::sync::scanner::scan_for_sync_group(sync_root, scope, Some(group))?,
        None => crate::sync::scanner::scan_for_sync(sync_root, scope)?,
    };

    let mut records = HashMap::new();

    for entry in &local_entries {
        if entry.sync_kind == crate::sync::types::SyncKind::Upload
            && entry.relative_path != SYNC_MANIFEST_PATH
        {
            let path = entry.relative_path.clone();
            let local_hash = entry.file_hash.clone();

            // 账本存在但当前磁盘 hash 已不一致：说明文件被外部工具改过，
            // 本事实已过期，记录诊断后回退到 manifest/mtime。
            if let Some(mutation) = local_mutations.get(&path) {
                if mutation.is_upsert() && mutation.content_hash != local_hash {
                    log::warn!(
                        "[sync] local mutation hash mismatch for {}: fact={} disk={} — falling back to manifest/mtime",
                        path,
                        mutation.content_hash,
                        local_hash
                    );
                }
            }

            // 当前 hash 与 old manifest record hash 相同
            // → 直接 clone old manifest record，保留原 device_id。
            if let Some(old_rec) = old_manifest_records.get(&path) {
                if old_rec.content_hash == local_hash && old_rec.op == "upsert" {
                    records.insert(path.clone(), old_rec.clone());
                    continue;
                }
                // Issue #993：复用失败 → 重建 record 用当前 mtime/device_id，LWW 元数据
                // 可能与 remote 不一致 → 下轮 LWW 判 remote 赢 → 重复下载。记录原因便于
                // 运行时定位收敛失败的根因（不改变 LWW 取胜规则，仅诊断）。
                if old_rec.content_hash != local_hash {
                    log::debug!(
                        "[sync] snapshot_local_records: {} manifest hash {} != file hash {} — rebuilding record (content diverged since manifest write-back)",
                        path,
                        old_rec.content_hash,
                        local_hash
                    );
                } else {
                    log::debug!(
                        "[sync] snapshot_local_records: {} manifest op={} != upsert — rebuilding record",
                        path,
                        old_rec.op
                    );
                }
            }

            // 旧 manifest 没有可复用的当前版本时，Core 事务事实优先于 mtime：
            // MCP 在应用退出后写入时，只有账本保存了真实提交时间与设备身份。
            // 只有账本基线仍等于该分组最后共同基线时才可信；基线被同步改写后，
            // 旧事实必须回退到 manifest/mtime，不能继续冒充当前版本。
            if let Some(mutation) = local_mutations.get(&path) {
                if mutation.is_upsert() && mutation.content_hash == local_hash {
                    let base_matches = match mutation.base_hash.as_deref() {
                        Some(base_hash) => {
                            state.known_files.get(&path).map(String::as_str) == Some(base_hash)
                        }
                        None => !state.known_files.contains_key(&path),
                    };
                    if base_matches {
                        records.insert(
                            path.clone(),
                            ManifestFileRecord {
                                path,
                                content_hash: local_hash,
                                updated_at_ms: mutation.updated_at_ms,
                                deleted_at_ms: None,
                                device_id: mutation.device_id.clone(),
                                op: "upsert".to_string(),
                                schema_version: 1,
                            },
                        );
                        continue;
                    }
                    log::warn!(
                        "[sync] local mutation base mismatch for {}: fact={:?} known={:?} — falling back to manifest/mtime",
                        path,
                        mutation.base_hash,
                        state.known_files.get(&path)
                    );
                }
            }

            // 当前 hash 改了或是新文件 → 用当前文件 mtime + 当前真实 device_id。
            let updated_at_ms = if let Some(known_hash) = state.known_files.get(&path) {
                if *known_hash == local_hash {
                    state
                        .known_files_updated_at
                        .get(&path)
                        .cloned()
                        .unwrap_or(0)
                } else {
                    read_mtime_ms(sync_root, &path)?
                }
            } else {
                read_mtime_ms(sync_root, &path)?
            };

            records.insert(
                path.clone(),
                ManifestFileRecord {
                    path,
                    content_hash: local_hash,
                    updated_at_ms,
                    deleted_at_ms: None,
                    device_id: state.device_id.clone(),
                    op: "upsert".to_string(),
                    schema_version: 1,
                },
            );
        }
    }

    // 4. known file 消失 → 有 tombstone 用真实删除时间；
    //    无 tombstone → 记住第一条缺失路径，不伪造 delete record。
    //    只允许明确 tombstone / durable delete fact 产生 op="delete"。
    let mut first_missing = None;
    for path in state.known_files.keys() {
        if records.contains_key(path) {
            continue;
        }
        if !SyncService::is_whitelisted_path(path, scope)
            || SyncService::is_blacklisted_path(path, scope)
        {
            continue;
        }
        if !sync_root.join(path).exists() {
            // Core 事务已持久化的删除事实：只要基线与同步状态一致，就直接
            // 生成真实 delete record，不把文件消失误报成“缺失无删除证据”。
            if let Some(mutation) = local_mutations.get(path) {
                let known_hash = state.known_files.get(path).cloned().unwrap_or_default();
                if mutation.is_delete()
                    && mutation.base_hash.as_deref() == Some(known_hash.as_str())
                {
                    records.insert(path.clone(), delete_record_from_mutation(path, mutation));
                    continue;
                }
            }
            // A committed manifest delete is already durable deletion evidence;
            // it must not also be reported as an unexplained missing local file.
            if old_manifest_records
                .get(path)
                .is_some_and(|record| record.op == "delete")
            {
                continue;
            }
            // 有真实 tombstone → 用 tombstone 的 deleted_at + deleted_by/device_id。
            if let Some(tombstone) = state.tombstones.iter().find(|t| t.original_path == *path) {
                let deleted_at_ms = tombstone.deleted_at * 1000;
                records.insert(
                    path.clone(),
                    ManifestFileRecord {
                        path: path.clone(),
                        content_hash: String::new(),
                        updated_at_ms: deleted_at_ms,
                        deleted_at_ms: Some(deleted_at_ms),
                        device_id: if tombstone.deleted_by.is_empty() {
                            state.device_id.clone()
                        } else {
                            tombstone.deleted_by.clone()
                        },
                        op: "delete".to_string(),
                        schema_version: 1,
                    },
                );
            } else {
                // 可能是未下载完整、工作区损坏或人工移动，不可推断为删除。
                first_missing.get_or_insert_with(|| MissingKnownFile {
                    path: path.clone(),
                    cause: MissingCause::KnownFile,
                });
            }
        }
    }

    // 5. manifest 中有 upsert record 但文件不在磁盘上
    //    且不在 known_files → 不再把旧 upsert 冒充当前本地事实。
    //    - 文件实际存在 → 说明被 whitelisted/blacklisted 跳过，不管（上面 step 3 已处理）；
    //    - 文件不存在 + 有 tombstone（state.tombstones 中 original_path 匹配）
    //      → 生成 Delete record（用 tombstone 的 deleted_at*1000 作为 deleted_at_ms
    //      和 updated_at_ms，device_id 用 tombstone.deleted_by 或 state.device_id）；
    //    - 文件不存在 + 无 tombstone → 返回 Err（不能伪造当前本地事实）。
    for (path, old_rec) in &old_manifest_records {
        if records.contains_key(path) {
            continue;
        }
        // A committed manifest delete is a durable local delete fact even when
        // state.local.json no longer lists the path. Preserve it so the next LWW
        // merge cannot interpret a stale remote upsert as missing local content.
        if old_rec.op == "delete" {
            if !sync_root.join(path).exists() {
                let validated = ValidatedSyncPath::new(path)?;
                let normalized = validated.as_str();
                let whitelisted = app_group.map_or_else(
                    || SyncService::is_whitelisted_path(normalized, scope),
                    |group| SyncService::is_whitelisted_app_group_path(normalized, group),
                );
                if normalized != SYNC_MANIFEST_PATH
                    && whitelisted
                    && !SyncService::is_blacklisted_path(normalized, scope)
                {
                    let mut record = old_rec.clone();
                    record.path = normalized.to_string();
                    records.insert(normalized.to_string(), record);
                }
            }
            continue;
        }
        if old_rec.op != "upsert" {
            continue;
        }
        // 文件实际存在 → 上面 step 3 已处理（whitelisted 之外或被跳过的）。
        if sync_root.join(path).exists() {
            continue;
        }
        // 先采用 Core 事务的删除事实（基线必须与旧 manifest 记录一致）。
        if let Some(mutation) = local_mutations.get(path) {
            if mutation.is_delete()
                && mutation.base_hash.as_deref() == Some(old_rec.content_hash.as_str())
            {
                records.insert(path.clone(), delete_record_from_mutation(path, mutation));
                continue;
            }
        }
        // 文件不存在 → 查找 tombstone。
        if let Some(tombstone) = state.tombstones.iter().find(|t| t.original_path == *path) {
            let deleted_at_ms = tombstone.deleted_at * 1000;
            records.insert(
                path.clone(),
                ManifestFileRecord {
                    path: path.clone(),
                    content_hash: String::new(),
                    updated_at_ms: deleted_at_ms,
                    deleted_at_ms: Some(deleted_at_ms),
                    device_id: if tombstone.deleted_by.is_empty() {
                        state.device_id.clone()
                    } else {
                        tombstone.deleted_by.clone()
                    },
                    op: "delete".to_string(),
                    schema_version: 1,
                },
            );
        } else {
            // 旧 upsert 无法证明当前本地版本。
            first_missing.get_or_insert_with(|| MissingKnownFile {
                path: path.clone(),
                cause: MissingCause::OldManifestUpsert,
            });
        }
    }

    Ok(LocalSnapshot {
        records,
        first_missing,
    })
}

/// 构建远端文件记录。
///
/// 从远端 manifest 和 tree 构建 `path → ManifestFileRecord` 映射。
/// 远端 tree 中存在但 manifest 中无记录的文件（首次同步或 manifest 损失），
/// 通过 `provider.read` 读取远端正文算 MD5 作为 `content_hash` 补充记录。
///
/// **不变量**：返回的 `ManifestFileRecord.content_hash` 始终是 MD5（32位 hex）。
/// - manifest 明确给出的 `op == "upsert"` 记录，若 `content_hash` 已是 MD5 直接保留；
///   若不是 MD5（旧版本可能写入 40 位 Git blob SHA），读远端正文算 MD5 替换。
/// - tree 有文件但 manifest 无记录的 fallback 记录，读远端正文算 MD5 作为 `content_hash`，
///   不再把 40 位 Git blob SHA 塞进 `content_hash`。tree SHA 只留在 `remote_tree_files` 里
///   （由调用方持有），不写进 `content_hash`。
/// - 远端正文读不到（`provider.read` 返回 `None`）时返回 `Err`，不伪造内容哈希。
///
/// 所有远端路径在进入同步逻辑前必须通过 [`ValidatedSyncPath`] 验证；
/// 非法路径（绝对路径、`..` 穿越、Windows prefix 等）直接返回错误，
/// 不做"清洗后继续用"。
pub(super) fn build_remote_records(
    remote_manifest: SyncManifest,
    remote_tree_files: &HashMap<String, String>,
    scope: SyncScope,
    app_group: Option<&crate::sync::types::AppDataGroup>,
    provider: &dyn SyncProvider,
    source_remote_prefix: &str,
) -> crate::Result<HashMap<String, ManifestFileRecord>> {
    let mut remote_records = HashMap::new();
    // 两个来源（remote_manifest.files / remote_tree_files）按同一顺序处理：
    //   ValidatedSyncPath::new → 用 normalized 判断 SYNC_MANIFEST_PATH
    //   → is_whitelisted_path / is_blacklisted_path → 插入 map。
    // manifest 和 tree 两个远端来源都先标准化再判断 SYNC_MANIFEST_PATH，
    // 共用同一条边界：远端给出 `app-meta\sync\manifest.sync.json`（反斜杠形式）
    // 时标准化后正好是保留的 manifest 路径，会被这里 continue 跳过，
    // 不会作为普通 ManifestFileRecord 插进 remote_records。
    // 用 ValidatedSyncPath::as_str() 的标准化路径写回 record.path 和 map key，
    // 避免 `volumes\a\chapter.md` 与 `volumes/a/chapter.md` 成为两份逻辑路径。
    for mut rec in remote_manifest.files {
        let validated = ValidatedSyncPath::new(&rec.path)?;
        let normalized = validated.as_str();
        if normalized == SYNC_MANIFEST_PATH {
            continue;
        }
        let whitelisted = app_group.map_or_else(
            || SyncService::is_whitelisted_path(normalized, scope),
            |group| SyncService::is_whitelisted_app_group_path(normalized, group),
        );
        if !whitelisted || SyncService::is_blacklisted_path(normalized, scope) {
            continue;
        }
        rec.path = normalized.to_string();
        // manifest 明确给出的 upsert 记录：若 content_hash 不是 MD5（旧版本可能写入
        // 40 位 Git blob SHA），读远端正文算 MD5 替换，保证 content_hash 始终是 MD5。
        // 远端文件不存在时返回 Err，不伪造内容哈希。
        if rec.op == "upsert" && !crate::sync::hash::is_md5_content_hash(&rec.content_hash) {
            let remote_path = format!("{}/{}", source_remote_prefix, normalized);
            let remote_obj = provider.read(&remote_path)?;
            match remote_obj {
                Some(obj) => {
                    rec.content_hash = crate::sync::hash::content_md5(&obj.content);
                }
                None => {
                    return Err(crate::Error::Other(format!(
                        "build_remote_records: manifest upsert for {} but remote object missing \
                         at {} — cannot fabricate content hash",
                        normalized, remote_path
                    )));
                }
            }
        }
        remote_records.insert(normalized.to_string(), rec);
    }

    for (path, sha) in remote_tree_files {
        let validated = ValidatedSyncPath::new(path)?;
        let normalized = validated.as_str();
        // 用标准化后的路径判断，避免反斜杠形式和 / 形式指向同一逻辑路径时
        // tree 记录覆盖 manifest 的 LWW 元数据。
        if normalized == SYNC_MANIFEST_PATH || remote_records.contains_key(normalized) {
            continue;
        }
        let whitelisted = app_group.map_or_else(
            || SyncService::is_whitelisted_path(normalized, scope),
            |group| SyncService::is_whitelisted_app_group_path(normalized, group),
        );
        if !whitelisted || SyncService::is_blacklisted_path(normalized, scope) {
            continue;
        }
        // tree 有文件但 manifest 无记录：读远端正文算 MD5 作为 content_hash，
        // 不再用 40 位 Git blob SHA（sha）作为 content_hash。tree SHA 只留在
        // remote_tree_files 里（由调用方持有），不写进 content_hash。
        // 远端文件不存在时返回 Err，不伪造内容哈希。
        let remote_path = format!("{}/{}", source_remote_prefix, normalized);
        let remote_obj = provider.read(&remote_path)?;
        let content_hash = match remote_obj {
            Some(obj) => crate::sync::hash::content_md5(&obj.content),
            None => {
                return Err(crate::Error::Other(format!(
                    "build_remote_records: tree entry for {} but remote object missing at {} \
                     — cannot fabricate content hash",
                    normalized, remote_path
                )));
            }
        };
        let _ = sha; // tree SHA 不写进 content_hash，仅留在 remote_tree_files 里。
        remote_records.insert(
            normalized.to_string(),
            ManifestFileRecord {
                path: normalized.to_string(),
                content_hash,
                updated_at_ms: 0,
                deleted_at_ms: None,
                device_id: "remote".to_string(),
                op: "upsert".to_string(),
                schema_version: 1,
            },
        );
    }

    Ok(remote_records)
}

fn delete_record_from_mutation(
    path: &str,
    mutation: &crate::sync::local_mutations::LocalMutationRecord,
) -> ManifestFileRecord {
    let deleted_at_ms = mutation.deleted_at_ms.unwrap_or(mutation.updated_at_ms);
    ManifestFileRecord {
        path: path.to_string(),
        content_hash: String::new(),
        updated_at_ms: deleted_at_ms,
        deleted_at_ms: Some(deleted_at_ms),
        device_id: mutation.device_id.clone(),
        op: "delete".to_string(),
        schema_version: 1,
    }
}

/// 读取文件 mtime，失败时返回 `Err`。
///
/// 不再 `unwrap_or(fallback_ms)` — 二次 metadata 失败（竞态删/权限变）伪造
/// "当前时间"的 LWW 记录会让本地文件错误地胜过远端。metadata / modified /
/// epoch 转换任一失败直接 `Err`，调用方应走 Retry。
fn read_mtime_ms(sync_root: &Path, path: &str) -> crate::error::Result<i64> {
    let metadata = std::fs::metadata(sync_root.join(path)).map_err(|e| {
        crate::Error::Io(std::io::Error::other(format!(
            "read_mtime_ms: metadata failed for {path}: {e}"
        )))
    })?;
    let modified = metadata.modified().map_err(|e| {
        crate::Error::Io(std::io::Error::other(format!(
            "read_mtime_ms: modified failed for {path}: {e}"
        )))
    })?;
    let duration = modified
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .map_err(|e| {
            crate::Error::Io(std::io::Error::other(format!(
                "read_mtime_ms: mtime before epoch for {path}: {e}"
            )))
        })?;
    Ok(i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
}

/// 读取旧单文件清单（只读回退；不存在 → `None`，损坏 → `Err`）。
fn read_legacy_single_manifest(path: &Path) -> crate::Result<Option<SyncManifest>> {
    let content = match std::fs::read(path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(crate::Error::Io(std::io::Error::new(
                error.kind(),
                format!("read legacy manifest {}: {error}", path.display()),
            )))
        }
    };
    let manifest = serde_json::from_slice::<SyncManifest>(&content).map_err(|error| {
        crate::Error::Other(format!(
            "legacy manifest {} is corrupt: {error}",
            path.display()
        ))
    })?;
    Ok(Some(manifest))
}

#[cfg(test)]
mod tests;
