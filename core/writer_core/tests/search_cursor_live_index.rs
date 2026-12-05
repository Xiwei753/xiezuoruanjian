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
