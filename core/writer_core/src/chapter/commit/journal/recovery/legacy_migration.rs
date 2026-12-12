//! 旧版章节提交事务迁移。

use super::*;

/// 启动恢复时把旧的扁平事务目录一次性迁入每章目录；旧布局只在这里出现。
pub(super) fn migrate_legacy_transactions(project_root: &Path) -> Result<()> {
    let root = journal_root(project_root);
    let entries = match fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(Error::Other(format!(
                "failed to read chapter commit journal root {}: {error}",
                root.display()
            )))
        }
    };
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let dir = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name == CHAPTERS_DIR || name == CONFLICT_DIR {
            continue;
        }
        let manifest_path = dir.join("manifest.json");
        let raw = match fs::read_to_string(&manifest_path) {
            Ok(raw) => raw,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                fs::remove_dir_all(&dir)?;
                continue;
            }
            Err(error) => {
                return Err(Error::Other(format!(
                    "failed to read chapter commit manifest {}: {error}",
                    manifest_path.display()
                )))
            }
        };
        let manifest: ChapterCommitManifest = serde_json::from_str(&raw).map_err(|error| {
            Error::Other(format!(
                "legacy chapter commit manifest {} is corrupt: {error}",
                manifest_path.display()
            ))
        })?;
        let target = chapter_transaction_dir(project_root, &manifest.key, &manifest.transaction_id);
        if target.exists() {
            return Err(Error::Other(format!(
                "legacy chapter commit {} conflicts with existing transaction {}",
                dir.display(),
                target.display()
            )));
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(&dir, &target).map_err(|error| {
            Error::Other(format!(
                "failed to migrate legacy chapter commit {} -> {}: {error}",
                dir.display(),
                target.display()
            ))
        })?;
    }
    let legacy_locator = root.join("chapter-pending");
    if legacy_locator.exists() {
        fs::remove_dir_all(&legacy_locator)?;
    }
    Ok(())
}
