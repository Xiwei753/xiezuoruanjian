#![allow(clippy::unwrap_used, clippy::expect_used)] // 测试/基准夹具允许直接解包。
use writer_core::api::types::{StarMapNodeDto, StarMapNodeKindDto, StarMapPointDto};
use writer_core::editor::EditorTransactionCause;
use writer_core::facade::WriterCore;
use writer_core::writing_stats::{with_mutation_context, MutationContext};
use writer_core::WriterCoreApi;

#[test]
fn explorer_matches_standalone_projections_with_writing_and_shared_assets() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path();
    let projects = workspace.join("projects");
    std::fs::create_dir(&projects).unwrap();
    let api = WriterCoreApi::new(workspace, &projects);
    let host = api.create_starmap("Host", "", None).unwrap().starmap_id;
    let target = api.create_starmap("Target", "", None).unwrap().starmap_id;
    let node = api
        .add_starmap_node(
            &host,
            StarMapNodeDto {
                id: "n_stats_explorer_fixture".into(),
                asset_id: String::new(),
                title: "甲乙".into(),
                kind: StarMapNodeKindDto::Note,
                payload: None,
                content: Default::default(),
                anchors: Vec::new(),
                portal: None,
                position: StarMapPointDto { x: 0.0, y: 0.0 },
                style: Default::default(),
                provenance: Default::default(),
                created_at: 0,
                updated_at: 0,
                definition_revision: 0,
            },
            0.0,
            0.0,
        )
        .unwrap();
    with_mutation_context(MutationContext::mcp(), || {
        api.add_starmap_node_reference(&target, &node.asset_id, 10.0, 0.0)
    })
    .unwrap();

    let now = chrono::Utc::now().timestamp_millis();
    let writing = WriterCore::new(workspace, &projects);
    for _ in 0..2 {
        writing
            .record_editor_change_stats(
                "linux",
                "synthetic_project",
                "synthetic_volume",
                "synthetic_chapter",
                EditorTransactionCause::Typing,
                10,
                0,
                "stats-explorer-shared-history-edit",
                now,
            )
            .unwrap();
    }

    let cold = WriterCoreApi::new(workspace, &projects);
    let today = writer_core::writing_stats::calendar::local_today_date();
    for api in [&api, &cold, &cold] {
        let stats = api
            .get_writing_stats_explorer("custom", Some(&today), Some(&today))
            .unwrap();
        let got_contributions = stats.contributions.unwrap();
        let got_starmaps = stats.star_map.unwrap();
        assert_eq!(
            got_contributions,
            api.get_contribution_stats(&today, &today, None, None, None, None)
                .unwrap()
        );
        assert_eq!(
            got_starmaps,
            api.get_starmap_stats(&today, &today, None).unwrap()
        );
        assert!(stats.lifetime.total_human_typed_chars >= 10);
        assert_eq!(
            got_contributions.retained_total_chars, 2,
            "the referenced material is one canonical text"
        );
        assert_eq!(
            got_starmaps.current_chars, 4,
            "two independent canvas instances show the same text"
        );
    }
}
