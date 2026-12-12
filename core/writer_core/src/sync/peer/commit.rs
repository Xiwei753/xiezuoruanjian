//! Peer 对象提交与语义候选合并。

use super::*;

/// Core 对单个已暂存对象完成版本比较、冲突保存与 live/清单落盘。
pub fn commit_object(
    app_data_root: &Path,
    projects_root: &Path,
    request: &PeerCommitRequest,
    guard: &crate::storage::WorkspaceWriteLock,
) -> crate::Result<PeerCommitOutcome> {
    use crate::sync::object_compare::{compare_object, ObjectSide, ObjectVerdict};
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
        if crate::sync::hash::content_md5(&bytes) != request.content_hash {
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
        .map(|bytes| crate::sync::hash::content_md5(bytes));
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
            .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
            .unwrap_or(i64::MAX),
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
                    effective_hash = crate::sync::hash::content_md5(&bytes);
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
    } else if local_bytes.is_none()
        || matches!(base, ObjectSide::Present(ref hash)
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
    if hash == crate::sync::hash::content_md5(&std::fs::read(root.join(relative))?) {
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
