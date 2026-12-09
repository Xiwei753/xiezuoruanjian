use super::*;
use tempfile::tempdir;

fn setup_temp_dir() -> tempfile::TempDir {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("starmaps")).unwrap();
    dir
}

#[test]
fn test_journal_prepare_and_cleanup() {
    let dir = setup_temp_dir();
    let app_data_root = dir.path();

    let mut tx = StarMapChildEmbedTransaction::new(
        "sm_host",
        "sm_child",
        "Child Title",
        crate::starmap::types::StarMapPoint::default(),
        app_data_root,
    );

    // prepare 写 journal 到磁盘
    tx.prepare().unwrap();
    let journal_path = tx.journal_path.clone();
    assert!(journal_path.exists());

    // complete + cleanup 删除 journal
    tx.complete().unwrap();
    tx.cleanup_journal().unwrap();
    assert!(!journal_path.exists());
}

#[test]
fn test_journal_advance_phase_persists() {
    let dir = setup_temp_dir();
    let app_data_root = dir.path();

    let mut tx = StarMapChildEmbedTransaction::new(
        "sm_host",
        "sm_child",
        "Child Title",
        crate::starmap::types::StarMapPoint::default(),
        app_data_root,
    );

    tx.prepare().unwrap();
    tx.mark_child_created().unwrap();

    // 重新读取 journal 验证 phase 已持久化
    let content = fs::read(&tx.journal_path).unwrap();
    let journal: StarMapChildEmbedJournal = serde_json::from_slice(&content).unwrap();
    assert_eq!(journal.phase, StarMapChildEmbedPhase::ChildCreated);

    tx.mark_embed_added().unwrap();
    let content = fs::read(&tx.journal_path).unwrap();
    let journal: StarMapChildEmbedJournal = serde_json::from_slice(&content).unwrap();
    assert_eq!(journal.phase, StarMapChildEmbedPhase::EmbedAdded);

    tx.complete().unwrap();
    tx.cleanup_journal().unwrap();
}

#[test]
fn test_recover_pending_no_journals() {
    let dir = setup_temp_dir();
    let app_data_root = dir.path();

    // 没有任何 journal 文件，恢复应该成功且返回空列表
    let recovered = recover_pending_child_embed_transactions(app_data_root).unwrap();
    assert!(recovered.is_empty());
}

#[test]
fn test_recover_pending_phase_clears_journal_when_no_child() {
    let dir = setup_temp_dir();
    let app_data_root = dir.path();

    let mut tx = StarMapChildEmbedTransaction::new(
        "sm_host",
        "sm_child",
        "Child Title",
        crate::starmap::types::StarMapPoint::default(),
        app_data_root,
    );
    tx.prepare().unwrap();
    assert!(tx.journal_path.exists());

    // 模拟崩溃：直接恢复，不推进 phase。
    // Pending + 磁盘上无 child meta、无 index → 清 journal。
    let recovered = recover_pending_child_embed_transactions(app_data_root).unwrap();
    assert!(recovered.is_empty());

    // Pending phase 且磁盘上无 child → 清除 journal
    assert!(!tx.journal_path.exists());
}

#[test]
fn test_recover_pending_phase_with_child_exists_repairs_embed() {
    let dir = setup_temp_dir();
    let app_data_root = dir.path();

    // 先创建宿主星图和子星图（模拟崩溃窗口：journal Pending 但 child 已落盘）
    let host_meta = crate::starmap::create_starmap(app_data_root, "Host", "", None).unwrap();
    let child_meta = crate::starmap::create_starmap(app_data_root, "Child", "", None).unwrap();

    // 写一个 Pending phase 的 journal（模拟崩溃在 mark_child_created 之前）
    let mut tx = StarMapChildEmbedTransaction::new(
        &host_meta.starmap_id,
        &child_meta.starmap_id,
        "Child",
        crate::starmap::types::StarMapPoint::default(),
        app_data_root,
    );
    tx.prepare().unwrap();
    // 不调 mark_child_created，phase 仍是 Pending

    // 恢复：Pending 但磁盘上 child 已存在 → 补 Embed，返回 RecoveredStarMapChildEmbed
    let recovered = recover_pending_child_embed_transactions(app_data_root).unwrap();
    assert_eq!(recovered.len(), 1);
    assert_eq!(recovered[0].journal_token, tx.tx_id());

    // journal 不应被删除（推进到 EmbedAdded，等待 bootstrap 补 history）
    assert!(tx.journal_path.exists());

    // 验证 journal phase 已推进到 EmbedAdded
    let content = fs::read(&tx.journal_path).unwrap();
    let journal: StarMapChildEmbedJournal = serde_json::from_slice(&content).unwrap();
    assert_eq!(journal.phase, StarMapChildEmbedPhase::EmbedAdded);

    // 验证 embed 已被补建
    let mut store = crate::starmap::store::StarMapStore::new(app_data_root, &host_meta.starmap_id);
    store.load_full().unwrap();
    let graph = store.to_starmap_graph();
    assert_eq!(graph.embeds.len(), 1);
    assert_eq!(graph.embeds[0].target_starmap_id, child_meta.starmap_id);
}

#[test]
fn test_recover_pending_phase_index_has_child_but_no_meta() {
    let dir = setup_temp_dir();
    let app_data_root = dir.path();

    // 创建宿主星图
    let host_meta = crate::starmap::create_starmap(app_data_root, "Host", "", None).unwrap();

    // 手动在 index.json 中加入一个不存在的 child id（模拟半状态）
    let index_path = app_data_root.join("starmaps").join("index.json");
    let content = fs::read_to_string(&index_path).unwrap();
    let mut idx: crate::starmap::StarMapIndexRecord = serde_json::from_str(&content).unwrap();
    idx.starmap_ids.push("sm_half_child".to_string());
    let new_content = serde_json::to_string_pretty(&idx).unwrap();
    crate::storage::atomic_write_string(&index_path, &new_content).unwrap();

    // 写一个 Pending phase 的 journal
    let mut tx = StarMapChildEmbedTransaction::new(
        &host_meta.starmap_id,
        "sm_half_child",
        "Child",
        crate::starmap::types::StarMapPoint::default(),
        app_data_root,
    );
    tx.prepare().unwrap();

    // 恢复：Pending + index 有 child 但 meta 不存在 → 修正 index，清 journal
    let recovered = recover_pending_child_embed_transactions(app_data_root).unwrap();
    assert!(recovered.is_empty());
    assert!(!tx.journal_path.exists());

    // 验证 index 中的半状态 child 引用已被移除
    let content = fs::read_to_string(&index_path).unwrap();
    let idx: crate::starmap::StarMapIndexRecord = serde_json::from_str(&content).unwrap();
    assert!(!idx.starmap_ids.iter().any(|id| id == "sm_half_child"));
}

#[test]
fn test_recover_completed_clears_journal() {
    let dir = setup_temp_dir();
    let app_data_root = dir.path();

    let mut tx = StarMapChildEmbedTransaction::new(
        "sm_host",
        "sm_child",
        "Child Title",
        crate::starmap::types::StarMapPoint::default(),
        app_data_root,
    );
    tx.prepare().unwrap();
    tx.complete().unwrap();
    // 不调 cleanup_journal，模拟崩溃

    let recovered = recover_pending_child_embed_transactions(app_data_root).unwrap();
    assert!(recovered.is_empty());
    assert!(!tx.journal_path.exists());
}

#[test]
fn test_recover_child_created_embed_exists_returns_change_set() {
    let dir = setup_temp_dir();
    let app_data_root = dir.path();

    // 先创建宿主星图和子星图
    let host_meta = crate::starmap::create_starmap(app_data_root, "Host", "", None).unwrap();
    let child_meta = crate::starmap::create_starmap(app_data_root, "Child", "", None).unwrap();

    // 在宿主图中添加 embed 指向 child
    let now = crate::starmap::now_epoch();
    let embed = crate::starmap::types::StarMapEmbed {
        instance_id: format!("em_{}", uuid::Uuid::new_v4()),
        target_starmap_id: child_meta.starmap_id.clone(),
        label: Some("Child".to_string()),
        position: crate::starmap::types::StarMapPoint::default(),
        host_path: crate::starmap::types::StarMapTargetPath {
            starmap_id: host_meta.starmap_id.clone(),
            segments: Vec::new(),
            target: crate::starmap::semantic::StarMapTargetDetail::Starmap,
        },
        provenance: crate::starmap::semantic::StarMapProvenance::default(),
        created_at: now,
        updated_at: now,
    };
    let mut store = crate::starmap::store::StarMapStore::new(app_data_root, &host_meta.starmap_id);
    store.load_full().unwrap();
    store.upsert_embed(embed);
    store.flush().unwrap();

    // 写一个 ChildCreated phase 的 journal
    let mut tx = StarMapChildEmbedTransaction::new(
        &host_meta.starmap_id,
        &child_meta.starmap_id,
        "Child",
        crate::starmap::types::StarMapPoint::default(),
        app_data_root,
    );
    tx.prepare().unwrap();
    tx.mark_child_created().unwrap();

    // 恢复：embed 已存在 → 推进到 EmbedAdded，返回 change-set，不删 journal
    let recovered = recover_pending_child_embed_transactions(app_data_root).unwrap();
    assert_eq!(recovered.len(), 1);
    assert_eq!(recovered[0].journal_token, tx.tx_id());

    // journal 不应被删除（等待 bootstrap 补 history）
    assert!(tx.journal_path.exists());

    // 验证 journal phase 已推进到 EmbedAdded
    let content = fs::read(&tx.journal_path).unwrap();
    let journal: StarMapChildEmbedJournal = serde_json::from_slice(&content).unwrap();
    assert_eq!(journal.phase, StarMapChildEmbedPhase::EmbedAdded);
}

#[test]
fn test_recover_child_created_embed_missing_repairs_and_returns_change_set() {
    let dir = setup_temp_dir();
    let app_data_root = dir.path();

    // 创建宿主星图和子星图，但不添加 embed
    let host_meta = crate::starmap::create_starmap(app_data_root, "Host", "", None).unwrap();
    let child_meta = crate::starmap::create_starmap(app_data_root, "Child", "", None).unwrap();

    // 写一个 ChildCreated phase 的 journal
    let mut tx = StarMapChildEmbedTransaction::new(
        &host_meta.starmap_id,
        &child_meta.starmap_id,
        "Child",
        crate::starmap::types::StarMapPoint::default(),
        app_data_root,
    );
    tx.prepare().unwrap();
    tx.mark_child_created().unwrap();

    // 恢复：embed 不存在 → 补建 embed，推进到 EmbedAdded，返回 change-set
    let recovered = recover_pending_child_embed_transactions(app_data_root).unwrap();
    assert_eq!(recovered.len(), 1);
    assert_eq!(recovered[0].journal_token, tx.tx_id());

    // journal 不应被删除（等待 bootstrap 补 history）
    assert!(tx.journal_path.exists());

    // 验证 journal phase 已推进到 EmbedAdded
    let content = fs::read(&tx.journal_path).unwrap();
    let journal: StarMapChildEmbedJournal = serde_json::from_slice(&content).unwrap();
    assert_eq!(journal.phase, StarMapChildEmbedPhase::EmbedAdded);

    // 验证 embed 已被补建
    let mut store = crate::starmap::store::StarMapStore::new(app_data_root, &host_meta.starmap_id);
    store.load_full().unwrap();
    let graph = store.to_starmap_graph();
    assert_eq!(graph.embeds.len(), 1);
    assert_eq!(graph.embeds[0].target_starmap_id, child_meta.starmap_id);
}

#[test]
fn test_recover_child_created_child_meta_missing_clears() {
    let dir = setup_temp_dir();
    let app_data_root = dir.path();

    // 只创建宿主星图，不创建子星图
    let host_meta = crate::starmap::create_starmap(app_data_root, "Host", "", None).unwrap();

    // 写一个 ChildCreated phase 的 journal（模拟 child 创建失败）
    let mut tx = StarMapChildEmbedTransaction::new(
        &host_meta.starmap_id,
        "sm_nonexistent_child",
        "Child",
        crate::starmap::types::StarMapPoint::default(),
        app_data_root,
    );
    tx.prepare().unwrap();
    tx.mark_child_created().unwrap();

    // 恢复：child meta 不存在 → 清 journal
    let recovered = recover_pending_child_embed_transactions(app_data_root).unwrap();
    assert!(recovered.is_empty());
    assert!(!tx.journal_path.exists());
}

#[test]
fn test_recover_embed_added_returns_change_set() {
    let dir = setup_temp_dir();
    let app_data_root = dir.path();

    // 创建宿主星图和子星图，并添加 embed
    let host_meta = crate::starmap::create_starmap(app_data_root, "Host", "", None).unwrap();
    let child_meta = crate::starmap::create_starmap(app_data_root, "Child", "", None).unwrap();

    let now = crate::starmap::now_epoch();
    let embed = crate::starmap::types::StarMapEmbed {
        instance_id: format!("em_{}", uuid::Uuid::new_v4()),
        target_starmap_id: child_meta.starmap_id.clone(),
        label: Some("Child".to_string()),
        position: crate::starmap::types::StarMapPoint::default(),
        host_path: crate::starmap::types::StarMapTargetPath {
            starmap_id: host_meta.starmap_id.clone(),
            segments: Vec::new(),
            target: crate::starmap::semantic::StarMapTargetDetail::Starmap,
        },
        provenance: crate::starmap::semantic::StarMapProvenance::default(),
        created_at: now,
        updated_at: now,
    };
    let mut store = crate::starmap::store::StarMapStore::new(app_data_root, &host_meta.starmap_id);
    store.load_full().unwrap();
    store.upsert_embed(embed);
    store.flush().unwrap();

    // 写一个 EmbedAdded phase 的 journal（模拟崩溃在 complete 之前）
    let mut tx = StarMapChildEmbedTransaction::new(
        &host_meta.starmap_id,
        &child_meta.starmap_id,
        "Child",
        crate::starmap::types::StarMapPoint::default(),
        app_data_root,
    );
    tx.prepare().unwrap();
    tx.mark_child_created().unwrap();
    tx.mark_embed_added().unwrap();

    // 恢复：EmbedAdded → 返回 change-set，不删 journal
    let recovered = recover_pending_child_embed_transactions(app_data_root).unwrap();
    assert_eq!(recovered.len(), 1);
    assert_eq!(recovered[0].journal_token, tx.tx_id());

    // journal 不应被删除
    assert!(tx.journal_path.exists());
}

#[test]
fn test_recovered_change_set_contains_correct_paths() {
    let dir = setup_temp_dir();
    let app_data_root = dir.path();

    // 创建宿主星图和子星图，但不添加 embed
    let host_meta = crate::starmap::create_starmap(app_data_root, "Host", "", None).unwrap();
    let child_meta = crate::starmap::create_starmap(app_data_root, "Child", "", None).unwrap();

    // 写一个 ChildCreated phase 的 journal
    let mut tx = StarMapChildEmbedTransaction::new(
        &host_meta.starmap_id,
        &child_meta.starmap_id,
        "Child",
        crate::starmap::types::StarMapPoint::default(),
        app_data_root,
    );
    tx.prepare().unwrap();
    tx.mark_child_created().unwrap();

    // 恢复：补建 embed，返回 change-set
    let recovered = recover_pending_child_embed_transactions(app_data_root).unwrap();
    assert_eq!(recovered.len(), 1);

    let changes = &recovered[0].changes;
    let flat_paths = changes.to_flat_paths();

    // 验证 change-set 包含 child meta 路径
    let child_meta_rel =
        PathBuf::from("starmaps").join(format!("{}.meta.json", child_meta.starmap_id));
    assert!(
        flat_paths.iter().any(|p| p == &child_meta_rel),
        "change-set should contain child meta path: {:?}",
        child_meta_rel
    );

    // 验证 change-set 包含 index.json 路径
    let index_rel = PathBuf::from("starmaps").join("index.json");
    assert!(
        flat_paths.iter().any(|p| p == &index_rel),
        "change-set should contain index.json path: {:?}",
        index_rel
    );
}

/// 旧版 journal 不带 `embed_instance_id` 字段（`String` → `Option<String>` + `serde(default)`）。
/// 验证旧 journal 能被反序列化，且 `embed_instance_id` 为 `None`。
#[test]
fn test_legacy_journal_without_embed_instance_id_deserializes() {
    // 模拟旧版 journal JSON：没有 embed_instance_id 字段
    let legacy_json = serde_json::json!({
        "tx_id": "legacy_tx_001",
        "host_starmap_id": "sm_host",
        "child_starmap_id": "sm_child",
        "title": "Legacy Child",
        "position": crate::starmap::types::StarMapPoint::default(),
        "phase": "child_created",
    });

    let journal: StarMapChildEmbedJournal =
        serde_json::from_value(legacy_json).expect("旧版 journal 必须能反序列化");
    assert_eq!(journal.tx_id, "legacy_tx_001");
    assert_eq!(journal.host_starmap_id, "sm_host");
    assert_eq!(journal.child_starmap_id, "sm_child");
    assert!(
        journal.embed_instance_id.is_none(),
        "旧版 journal 反序列化后 embed_instance_id 应为 None"
    );
    assert_eq!(journal.phase, StarMapChildEmbedPhase::ChildCreated);
}

/// 旧版 journal（无 embed_instance_id）在恢复时会被 backfill：
/// 如果 host graph 中已有指向 child 的 Embed，用它的 instance_id 回填。
#[test]
fn test_legacy_journal_backfill_from_existing_embed() {
    let dir = setup_temp_dir();
    let app_data_root = dir.path();

    // 创建宿主星图和子星图
    let host_meta = crate::starmap::create_starmap(app_data_root, "Host", "", None).unwrap();
    let child_meta = crate::starmap::create_starmap(app_data_root, "Child", "", None).unwrap();

    // 在宿主图中添加 embed 指向 child（模拟旧版本创建的 embed）
    let existing_embed_id = format!("em_legacy_{}", uuid::Uuid::new_v4());
    let now = crate::starmap::now_epoch();
    let embed = crate::starmap::types::StarMapEmbed {
        instance_id: existing_embed_id.clone(),
        target_starmap_id: child_meta.starmap_id.clone(),
        label: Some("Child".to_string()),
        position: crate::starmap::types::StarMapPoint::default(),
        host_path: crate::starmap::types::StarMapTargetPath {
            starmap_id: host_meta.starmap_id.clone(),
            segments: Vec::new(),
            target: crate::starmap::semantic::StarMapTargetDetail::Starmap,
        },
        provenance: crate::starmap::semantic::StarMapProvenance::default(),
        created_at: now,
        updated_at: now,
    };
    let mut store = crate::starmap::store::StarMapStore::new(app_data_root, &host_meta.starmap_id);
    store.load_full().unwrap();
    store.upsert_embed(embed);
    store.flush().unwrap();

    // 手动写一个旧版格式的 journal（不带 embed_instance_id 字段）
    let journals_dir = app_data_root.join(CHILD_EMBED_JOURNALS_DIR);
    std::fs::create_dir_all(&journals_dir).unwrap();
    let journal_path = journals_dir.join(format!("{}legacy_tx_002", CHILD_EMBED_JOURNAL_PREFIX));
    let legacy_journal = serde_json::json!({
        "tx_id": "legacy_tx_002",
        "host_starmap_id": host_meta.starmap_id,
        "child_starmap_id": child_meta.starmap_id,
        "title": "Child",
        "position": crate::starmap::types::StarMapPoint::default(),
        "phase": "child_created",
    });
    let content = serde_json::to_vec(&legacy_journal).unwrap();
    crate::storage::atomic_write_bytes(&journal_path, &content).unwrap();

    // 恢复：旧 journal 应被反序列化，backfill 从 host graph 中找到 embed 的 instance_id
    let recovered = recover_pending_child_embed_transactions(app_data_root).unwrap();
    assert_eq!(recovered.len(), 1, "应恢复一个子嵌入事务");
    assert_eq!(recovered[0].journal_token, "legacy_tx_002");

    // 验证 journal 文件已被更新（backfill 后 embed_instance_id 不再是 None）
    let updated_content = fs::read(&journal_path).unwrap();
    let updated_journal: StarMapChildEmbedJournal =
        serde_json::from_slice(&updated_content).unwrap();
    assert_eq!(
        updated_journal.embed_instance_id,
        Some(existing_embed_id.clone()),
        "backfill 应从 host graph 中找到现有 embed 的 instance_id"
    );
    assert_eq!(updated_journal.phase, StarMapChildEmbedPhase::EmbedAdded);
}

/// 旧版 journal（无 embed_instance_id）在恢复时会被 backfill：
/// 如果 host graph 中没有指向 child 的 Embed，生成新的 embed_instance_id。
#[test]
fn test_legacy_journal_backfill_generates_new_id_when_no_embed() {
    let dir = setup_temp_dir();
    let app_data_root = dir.path();

    // 创建宿主星图和子星图，但不添加 embed
    let host_meta = crate::starmap::create_starmap(app_data_root, "Host", "", None).unwrap();
    let child_meta = crate::starmap::create_starmap(app_data_root, "Child", "", None).unwrap();

    // 手动写一个旧版格式的 journal（不带 embed_instance_id 字段）
    let journals_dir = app_data_root.join(CHILD_EMBED_JOURNALS_DIR);
    std::fs::create_dir_all(&journals_dir).unwrap();
    let journal_path = journals_dir.join(format!("{}legacy_tx_003", CHILD_EMBED_JOURNAL_PREFIX));
    let legacy_journal = serde_json::json!({
        "tx_id": "legacy_tx_003",
        "host_starmap_id": host_meta.starmap_id,
        "child_starmap_id": child_meta.starmap_id,
        "title": "Child",
        "position": crate::starmap::types::StarMapPoint::default(),
        "phase": "child_created",
    });
    let content = serde_json::to_vec(&legacy_journal).unwrap();
    crate::storage::atomic_write_bytes(&journal_path, &content).unwrap();

    // 恢复：旧 journal 应被反序列化，backfill 生成新的 embed_instance_id
    let recovered = recover_pending_child_embed_transactions(app_data_root).unwrap();
    assert_eq!(recovered.len(), 1, "应恢复一个子嵌入事务");
    assert_eq!(recovered[0].journal_token, "legacy_tx_003");

    // 验证 journal 文件已被更新（backfill 后 embed_instance_id 不再是 None）
    let updated_content = fs::read(&journal_path).unwrap();
    let updated_journal: StarMapChildEmbedJournal =
        serde_json::from_slice(&updated_content).unwrap();
    assert!(
        updated_journal.embed_instance_id.is_some(),
        "backfill 应生成新的 embed_instance_id"
    );
    assert!(
        updated_journal
            .embed_instance_id
            .as_ref()
            .unwrap()
            .starts_with("em_"),
        "生成的 embed_instance_id 应以 em_ 前缀开头"
    );

    // 验证 embed 已被补建，且 instance_id 与 backfill 生成的一致
    let mut store = crate::starmap::store::StarMapStore::new(app_data_root, &host_meta.starmap_id);
    store.load_full().unwrap();
    let graph = store.to_starmap_graph();
    assert_eq!(graph.embeds.len(), 1, "应补建一个 embed");
    assert_eq!(
        graph.embeds[0].instance_id,
        updated_journal.embed_instance_id.unwrap(),
        "补建的 embed instance_id 应与 backfill 生成的一致"
    );
}

/// `check_embed_exists` 做双重确认：instance_id + target_starmap_id。
/// 即使 host graph 中有其他 embed 指向同一 child，也不会误判。
#[test]
fn test_check_embed_exists_double_confirmation() {
    let dir = setup_temp_dir();
    let app_data_root = dir.path();

    let host_meta = crate::starmap::create_starmap(app_data_root, "Host", "", None).unwrap();
    let child_meta = crate::starmap::create_starmap(app_data_root, "Child", "", None).unwrap();

    // 在宿主图中添加一个指向 child 的 embed，但 instance_id 不同
    let other_embed_id = format!("em_other_{}", uuid::Uuid::new_v4());
    let now = crate::starmap::now_epoch();
    let embed = crate::starmap::types::StarMapEmbed {
        instance_id: other_embed_id.clone(),
        target_starmap_id: child_meta.starmap_id.clone(),
        label: Some("Child".to_string()),
        position: crate::starmap::types::StarMapPoint::default(),
        host_path: crate::starmap::types::StarMapTargetPath {
            starmap_id: host_meta.starmap_id.clone(),
            segments: Vec::new(),
            target: crate::starmap::semantic::StarMapTargetDetail::Starmap,
        },
        provenance: crate::starmap::semantic::StarMapProvenance::default(),
        created_at: now,
        updated_at: now,
    };
    let mut store = crate::starmap::store::StarMapStore::new(app_data_root, &host_meta.starmap_id);
    store.load_full().unwrap();
    store.upsert_embed(embed);
    store.flush().unwrap();

    // 用不同的 embed_instance_id 检查：应返回 false（不误判为已存在）
    let exists = check_embed_exists(
        app_data_root,
        &host_meta.starmap_id,
        "em_expected_different_id",
        &child_meta.starmap_id,
    )
    .unwrap();
    assert!(
        !exists,
        "check_embed_exists 不应仅凭 target_starmap_id 误判为已存在"
    );

    // 用正确的 embed_instance_id 检查：应返回 true
    let exists = check_embed_exists(
        app_data_root,
        &host_meta.starmap_id,
        &other_embed_id,
        &child_meta.starmap_id,
    )
    .unwrap();
    assert!(exists, "instance_id + target 都匹配时应返回 true");
}
