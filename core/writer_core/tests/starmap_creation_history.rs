#![allow(clippy::unwrap_used, clippy::expect_used)] // 测试/基准夹具允许直接解包。
use serde_json::{json, Value};
use writer_core::api::WriterCoreApi;
use writer_core::starmap::types::{StarMapEmbed, StarMapGraph};
use writer_core::starmap::StarMapMeta;
use writer_core::writing_stats::contribution::{
    ContributionEvent, ContributionObjectType, ContributionOperation, MutationContext,
};
use writer_core::writing_stats::contribution_store::ContributionStore;
use writer_core::writing_stats::starmap_proof::StarMapProofDelta;

fn event(device: &str, at: i64, delta: StarMapProofDelta) -> ContributionEvent {
    let context = MutationContext::human_ui().with_transaction_id(format!("txn-{at}"));
    let mut event = ContributionEvent::new(
        &context,
        "",
        delta.object_type,
        delta.object_id.clone(),
        delta.operation,
        Some(delta.starmap_id.clone()),
        None,
        None,
    );
    event.origin_device_id = device.to_owned();
    event.platform = if device == "mobile" {
        "harmony"
    } else {
        "linux"
    }
    .into();
    event.occurred_at_ms = at;
    event.attach_replay(delta, Some(0));
    event
}

fn map(device: &str, at: i64, id: &str, title: &str) -> ContributionEvent {
    let meta = StarMapMeta {
        starmap_id: id.into(),
        title: title.into(),
        description: String::new(),
        project_id: None,
        accent_color: "#99aacc".into(),
        created_at: 1,
        updated_at: 1,
    };
    event(
        device,
        at,
        StarMapProofDelta::for_meta(id, ContributionOperation::Create, None, Some(&meta)),
    )
}

fn embed(device: &str, at: i64, host: &str, target: &str, delete: bool) -> ContributionEvent {
    let graph = StarMapGraph {
        starmap_id: host.into(),
        embeds: vec![StarMapEmbed {
            instance_id: format!("{host}-{target}"),
            target_starmap_id: target.into(),
            label: Some(target.into()),
            position: Default::default(),
            host_path: Default::default(),
            provenance: Default::default(),
            created_at: 1,
            updated_at: 1,
        }],
        ..Default::default()
    };
    event(
        device,
        at,
        StarMapProofDelta::for_object(
            host,
            ContributionObjectType::StarMapEmbed,
            &format!("{host}-{target}"),
            if delete {
                ContributionOperation::Delete
            } else {
                ContributionOperation::Create
            },
            delete.then_some(&graph),
            (!delete).then_some(&graph),
        ),
    )
}

#[test]
fn creation_history_projection_follows_source_and_historical_reachability_without_changing_proof() {
    let temp = tempfile::tempdir().unwrap();
    let projects = temp.path().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    let store = ContributionStore::new(temp.path());
    let mut unlink = embed("desktop", 800, "root", "child", true);
    // An older deletion can omit its previous object; applying its identity
    // must still invalidate the root's reachable set.
    unlink.replay_delta.as_mut().unwrap().before = None;
    let events = vec![
        map("desktop", 100, "root", "Root"),
        embed("desktop", 200, "root", "child", false),
        map("mobile", 300, "child", "Child"),
        embed("mobile", 400, "child", "deep", false),
        map("desktop", 500, "deep", "Deep"),
        embed("desktop", 600, "root", "sibling", false),
        map("mobile", 700, "sibling", "Sibling"),
        unlink,
        map("desktop", 900, "unrelated", "Unrelated"),
        map("mobile", 1000, "child", "Detached edit"),
    ];
    assert_eq!(store.record_events(events.clone()).unwrap(), 10);
    assert_eq!(store.record_events(events).unwrap(), 0);
    let api = WriterCoreApi::new(temp.path(), &projects);

    let frame = |position, focus| -> Value {
        serde_json::from_str(
            &api.replay_starmap_proof_json(
                &json!({
                    "creationHistory": true, "starmapId": "root",
                    "targetPosition": position, "focusStarmapId": focus
                })
                .to_string(),
            )
            .unwrap(),
        )
        .unwrap()
    };
    for (position, active, device) in [
        (1, "root", "desktop"),
        (3, "child", "mobile"),
        (5, "deep", "desktop"),
        (7, "sibling", "mobile"),
        (8, "root", "desktop"),
    ] {
        let value = frame(position, "");
        assert_eq!(value["starmapId"], active);
        assert_eq!(value["event"]["deviceId"], device);
        assert_eq!(value["totalEvents"], 8);
    }
    let inspected = frame(7, "deep");
    assert_eq!(inspected["starmapId"], "deep");
    assert_eq!(inspected["focusPath"][0]["starmapId"], "child");
    assert_eq!(inspected["focusPath"][1]["starmapId"], "deep");
    let rewound = frame(3, "");
    assert_eq!(rewound["starmapId"], "child");
    assert_eq!(rewound["event"]["platform"], "harmony");
    assert_eq!(frame(0, "")["starmapId"], "root");
    assert!(frame(0, "").get("event").is_none());

    let proof: Value = serde_json::from_str(
        &api.replay_starmap_proof_json(
            r#"{"starmapId":"root","deviceId":"desktop","targetPosition":1}"#,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(proof["starmapId"], "root");
    assert_eq!(proof["deviceId"], "desktop");
    assert!(proof.get("rootStarmapId").is_none());
}

#[test]
fn proof_replay_clamps_maximum_event_index_to_the_last_frame() {
    let temp = tempfile::tempdir().unwrap();
    let projects = temp.path().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    let store = ContributionStore::new(temp.path());
    assert_eq!(
        store
            .record_events(vec![
                map("desktop", 100, "root", "Root"),
                embed("desktop", 200, "root", "child", false),
            ])
            .unwrap(),
        2,
    );

    let api = WriterCoreApi::new(temp.path(), &projects);
    let replay = |request: Value| -> Value {
        serde_json::from_str(&api.replay_starmap_proof_json(&request.to_string()).unwrap()).unwrap()
    };
    let last = replay(json!({"starmapId": "root", "deviceId": "desktop", "targetPosition": 2}));
    let overshot =
        replay(json!({"starmapId": "root", "deviceId": "desktop", "targetIndex": usize::MAX}));
    assert_eq!(last["position"], 2);
    assert_eq!(overshot, last);
    let baseline = replay(json!({
        "starmapId": "root", "deviceId": "desktop", "targetPosition": 0,
        "targetIndex": usize::MAX,
    }));
    assert_eq!(baseline["position"], 0);
}
