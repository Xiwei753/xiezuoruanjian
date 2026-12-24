//! 远端对象快照的增量下载（Issue #1066）。
//!
//! 传输层只做三件事：
//!
//! 1. 读远端固定 HEAD 上的对象索引（manifest）；
//! 2. 已确认基线命中直接跳过；本地内容已等于新远端版本时复用该内容。
//!    其余变化或明确要求采用远端的对象才下载；缺失的远端 blob 是真实读失败；
//! 3. 把远端索引记录原样写进 staging manifest，供提交阶段做唯一一次裁决。
//!
//! 这里不做业务合并、不做 LWW 裁决、不复制本地整棵目录：裁决只在
//! [`crate::sync::staging::StagingRun::compute_commit_plan`] 里发生一次。
//!
//! 远端索引缺失（首次同步 / 旧端只写了对象文件）时退化为列出远端对象并逐个
//! 下载，用实际内容建立第一版索引；远端索引存在时它是权威快照：索引里没有
//! 的已确认对象表示远端删除。

use std::collections::BTreeMap;
use std::path::Path;

use crate::error::Result;
use crate::sync::provider::SyncProvider;
use crate::sync::types::{AppDataGroup, ManifestFileRecord, SyncManifest, SyncState, SyncTarget};

/// 远端索引是否存在。缺索引时远端完整树列表才是"全集"，不能把本地独有
/// 对象当成远端删除。
pub(crate) const REMOTE_INDEX_STATE_FILE: &str = ".remote-index-state.json";

/// 一次增量下载的结果。
#[derive(Debug, Default, Clone)]
pub(crate) struct RemoteStageOutcome {
    /// 本轮从远端下载并写入 staging 的相对路径。
    pub downloaded: Vec<String>,
    /// 远端索引里记录的删除事实（对象相对路径）。
    pub remote_deletes: Vec<String>,
    /// staging 里写入的远端记录总数。
    pub records: usize,
    /// 远端是否有权威索引。false 表示本轮远端完整树列表就是唯一事实来源。
    pub has_index: bool,
}

/// staging manifest 的相对路径（按 target 的 group 决定）。
pub(crate) fn staging_manifest_rel(target: &SyncTarget) -> String {
    target
        .app_group
        .as_ref()
        .map(AppDataGroup::local_manifest_path)
        .unwrap_or_else(|| crate::sync::lww::SYNC_MANIFEST_PATH.to_string())
}

/// 读取远端索引；返回 `None` 表示远端还没有索引（首次同步/旧端）。
fn read_remote_index(
    provider: &dyn SyncProvider,
    target: &SyncTarget,
) -> Result<Option<SyncManifest>> {
    crate::sync::lww::fetch_remote_manifest_at(provider, &target.remote_prefix)
}

/// 本机已确认基线与旧冲突遗留的"下一轮取远端"路径。
fn load_known_files(
    sync_root: &Path,
    target: &SyncTarget,
) -> Result<(BTreeMap<String, String>, std::collections::HashSet<String>)> {
    let state: SyncState = match &target.app_group {
        Some(group) => {
            crate::sync::SyncService::load_sync_state_read_only_for_group(sync_root, group, None)?
        }
        None => crate::sync::SyncService::load_sync_state_read_only(sync_root, None)?,
    };
    Ok((
        state.known_files.into_iter().collect(),
        state.pending_take_remote,
    ))
}

/// 无远端索引时按实际树读取对象，返回强类型记录与内容；
/// 下载和旧库组迁移共用同一入口。
pub(crate) fn read_remote_tree(
    provider: &dyn SyncProvider,
    prefix: &str,
    group: Option<&AppDataGroup>,
    mut on_object: impl FnMut(ManifestFileRecord, Vec<u8>) -> Result<()>,
) -> Result<()> {
    let prefix = prefix.trim_end_matches('/');
    for entry in provider.list_objects(prefix)? {
        let rel = entry.path.trim_start_matches('/').to_string();
        if rel.is_empty()
            || rel.starts_with("__generations__/")
            || rel.contains("/__generations__/")
        {
            continue;
        }
        if let Some(group) = group {
            if !group.owns_path(&rel) {
                continue;
            }
        }
        let validated = crate::sync::path::ValidatedSyncPath::new(&rel)?;
        let rel = validated.as_str().to_string();
        let remote_path = format!("{prefix}/{rel}");
        let Some(object) = provider.read(&remote_path)? else {
            return Err(crate::Error::Other(format!(
                "remote object blob missing at {remote_path}: no index and object unreadable"
            )));
        };
        let hash = crate::sync::hash::content_md5(&object.content);
        on_object(
            ManifestFileRecord {
                path: rel,
                content_hash: hash,
                updated_at_ms: 0,
                deleted_at_ms: None,
                device_id: String::new(),
                op: "upsert".to_string(),
                schema_version: 1,
            },
            object.content,
        )?;
    }
    Ok(())
}

/// 增量下载远端变化对象到 staging，并把远端索引记录写进 staging manifest。
///
/// - 远端内容与已确认基线相同 → 不下载（未参与本轮）；
/// - 远端版本变化且本地已有同版字节 → 用本地副本做 staging，不重复下载；
/// - 旧冲突记录要求采用远端 → 即使停在基线也下载，供提交阶段直接落地；
/// - 远端索引记录了 delete → 只写记录，不读 blob。
pub(crate) fn stage_remote_changes(
    provider: &dyn SyncProvider,
    target: &SyncTarget,
    known_root: &Path,
    staging_root: &Path,
) -> Result<RemoteStageOutcome> {
    let (known, pending_take_remote) = load_known_files(known_root, target)?;
    // 先把旧 starmap:library 清单并入新组迁移输入；返回的合并清单包含
    // 旧组独有对象，后续下载/裁决与正常对象完全一致。
    let (migrated_manifest, legacy_sources) =
        if matches!(target.app_group.as_ref(), Some(AppDataGroup::StarmapIndex)) {
            match crate::sync::app_data_group_catalog::migrate_legacy_library_group(
                provider, target,
            )? {
                Some(migration) => (Some(migration.manifest), migration.sources),
                None => (None, std::collections::BTreeMap::new()),
            }
        } else {
            (None, std::collections::BTreeMap::new())
        };
    if !legacy_sources.is_empty() {
        let marker = staging_root.join(".legacy-library-sources.json");
        std::fs::write(
            &marker,
            serde_json::to_vec(&legacy_sources).map_err(crate::Error::from)?,
        )?;
    }
    let mut outcome = RemoteStageOutcome::default();

    let remote_manifest = match migrated_manifest {
        Some(manifest) => Some(manifest),
        None => read_remote_index(provider, target)?,
    };
    let mut records: BTreeMap<String, ManifestFileRecord> = BTreeMap::new();
    let has_index = remote_manifest.is_some();

    match remote_manifest {
        Some(manifest) => {
            for record in manifest.files {
                records.insert(record.path.clone(), record);
            }
        }
        None => {
            // 首次同步/旧端：按实际树读取对象并写入 staging。
            read_remote_tree(
                provider,
                &target.remote_prefix,
                target.app_group.as_ref(),
                |record, content| {
                    write_staging_blob(staging_root, &record.path, &content)?;
                    outcome.downloaded.push(record.path.clone());
                    records.insert(record.path.clone(), record);
                    Ok(())
                },
            )?;
        }
    }

    records.retain(|path, _| {
        crate::sync::content_class::classify_content_path(path)
            != crate::sync::content_class::ContentClass::LocalOnly
            && target
                .app_group
                .as_ref()
                .is_none_or(|group| group.owns_path(path))
    });

    // 有索引时只下载真正变化的 blob；无索引时上面已经按远端完整树下载过。
    if has_index {
        let mut downloads = Vec::new();
        let canonical_root = std::cell::OnceCell::new();
        for record in records.values() {
            if record.op == "delete" {
                outcome.remote_deletes.push(record.path.clone());
                continue;
            }
            if record.content_hash.is_empty() {
                continue;
            }
            let validated = crate::sync::path::ValidatedSyncPath::new(&record.path)?;
            let force_fetch = pending_take_remote.contains(&record.path);
            let local_path = validated.join_under(known_root);
            let local_present = local_path.is_file();
            if !force_fetch
                && local_present
                && known.get(&record.path).map(String::as_str) == Some(record.content_hash.as_str())
            {
                // 远端停在已确认基线且本地对象仍在：本轮未参与。
                // 本地对象缺失时仍要取固定版本 blob，供提交阶段恢复内容。
                continue;
            }
            // A remote write may already have succeeded even though the
            // previous response was lost. Freeze an identical local copy in
            // staging: if live changes before commit, the pinned bytes are
            // still available for conflict comparison or applying the remote.
            if !force_fetch && local_present {
                let root = canonical_root.get_or_init(|| known_root.canonicalize().ok());
                if let (Some(root), Ok(candidate)) = (root, local_path.canonicalize()) {
                    if candidate.starts_with(root) {
                        if let Ok(bytes) = std::fs::read(candidate) {
                            if crate::sync::hash::content_md5(&bytes) == record.content_hash {
                                write_staging_blob(staging_root, validated.as_str(), &bytes)?;
                                continue;
                            }
                        }
                    }
                }
            }
            let remote_path = format!(
                "{}/{}",
                target.remote_prefix.trim_end_matches('/'),
                validated.as_str()
            );
            let source_path = legacy_sources
                .get(&record.path)
                .map(|source| format!("{}/{}", source.prefix, record.path))
                .unwrap_or_else(|| remote_path.clone());
            downloads.push((record, source_path));
        }

        // Each object comes from the same pinned snapshot. Overlap API waits
        // without increasing the number of requests or allowing unbounded reads.
        let limit = provider.capabilities().max_parallel_downloads.clamp(1, 4);
        for batch in downloads.chunks(limit) {
            download_batch(batch, |(record, source_path)| {
                let Some(object) = provider.read(source_path)? else {
                    return Err(crate::Error::Other(format!(
                        "remote object blob missing at {source_path}: fixed HEAD index declares {}",
                        record.path
                    )));
                };
                let actual = crate::sync::hash::content_md5(&object.content);
                if actual != record.content_hash {
                    return Err(crate::Error::Other(format!(
                        "remote object content hash mismatch: path={} expected={} actual={actual}",
                        record.path, record.content_hash
                    )));
                }
                write_staging_blob(staging_root, &record.path, &object.content)
            })?;
            outcome
                .downloaded
                .extend(batch.iter().map(|(record, _)| record.path.clone()));
        }
    }

    outcome.downloaded.sort();
    outcome.downloaded.dedup();
    outcome.records = records.len();
    outcome.has_index = has_index;

    // 远端索引记录原样写进 staging manifest：提交阶段只读这一份事实。
    let manifest = SyncManifest {
        files: records.into_values().collect(),
    };
    let rel = staging_manifest_rel(target);
    let path = staging_root.join(&rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let content = serde_json::to_vec_pretty(&manifest)?;
    crate::storage::transaction::atomic_write_bytes(&path, &content)?;
    // 记录本轮远端是否有索引：提交阶段据此区分"远端删除"和"远端没有全集"，
    // 避免把本地独有对象/首次发布误判成远端删除。
    let index_state = staging_root.join(REMOTE_INDEX_STATE_FILE);
    let state_content = serde_json::json!({ "hasIndex": has_index }).to_string();
    crate::storage::transaction::atomic_write_bytes(&index_state, state_content.as_bytes())?;
    Ok(outcome)
}

fn download_batch<T: Sync>(items: &[T], download: impl Fn(&T) -> Result<()> + Sync) -> Result<()> {
    if items.len() <= 1 {
        return items.iter().try_for_each(download);
    }
    std::thread::scope(|scope| {
        let workers = items
            .iter()
            .map(|item| std::thread::Builder::new().spawn_scoped(scope, || download(item)))
            .collect::<std::io::Result<Vec<_>>>()?;
        // Join the whole batch before returning an error. Staging can then be
        // cleaned up by the caller without any worker still writing into it.
        workers
            .into_iter()
            .map(|worker| {
                worker.join().unwrap_or_else(|_| {
                    Err(crate::Error::Other("sync download worker panicked".into()))
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .collect()
    })
}

pub(crate) fn write_staging_blob(staging_root: &Path, rel: &str, content: &[u8]) -> Result<()> {
    let path = staging_root.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // staging 只是本轮运行的临时目录，失败或崩溃时整轮会被清理，不需要
    // 逐文件 fsync。真正 durable 的写入在 commit decision 发布阶段完成。
    // 逐文件 fsync（文件 + 父目录）在移动端存储上会把上万对象的首次同步
    // 拖到数分钟，因此这里直接写临时快照。
    std::fs::write(&path, content)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::download_batch;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn staged_downloads_overlap_and_join_after_a_failure() {
        use std::sync::{Condvar, Mutex};
        use std::time::Duration;
        let arrived = (Mutex::new(0), Condvar::new());
        let finished = AtomicUsize::new(0);
        let result = download_batch(&[false, true, false, false], |&fail| {
            let (count, wake) = &arrived;
            let mut count = count.lock().unwrap();
            *count += 1;
            wake.notify_all();
            let (_guard, timeout) = wake
                .wait_timeout_while(count, Duration::from_secs(2), |n| *n < 4)
                .unwrap();
            assert!(!timeout.timed_out(), "all four reads should overlap");
            finished.fetch_add(1, Ordering::SeqCst);
            if fail {
                Err(crate::Error::Other("synthetic transport failure".into()))
            } else {
                Ok(())
            }
        });
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("synthetic transport failure"));
        assert_eq!(finished.load(Ordering::SeqCst), 4);
    }
}
