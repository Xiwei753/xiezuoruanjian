use crate::starmap::semantic::StarMapTargetDetail;
use crate::starmap::types::reference::StarMapTargetPath;
use crate::starmap::types::*;
use crate::starmap::*;
use tempfile::tempdir;

fn setup_temp_dir() -> tempfile::TempDir {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("projects")).unwrap();
    dir
}

///   test 专用：走底层 plan/apply 删除星图（不走 durable journal history）。
/// 底层 `starmap::delete_starmap` 已删除（被 `WriterCoreApi::delete_starmap`
/// 替代），unit test 直接调 `starmap_delete::plan_delete_starmap` +
/// `apply_planned_delete_starmap` 验证同样的物理删除 + tombstone 行为。
fn delete_starmap(app_data_root: &Path, starmap_id: &str) -> Result<()> {
    let device_id = crate::sync::SyncService::load_sync_state(app_data_root)
        .map(|s| s.device_id)
        .unwrap_or_default();
    let (_change_set, planned) = crate::storage::journal::starmap_delete::plan_delete_starmap(
        app_data_root,
        starmap_id,
        &device_id,
    )?;
    crate::storage::journal::starmap_delete::apply_planned_delete_starmap(
        app_data_root,
        starmap_id,
        &planned,
    )?;
    Ok(())
}

#[test]
fn test_create_and_list_starmaps() {
    let dir = setup_temp_dir();
    let _meta1 = create_starmap(dir.path(), "Star Map 1", "desc1", None).unwrap();
    let _meta2 = create_starmap(dir.path(), "Star Map 2", "desc2", Some("#FF0000")).unwrap();

    let all = list_starmaps(dir.path()).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].title, "Star Map 1");
    assert_eq!(all[1].title, "Star Map 2");
    assert_eq!(all[1].accent_color, "#FF0000");
}

/// 普通新建星图 = 一级身份：id 同时进入 starmap_ids 与 root_starmap_ids，
/// 一级列表直接读显式 root 集合。
#[test]
fn create_starmap_registers_explicit_root_identity() {
    let dir = setup_temp_dir();
    let root = create_starmap(dir.path(), "Root", "", None).unwrap();

    let idx = super::super::load_index(dir.path()).unwrap();
    assert!(idx.starmap_ids.contains(&root.starmap_id));
    assert_eq!(idx.root_starmap_ids, vec![root.starmap_id.clone()]);

    let roots = list_root_starmaps(dir.path()).unwrap();
    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].starmap_id, root.starmap_id);
}

/// 嵌套子星图原子创建 = 只进 starmap_ids，一级列表不出现，
/// 不依赖任何 Embed 关系事后过滤。
#[test]
fn create_nested_starmap_only_registers_starmap_ids() {
    let dir = setup_temp_dir();
    let root = create_starmap(dir.path(), "Root", "", None).unwrap();
    let child = create_nested_starmap_with_id(dir.path(), "sm_nested", "Nested", "", None).unwrap();

    let idx = super::super::load_index(dir.path()).unwrap();
    assert!(idx.starmap_ids.contains(&child.starmap_id));
    assert!(
        !idx.root_starmap_ids.contains(&child.starmap_id),
        "嵌套入口创建时就不写 root_starmap_ids"
    );
    assert_eq!(idx.root_starmap_ids, vec![root.starmap_id.clone()]);

    let roots = list_root_starmaps(dir.path()).unwrap();
    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].starmap_id, root.starmap_id);
}

/// 删除星图同时从两个集合移除：一级列表和总表都不会再出现该 id。
#[test]
fn delete_starmap_removes_root_and_master_identity() {
    let dir = setup_temp_dir();
    let keep = create_starmap(dir.path(), "Keep", "", None).unwrap();
    let remove = create_starmap(dir.path(), "Remove", "", None).unwrap();

    delete_starmap(dir.path(), &remove.starmap_id).unwrap();

    let idx = super::super::load_index(dir.path()).unwrap();
    assert!(!idx.starmap_ids.contains(&remove.starmap_id));
    assert!(!idx.root_starmap_ids.contains(&remove.starmap_id));

    let roots = list_root_starmaps(dir.path()).unwrap();
    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].starmap_id, keep.starmap_id);
}

#[test]
fn test_bind_and_get_main_starmap() {
    let dir = setup_temp_dir();
    let sm = create_starmap(dir.path(), "My Map", "", None).unwrap();

    bind_starmap_to_project(dir.path(), &sm.starmap_id, "proj1").unwrap();
    set_main_starmap_for_project(dir.path(), &sm.starmap_id, "proj1").unwrap();

    let main = get_main_starmap_for_project(dir.path(), "proj1").unwrap();
    assert!(main.is_some());
    assert_eq!(main.unwrap().starmap_id, sm.starmap_id);
}

#[test]
fn test_delete_starmap_no_cascade() {
    let dir = setup_temp_dir();
    let sm1 = create_starmap(dir.path(), "Map 1", "", None).unwrap();
    let sm2 = create_starmap(dir.path(), "Map 2", "", None).unwrap();

    delete_starmap(dir.path(), &sm1.starmap_id).unwrap();

    let all = list_starmaps(dir.path()).unwrap();
    assert_eq!(all.len(), 1);
    assert!(all.iter().any(|m| m.starmap_id == sm2.starmap_id));
}

#[test]
fn test_rename_starmap() {
    let dir = setup_temp_dir();
    let sm = create_starmap(dir.path(), "Old Name", "", None).unwrap();
    let renamed = rename_starmap(dir.path(), &sm.starmap_id, "New Name").unwrap();
    assert_eq!(renamed.title, "New Name");

    let from_index = list_starmaps(dir.path()).unwrap();
    assert_eq!(from_index[0].title, "New Name");
}

fn create_starmap_with_fixed_rename_timestamp(dir: &Path) -> StarMapMeta {
    let mut meta = create_starmap(dir, "同名", "", None).unwrap();
    meta.created_at = 1;
    meta.updated_at = 1;
    super::super::save_starmap_meta(dir, &meta).unwrap();
    meta
}

#[test]
fn rename_starmap_same_title_raw_keeps_timestamp() {
    let dir = setup_temp_dir();
    let meta = create_starmap_with_fixed_rename_timestamp(dir.path());
    let unchanged = rename_starmap(dir.path(), &meta.starmap_id, &meta.title).unwrap();
    assert_eq!(unchanged.updated_at, meta.updated_at);
    assert_eq!(
        get_starmap(dir.path(), &meta.starmap_id)
            .unwrap()
            .updated_at,
        meta.updated_at
    );
}

#[test]
fn rename_starmap_same_title_api_keeps_timestamp_and_targets_by_id() {
    let dir = setup_temp_dir();
    let meta = create_starmap_with_fixed_rename_timestamp(dir.path());
    let other = create_starmap(dir.path(), &meta.title, "", None).unwrap();
    let api = crate::api::WriterCoreApi::new(dir.path(), dir.path().join("projects"));

    let unchanged = api.rename_starmap(&meta.starmap_id, &meta.title).unwrap();
    assert_eq!(unchanged.updated_at, meta.updated_at);
    let updated = api.rename_starmap(&meta.starmap_id, "新标题").unwrap();
    assert_eq!(updated.starmap_id, meta.starmap_id);
    assert_eq!(updated.title, "新标题");
    assert!(updated.updated_at > meta.updated_at);
    assert_eq!(
        get_starmap(dir.path(), &other.starmap_id).unwrap().title,
        meta.title
    );
}

#[test]
fn test_unbind_starmap() {
    let dir = setup_temp_dir();
    let sm = create_starmap(dir.path(), "Map", "", None).unwrap();
    bind_starmap_to_project(dir.path(), &sm.starmap_id, "proj1").unwrap();
    set_main_starmap_for_project(dir.path(), &sm.starmap_id, "proj1").unwrap();

    unbind_starmap_from_project(dir.path(), &sm.starmap_id).unwrap();

    let main = get_main_starmap_for_project(dir.path(), "proj1").unwrap();
    assert!(main.is_none());
}

#[test]
fn test_delete_starmap_edge_protection() {
    let dir = setup_temp_dir();
    let parent = create_starmap(dir.path(), "Parent", "", None).unwrap();
    let child = create_starmap(dir.path(), "Child", "", None).unwrap();

    let use_store_get = |ws: &std::path::Path, sid: &str| -> StarMapGraph {
        let mut s = crate::starmap::store::StarMapStore::new(ws, sid);
        s.load_full().unwrap();
        s.to_starmap_graph()
    };
    let use_store_save = |ws: &std::path::Path, sid: &str, g: &StarMapGraph| {
        let mut s = crate::starmap::store::StarMapStore::new(ws, sid);
        s.load_full().unwrap();
        for node in &g.nodes {
            s.upsert_node(node.clone());
        }
        for edge in &g.edges {
            s.upsert_edge(edge.clone());
        }
        for embed in &g.embeds {
            s.upsert_embed(embed.clone());
        }
        for link in &g.links {
            s.upsert_link(link.clone());
        }
        s.flush().unwrap();
    };
    let use_store_delete_edge = |ws: &std::path::Path, sid: &str, eid: &str| {
        let mut s = crate::starmap::store::StarMapStore::new(ws, sid);
        s.load_full().unwrap();
        s.delete_edge(eid).unwrap();
        s.flush().unwrap();
    };

    let mut parent_graph = use_store_get(dir.path(), &parent.starmap_id);
    let internal_edge = StarMapEdge {
        id: "internal_e".to_string(),
        from: StarMapTargetPath {
            starmap_id: parent.starmap_id.clone(),
            segments: vec![],
            target: StarMapTargetDetail::Starmap,
        },
        to: StarMapTargetPath {
            starmap_id: parent.starmap_id.clone(),
            segments: vec![],
            target: StarMapTargetDetail::Starmap,
        },
        kind: StarMapEdgeKind::RelatedTo,
        label: None,
        payload: None,
        created_at: 0,
        updated_at: 0,
    };
    parent_graph.edges.push(internal_edge);
    use_store_save(dir.path(), &parent.starmap_id, &parent_graph);

    let mut parent_graph = use_store_get(dir.path(), &parent.starmap_id);
    let external_edge = StarMapEdge {
        id: "external_e".to_string(),
        from: StarMapTargetPath {
            starmap_id: parent.starmap_id.clone(),
            segments: vec![],
            target: StarMapTargetDetail::Starmap,
        },
        to: StarMapTargetPath {
            starmap_id: child.starmap_id.clone(),
            segments: vec![],
            target: StarMapTargetDetail::Starmap,
        },
        kind: StarMapEdgeKind::RelatedTo,
        label: None,
        payload: None,
        created_at: 0,
        updated_at: 0,
    };
    parent_graph.edges.push(external_edge);
    use_store_save(dir.path(), &parent.starmap_id, &parent_graph);

    let refs = find_starmap_references(dir.path(), &child.starmap_id).unwrap();
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].ref_type, "edge");
    assert_eq!(refs[0].ref_id, "external_e");

    assert!(delete_starmap(dir.path(), &child.starmap_id).is_err());

    use_store_delete_edge(dir.path(), &parent.starmap_id, "external_e");

    assert!(delete_starmap(dir.path(), &child.starmap_id).is_ok());
    assert!(delete_starmap(dir.path(), &parent.starmap_id).is_ok());
}

#[test]
fn test_list_starmaps_for_project_excludes_unbound() {
    let dir = setup_temp_dir();
    let sm_bound = create_starmap(dir.path(), "Bound", "", None).unwrap();
    let _sm_unbound = create_starmap(dir.path(), "Unbound", "", None).unwrap();
    let _sm_other = create_starmap(dir.path(), "Other", "", None).unwrap();

    bind_starmap_to_project(dir.path(), &sm_bound.starmap_id, "proj1").unwrap();
    bind_starmap_to_project(dir.path(), &_sm_other.starmap_id, "proj2").unwrap();

    let for_proj1 = list_starmaps_bound_to_project(dir.path(), "proj1").unwrap();
    assert_eq!(for_proj1.len(), 1);
    assert_eq!(for_proj1[0].starmap_id, sm_bound.starmap_id);

    let bound_proj1 = list_starmaps_bound_to_project(dir.path(), "proj1").unwrap();
    assert_eq!(bound_proj1.len(), 1);
    assert_eq!(bound_proj1[0].starmap_id, sm_bound.starmap_id);

    let for_proj2 = list_starmaps_bound_to_project(dir.path(), "proj2").unwrap();
    assert_eq!(for_proj2.len(), 1);
    assert_eq!(for_proj2[0].starmap_id, _sm_other.starmap_id);

    let for_nonexistent = list_starmaps_bound_to_project(dir.path(), "no_such_project").unwrap();
    assert!(for_nonexistent.is_empty());
}

#[test]
fn test_delete_starmap_order_no_dangling_index() {
    // 验证 delete_starmap 的新写盘顺序不留 dangling index：
    // 当 index 已不引用某 id 但 meta/对象目录仍在（孤儿状态）时，
    // 再次调用 delete_starmap 应能成功清理（Ok），且之后 list_starmaps 不报错。
    let dir = setup_temp_dir();
    let sm = create_starmap(dir.path(), "Orphan", "", None).unwrap();
    bind_starmap_to_project(dir.path(), &sm.starmap_id, "proj1").unwrap();
    set_main_starmap_for_project(dir.path(), &sm.starmap_id, "proj1").unwrap();

    // 手动构造孤儿状态：从 index 移除该 id 和 main 映射，但保留 meta 文件和对象目录。
    // tests/meta.rs 是 starmap::tests::meta 子模块，能通过 super::super 访问 starmap 私有 fns。
    {
        let mut idx = super::super::load_index(dir.path()).unwrap();
        idx.starmap_ids.retain(|id| id != &sm.starmap_id);
        idx.main_starmap_by_project
            .retain(|_, v| v != &sm.starmap_id);
        idx.updated_at = super::super::now_epoch();
        super::super::save_index(dir.path(), &idx).unwrap();
    }

    // 此时 meta 文件和 starmaps/{id}/ 目录仍在（孤儿）。
    let meta_path = dir
        .path()
        .join("starmaps")
        .join(format!("{}.meta.json", sm.starmap_id));
    assert!(meta_path.exists(), "orphan meta file should still exist");

    // 调 delete_starmap 应 Ok：index 已不引用该 id 时 retain 是 no-op，
    // 后续删除对象目录和 meta 仍会执行。
    delete_starmap(dir.path(), &sm.starmap_id).unwrap();

    // 之后 list_starmaps 应 Ok 且空。
    let all = list_starmaps(dir.path()).unwrap();
    assert!(
        all.is_empty(),
        "list_starmaps should be empty after cleanup"
    );

    // meta 文件和对象目录应被清理。
    assert!(!meta_path.exists(), "orphan meta should be cleaned up");
    let graph_dir = dir.path().join("starmaps").join(&sm.starmap_id);
    assert!(!graph_dir.exists(), "orphan graph dir should be cleaned up");
}
