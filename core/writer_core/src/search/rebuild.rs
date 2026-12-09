use std::path::Path;

use super::extractor;
use crate::error::Result;

/// 从磁盘提取一次搜索索引。
///
/// 返回成功提取的条目和失败来源：只有顶层目录无法枚举等整体失败才返回 `Err`；
/// 单个作品/卷/章节/星图/设置文件的读取或解析失败记录在
/// [`extractor::ExtractionReport`] 的 `failures` 中，由索引更新入口保留对应旧条目。
pub fn rebuild_index(
    app_data_root: &Path,
    projects_root: &Path,
    project_id: Option<&str>,
) -> Result<extractor::ExtractionReport> {
    let mut report = extractor::extract_chapter_entries(projects_root, project_id)?;
    report.extend(extractor::extract_starmap_entries(
        app_data_root,
        project_id,
    )?);
    report.extend(extractor::extract_setting_entries(app_data_root)?);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use crate::api::service::WriterCoreApi;
    use crate::search::{SearchField, SearchResult, SearchScope};

    #[test]
    fn search_settings_uses_visible_items_without_hiding_other_scopes() {
        let data = tempfile::tempdir().unwrap();
        let api = WriterCoreApi::new(data.path(), data.path().join("projects"));
        let project = api.create_project("测试作品").unwrap();
        let volume = api.create_volume(&project.id, "一卷").unwrap();
        let chapter = api
            .create_chapter(&project.id, &volume.id, "测试章节")
            .unwrap();
        api.save_chapter_content(&project.id, &volume.id, &chapter.id, "正文有同步操作")
            .unwrap();
        let map = api.create_starmap("测试星图", "", None).unwrap();
        let node = crate::starmap::types::StarMapNode {
            id: "fixture-node".into(),
            asset_id: "fixture-node".into(),
            title: "同步节点".into(),
            kind: crate::starmap::types::StarMapNodeKind::Note,
            payload: None,
            content: Default::default(),
            anchors: Vec::new(),
            portal: None,
            position: Default::default(),
            style: Default::default(),
            provenance: Default::default(),
            created_at: 0,
            updated_at: 0,
            definition_revision: 0,
        };
        api.add_starmap_node(&map.starmap_id, node.into(), 0.0, 0.0)
            .unwrap();
        let legacy = r#"{"fontSize":55,"themeMode":"dark"}"#;
        std::fs::write(
            data.path().join("settings.local.json"),
            r#"{"editorFontSize":16}"#,
        )
        .unwrap();
        std::fs::write(data.path().join("settings.sync.json"), legacy).unwrap();
        api.rebuild_search_index_json(None).unwrap();
        let search = |query, scope| -> Vec<SearchResult> {
            serde_json::from_str(&api.global_search_json(query, scope, 20, None).unwrap()).unwrap()
        };
        let mixed = search("同步", "all");
        assert_eq!(
            mixed
                .iter()
                .filter(|hit| hit.scope == SearchScope::Setting)
                .count(),
            1
        );
        assert!(mixed
            .iter()
            .any(|hit| hit.scope == SearchScope::StarmapNode));
        assert!(mixed
            .iter()
            .any(|hit| hit.scope == SearchScope::ChapterBody && hit.field == SearchField::Body));
        let font = search("字号", "setting");
        assert_eq!(font.len(), 1);
        assert_eq!(
            font[0].target.setting_key.as_deref(),
            Some("editorFontSize")
        );
        assert!(!font[0].summary.contains("editorFontSize"));
        assert!(search("旧版", "setting").is_empty());
        assert_eq!(
            std::fs::read_to_string(data.path().join("settings.sync.json")).unwrap(),
            legacy
        );
    }
    #[test]
    fn obsolete_diagnostics_preferences_are_preserved_but_not_search_results() {
        let data = tempfile::tempdir().unwrap();
        let api = WriterCoreApi::new(data.path(), data.path().join("projects"));
        let json = r#"{"diagnosticsEnabled":false,"diagnosticsVerbose":true,"statsDeviceId":"fixture-device","editorFontSize":16}"#;
        let settings = data.path().join("settings.local.json");
        std::fs::write(&settings, json).unwrap();
        api.rebuild_search_index_json(None).unwrap();

        for query in ["日志", "统计设备标识"] {
            let results = api.global_search_json(query, "setting", 20, None).unwrap();
            assert!(serde_json::from_str::<Vec<SearchResult>>(&results)
                .unwrap()
                .is_empty());
        }
        let font = api.global_search_json("字号", "setting", 20, None).unwrap();
        let font = serde_json::from_str::<Vec<SearchResult>>(&font).unwrap();
        assert!(font
            .iter()
            .any(|hit| hit.target.setting_key.as_deref() == Some("editorFontSize")));
        assert_eq!(std::fs::read_to_string(settings).unwrap(), json);
    }
}
