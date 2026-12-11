#![allow(clippy::expect_used)]

use super::*;
use serde_json::Value;

#[test]
fn root_graph_refresh_failure_retains_directory_until_retry_succeeds() {
    let workspace = tempfile::tempdir().expect("test workspace");
    let app = AppRef::default();
    let opened = app
        .with_app_mut(|backend| {
            backend.open_data_root_for_tests(workspace.path().to_str().expect("UTF-8 path"))
        })
        .expect("open app workspace");
    assert!(
        StarmapTreeModelRust::envelope_data(&opened.to_string()).is_some(),
        "{opened}"
    );
    let core = app
        .with_app(|backend| backend.core_api())
        .expect("access app")
        .expect("open Core");
    let root = core
        .create_starmap("Directory", "", None)
        .expect("root map");
    let other = core.create_starmap("Other", "", None).expect("another map");
    let first_node = crate::starmap_bridge::create_starmap_node(
        &core,
        &root.starmap_id,
        "First",
        "Note",
        0.0,
        0.0,
    );
    assert!(
        StarmapTreeModelRust::envelope_data(&first_node).is_some(),
        "{first_node}"
    );

    let mut model = StarmapTreeModelRust {
        app,
        state: RefCell::default(),
    };
    model.set_root_starmap_id(&root.starmap_id);
    model.refresh().expect("initial directory");
    let key = route_key(&root.starmap_id, &[]);
    model.set_expanded(&key, true);
    let before = model.visible_rows_json();
    let expanded = model.expanded_keys_json();
    let rows: Vec<Value> = serde_json::from_str(&before).expect("rows");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1]["title"], "First");

    // 只在合成工作区注入锁文件打开失败：元信息仍可读，读取 graph 会失败。
    let lock = workspace.path().join("workspace.write.lock");
    std::fs::remove_file(&lock).expect("remove idle test lock");
    std::fs::create_dir(&lock).expect("inject lock open failure");
    assert!(core.get_starmap(&root.starmap_id).is_ok());
    assert!(core.get_starmap_graph(&root.starmap_id).is_err());
    let failed = model.refresh();
    assert_eq!(
        model.visible_rows_json(),
        before,
        "failed refresh erased the directory"
    );
    assert_eq!(model.expanded_keys_json(), expanded);
    assert!(failed.is_err());

    std::fs::remove_dir(&lock).expect("restore test lock");
    let second_node = crate::starmap_bridge::create_starmap_node(
        &core,
        &root.starmap_id,
        "Second",
        "Note",
        10.0,
        0.0,
    );
    assert!(
        StarmapTreeModelRust::envelope_data(&second_node).is_some(),
        "{second_node}"
    );
    model.refresh().expect("same root is readable after retry");
    model.set_expanded(&key, true);
    let rows: Vec<Value> = serde_json::from_str(&model.visible_rows_json()).expect("rows");
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().any(|row| row["title"] == "Second"));

    // 换根后不能显示前一个星图；真实空图也不应被当成读取失败。
    std::fs::remove_file(&lock).expect("remove idle test lock");
    std::fs::create_dir(&lock).expect("inject lock open failure");
    model.set_root_starmap_id(&other.starmap_id);
    assert!(model.refresh().is_err());
    assert_eq!(model.visible_rows_json(), "[]");
    std::fs::remove_dir(lock).expect("restore test lock");
    model.refresh().expect("empty map is readable after retry");
    let rows: Vec<Value> = serde_json::from_str(&model.visible_rows_json()).expect("rows");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["title"], "Other");
    assert_eq!(rows[0]["hasChildren"], false);
}
