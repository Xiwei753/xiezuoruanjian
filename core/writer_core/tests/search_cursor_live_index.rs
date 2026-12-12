#![allow(clippy::unwrap_used, clippy::expect_used)] // 测试/基准夹具允许直接解包。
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
    assert!(
        next.items.is_empty(),
        "no results now sort after the boundary"
    );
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

#[test]
fn paged_paths_use_parent_titles_and_fall_back_to_the_result_title() {
    use writer_core::search::SearchTarget;

    let mut service = SearchIndexService::new();
    let project = SearchTarget {
        project_id: Some("p1".into()),
        ..SearchTarget::default()
    };
    let volume = SearchTarget {
        volume_id: Some("v1".into()),
        ..project.clone()
    };
    let chapter = SearchTarget {
        chapter_id: Some("c1".into()),
        ..volume.clone()
    };
    let other_chapter = SearchTarget {
        chapter_id: Some("c2".into()),
        ..volume.clone()
    };
    for (id, scope, title, body, target) in [
        ("project", SearchScope::ProjectTitle, "作品", "", project),
        ("volume", SearchScope::VolumeTitle, "卷一", "", volume),
        (
            "title",
            SearchScope::ChapterTitle,
            "章一",
            "",
            chapter.clone(),
        ),
        ("a", SearchScope::ChapterBody, "正文旧标题", "命中", chapter),
        ("b", SearchScope::ChapterBody, "章二", "命中", other_chapter),
    ] {
        service.enqueue_update(SearchIndexUpdate {
            action: SearchIndexAction::Upsert,
            object_id: id.into(),
            scope,
            title: title.into(),
            body: body.into(),
            target: Some(target),
        });
    }

    let context = SearchContext::default();
    let first = service.search_page("命中", SearchScope::ChapterBody, 1, None, &context);
    assert_eq!(first.items[0].path, "作品 / 卷一 / 章一");
    let next = service.search_page(
        "命中",
        SearchScope::ChapterBody,
        1,
        first.next_cursor.as_deref(),
        &context,
    );
    assert_eq!(next.items[0].path, "作品 / 卷一 / 章二");
    assert!(next.next_cursor.is_none());
}

#[test]
fn casefold_search_preserves_source_and_summary_ranges() {
    for (text, query, expected) in [
        ("猫A猫a", "a", vec!["A", "a"]),
        ("猫İ猫i", "i", vec!["İ", "i"]),
        ("前İX后", "i\u{307}x", vec!["İX"]),
        ("前ΣΟΣ后", "σοσ", vec!["ΣΟΣ"]),
    ] {
        let mut service = SearchIndexService::new();
        service.enqueue_update(SearchIndexUpdate {
            action: SearchIndexAction::Upsert,
            object_id: "fixture".into(),
            scope: SearchScope::ChapterBody,
            title: "chapter".into(),
            body: text.into(),
            target: None,
        });
        let results = service.search(query, SearchScope::ChapterBody, 10, None);
        let matched: Vec<_> = results
            .iter()
            .map(|result| {
                let raw = &text[result.byte_start..result.byte_end];
                let (start, end) = result.summary_match_ranges[0];
                assert_eq!(&result.summary[start..end], raw);
                raw
            })
            .collect();
        assert_eq!(matched, expected, "query {query:?} in {text:?}");
    }
}

#[test]
fn authorized_search_pages_keep_rank_and_offsets_for_global_and_scoped_queries() {
    use writer_core::search::{SearchAuthorization, SearchTarget};

    let mut index = SearchIndexService::new();
    let body = "猫，猫";
    for (id, project_id) in [("z", "allowed"), ("a-private", "private"), ("b", "allowed")] {
        index.enqueue_update(SearchIndexUpdate {
            action: SearchIndexAction::Upsert,
            object_id: id.into(),
            scope: SearchScope::ChapterBody,
            title: "章节".into(),
            body: body.into(),
            target: Some(SearchTarget {
                project_id: Some(project_id.into()),
                ..Default::default()
            }),
        });
    }
    let context = SearchContext::default();
    let authorization = SearchAuthorization {
        project_id: Some("allowed".into()),
        ..Default::default()
    };
    for scope in [SearchScope::All, SearchScope::ChapterBody] {
        let mut cursor = None;
        for (id, offset) in [("b", 0), ("b", 6), ("z", 0), ("z", 6)] {
            let page = index.search_page_authorized(
                "猫",
                scope,
                1,
                cursor.as_deref(),
                &context,
                &authorization,
            );
            assert_eq!(page.items.len(), 1);
            let item = &page.items[0];
            assert_eq!(item.object_id, id);
            assert_eq!(item.byte_start, offset);
            assert_eq!(&body[item.byte_start..item.byte_end], "猫");
            cursor = page.next_cursor;
            assert_eq!(cursor.is_none(), id == "z" && offset == 6);
        }
    }
}

#[test]
fn overlapping_body_matches_keep_distinct_original_ranges() {
    let mut index = SearchIndexService::new();
    let body = "猫猫猫";
    index.enqueue_update(SearchIndexUpdate {
        action: SearchIndexAction::Upsert,
        object_id: "overlap".into(),
        scope: SearchScope::ChapterBody,
        title: "章节".into(),
        body: body.into(),
        target: None,
    });
    let page = index.search_page(
        "猫猫",
        SearchScope::ChapterBody,
        20,
        None,
        &SearchContext::default(),
    );
    let ranges: Vec<_> = page
        .items
        .iter()
        .map(|item| (item.byte_start, item.byte_end))
        .collect();
    assert_eq!(ranges, [(0, 6), (3, 9)]);
}

#[test]
fn large_result_set_keeps_context_priority_and_complete_page_order() {
    use writer_core::search::SearchTarget;

    let mut index = SearchIndexService::new();
    let target = |chapter: &str| SearchTarget {
        chapter_id: Some(chapter.into()),
        ..Default::default()
    };
    let mut updates: Vec<_> = (0..243)
        .rev()
        .map(|i| {
            let id = format!("chapter-{i:03}");
            SearchIndexUpdate {
                target: Some(target(&id)),
                object_id: id,
                ..update("", SearchIndexAction::Upsert)
            }
        })
        .collect();
    updates.push(SearchIndexUpdate {
        target: Some(target("z-current")),
        ..update("z-current", SearchIndexAction::Upsert)
    });
    index.enqueue_updates(updates);
    let context = SearchContext {
        current_chapter_id: Some("z-current".into()),
        ..Default::default()
    };
    let mut cursor = None;
    let mut actual = Vec::new();
    for _ in 0..8 {
        let page = index.search_page("fixture", SCOPE, 37, cursor.as_deref(), &context);
        actual.extend(page.items.into_iter().map(|item| item.object_id));
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    assert!(cursor.is_none());
    let expected = std::iter::once("z-current".to_string())
        .chain((0..243).map(|i| format!("chapter-{i:03}")))
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);
}

#[test]
fn chapter_paths_use_full_owner_identity_when_imported_ids_repeat() {
    use writer_core::search::SearchTarget;

    let mut index = SearchIndexService::new();
    for (project, project_title, volume_id, volume_title, chapter_title) in [
        ("a", "甲作品", "shared-volume", "甲卷", "甲章"),
        ("a", "甲作品", "second-volume", "次卷", "次章"),
        ("b", "乙作品", "shared-volume", "乙卷", "乙章"),
    ] {
        let project_target = SearchTarget {
            project_id: Some(project.into()),
            ..Default::default()
        };
        let volume = SearchTarget {
            volume_id: Some(volume_id.into()),
            ..project_target.clone()
        };
        let chapter = SearchTarget {
            chapter_id: Some("same-chapter".into()),
            ..volume.clone()
        };
        for (name, scope, title, body, target) in [
            (
                "project",
                SearchScope::ProjectTitle,
                project_title,
                "",
                project_target,
            ),
            ("volume", SearchScope::VolumeTitle, volume_title, "", volume),
            (
                "chapter",
                SearchScope::ChapterTitle,
                chapter_title,
                "",
                chapter.clone(),
            ),
            (
                "body",
                SearchScope::ChapterBody,
                "正文缓存旧标题",
                "唯一关键字",
                chapter,
            ),
        ] {
            index.enqueue_update(SearchIndexUpdate {
                action: SearchIndexAction::Upsert,
                object_id: format!("{project}:{volume_id}:{name}"),
                scope,
                title: title.into(),
                body: body.into(),
                target: Some(target),
            });
        }
    }

    let page = index.search_page(
        "唯一关键字",
        SearchScope::ChapterBody,
        8,
        None,
        &SearchContext::default(),
    );
    let paths: Vec<_> = page.items.iter().map(|hit| hit.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "甲作品 / 次卷 / 次章",
            "甲作品 / 甲卷 / 甲章",
            "乙作品 / 乙卷 / 乙章",
        ]
    );
}
