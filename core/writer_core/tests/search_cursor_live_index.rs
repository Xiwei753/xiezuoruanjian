use writer_core::search::{
    SearchContext, SearchIndexAction, SearchIndexService, SearchIndexUpdate, SearchScope,
};

const SCOPE: SearchScope = SearchScope::ChapterTitle;

fn update(id: &str, action: SearchIndexAction) -> SearchIndexUpdate {
    SearchIndexUpdate {
        action,
        object_id: id.into(),
        scope: SCOPE,
        title: "fixture second".into(),
        body: String::new(),
        target: None,
    }
}

fn index() -> SearchIndexService {
    let mut service = SearchIndexService::new();
    service.enqueue_updates(
        ["a", "b", "c"]
            .into_iter()
            .map(|id| update(id, SearchIndexAction::Upsert))
            .collect(),
    );
    service
}

#[test]
fn removed_tail_does_not_repeat_previous_page() {
    let mut service = index();
    let context = SearchContext::default();
    let first = service.search_page("fixture", SCOPE, 2, None, &context);
    assert_eq!(first.items[0].object_id, "a");
    assert_eq!(first.items[1].object_id, "b");
    let cursor = first.next_cursor.unwrap();

    service.enqueue_update(update("c", SearchIndexAction::Delete));

    let next = service.search_page("fixture", SCOPE, 2, Some(&cursor), &context);
    assert!(next.items.is_empty(), "no results now sort after the boundary");
    assert!(next.next_cursor.is_none());
}

#[test]
fn deleted_boundary_still_advances_and_different_query_restarts() {
    let mut service = index();
    let context = SearchContext::default();
    let first = service.search_page("fixture", SCOPE, 2, None, &context);
    let cursor = first.next_cursor.unwrap();
    service.enqueue_update(update("b", SearchIndexAction::Delete));

    let next = service.search_page("fixture", SCOPE, 2, Some(&cursor), &context);
    assert_eq!(next.items.len(), 1);
    assert_eq!(next.items[0].object_id, "c");

    let new_query = service.search_page("second", SCOPE, 2, Some(&cursor), &context);
    assert_eq!(new_query.items.len(), 2);
    assert_eq!(new_query.items[0].object_id, "a");
}

#[test]
fn paged_body_results_keep_unicode_offsets_summaries_and_legacy_cursor_order() {
    let mut service = SearchIndexService::new();
    let context = SearchContext::default();
    let scope = SearchScope::ChapterBody;
    let body = "🐈 猫和猫\n".repeat(20);
    for id in ["b", "a"] {
        service.enqueue_update(SearchIndexUpdate {
            action: SearchIndexAction::Upsert,
            object_id: id.into(),
            scope,
            title: "章节".into(),
            body: body.clone(),
            target: None,
        });
    }

    let whole = service.search_page("猫", scope, 200, None, &context);
    assert_eq!(whole.items.len(), 80);
    assert!(whole.next_cursor.is_none());
    for item in &whole.items {
        assert_eq!(&body[item.byte_start..item.byte_end], "猫");
        let (start, end) = item.summary_match_ranges[0];
        assert_eq!(&item.summary[start..end], "猫");
    }

    let mut cursor = None;
    let mut paged = vec![];
    // 7 cuts both inside a chapter and across chapter boundaries.
    for _ in 0..12 {
        let page = service.search_page("猫", scope, 7, cursor.as_deref(), &context);
        assert!(page.items.len() <= 7);
        paged.extend(page.items);
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    assert!(cursor.is_none());
    assert_eq!(
        serde_json::to_value(paged).unwrap(),
        serde_json::to_value(&whole.items).unwrap()
    );

    let legacy = service.search_page("猫", scope, 1, Some("a"), &context);
    assert_eq!(legacy.items[0].object_id, "a");
    assert_eq!(legacy.items[0].byte_start, whole.items[1].byte_start);
}
