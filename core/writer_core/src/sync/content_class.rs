//! 同步路径分类。
//!
//! 路径分类供同步准入和提交入口使用；对象版本的胜负统一由
//! [`super::object_compare`] 按共同基线和两侧版本决定。

/// 标识路径所属的数据类别，不决定同步对象的版本胜负。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ContentClass {
    /// User-authored text: chapter.md, note.md, outline.md, scene.md, etc.
    UserTextDocument,
    /// Project/volume/chapter metadata JSON.
    Metadata,
    /// Local-only data (backups, app-meta internals). Never synced.
    LocalOnly,
    /// Synced StarMap objects (aggregate index, meta, object files).
    StarMap,
    /// 作品级校对结果记录（`correction/results/**.json`）。
    CorrectionResult,
    /// Generated or cache data.
    GeneratedCache,
}

/// Classify a sync-root-relative path into a content category.
///
/// Uses suffix-based rules so it works for any project/volume/chapter ID.
/// The path is normalized to forward slashes before matching to ensure
/// correct behavior on Windows where local paths may contain backslashes.
pub(crate) fn classify_content_path(raw_path: &str) -> ContentClass {
    // Normalize backslashes to forward slashes for consistent matching on Windows
    let path = if raw_path.contains('\\') {
        std::borrow::Cow::Owned(raw_path.replace('\\', "/"))
    } else {
        std::borrow::Cow::Borrowed(raw_path)
    };

    // Local-only directories
    if path.starts_with("backups/") || path.starts_with("app-meta/") {
        return ContentClass::LocalOnly;
    }

    // 素材反向引用索引是可从画布实例重建的派生数据，不能进入同步，
    // 否则每次拖动/新增引用都会制造无业务意义的跨设备冲突。
    if path == "starmaps/library/references.json" {
        return ContentClass::LocalOnly;
    }

    // graph.json 是本地 revision/成员/派生索引，不属于同步对象。
    if path.starts_with("starmaps/") && path.ends_with("/graph.json") {
        return ContentClass::LocalOnly;
    }

    // 在通用 JSON 判断之前识别作品级校对结果记录。
    if crate::correction::is_synced_result_path(&path) {
        return ContentClass::CorrectionResult;
    }

    // 本地索引已排除，其余星图 JSON 归星图同步类型。
    if path.starts_with("starmaps/") && path.ends_with(".json") {
        return ContentClass::StarMap;
    }

    // 最近编辑的每设备分区是应用级元数据，按文件级 LWW 同步。
    if crate::sync::types::is_recent_edits_device_path(&path) {
        return ContentClass::Metadata;
    }

    // Annotation records are independent JSON files, not a project-wide snapshot.
    // This includes the global annotation domain (`app_data_root/annotations/...`):
    // navigation links live here now, so project and global link records both
    // classify as Metadata instead of StarMap object files.
    if path.starts_with("annotations/")
        && path.ends_with(".json")
        && path.split('/').nth(1).is_some_and(|collection| {
            matches!(
                collection,
                "tags" | "bindings" | "entries" | "anchors" | "links"
            )
        })
    {
        return ContentClass::Metadata;
    }

    // User text documents: any .md file under /chapters/, plus
    // note.md, outline.md, scene.md, character_notes.md, timeline_notes.md
    // anywhere in the sync root
    if path.ends_with(".md") {
        if path.contains("/chapters/") {
            return ContentClass::UserTextDocument;
        }
        let filename = path.rsplit('/').next().unwrap_or(&path);
        if matches!(
            filename,
            "note.md"
                | "outline.md"
                | "scene.md"
                | "character_notes.md"
                | "timeline_notes.md"
                | "draft.md"
        ) {
            return ContentClass::UserTextDocument;
        }
        return ContentClass::GeneratedCache;
    }

    if crate::settings::proof_device_aliases::is_record_path(&path) {
        return ContentClass::Metadata;
    }

    // Metadata JSON files
    if path.ends_with(".json") {
        let filename = path.rsplit('/').next().unwrap_or(&path);
        if matches!(
            filename,
            "project.json"
                | "volume.json"
                | "chapter.meta.json"
                | "starmap.json"
                | "writing_stats.json"
        ) {
            return ContentClass::Metadata;
        }
    }

    ContentClass::GeneratedCache
}

#[cfg(test)]
mod tests;
