#![allow(clippy::unwrap_used, clippy::expect_used)] // 测试/基准夹具允许直接解包。
#[test]
fn transaction_search_index_keeps_the_last_action_per_object() {
    use writer_core::search::{
        SearchIndexAction as Action, SearchIndexService, SearchIndexTransactionAction as Tx,
        SearchIndexUpdate, SearchScope,
    };

    let update = |id: &str, action, title: &str| {
        Tx::Update(SearchIndexUpdate {
            action,
            object_id: id.into(),
            scope: SearchScope::StarmapNode,
            title: title.into(),
            body: String::new(),
            target: None,
        })
    };
    let mut service = SearchIndexService::new();
    service.apply_transaction_actions(vec![
        update("node:1", Action::Delete, ""),
        update("node:1", Action::Upsert, "Earlier"),
        update("node:2", Action::Upsert, "Unrelated"),
        update("node:1", Action::Upsert, "Latest"),
    ]);
    assert!(service
        .search("Earlier", SearchScope::All, 10, None)
        .is_empty());
    assert_eq!(
        service.search("Latest", SearchScope::All, 10, None).len(),
        1
    );
    assert_eq!(
        service
            .search("Unrelated", SearchScope::All, 10, None)
            .len(),
        1
    );

    service.apply_transaction_actions(vec![
        update("node:1", Action::Delete, ""),
        update("node:1", Action::Upsert, "Temporary"),
        update("node:1", Action::Delete, ""),
    ]);
    assert!(service
        .search("Temporary", SearchScope::All, 10, None)
        .is_empty());
    assert!(service
        .search("Latest", SearchScope::All, 10, None)
        .is_empty());
}

#[test]
fn transaction_search_index_keeps_prefix_deletes_between_batches() {
    use writer_core::search::{
        SearchIndexAction, SearchIndexService, SearchIndexTransactionAction as Tx,
        SearchIndexUpdate, SearchScope,
    };

    let upsert = |id: &str, title: &str| {
        Tx::Update(SearchIndexUpdate {
            action: SearchIndexAction::Upsert,
            object_id: id.into(),
            scope: SearchScope::StarmapNode,
            title: title.into(),
            body: String::new(),
            target: None,
        })
    };
    let mut service = SearchIndexService::new();
    service.apply_transaction_actions(vec![
        upsert("map:before", "Discard"),
        upsert("map:keep", "Former"),
        upsert("other:node", "Unrelated"),
        Tx::DeletePrefix("map:".into()),
        upsert("map:keep", "Retained"),
    ]);
    assert!(service
        .search("Discard", SearchScope::All, 10, None)
        .is_empty());
    assert!(service
        .search("Former", SearchScope::All, 10, None)
        .is_empty());
    assert_eq!(
        service.search("Retained", SearchScope::All, 10, None).len(),
        1
    );
    assert_eq!(
        service
            .search("Unrelated", SearchScope::All, 10, None)
            .len(),
        1
    );
}

#[test]
fn project_rebuild_retains_failed_sources_and_other_projects() {
    use writer_core::search::extractor::{ExtractionFailure, ExtractionReport};
    use writer_core::search::{IndexEntry, SearchIndexService, SearchScope, SearchTarget};

    const BODY: SearchScope = SearchScope::ChapterBody;
    const TITLE: SearchScope = SearchScope::ChapterTitle;
    let entry = |project: &str, id: &str, scope, text: &str| IndexEntry {
        object_id: id.into(),
        scope,
        title: text.into(),
        body: text.into(),
        target: SearchTarget {
            project_id: Some(project.into()),
            chapter_id: Some(id.into()),
            ..SearchTarget::default()
        },
    };
    let mut service = SearchIndexService::new();
    service.rebuild_from_extraction(ExtractionReport {
        entries: vec![
            entry("p1", "failed", BODY, "retained failure"),
            entry("p1", "stale", BODY, "stale entry"),
            entry("p1", "changed", TITLE, "old title"),
            entry("p2", "outside", BODY, "unchanged other book"),
        ],
        failures: vec![],
    });
    service.rebuild_project_from_extraction(
        "p1",
        ExtractionReport {
            entries: vec![entry("p1", "changed", BODY, "new body")],
            failures: vec![ExtractionFailure {
                path: "synthetic/chapter.md".into(),
                error: "fixture read failure".into(),
                scope: BODY,
                target: SearchTarget {
                    project_id: Some("p1".into()),
                    chapter_id: Some("failed".into()),
                    ..SearchTarget::default()
                },
            }],
        },
    );
    assert_eq!(service.search("retained failure", BODY, 10, None).len(), 1);
    assert_eq!(
        service.search("unchanged other book", BODY, 10, None).len(),
        1
    );
    assert_eq!(service.search("new body", BODY, 10, None).len(), 1);
    assert!(service.search("stale entry", BODY, 10, None).is_empty());
    assert!(service.search("old title", TITLE, 10, None).is_empty());
    assert_eq!(service.backend().scope_count(BODY), 3);
    assert_eq!(service.backend().scope_count(TITLE), 0);
    assert_eq!(service.last_rebuild_failures().len(), 1);
}
