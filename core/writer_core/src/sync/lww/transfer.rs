//! 同步对象落地时将远端已删除的文件移至回收站。

use std::path::Path;

use crate::sync::path::ValidatedSyncPath;

/// 将远端已删除的文件移至 trash 目录而非直接删除。
///
/// trash 文件名格式：`{timestamp}_{uuid}_{original_filename}`。
/// rename 失败必须显式报错：真实文件还在时不能先把对象索引当成"已经删除"。
pub(crate) fn move_to_trash(sync_root: &Path, paths: &[String]) -> crate::Result<()> {
    for path in paths {
        let validated = ValidatedSyncPath::new(path)?;
        let full_path = validated.join_under(sync_root);
        if full_path.exists() {
            let filename = full_path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let trash_dir = sync_root.join("app-meta/sync/trash");
            std::fs::create_dir_all(&trash_dir)?;
            let trash_path = trash_dir.join(format!(
                "{}_{}_{}",
                chrono::Utc::now().timestamp_millis(),
                uuid::Uuid::new_v4(),
                filename
            ));
            crate::storage::transaction::durable_rename(&full_path, &trash_path).map_err(|e| {
                crate::Error::Io(std::io::Error::other(format!(
                    "move_to_trash: failed to move {} to trash: {}",
                    path, e
                )))
            })?;
        }
    }
    Ok(())
}
