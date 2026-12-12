//! 星图证明检查点的读写与查询 API。

use super::*;

/// 普通读取不会调用该函数，因此不会替其它来源设备写分区文件。
pub fn ensure_checkpoint_storage(root: &Path, device_id: &str, starmap_id: &str) -> Result<()> {
    validate_partition(device_id, starmap_id)?;
    let index_path = starmap_checkpoint_index_path(root, device_id, starmap_id);
    if index_path.is_file() {
        return Ok(());
    }
    let _guard = checkpoint_index_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if index_path.is_file() {
        return Ok(());
    }
    let legacy_path = starmap_checkpoint_path(root, device_id, starmap_id);
    let legacy_present = legacy_path.is_file();
    let snapshots = snapshot_checkpoint_headers(root, device_id, starmap_id)?;
    let protected: std::collections::HashSet<u64> =
        snapshots.iter().map(|header| header.position).collect();
    let headers = merge_headers(
        snapshots,
        materialize_legacy_checkpoints(root, device_id, starmap_id, &protected)?,
    );
    if headers.is_empty() && !legacy_present {
        return Ok(());
    }
    write_index(root, device_id, starmap_id, &headers)?;
    if legacy_present {
        let _ = fs::rename(&legacy_path, migrated_checkpoint_path(&legacy_path));
    }
    Ok(())
}

pub fn list_checkpoint_headers(
    root: &Path,
    device_id: &str,
    starmap_id: &str,
) -> Result<Vec<StarMapCheckpointHeader>> {
    load_checkpoint_index(root, device_id, starmap_id)
}

pub fn last_checkpoint_position(
    root: &Path,
    device_id: &str,
    starmap_id: &str,
) -> Result<Option<u64>> {
    Ok(load_checkpoint_index(root, device_id, starmap_id)?
        .into_iter()
        .map(|header| header.position)
        .max())
}

fn checkpoint_matches_header(
    mut checkpoint: StarMapProofCheckpoint,
    header: &StarMapCheckpointHeader,
) -> Option<StarMapProofCheckpoint> {
    if checkpoint.state_sha256.is_empty() {
        checkpoint.state_sha256 = state_sha256(&checkpoint.state);
    }
    let matches = checkpoint.format_version == STARMAP_CHECKPOINT_FORMAT_VERSION
        && checkpoint.starmap_id == header.starmap_id
        && checkpoint.device_id == header.device_id
        && checkpoint.position == header.position
        && checkpoint.event_chain_head == header.event_chain_head
        && checkpoint.created_at_ms == header.created_at_ms
        && checkpoint.reason == header.reason
        && checkpoint.source_device_id == header.source_device_id
        && checkpoint.history_complete == header.history_complete
        && !header.state_sha256.is_empty()
        && checkpoint.state_sha256 == header.state_sha256
        && checkpoint.state_root == header.state_root
        && checkpoint.hash_matches();
    matches.then_some(checkpoint)
}

fn legacy_checkpoint_at(
    root: &Path,
    device_id: &str,
    starmap_id: &str,
    header: &StarMapCheckpointHeader,
) -> Result<Option<StarMapProofCheckpoint>> {
    let Some(checkpoints) = read_legacy_checkpoints(root, device_id, starmap_id)? else {
        return Ok(None);
    };
    Ok(checkpoints
        .into_iter()
        .find(|checkpoint| checkpoint.position == header.position)
        .and_then(|checkpoint| checkpoint_matches_header(checkpoint, header)))
}

fn read_snapshot_checkpoint(
    root: &Path,
    device_id: &str,
    starmap_id: &str,
    header: &StarMapCheckpointHeader,
) -> Result<Option<StarMapProofCheckpoint>> {
    let path = snapshot_path(root, device_id, starmap_id, header);
    let content = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::Other(format!(
                "starmap checkpoint snapshot missing: {}",
                path.display()
            )));
        }
        Err(error) => return Err(error.into()),
    };
    let checkpoint = serde_json::from_str::<StarMapProofCheckpoint>(&content).map_err(|error| {
        Error::Other(format!(
            "corrupt starmap checkpoint snapshot {}: {error}",
            path.display()
        ))
    })?;
    Ok(checkpoint_matches_header(checkpoint, header))
}

pub fn load_checkpoint_at(
    root: &Path,
    device_id: &str,
    starmap_id: &str,
    position: u64,
) -> Result<Option<StarMapProofCheckpoint>> {
    let Some(header) = load_checkpoint_index(root, device_id, starmap_id)?
        .into_iter()
        .find(|header| header.position == position)
    else {
        return Ok(None);
    };
    match read_snapshot_checkpoint(root, device_id, starmap_id, &header) {
        Ok(Some(checkpoint)) => Ok(Some(checkpoint)),
        // 索引/旧日志存在但快照尚未迁移时，旧 JSONL 仍可作为只读来源。
        Ok(None) => legacy_checkpoint_at(root, device_id, starmap_id, &header),
        Err(error) => match legacy_checkpoint_at(root, device_id, starmap_id, &header)? {
            Some(checkpoint) => Ok(Some(checkpoint)),
            None => Err(error),
        },
    }
}

pub fn load_latest_checkpoint_at_or_before(
    root: &Path,
    device_id: &str,
    starmap_id: &str,
    target_position: u64,
) -> Result<Option<StarMapProofCheckpoint>> {
    let Some(header) = load_checkpoint_index(root, device_id, starmap_id)?
        .into_iter()
        .filter(|header| header.position <= target_position)
        .max_by_key(|header| header.position)
    else {
        return Ok(None);
    };
    load_checkpoint_at(root, device_id, starmap_id, header.position)
}

/// 是否存在可用的星图历史检查点。
///
/// 返回 `Ok(false)` 只表示“确实没有可用的历史事实”：索引为空，或索引存在但
/// 没有任何可用快照/旧 JSONL 同位置记录。索引或快照读取失败必须返回错误，
/// 写路径不得据此补写基线覆盖既有事实。
pub fn has_starmap_checkpoints(root: &Path, device_id: &str, starmap_id: &str) -> Result<bool> {
    let headers = load_checkpoint_index(root, device_id, starmap_id)?;
    if headers.is_empty() {
        return Ok(false);
    }
    for header in &headers {
        // 文件存在不等于检查点可用：按现有读取路径真正解析快照内容，
        // 损坏/半写入的快照不能当作可用历史。
        match read_snapshot_checkpoint(root, device_id, starmap_id, header) {
            Ok(Some(_)) => return Ok(true),
            Ok(None) => {}
            Err(error) => return Err(error),
        }
    }
    // 索引存在但快照全缺失/未迁移时不能算作可用历史，否则旧星图永远无法
    // 补建基线。旧 JSONL 中的同位置事实仍算有效来源。
    let legacy = read_legacy_checkpoints(root, device_id, starmap_id)?;
    Ok(legacy.is_some_and(|checkpoints| {
        checkpoints.iter().any(|checkpoint| {
            headers
                .iter()
                .any(|header| header.position == checkpoint.position)
        })
    }))
}

/// 全量枚举检查点（导出/证明等需要完整读取的路径使用）。
pub fn load_starmap_checkpoints(
    root: &Path,
    device_id: &str,
    starmap_id: &str,
) -> Result<Vec<StarMapProofCheckpoint>> {
    let headers = load_checkpoint_index(root, device_id, starmap_id)?;
    let mut checkpoints = Vec::new();
    let mut failures = Vec::new();
    for header in headers.iter() {
        match read_snapshot_checkpoint(root, device_id, starmap_id, header) {
            Ok(Some(checkpoint)) => checkpoints.push(checkpoint),
            Ok(None) => failures.push((
                header.clone(),
                Error::Other(format!(
                    "starmap checkpoint snapshot does not match index at position {}",
                    header.position
                )),
            )),
            Err(error) => failures.push((header.clone(), error)),
        }
    }
    if !failures.is_empty() {
        // 旧 JSONL 兼容分支只解析一次，避免导出时按位置重复扫描。
        if let Some(legacy) = read_legacy_checkpoints(root, device_id, starmap_id)? {
            for checkpoint in legacy {
                let Some(index) = failures
                    .iter()
                    .position(|(header, _)| header.position == checkpoint.position)
                else {
                    continue;
                };
                let Some(checkpoint) = checkpoint_matches_header(checkpoint, &failures[index].0)
                else {
                    continue;
                };
                checkpoints.push(checkpoint);
                failures.swap_remove(index);
            }
        }
    }
    if let Some((_, error)) = failures.into_iter().next() {
        return Err(error);
    }
    Ok(sort_dedup_checkpoints(checkpoints))
}

/// 追加检查点；按分支 + position 幂等，索引与快照同一临界区更新。
pub fn append_starmap_checkpoint(root: &Path, checkpoint: &StarMapProofCheckpoint) -> Result<bool> {
    validate_partition(&checkpoint.device_id, &checkpoint.starmap_id)?;
    if checkpoint.format_version != STARMAP_CHECKPOINT_FORMAT_VERSION {
        return Err(Error::Other(format!(
            "unsupported starmap checkpoint format: {}",
            checkpoint.format_version
        )));
    }
    if checkpoint.state_sha256.is_empty() || !checkpoint.hash_matches() {
        return Err(Error::Other(format!(
            "invalid starmap checkpoint state hash at position {}",
            checkpoint.position
        )));
    }
    let _guard = checkpoint_index_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let index_path =
        starmap_checkpoint_index_path(root, &checkpoint.device_id, &checkpoint.starmap_id);
    let legacy_path = starmap_checkpoint_path(root, &checkpoint.device_id, &checkpoint.starmap_id);
    let index_present = index_path.is_file();
    let legacy_present = legacy_path.is_file();
    let mut headers = if index_present {
        load_checkpoint_index(root, &checkpoint.device_id, &checkpoint.starmap_id)?
    } else {
        let snapshots =
            snapshot_checkpoint_headers(root, &checkpoint.device_id, &checkpoint.starmap_id)?;
        let protected: std::collections::HashSet<u64> =
            snapshots.iter().map(|header| header.position).collect();
        merge_headers(
            snapshots,
            materialize_legacy_checkpoints(
                root,
                &checkpoint.device_id,
                &checkpoint.starmap_id,
                &protected,
            )?,
        )
    };
    let existing_index = headers
        .iter()
        .position(|header| header.position == checkpoint.position);
    let existing_valid = existing_index.is_some_and(|index| {
        read_snapshot_checkpoint(
            root,
            &checkpoint.device_id,
            &checkpoint.starmap_id,
            &headers[index],
        )
        .ok()
        .flatten()
        .is_some()
    });
    if existing_index.is_some() && existing_valid {
        // 已有同位置有效检查点；如果索引是本次迁移才建立的，仍需落索引。
        if !index_present {
            write_index(
                root,
                &checkpoint.device_id,
                &checkpoint.starmap_id,
                &headers,
            )?;
        }
        if !index_present && legacy_present {
            let _ = fs::rename(&legacy_path, migrated_checkpoint_path(&legacy_path));
        }
        return Ok(false);
    }
    // 先写快照再写索引：任何时刻索引都不会指向不存在的快照。
    write_snapshot(root, checkpoint)?;
    match existing_index {
        Some(index) => headers[index] = checkpoint.header(),
        None => headers.push(checkpoint.header()),
    }
    let headers = sort_dedup_headers(headers);
    write_index(
        root,
        &checkpoint.device_id,
        &checkpoint.starmap_id,
        &headers,
    )?;
    if !index_present && legacy_present {
        let _ = fs::rename(&legacy_path, migrated_checkpoint_path(&legacy_path));
    }
    Ok(true)
}

/// 找到其它设备分支为同一张星图保存的真实基线。
pub fn find_other_branch_baseline(
    root: &Path,
    starmap_id: &str,
    exclude_device_id: &str,
) -> Result<Option<StarMapProofCheckpoint>> {
    let events_root = root.join("stats/events");
    if !events_root.is_dir() {
        return Ok(None);
    }
    let mut devices: Vec<String> = fs::read_dir(&events_root)?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|device| device != exclude_device_id && valid_segment(device))
        .collect();
    devices.sort();
    for device in devices {
        match load_checkpoint_at(root, &device, starmap_id, 0) {
            Ok(Some(checkpoint)) => return Ok(Some(checkpoint)),
            Ok(None) => {}
            // 损坏的其它分支不能阻止继续寻找可用基线。
            Err(_) => continue,
        }
    }
    Ok(None)
}

/// 判断某个分支是否有可用的完整基线（位置 0 的检查点）。
/// 只有快照实际载入并通过校验时才视为有效基线。
pub fn has_branch_baseline(
    root: &Path,
    device_id: &str,
    starmap_id: &str,
) -> Result<Option<StarMapProofCheckpoint>> {
    load_checkpoint_at(root, device_id, starmap_id, 0)
}

/// 基线检查点使用的格式版本与证明格式保持一致。
pub const fn proof_format_version() -> u32 {
    STARMAP_PROOF_FORMAT_VERSION
}

