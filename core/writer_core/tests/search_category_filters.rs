#![allow(clippy::unwrap_used, clippy::expect_used)] // 测试/基准夹具允许直接解包。
use tempfile::tempdir;
use writer_core::api::WriterCoreApi;
use writer_core::search::{SearchIndexAction, SearchIndexUpdate, SearchResultPage, SearchScope};

#[test]
fn categories_filter_before_pagination_and_preserve_specific_result_scopes() {
    let root = tempdir().unwrap();
    let api = WriterCoreApi::new(root.path(), root.path().join("projects"));
    use SearchScope::*;
    for (id, scope) in [
        ("project", ProjectTitle),
        ("volume", VolumeTitle),
        ("chapter", ChapterTitle),
        ("body", ChapterBody),
        ("note", ChapterNote),
        ("map", StarmapTitle),
        ("node", StarmapNode),
        ("edge", StarmapEdgeLabel),
        ("link", StarmapLink),
        ("embed", StarmapEmbed),
        ("setting", Setting),
    ] {
        api.apply_search_index_update(SearchIndexUpdate {
            action: SearchIndexAction::Upsert,
            object_id: id.into(),
            scope,
            title: "相同的词".into(),
            body: "相同的词".into(),
            target: None,
        });
    }
    let page = |scope: &str, limit: u32, cursor: Option<&str>| -> SearchResultPage {
        let json = api
            .global_search_page_json("相同", scope, limit, cursor, None)
            .unwrap();
        serde_json::from_str(&json).unwrap()
    };

    let all = page("all", 40, None);
    assert_eq!(all.items.len(), 11);
    for (category, expected) in [
        (
            "starmaps",
            &[
                StarmapTitle,
                StarmapNode,
                StarmapEdgeLabel,
                StarmapLink,
                StarmapEmbed,
            ][..],
        ),
        (
            "titles",
            &[ProjectTitle, VolumeTitle, ChapterTitle, StarmapTitle][..],
        ),
        ("starmapNode", &[StarmapNode][..]),
        ("setting", &[Setting][..]),
        ("chapterBody", &[ChapterBody][..]),
    ] {
        let expected_ids: Vec<_> = all
            .items
            .iter()
            .filter(|result| expected.contains(&result.scope))
            .map(|result| &result.object_id)
            .collect();
        let mut ids = Vec::new();
        let mut cursor = None;
        loop {
            let result = page(category, 1, cursor.as_deref());
            assert_eq!(result.items.len(), 1);
            assert!(expected.contains(&result.items[0].scope));
            ids.push(result.items[0].object_id.clone());
            cursor = result.next_cursor;
            if cursor.is_none() {
                break;
            }
            assert!(
                ids.len() < expected.len(),
                "repeated or unfiltered page for {category}"
            );
        }
        assert_eq!(ids.iter().collect::<Vec<_>>(), expected_ids);
    }

    let old_cursor = page("starmaps", 1, None).next_cursor.unwrap();
    let titles = page("titles", 1, Some(&old_cursor));
    assert_eq!(
        titles.items[0].object_id,
        page("titles", 1, None).items[0].object_id
    );
}
