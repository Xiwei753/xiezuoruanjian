#![allow(clippy::unwrap_used, clippy::expect_used)] // 测试/基准夹具允许直接解包。
use writer_core::api::WriterCoreApi;
use writer_core::search::SearchScope;
use writer_core::storage::git_repo_layout::GitRepoLayout;
use writer_core::storage::{ensure_workspace_repo, git_runtime};

#[test]
fn mcp_scoped_titles_keep_project_boundaries_and_parent_paths() {
    git_runtime::ensure_initialized().unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    let projects = root.join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    ensure_workspace_repo(&GitRepoLayout::new(root.to_path_buf())).unwrap();
    let api = WriterCoreApi::new(root, &projects);
    let project = api.create_project("检索作品").unwrap().id;
    let volume = api.create_volume(&project, "检索卷").unwrap().id;
    let chapter = api.create_chapter(&project, &volume, "检索甲").unwrap().id;
    api.create_chapter(&project, &volume, "检索乙").unwrap();
    let body = projects
        .join(&project)
        .join("volumes")
        .join(&volume)
        .join("chapters")
        .join(&chapter)
        .join("chapter.md");
    std::fs::write(&body, "独立正文命中").unwrap();
    api.update_chapter_note(&project, &volume, &chapter, "独立备注命中")
        .unwrap();
    let other = api.create_project("检索外部").unwrap().id;
    let other_volume = api.create_volume(&other, "检索外部卷").unwrap().id;
    api.create_chapter(&other, &other_volume, "检索外部章")
        .unwrap();

    let query = |scope, cursor: Option<&str>| {
        api.mcp_search_page_scoped("检索", scope, 1, cursor, Some(&project), &[])
            .unwrap()
    };
    let result = query("projectTitle", None);
    assert_eq!(result.items[0].scope, SearchScope::ProjectTitle);
    assert_eq!(result.items[0].path, "检索作品");
    assert!(result.next_cursor.is_none());
    let result = query("volumeTitle", None);
    assert_eq!(result.items[0].scope, SearchScope::VolumeTitle);
    assert_eq!(result.items[0].path, "检索作品 / 检索卷");
    assert!(result.next_cursor.is_none());

    let first = query("chapterTitle", None);
    let second = query("chapterTitle", first.next_cursor.as_deref());
    assert!(first.next_cursor.is_some());
    assert!(second.next_cursor.is_none());
    let mut titles = [
        first.items[0].title.as_str(),
        second.items[0].title.as_str(),
    ];
    titles.sort_unstable();
    assert_eq!(titles, ["检索乙", "检索甲"]);
    for hit in first.items.iter().chain(&second.items) {
        assert_eq!(hit.scope, SearchScope::ChapterTitle);
        assert_eq!(hit.target.project_id.as_deref(), Some(project.as_str()));
        assert_eq!(hit.path, format!("检索作品 / 检索卷 / {}", hit.title));
    }

    for (scope, text, expected_scope) in [
        ("chapterBody", "独立正文", SearchScope::ChapterBody),
        ("chapterNote", "独立备注", SearchScope::ChapterNote),
        ("all", "独立正文", SearchScope::ChapterBody),
        ("all", "独立备注", SearchScope::ChapterNote),
    ] {
        let page = api
            .mcp_search_page_scoped(text, scope, 5, None, Some(&project), &[])
            .unwrap();
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].scope, expected_scope);
        assert_eq!(page.items[0].path, "检索作品 / 检索卷 / 检索甲");
    }
}

#[test]
fn mcp_starmap_titles_keep_map_authorization_and_cursor_order() {
    let fixture = tempfile::tempdir().unwrap();
    let api = WriterCoreApi::new(fixture.path(), fixture.path().join("projects"));
    let a = api.create_starmap("星图甲", "", None).unwrap().starmap_id;
    let b = api.create_starmap("星图乙", "", None).unwrap().starmap_id;
    let foreign = api.create_starmap("星图外部", "", None).unwrap().starmap_id;
    let mut authorized = [a, b];
    authorized.sort();
    let first = api
        .mcp_search_page_scoped("星图", "starmapTitle", 1, None, None, &authorized)
        .unwrap();
    assert_eq!(first.items.len(), 1);
    assert!(first.next_cursor.is_some());
    let second = api
        .mcp_search_page_scoped(
            "星图",
            "starmapTitle",
            1,
            first.next_cursor.as_deref(),
            None,
            &authorized,
        )
        .unwrap();
    assert_eq!(second.items.len(), 1);
    assert!(second.next_cursor.is_none());
    let hits = first.items.iter().chain(&second.items);
    for (hit, expected) in hits.zip(&authorized) {
        assert_eq!(hit.scope, SearchScope::StarmapTitle);
        assert_eq!(hit.target.starmap_id.as_deref(), Some(expected.as_str()));
        assert_ne!(hit.target.starmap_id.as_deref(), Some(foreign.as_str()));
        assert_eq!(hit.path, hit.title);
    }
}

#[test]
fn mcp_starmap_categories_keep_matches_paths_and_targets() {
    use writer_core::starmap::types::{
        StarMapEdge, StarMapEdgeKind, StarMapEmbed, StarMapLink, StarMapTargetPath,
    };

    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    let api = WriterCoreApi::new(root, root.join("projects"));
    let id = api.create_starmap("授权画布", "", None).unwrap().starmap_id;
    let outside = api.create_starmap("其它画布", "", None).unwrap().starmap_id;

    for map in [&id, &outside] {
        let target = StarMapTargetPath {
            starmap_id: map.to_string(),
            ..Default::default()
        };
        let fixtures = [
            (
                "edges",
                serde_json::to_vec(&StarMapEdge {
                    id: "fixture".into(),
                    from: target.clone(),
                    to: target.clone(),
                    kind: StarMapEdgeKind::RelatedTo,
                    label: Some("检索连线".into()),
                    payload: None,
                    created_at: 0,
                    updated_at: 0,
                })
                .unwrap(),
            ),
            (
                "links",
                serde_json::to_vec(&StarMapLink {
                    link_id: "fixture".into(),
                    source: target.clone(),
                    target: target.clone(),
                    label: Some("检索链接".into()),
                    created_at: 0,
                    updated_at: 0,
                })
                .unwrap(),
            ),
            (
                "embeds",
                serde_json::to_vec(&StarMapEmbed {
                    instance_id: "fixture".into(),
                    target_starmap_id: outside.clone(),
                    label: Some("检索嵌入".into()),
                    position: Default::default(),
                    host_path: target,
                    provenance: Default::default(),
                    created_at: 0,
                    updated_at: 0,
                })
                .unwrap(),
            ),
        ];
        for (subdir, bytes) in fixtures {
            let target = root.join("starmaps").join(map).join(subdir);
            std::fs::create_dir_all(&target).unwrap();
            std::fs::write(target.join("fixture.json"), bytes).unwrap();
        }
    }

    let allowed = [id.clone()];
    let search = |scope| {
        api.mcp_search_page_scoped("检索", scope, 8, None, None, &allowed)
            .unwrap()
    };
    let all = search("all");
    assert_eq!(all.items.len(), 3);
    for (name, scope) in [
        ("starmapEdgeLabel", SearchScope::StarmapEdgeLabel),
        ("starmapLink", SearchScope::StarmapLink),
        ("starmapEmbed", SearchScope::StarmapEmbed),
    ] {
        let scoped = search(name);
        assert_eq!(scoped.items.len(), 1);
        let hit = &scoped.items[0];
        assert_eq!(hit.scope, scope);
        assert_eq!(hit.path, "授权画布");
        assert_eq!(hit.target.starmap_id.as_deref(), Some(id.as_str()));
        let from_all = all.items.iter().find(|hit| hit.scope == scope).unwrap();
        assert_eq!(hit.object_id, from_all.object_id);
        assert_eq!(hit.title, from_all.title);
    }
}
