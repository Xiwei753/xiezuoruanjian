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
