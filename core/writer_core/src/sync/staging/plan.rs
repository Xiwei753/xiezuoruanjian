//! 统一对象比较 → 一次不可变提交决议（Issue #1066）。
//!
//! 这是同步唯一的裁决点。输入只有版本事实：
//!
//! - **共同基线**：`state.local.json` 里已确认的内容摘要 / 已确认删除，或从未同步；
//! - **本地**：本轮持久 mutation 账本给出的版本 / 显式删除，其次按磁盘当前内容；
//! - **远端**：传输层写进 staging manifest 的固定 HEAD 索引记录（upsert / delete），
//!   远端完整树里没有的对象就是已删除，不用 marker 反推。
//!
//! 裁决由 [`crate::sync::object_compare::compare_object`] 给出，没有业务分类、
//! 没有设备时钟、没有二次语义合并。

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::error::Result;
use crate::sync::object_compare::{compare_object, ObjectConflictSide, ObjectSide, ObjectVerdict};
use crate::sync::types::{AppDataGroup, ManifestFileRecord, SyncManifest, SyncState};

use super::commit_plan::{
    BaselineUpdate, CommitAction, CommitPlan, ObjectDecision, PublishObject, StagingConflict,
};
use super::resolve::{
    read_staging_manifest, read_staging_manifest_for_group, ManifestRecord,
};
use super::run::StagingRun;

/// 计算本轮提交决议。
pub(crate) fn compute(
    run: &StagingRun,
    live_root: &Path,
    ledger: &HashMap<String, crate::sync::local_mutations::LocalMutationRecord>,
) -> Result<CommitPlan> {
    let group = run.app_group().cloned();
    let staging_root = run.staging_root();
    let mut plan = CommitPlan::default();

    // 1. 远端固定 HEAD 的版本事实。
    let remote_records: HashMap<String, ManifestRecord> = match &group {
        Some(group) => read_staging_manifest_for_group(&staging_root, group)?,
        None => read_staging_manifest(&staging_root)?,
    }
    .unwrap_or_default()
    .into_iter()
    .collect();
    // 远端没有权威索引时，"索引里没有"不是删除：staging 完整树列表才是全集，
    // 本地独有对象应按从未同步过的新对象上传，而不是被清掉。
    let remote_index_available = remote_index_present(&staging_root);

    // 2. 已确认版本索引（唯一权威状态始终是 live root；删除作品在 Prepare
    //    阶段已把回收区的已确认版本写成 live 的初始索引）。
    let mut state = load_state(run, live_root)?;

    // 3. 第一次建立索引：把本地已有对象按磁盘内容导入一次持久 mutation 账本，
    //    正常同步之后只按账本与远端版本差异迭代。
    let local_state_path = match &group {
        Some(group) => group.local_state_path(),
        None => "app-meta/sync/state.local.json".to_string(),
    };
    // 是否初始化只看本机索引是否存在，不看远端有没有数据：旧本地作品在
    // 已有远端仓库时首次同步也要导入。
    let local_manifest_rel = manifest_rel(group.as_ref());
    let has_local_index = live_root.join(&local_state_path).exists()
        || crate::sync::lww::ManifestStore::new(live_root, &local_manifest_rel.to_string_lossy())
            .load_root()?
            .is_some();
    let mut initialized_from_disk = false;
    if !run.delete_intent()
        && !has_local_index
        && state.tombstones.is_empty()
        && state.deleted_files.is_empty()
    {
        crate::sync::local_mutations::rebuild_pending_from_disk(
            live_root,
            run.scope(),
            group.as_ref(),
        )?;
        state = load_state(run, live_root)?;
        initialized_from_disk = true;
    }

    let known: HashMap<String, String> = state.known_files.clone();
    let tombstones: HashSet<String> = state
        .tombstones
        .iter()
        .map(|tombstone| tombstone.original_path.clone())
        .collect();
    let deleted_facts: HashSet<String> = state.deleted_files.iter().cloned().collect();
    let pending_take_remote: HashSet<String> = state.pending_take_remote.iter().cloned().collect();

    // 4. 本轮持久 mutation：决定本地版本与受影响集合。
    // 账本由实际提交函数在同一把锁内读取；只有首次从磁盘导入时账本刚被
    // 写入新事实，才需要重读一次。
    // 只使用已确认序号之后的过滤 pending；首次从磁盘导入时重读一次。
    let pending = if initialized_from_disk {
        crate::sync::local_mutations::pending_records(live_root, run.scope(), group.as_ref())?
    } else {
        crate::sync::local_mutations::pending_records_in(
            ledger,
            &state.confirmed_mutation_seq,
            run.scope(),
            group.as_ref(),
        )?
    };

    // 5. 参与本轮比较的路径：待同步 ledger ∪ 已确认基线 ∪ 远端变化 ∪
    //    本地索引独有对象。没有版本差异的 known 对象不再逐轮重读。
    let mut paths: BTreeSet<String> = BTreeSet::new();
    let mut insert = |path: &str| {
        if group.as_ref().map_or(true, |group| group.owns_path(path))
            && !is_engine_path(path, group.as_ref())
        {
            paths.insert(path.to_string());
        }
    };
    for path in pending
        .keys()
        .chain(tombstones.iter())
        .chain(pending_take_remote.iter())
    {
        insert(path);
    }
    for (path, record) in &remote_records {
        let changed = known.get(path).map_or(true, |base| {
            record.op == "delete" || record.content_hash != *base
        });
        if changed {
            insert(path);
        }
    }
    // 远端完整树（索引或 provider.list）里没有的已确认对象就是远端删除。
    for path in known.keys() {
        if !remote_records.contains_key(path) {
            insert(path);
        }
    }
    // 传输阶段为了恢复"本地缺失但远端内容等于基线"的对象下载了 blob；
    // 这些路径也必须进入本轮比较，否则下载后无人应用。
    for (path, record) in &remote_records {
        if record.op != "delete"
            && staging_root.join(path).is_file()
            && !live_root.join(path).is_file()
        {
            insert(path);
        }
    }
    if run.delete_intent() {
        for path in known.keys() {
            insert(path);
        }
        for entry in crate::sync::scanner::scan_for_sync_group(
            live_root,
            run.scope(),
            group.as_ref(),
        )? {
            insert(&entry.relative_path);
        }
    }

    // 最终远端索引只从固定 HEAD 的远端记录出发，再叠加本轮真实决议；
    // 不从本地清单反推远端状态（复审 #7239824124 第 1 项）。
    let mut final_records: BTreeMap<String, ManifestFileRecord> = remote_records
        .iter()
        .map(|(path, record)| (path.clone(), to_file_record(record)))
        .collect();
    final_records.retain(|path, _| !is_engine_path(path, group.as_ref()));

    let delete_intent = run.delete_intent();
    let mut deferred_graphs = Vec::new();
    for path in paths {
        let path = crate::sync::path::ValidatedSyncPath::new(&path)?
            .as_str()
            .to_string();
        let rel = PathBuf::from(&path);
        let incoming_bytes = read_optional(staging_root.join(&rel))?;
        let remote_record = remote_records.get(&path);
        let pending_record = pending.get(&path);

        // 本地版本：删除意图 > 账本事实 > 磁盘当前内容 > 显式删除。
        let (local_side, local_bytes) = if delete_intent {
            let full = live_root.join(&rel);
            match std::fs::read(&full) {
                Ok(bytes) => (
                    ObjectSide::Present(crate::sync::hash::content_md5(&bytes)),
                    Some(std::sync::Arc::from(bytes)),
                ),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    (ObjectSide::Deleted, None)
                }
                Err(error) => {
                    return Err(crate::Error::Other(format!(
                        "delete-intent object {} cannot be read: {error}",
                        full.display()
                    )))
                }
            }
        } else if let Some(record) = pending_record {
            if record.is_delete() {
                (ObjectSide::Deleted, None)
            } else if record.content_hash.is_empty() {
                (ObjectSide::Absent, None)
            } else {
                // 账本记录的是业务提交内容；磁盘被外部改写时以磁盘为准，
                // 但待发布对象必须真实存在，读取失败就是本轮读失败。
                let full = live_root.join(&rel);
                let bytes = std::fs::read(&full).map_err(|error| {
                    crate::Error::Other(format!(
                        "pending object {} cannot be read: {error}",
                        full.display()
                    ))
                })?;
                let side = ObjectSide::Present(crate::sync::hash::content_md5(&bytes));
                (side, Some(std::sync::Arc::from(bytes)))
            }
        } else {
            local_side_from_disk(live_root, &rel, &tombstones, &deleted_facts)?
        };

        // 远端版本：索引记录就是固定 HEAD 的版本；有权威索引时，完整树里
        // 缺少的已确认对象才是远端删除。没有索引时缺失只能是 Absent（本轮
        // 未参与/从未同步），不能传播成删除。
        let remote_side = match remote_record {
            Some(record) if record.op == "delete" => ObjectSide::Deleted,
            Some(record) if !record.content_hash.is_empty() => {
                ObjectSide::Present(record.content_hash.clone())
            }
            Some(_) => ObjectSide::Absent,
            None if remote_index_available => ObjectSide::Deleted,
            None => ObjectSide::Absent,
        };

        // 共同基线只取已确认版本；tombstone 是本地待发布删除，不是基线。
        let base_side = if let Some(hash) = known.get(&path) {
            ObjectSide::Present(hash.clone())
        } else if deleted_facts.contains(&path) {
            ObjectSide::Deleted
        } else {
            ObjectSide::Absent
        };

        // 旧冲突遗留的"下一轮取远端"：远端版本在传输阶段已强制下载，
        // 本轮直接采用远端；远端已删除时同样应用删除。
        let verdict = if pending_take_remote.contains(&path) {
            match &remote_side {
                ObjectSide::Present(_) => ObjectVerdict::ApplyRemoteUpsert,
                ObjectSide::Deleted => ObjectVerdict::ApplyRemoteDelete,
                ObjectSide::Absent => compare_object(&base_side, &local_side, &remote_side),
            }
        } else {
            compare_object(&base_side, &local_side, &remote_side)
        };
        // graph.json 不作为独立业务冲突：等本轮节点/边/嵌入对象决议完成后，
        // 由它们的最终成员增删一次性投影出 graph。显式 take_remote 仍走原裁决。
        if graph_meta_starmap_id(&path).is_some()
            && local_bytes.is_some()
            && incoming_bytes.is_some()
        {
            deferred_graphs.push(path.clone());
            continue;
        }
        apply_verdict(
            &mut plan,
            &mut final_records,
            &state,
            &path,
            &rel,
            &verdict,
            live_root,
            &local_side,
            local_bytes.as_ref(),
            &known,
            pending_record,
            remote_record,
            incoming_bytes.as_deref(),
            remote_index_available,
        )?;
    }

    // 任何对象被本轮决议影响时都要投影该星图的本地 graph，即使 graph.json
    // 本身未被下载。
    let mut affected_starmaps: BTreeSet<String> = BTreeSet::new();
    let mut collect = |path: &str| {
        if let Some(starmap_id) = starmap_object_starmap_id(path) {
            affected_starmaps.insert(starmap_id);
        }
    };
    for object in &plan.uploads {
        collect(&object.rel_path.to_string_lossy());
    }
    for action in &plan.content_actions {
        match action {
            CommitAction::Apply { rel_path, .. } | CommitAction::Delete { rel_path } => {
                collect(&rel_path.to_string_lossy());
            }
        }
    }
    for path in &plan.publish_deletes {
        collect(&path.to_string_lossy());
    }
    for update in &plan.confirmations {
        if update.content_hash.is_none() {
            collect(&update.rel_path.to_string_lossy());
        }
    }
    for starmap_id in affected_starmaps {
        let graph = format!("starmaps/{starmap_id}/graph.json");
        if !deferred_graphs.contains(&graph) {
            deferred_graphs.push(graph);
        }
    }

    project_graph_members(
        &mut plan,
        &mut final_records,
        &deferred_graphs,
        live_root,
        &staging_root,
        &state,
        &known,
        &pending,
        &remote_records,
    )?;

    // 6. 最终对象索引：只写与本机事实不同的内容寻址对象/索引/根，
    //    与正文、state 在同一个 SaveTransaction 里原子提交。
    let manifest_rel = manifest_rel(group.as_ref());
    let manifest = SyncManifest {
        files: final_records.into_values().collect(),
    };
    plan.remote_manifest = Some(manifest.clone());
    let store = crate::sync::lww::ManifestStore::new(live_root, &manifest_rel.to_string_lossy());
    let write_plan = store.plan_sync_manifest(&manifest, "")?;
    for (rel, bytes) in write_plan.writes {
        plan.engine_state_actions.push(CommitAction::Apply {
            rel_path: PathBuf::from(rel),
            content: bytes,
        });
    }
    for rel in write_plan.deletes {
        plan.engine_state_actions.push(CommitAction::Delete {
            rel_path: PathBuf::from(rel),
        });
    }

    // 旧单文件清单已被 v2 存储取代：存储写完后在同一事务里删除它。
    if live_root.join(&manifest_rel).exists() {
        plan.engine_state_actions.push(CommitAction::Delete {
            rel_path: manifest_rel,
        });
    }

    Ok(plan)
}

/// `starmaps/<starmap_id>/graph.json` 的 starmap id。
fn graph_meta_starmap_id(path: &str) -> Option<&str> {
    let mut segments = path.split('/');
    match (
        segments.next(),
        segments.next(),
        segments.next(),
        segments.next(),
    ) {
        (Some("starmaps"), Some(id), Some("graph.json"), None) => Some(id),
        _ => None,
    }
}

/// 按本轮节点/边/嵌入的最终决议，一次性投影 graph 成员。
///
/// graph 不是独立业务对象：成员集合来自对象文件事实（本地/远端）和本轮
/// upsert/delete 决议；派生字段差异、revision map 不制造冲突。只有成员集合
/// 真正变化时才生成一份最终 bytes/hash，同时用于落盘、清单和发布。
#[allow(clippy::too_many_arguments)]
fn project_graph_members(
    plan: &mut CommitPlan,
    final_records: &mut BTreeMap<String, ManifestFileRecord>,
    graph_paths: &[String],
    live_root: &Path,
    staging_root: &Path,
    state: &SyncState,
    known: &HashMap<String, String>,
    pending: &BTreeMap<String, crate::sync::local_mutations::LocalMutationRecord>,
    remote_records: &HashMap<String, ManifestRecord>,
) -> Result<()> {
    use crate::starmap::store::meta::GraphMeta;

    for path in graph_paths {
        let rel = PathBuf::from(path);
        let local_bytes = read_optional(live_root.join(&rel))?;
        let incoming_bytes = read_optional(staging_root.join(&rel))?;
        let Some(local_bytes) = local_bytes else {
            continue;
        };
        if incoming_bytes.is_none() {
            // graph 未被下载：只把本轮对象变化应用到本地 graph，不发布远端。
            let mut meta = serde_json::from_slice::<GraphMeta>(&local_bytes).map_err(|error| {
                crate::Error::Other(format!("parse local graph.json {path}: {error}"))
            })?;
            let mut local_nodes = meta.node_ids.clone();
            let mut local_edges = meta.edge_ids.clone();
            let mut local_embeds = meta.embed_instance_ids.clone();
            for object in &plan.uploads {
                apply_member_path(
                    &mut local_nodes,
                    &mut local_edges,
                    &mut local_embeds,
                    object.rel_path.to_string_lossy().as_ref(),
                    true,
                );
            }
            for action in &plan.content_actions {
                match action {
                    CommitAction::Apply { rel_path, .. } => apply_member_path(
                        &mut local_nodes,
                        &mut local_edges,
                        &mut local_embeds,
                        rel_path.to_string_lossy().as_ref(),
                        true,
                    ),
                    CommitAction::Delete { rel_path } => apply_member_path(
                        &mut local_nodes,
                        &mut local_edges,
                        &mut local_embeds,
                        rel_path.to_string_lossy().as_ref(),
                        false,
                    ),
                }
            }
            for path in &plan.publish_deletes {
                apply_member_path(
                    &mut local_nodes,
                    &mut local_edges,
                    &mut local_embeds,
                    path.to_string_lossy().as_ref(),
                    false,
                );
            }
            for update in &plan.confirmations {
                if update.content_hash.is_none() {
                    apply_member_path(
                        &mut local_nodes,
                        &mut local_edges,
                        &mut local_embeds,
                        update.rel_path.to_string_lossy().as_ref(),
                        false,
                    );
                }
            }
            for ids in [&mut local_nodes, &mut local_edges, &mut local_embeds] {
                ids.sort();
                ids.dedup();
            }
            let changed = local_nodes != meta.node_ids
                || local_edges != meta.edge_ids
                || local_embeds != meta.embed_instance_ids;
            if changed {
                let next_revision = meta.package_revision.saturating_add(1);
                meta.node_ids = local_nodes;
                meta.edge_ids = local_edges;
                meta.embed_instance_ids = local_embeds;
                let mut delta =
                    crate::starmap::store::snapshot::GraphMetaDelta::default();
                collect_graph_member_changes(&mut delta, plan);
                let starmap_id = graph_meta_starmap_id(path).unwrap_or_default();
                let applied_bytes: HashMap<String, Vec<u8>> = plan
                    .content_actions
                    .iter()
                    .filter_map(|action| match action {
                        CommitAction::Apply { rel_path, content } => Some((
                            rel_path.to_string_lossy().replace('\\', "/"),
                            content.clone(),
                        )),
                        CommitAction::Delete { .. } => None,
                    })
                    .collect();
                for id in &meta.node_ids {
                    if let Some(kind) =
                        load_final_node_kind(live_root, &applied_bytes, starmap_id, id)
                    {
                        delta.nodes.push((id.clone(), kind));
                    }
                }
                for id in &meta.edge_ids {
                    if let Some(edge) =
                        load_final_edge(live_root, &applied_bytes, starmap_id, id)
                    {
                        delta.edges.push(edge);
                    }
                }
                for id in &meta.embed_instance_ids {
                    if let Some(embed) =
                        load_final_embed(live_root, &applied_bytes, starmap_id, id)
                    {
                        delta.embeds.push(embed);
                    }
                }
                crate::starmap::store::snapshot::apply_graph_meta_delta(
                    &mut meta,
                    &delta,
                    next_revision,
                );
                meta.package_revision = next_revision;
                meta.updated_at = crate::starmap::now_epoch();
                let bytes = serde_json::to_vec_pretty(&meta)?;
                plan.content_actions.push(CommitAction::Apply {
                    rel_path: rel.clone(),
                    content: bytes,
                });
            }
            continue;
        }
        let incoming_bytes = incoming_bytes.expect("checked above");
        let mut meta = serde_json::from_slice::<GraphMeta>(&local_bytes).map_err(|error| {
            crate::Error::Other(format!("parse local graph.json {path}: {error}"))
        })?;
        let remote_meta =
            serde_json::from_slice::<GraphMeta>(&incoming_bytes).map_err(|error| {
                crate::Error::Other(format!("parse remote graph.json {path}: {error}"))
            })?;
        let remote_record = remote_records.get(path);
        let mut local_nodes = meta.node_ids.clone();
        let mut local_edges = meta.edge_ids.clone();
        let mut local_embeds = meta.embed_instance_ids.clone();
        let mut node_ids = local_nodes.clone();
        let mut edge_ids = local_edges.clone();
        let mut embed_ids = local_embeds.clone();
        // 成员来自本轮真实业务结果，而不是诊断 decisions 或远端整图。
        for object in &plan.uploads {
            apply_member_path(
                &mut node_ids,
                &mut edge_ids,
                &mut embed_ids,
                object.rel_path.to_string_lossy().as_ref(),
                true,
            );
        }
        for action in &plan.content_actions {
            match action {
                CommitAction::Apply { rel_path, .. } => apply_member_path(
                    &mut node_ids,
                    &mut edge_ids,
                    &mut embed_ids,
                    rel_path.to_string_lossy().as_ref(),
                    true,
                ),
                CommitAction::Delete { rel_path } => apply_member_path(
                    &mut node_ids,
                    &mut edge_ids,
                    &mut embed_ids,
                    rel_path.to_string_lossy().as_ref(),
                    false,
                ),
            }
        }
        for path in &plan.publish_deletes {
            apply_member_path(
                &mut node_ids,
                &mut edge_ids,
                &mut embed_ids,
                path.to_string_lossy().as_ref(),
                false,
            );
        }
        for update in &plan.confirmations {
            if update.content_hash.is_none() {
                apply_member_path(
                    &mut node_ids,
                    &mut edge_ids,
                    &mut embed_ids,
                    update.rel_path.to_string_lossy().as_ref(),
                    false,
                );
            }
        }
        for ids in [&mut node_ids, &mut edge_ids, &mut embed_ids] {
            ids.sort();
            ids.dedup();
        }
        for ids in [&mut local_nodes, &mut local_edges, &mut local_embeds] {
            ids.sort();
            ids.dedup();
        }
        let local_side = ObjectSide::Present(crate::sync::hash::content_md5(&local_bytes));
        let remote_side = ObjectSide::Present(crate::sync::hash::content_md5(&incoming_bytes));
        let remote_members_same = node_ids == sorted_ids(&remote_meta.node_ids)
            && edge_ids == sorted_ids(&remote_meta.edge_ids)
            && embed_ids == sorted_ids(&remote_meta.embed_instance_ids);
        let local_members_same =
            node_ids == local_nodes && edge_ids == local_edges && embed_ids == local_embeds;

        // 无论成员是否变化，都先把本轮对象增删应用到本地 GraphMeta，生成
        // 本地索引与 revision；正常保存与同步共用同一份纯计算。
        let next_revision = meta
            .package_revision
            .max(remote_meta.package_revision)
            .saturating_add(1);
        meta.node_ids = node_ids;
        meta.edge_ids = edge_ids;
        meta.embed_instance_ids = embed_ids;
        let mut delta = crate::starmap::store::snapshot::GraphMetaDelta::default();
        collect_graph_member_changes(&mut delta, plan);
        let starmap_id = graph_meta_starmap_id(path).unwrap_or_default();
        let mut applied_bytes: HashMap<String, Vec<u8>> = HashMap::new();
        for action in &plan.content_actions {
            if let CommitAction::Apply { rel_path, content } = action {
                applied_bytes.insert(
                    rel_path.to_string_lossy().replace('\\', "/"),
                    content.clone(),
                );
            }
        }
        for id in &meta.node_ids {
            if let Some(kind) = load_final_node_kind(live_root, &applied_bytes, starmap_id, id) {
                delta.nodes.push((id.clone(), kind));
            }
        }
        for id in &meta.edge_ids {
            if let Some(edge) = load_final_edge(live_root, &applied_bytes, starmap_id, id) {
                delta.edges.push(edge);
            }
        }
        for id in &meta.embed_instance_ids {
            if let Some(embed) = load_final_embed(live_root, &applied_bytes, starmap_id, id) {
                delta.embeds.push(embed);
            }
        }
        crate::starmap::store::snapshot::apply_graph_meta_delta(
            &mut meta,
            &delta,
            next_revision,
        );
        meta.package_revision = next_revision;
        meta.updated_at = crate::starmap::now_epoch();
        let bytes = serde_json::to_vec_pretty(&meta)?;
        let projected_side = ObjectSide::Present(crate::sync::hash::content_md5(&bytes));
        let projected_arc: std::sync::Arc<[u8]> = std::sync::Arc::from(bytes.as_slice());
        let pending_record = pending.get(path);
        let local_changed = bytes != local_bytes;
        if local_changed {
            plan.content_actions.push(CommitAction::Apply {
                rel_path: rel.clone(),
                content: bytes.clone(),
            });
        }

        if local_members_same && remote_members_same {
            // 成员未变：只把本地派生索引/revision 落地；远端 graph 不重写。
            if local_changed {
                plan.noop.push(rel.clone());
                if let Some(record) = pending_record {
                    plan.settlements
                        .push(mutation_fact(path, record, "superseded"));
                }
                plan.decisions.push(ObjectDecision {
                    rel_path: rel.clone(),
                    action: "noop",
                    base_hash: known.get(path).cloned(),
                    local_hash: projected_side.hash().map(str::to_string),
                    remote_hash: remote_side.hash().map(str::to_string),
                    object_revision: pending_record.and_then(|record| record.object_revision),
                    deletion_source: None,
                    conflict_kind: None,
                });
                if let Some(record) = remote_record {
                    final_records.insert(path.clone(), to_file_record(record));
                }
            } else {
                apply_verdict(
                    plan,
                    final_records,
                    state,
                    path,
                    &rel,
                    &ObjectVerdict::NoOp,
                    live_root,
                    &projected_side,
                    Some(&projected_arc),
                    known,
                    pending_record,
                    remote_record,
                    Some(incoming_bytes.as_slice()),
                    true,
                )?;
            }
            continue;
        }

        // 最终成员等于本地：发布本轮投影后的本地 graph 字节。
        if local_members_same {
            apply_verdict(
                plan,
                final_records,
                state,
                path,
                &rel,
                &ObjectVerdict::PublishUpsert,
                live_root,
                &projected_side,
                Some(&projected_arc),
                known,
                pending_record,
                remote_record,
                Some(incoming_bytes.as_slice()),
                true,
            )?;
            continue;
        }

        // 最终成员等于远端：应用远端成员，但本地 revision/派生索引保留本轮
        // 投影结果（远端 graph 的 revision 不覆盖本机）。
        if remote_members_same {
            apply_verdict(
                plan,
                final_records,
                state,
                path,
                &rel,
                &ObjectVerdict::ApplyRemoteUpsert,
                live_root,
                &projected_side,
                Some(&projected_arc),
                known,
                pending_record,
                remote_record,
                Some(incoming_bytes.as_slice()),
                true,
            )?;
            if local_changed {
                plan.content_actions.push(CommitAction::Apply {
                    rel_path: rel.clone(),
                    content: bytes,
                });
            }
            continue;
        }

        // 两侧都不同：发布投影后的最终成员视图。
        apply_verdict(
            plan,
            final_records,
            state,
            path,
            &rel,
            &ObjectVerdict::PublishUpsert,
            live_root,
            &projected_side,
            Some(&projected_arc),
            known,
            pending_record,
            remote_record,
            Some(incoming_bytes.as_slice()),
            true,
        )?;
    }
    Ok(())
}

fn collect_graph_member_changes(
    delta: &mut crate::starmap::store::snapshot::GraphMetaDelta,
    plan: &CommitPlan,
) {
    for object in &plan.uploads {
        record_graph_member_change(
            delta,
            object.rel_path.to_string_lossy().as_ref(),
            true,
        );
    }
    for action in &plan.content_actions {
        match action {
            CommitAction::Apply { rel_path, .. } => record_graph_member_change(
                delta,
                rel_path.to_string_lossy().as_ref(),
                true,
            ),
            CommitAction::Delete { rel_path } => record_graph_member_change(
                delta,
                rel_path.to_string_lossy().as_ref(),
                false,
            ),
        }
    }
    for path in &plan.publish_deletes {
        record_graph_member_change(delta, path.to_string_lossy().as_ref(), false);
    }
    for update in &plan.confirmations {
        if update.content_hash.is_none() {
            record_graph_member_change(
                delta,
                update.rel_path.to_string_lossy().as_ref(),
                false,
            );
        }
    }
}

fn record_graph_member_change(
    delta: &mut crate::starmap::store::snapshot::GraphMetaDelta,
    path: &str,
    changed: bool,
) {
    let path = path.replace('\\', "/");
    let Some((kind, id)) = member_kind_and_id(&path) else {
        return;
    };
    let (changed_set, deleted_set) = match kind {
        "nodes" => (&mut delta.changed_node_ids, &mut delta.deleted_node_ids),
        "edges" => (&mut delta.changed_edge_ids, &mut delta.deleted_edge_ids),
        _ => (&mut delta.changed_embed_ids, &mut delta.deleted_embed_ids),
    };
    if changed {
        changed_set.insert(id.to_string());
    } else {
        deleted_set.insert(id.to_string());
    }
}

fn starmap_object_starmap_id(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let mut segments = path.split('/');
    match (
        segments.next(),
        segments.next(),
        segments.next(),
        segments.next(),
    ) {
        (Some("starmaps"), Some(starmap_id), Some(kind), Some(_))
            if starmap_id != "library" && matches!(kind, "nodes" | "edges" | "embeds") =>
        {
            Some(starmap_id.to_string())
        }
        _ => None,
    }
}

fn apply_member_path(
    node_ids: &mut Vec<String>,
    edge_ids: &mut Vec<String>,
    embed_ids: &mut Vec<String>,
    path: &str,
    add: bool,
) {
    let path = path.replace('\\', "/");
    let Some((kind, id)) = member_kind_and_id(&path) else {
        return;
    };
    let target = match kind {
        "nodes" => node_ids,
        "edges" => edge_ids,
        _ => embed_ids,
    };
    if add {
        if !target.iter().any(|existing| existing == id) {
            target.push(id.to_string());
        }
    } else {
        target.retain(|existing| existing != id);
    }
}

fn read_final_bytes(
    live_root: &Path,
    applied: &HashMap<String, Vec<u8>>,
    rel: &str,
) -> Option<Vec<u8>> {
    applied
        .get(rel)
        .cloned()
        .or_else(|| std::fs::read(live_root.join(rel)).ok())
}

fn load_final_node_kind(
    live_root: &Path,
    applied: &HashMap<String, Vec<u8>>,
    starmap_id: &str,
    node_id: &str,
) -> Option<crate::starmap::types::StarMapNodeKind> {
    let instance_rel = format!(
        "starmaps/{starmap_id}/nodes/{}/{node_id}.json",
        crate::starmap::package_storage::bucket_for_id(node_id)
    );
    let bytes = read_final_bytes(live_root, applied, &instance_rel)?;
    let instance: crate::starmap::types::StarMapNodeInstance =
        serde_json::from_slice(&bytes).ok()?;
    let definition_rel = format!(
        "starmaps/library/nodes/{}/{}.json",
        crate::starmap::package_storage::bucket_for_id(&instance.asset_id),
        instance.asset_id
    );
    let definition_bytes = read_final_bytes(live_root, applied, &definition_rel)?;
    let definition: crate::starmap::types::StarMapNodeDefinition =
        serde_json::from_slice(&definition_bytes).ok()?;
    Some(definition.kind)
}

fn load_final_edge(
    live_root: &Path,
    applied: &HashMap<String, Vec<u8>>,
    starmap_id: &str,
    edge_id: &str,
) -> Option<crate::starmap::types::StarMapEdge> {
    let rel = format!(
        "starmaps/{starmap_id}/edges/{}/{edge_id}.json",
        crate::starmap::package_storage::bucket_for_id(edge_id)
    );
    serde_json::from_slice(&read_final_bytes(live_root, applied, &rel)?).ok()
}

fn load_final_embed(
    live_root: &Path,
    applied: &HashMap<String, Vec<u8>>,
    starmap_id: &str,
    embed_id: &str,
) -> Option<crate::starmap::types::StarMapEmbed> {
    let rel = format!(
        "starmaps/{starmap_id}/embeds/{}/{embed_id}.json",
        crate::starmap::package_storage::bucket_for_id(embed_id)
    );
    serde_json::from_slice(&read_final_bytes(live_root, applied, &rel)?).ok()
}

fn sorted_ids(ids: &[String]) -> Vec<String> {
    let mut sorted = ids.to_vec();
    sorted.sort();
    sorted.dedup();
    sorted
}

fn member_kind_and_id(path: &str) -> Option<(&'static str, &str)> {
    let segments: Vec<&str> = path.split('/').collect();
    if segments.len() != 5 || segments[0] != "starmaps" {
        return None;
    }
    let kind = match segments[2] {
        "nodes" => "nodes",
        "edges" => "edges",
        "embeds" => "embeds",
        _ => return None,
    };
    let id = segments[4].strip_suffix(".json")?;
    Some((kind, id))
}

/// 本 staging run 的远端是否有权威索引。缺标记按"有索引"处理：旧 run
/// 没有该标记时保持既有删除语义，不能因为升级构建把历史删除全部忽略。
fn remote_index_present(staging_root: &Path) -> bool {
    let path = staging_root.join(super::download::REMOTE_INDEX_STATE_FILE);
    let Ok(bytes) = std::fs::read(&path) else {
        return true;
    };
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return true;
    };
    value
        .get("hasIndex")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true)
}

/// 从磁盘判定本地版本：文件存在就是当前内容，缺失只有显式删除事实才是删除。
fn local_side_from_disk(
    live_root: &Path,
    rel: &Path,
    tombstones: &HashSet<String>,
    deleted_facts: &HashSet<String>,
) -> Result<(ObjectSide, Option<std::sync::Arc<[u8]>>)> {
    let full = live_root.join(rel);
    if full.is_file() {
        let bytes = std::fs::read(&full)?;
        let side = ObjectSide::Present(crate::sync::hash::content_md5(&bytes));
        return Ok((side, Some(std::sync::Arc::from(bytes))));
    }
    let path = rel.to_string_lossy().replace('\\', "/");
    if tombstones.contains(&path) || deleted_facts.contains(&path) {
        return Ok((ObjectSide::Deleted, None));
    }
    Ok((ObjectSide::Absent, None))
}

#[allow(clippy::too_many_arguments)]
fn apply_verdict(
    plan: &mut CommitPlan,
    final_records: &mut BTreeMap<String, ManifestFileRecord>,
    state: &SyncState,
    path: &str,
    rel: &Path,
    verdict: &ObjectVerdict,
    live_root: &Path,
    local_side: &ObjectSide,
    local_bytes: Option<&std::sync::Arc<[u8]>>,
    known: &HashMap<String, String>,
    pending: Option<&crate::sync::local_mutations::LocalMutationRecord>,
    remote_meta: Option<&ManifestRecord>,
    incoming_bytes: Option<&[u8]>,
    remote_index_present: bool,
) -> Result<()> {
    // 先冻结最终裁决事实：提交 durable 后按这份记录写诊断，transfer 阶段
    // 只报告"发现了什么"，不再宣称对象已经本地删除。
    let deletion_source = match verdict {
        ObjectVerdict::PublishDelete => Some("local_tombstone"),
        ObjectVerdict::ApplyRemoteDelete | ObjectVerdict::ConfirmDelete => Some(
            match remote_meta {
                Some(_) => "remote_index_delete",
                None if remote_index_present => "remote_index_missing",
                None => "remote_absent",
            },
        ),
        _ => None,
    };
    plan.decisions.push(ObjectDecision {
        rel_path: rel.to_path_buf(),
        action: match verdict {
            ObjectVerdict::NoOp => "noop",
            ObjectVerdict::PublishUpsert => "publish_upsert",
            ObjectVerdict::PublishDelete => "publish_delete",
            ObjectVerdict::ApplyRemoteUpsert => "apply_remote_upsert",
            ObjectVerdict::ApplyRemoteDelete => "apply_remote_delete",
            ObjectVerdict::ConfirmDelete => "confirm_delete",
            ObjectVerdict::Conflict(_) => "conflict",
            ObjectVerdict::Unparticipated => "unparticipated",
        },
        base_hash: known.get(path).cloned(),
        local_hash: local_side.hash().map(str::to_string),
        remote_hash: remote_meta
            .filter(|record| record.op != "delete" && !record.content_hash.is_empty())
            .map(|record| record.content_hash.clone()),
        object_revision: pending.and_then(|record| record.object_revision),
        deletion_source,
        conflict_kind: match verdict {
            ObjectVerdict::Conflict(ObjectConflictSide::BothChanged) => Some("both_changed"),
            ObjectVerdict::Conflict(ObjectConflictSide::RemoteDeleted) => Some("remote_deleted"),
            ObjectVerdict::Conflict(ObjectConflictSide::LocalDeleted) => Some("local_deleted"),
            _ => None,
        },
    });
    match verdict {
        ObjectVerdict::NoOp => {
            plan.noop.push(rel.to_path_buf());
            if let Some(record) = pending {
                plan.settlements.push(mutation_fact(
                    path,
                    record,
                    if record.is_delete() { "delete" } else { "upsert" },
                ));
            }
            match remote_meta {
                Some(record) => {
                    final_records.insert(path.to_string(), to_file_record(record));
                    // 双方内容已一致但基线还停在旧版本：本轮直接确认。
                    if record.op != "delete" && known.get(path) != Some(&record.content_hash) {
                        plan.confirmations.push(BaselineUpdate {
                            rel_path: rel.to_path_buf(),
                            content_hash: Some(record.content_hash.clone()),
                        });
                    }
                }
                // 远端索引里没有该对象时不能凭空声明它存在：只有本轮真正
                // 上传/应用的对象才进入远端清单。
                None => {}
            }
        }
        ObjectVerdict::Unparticipated => {
            plan.noop.push(rel.to_path_buf());
        }
        ObjectVerdict::PublishUpsert => {
            let content = local_bytes.cloned().ok_or_else(|| {
                crate::Error::Other(format!(
                    "publish upsert without local content for {}",
                    rel.display()
                ))
            })?;
            let final_hash = crate::sync::hash::content_md5(&content);
            let updated_at_ms = pending
                .map(|record| record.updated_at_ms)
                .unwrap_or_else(|| file_modified_ms(live_root, rel));
            plan.uploads.push(PublishObject {
                rel_path: rel.to_path_buf(),
                content,
                base_hash: known.get(path).cloned(),
                final_hash: final_hash.clone(),
                mutation_seq: pending.map(|record| record.seq).unwrap_or(0),
                updated_at_ms,
                deleted_at_ms: None,
                transaction_id: pending
                    .map(|record| record.transaction_id.clone())
                    .unwrap_or_default(),
            });
            final_records.insert(path.to_string(), upsert_record(state, path, &final_hash));
        }
        ObjectVerdict::PublishDelete => {
            plan.publish_deletes.push(rel.to_path_buf());
            if let Some(record) = pending {
                plan.delete_facts
                    .push(mutation_fact(path, record, "delete"));
            } else {
                // 旧 tombstone 没有账本序号：仍然确认删除事实，只是不推进序号。
                let deleted_at_ms = state
                    .tombstones
                    .iter()
                    .find(|tombstone| tombstone.original_path == path)
                    .map(|tombstone| tombstone.deleted_at.saturating_mul(1000))
                    .unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
                plan.delete_facts
                    .push(crate::sync::local_mutations::PublishedMutation {
                        path: path.to_string(),
                        op: "delete".to_string(),
                        content_hash: String::new(),
                        seq: 0,
                        updated_at_ms: deleted_at_ms,
                        deleted_at_ms: Some(deleted_at_ms),
                    });
            }
            final_records.insert(path.to_string(), delete_record(state, path));
        }
        ObjectVerdict::ApplyRemoteUpsert => {
            if let Some(record) = pending {
                plan.settlements
                    .push(mutation_fact(path, record, "superseded"));
            }
            let record = remote_meta
                .filter(|record| record.op != "delete")
                .ok_or_else(|| crate::Error::Other(format!(
                    "remote index lost upsert record for {path}"
                )))?;
            let bytes = incoming_bytes.ok_or_else(|| {
                crate::Error::Other(format!(
                    "remote object blob missing for {path}; fixed HEAD content was not downloaded"
                ))
            })?;
            plan.content_actions.push(CommitAction::Apply {
                rel_path: rel.to_path_buf(),
                content: bytes.to_vec(),
            });
            final_records.insert(path.to_string(), to_file_record(record));
            plan.confirmations.push(BaselineUpdate {
                rel_path: rel.to_path_buf(),
                content_hash: Some(record.content_hash.clone()),
            });
        }
        ObjectVerdict::ApplyRemoteDelete => {
            if let Some(record) = pending {
                plan.settlements
                    .push(mutation_fact(path, record, "superseded"));
            }
            // 只有本地确实存在对象时才需要落盘删除；远端删除事实本身仍然确认。
            if !matches!(local_side, ObjectSide::Absent) {
                plan.content_actions.push(CommitAction::Delete {
                    rel_path: rel.to_path_buf(),
                });
            }
            final_records.insert(path.to_string(), delete_record(state, path));
            plan.confirmations.push(BaselineUpdate {
                rel_path: rel.to_path_buf(),
                content_hash: None,
            });
        }
        ObjectVerdict::ConfirmDelete => {
            plan.noop.push(rel.to_path_buf());
            if let Some(record) = pending {
                plan.settlements
                    .push(mutation_fact(path, record, "delete"));
            }
            final_records.remove(path);
            plan.confirmations.push(BaselineUpdate {
                rel_path: rel.to_path_buf(),
                content_hash: None,
            });
        }
        ObjectVerdict::Conflict(side) => {
            plan.conflict.push(StagingConflict {
                rel_path: rel.to_path_buf(),
                base_hash: known.get(path).cloned().unwrap_or_default(),
                local_hash: local_side.hash().unwrap_or_default().to_string(),
                incoming_hash: remote_meta
                    .map(|record| record.content_hash.clone())
                    .unwrap_or_default(),
                kind: match side {
                    ObjectConflictSide::BothChanged | ObjectConflictSide::LocalDeleted => {
                        crate::sync::types::SyncConflictKind::BothChanged
                    }
                    ObjectConflictSide::RemoteDeleted => {
                        crate::sync::types::SyncConflictKind::RemoteDeleted
                    }
                },
                remote_snapshot_path: None,
                remote_graph_snapshot_dir: None,
            });
            // 未决冲突：本地索引原样保留远端版本事实（远端 blob 没有变化），
            // 不能发布本地一侧的旧记录冒充远端。
            match remote_meta {
                Some(record) => {
                    final_records.insert(path.to_string(), to_file_record(record));
                }
                // 远端已删除、本地另有修改：远端索引保持"没有该对象"，
                // 不能拿本地旧清单把已删除对象重新写回远端。
                None => {
                    final_records.remove(path);
                }
            }
        }
    }
    Ok(())
}

fn mutation_fact(
    path: &str,
    record: &crate::sync::local_mutations::LocalMutationRecord,
    op: &str,
) -> crate::sync::local_mutations::PublishedMutation {
    crate::sync::local_mutations::PublishedMutation {
        path: path.to_string(),
        op: op.to_string(),
        content_hash: record.content_hash.clone(),
        seq: record.seq,
        updated_at_ms: record.updated_at_ms,
        deleted_at_ms: record.deleted_at_ms,
    }
}

fn file_modified_ms(live_root: &Path, rel: &Path) -> i64 {
    std::fs::metadata(live_root.join(rel))
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::SystemTime::UNIX_EPOCH).ok())
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or_else(|| chrono::Utc::now().timestamp_millis())
}

fn is_engine_path(path: &str, group: Option<&AppDataGroup>) -> bool {
    if let Some(group) = group {
        if path == group.local_manifest_path()
            || path == group.local_state_path()
            || path == group.local_conflicts_path()
        {
            return true;
        }
    }
    path.starts_with("app-meta/")
        || path == crate::sync::lww::SYNC_MANIFEST_PATH
        || path.starts_with(".git/")
}

fn manifest_rel(group: Option<&AppDataGroup>) -> PathBuf {
    PathBuf::from(
        group
            .map(AppDataGroup::local_manifest_path)
            .unwrap_or_else(|| crate::sync::lww::SYNC_MANIFEST_PATH.to_string()),
    )
}

fn load_state(run: &StagingRun, live_root: &Path) -> Result<SyncState> {
    match run.app_group() {
        Some(group) => crate::sync::SyncService::load_sync_state_read_only_for_group(
            live_root, group, None,
        ),
        None => crate::sync::SyncService::load_sync_state_read_only(live_root, None),
    }
}

fn read_optional(path: impl AsRef<Path>) -> Result<Option<Vec<u8>>> {
    let path = path.as_ref();
    if path.is_file() {
        Ok(Some(std::fs::read(path)?))
    } else {
        Ok(None)
    }
}

fn to_file_record(record: &ManifestRecord) -> ManifestFileRecord {
    ManifestFileRecord {
        path: record.path.clone(),
        content_hash: record.content_hash.clone(),
        updated_at_ms: record.updated_at_ms,
        deleted_at_ms: record.deleted_at_ms,
        device_id: record.device_id.clone(),
        op: record.op.clone(),
        schema_version: 1,
    }
}

fn upsert_record(state: &SyncState, path: &str, hash: &str) -> ManifestFileRecord {
    ManifestFileRecord {
        path: path.to_string(),
        content_hash: hash.to_string(),
        updated_at_ms: chrono::Utc::now().timestamp_millis(),
        deleted_at_ms: None,
        device_id: state.device_id.clone(),
        op: "upsert".to_string(),
        schema_version: 1,
    }
}

fn delete_record(state: &SyncState, path: &str) -> ManifestFileRecord {
    let deleted_at_ms = state
        .tombstones
        .iter()
        .find(|tombstone| tombstone.original_path == path)
        .map(|tombstone| tombstone.deleted_at.saturating_mul(1000))
        .unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
    ManifestFileRecord {
        path: path.to_string(),
        content_hash: String::new(),
        updated_at_ms: deleted_at_ms,
        deleted_at_ms: Some(deleted_at_ms),
        device_id: state.device_id.clone(),
        op: "delete".to_string(),
        schema_version: 1,
    }
}
