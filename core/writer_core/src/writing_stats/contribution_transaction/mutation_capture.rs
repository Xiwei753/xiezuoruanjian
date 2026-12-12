//! 贡献事务的根路径变更捕获。

use super::*;

pub(super) fn capture_root_mutations(
    root: &BackupRoot,
    sync_root: &Path,
    scope: SyncScope,
    base_rel: &str,
    transaction_id: &str,
    device_id: &str,
    base_hash_for: &mut dyn FnMut(&str) -> Result<Option<String>>,
    now_ms: i64,
) -> Result<Vec<LocalMutationRecord>> {
    let source = Path::new(&root.source);
    let backup = Path::new(&root.backup);
    let source_is_dir = source.is_dir();
    let backup_is_dir = root.existed && backup.is_dir();

    let mut records = Vec::new();
    if source_is_dir || backup_is_dir {
        let current = if source_is_dir {
            walk_relative_files(source)?
        } else {
            HashMap::new()
        };
        let previous = if backup_is_dir {
            walk_relative_files(backup)?
        } else {
            HashMap::new()
        };
        let mut paths: HashSet<String> = current.keys().cloned().collect();
        paths.extend(previous.keys().cloned());
        for sub_path in paths {
            let rel_path = if sub_path.is_empty() {
                base_rel.to_string()
            } else if base_rel.is_empty() {
                sub_path.clone()
            } else {
                format!("{base_rel}/{sub_path}")
            };
            if rel_path.is_empty() || !local_mutations::is_sync_business_path(&rel_path, scope) {
                continue;
            }
            let current_file = current.get(&sub_path);
            let previous_file = previous.get(&sub_path);
            let current_hash = current_file.map(|path| hash_file(path)).transpose()?;
            let previous_hash = previous_file.map(|path| hash_file(path)).transpose()?;
            if current_hash == previous_hash {
                continue;
            }
            let base_hash = base_hash_for(&rel_path)?;
            match current_hash {
                Some(content_hash) => records.push(make_mutation_record(
                    transaction_id,
                    sync_root,
                    &rel_path,
                    "upsert",
                    base_hash,
                    content_hash,
                    device_id,
                    now_ms,
                    current_file.and_then(|path| local_mutations::object_revision(path)),
                )),
                None => {
                    // 没有共同基线时不能把“本地曾经存在的文件消失”传给远端；
                    // 远端可能从未见过它，凭空 delete 会误删或制造假删除。
                    if base_hash.is_some() {
                        records.push(make_mutation_record(
                            transaction_id,
                            sync_root,
                            &rel_path,
                            "delete",
                            base_hash,
                            String::new(),
                            device_id,
                            now_ms,
                            None,
                        ));
                    }
                }
            }
        }
        return Ok(records);
    }

    if !local_mutations::is_sync_business_path(base_rel, scope) {
        return Ok(records);
    }
    let current_hash = source.is_file().then(|| hash_file(source)).transpose()?;
    let previous_hash = if root.existed && backup.is_file() {
        Some(hash_file(backup)?)
    } else {
        None
    };
    if current_hash == previous_hash {
        return Ok(records);
    }
    let base_hash = base_hash_for(base_rel)?;
    match current_hash {
        Some(content_hash) => records.push(make_mutation_record(
            transaction_id,
            sync_root,
            base_rel,
            "upsert",
            base_hash,
            content_hash,
            device_id,
            now_ms,
            source
                .is_file()
                .then(|| local_mutations::object_revision(source))
                .flatten(),
        )),
        None => {
            if base_hash.is_some() {
                records.push(make_mutation_record(
                    transaction_id,
                    sync_root,
                    base_rel,
                    "delete",
                    base_hash,
                    String::new(),
                    device_id,
                    now_ms,
                    None,
                ));
            }
        }
    }
    Ok(records)
}

fn make_mutation_record(
    transaction_id: &str,
    sync_root: &Path,
    rel_path: &str,
    op: &str,
    base_hash: Option<String>,
    content_hash: String,
    device_id: &str,
    now_ms: i64,
    object_revision: Option<u64>,
) -> LocalMutationRecord {
    let (object_type, object_id) = local_mutations::object_identity(rel_path);
    LocalMutationRecord {
        schema_version: 1,
        transaction_id: transaction_id.to_string(),
        sync_root: sync_root.to_string_lossy().into_owned(),
        path: rel_path.to_string(),
        object_type,
        object_id,
        op: op.to_string(),
        base_hash,
        content_hash,
        updated_at_ms: now_ms,
        deleted_at_ms: (op == "delete").then_some(now_ms),
        device_id: device_id.to_string(),
        object_revision,
        // 序号由账本在追加时统一分配；这里只是待追加的事实。
        seq: 0,
    }
}

fn walk_relative_files(root: &Path) -> Result<HashMap<String, PathBuf>> {
    let mut files = HashMap::new();
    for entry in walkdir::WalkDir::new(root).into_iter() {
        let entry = entry.map_err(|error| {
            Error::Io(std::io::Error::other(format!(
                "contribution transaction walk failed under {}: {error}",
                root.display()
            )))
        })?;
        if !entry.file_type().is_file() {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(root)
            .map_err(|error| {
                Error::Io(std::io::Error::other(format!(
                    "contribution transaction path normalization failed: {error}"
                )))
            })?
            .to_string_lossy()
            .replace('\\', "/");
        files.insert(relative, entry.path().to_path_buf());
    }
    Ok(files)
}

fn hash_file(path: &Path) -> Result<String> {
    crate::sync::hash::content_md5_file(path).map_err(|error| {
        Error::Io(std::io::Error::other(format!(
            "contribution transaction hash failed for {}: {error}",
            path.display()
        )))
    })
}

pub(super) fn copy_path(source: &Path, target: &Path) -> Result<()> {
    if source.is_dir() {
        fs::create_dir_all(target)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            copy_path(&entry.path(), &target.join(entry.file_name()))?;
        }
    } else {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(source, target)?;
    }
    Ok(())
}

pub(super) fn remove_path(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => {
            fs::remove_dir_all(path)?;
        }
        Ok(_) => {
            fs::remove_file(path)?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}


