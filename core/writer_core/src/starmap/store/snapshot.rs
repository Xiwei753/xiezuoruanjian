use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::starmap::types::*;

use super::meta::GraphMeta;
use super::relation_index::*;
use super::types::*;
use super::StarMapStore;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhasedSnapshotRequest {
    pub target_phase: LoadPhase,
    pub since_revision: u64,
}

impl Default for PhasedSnapshotRequest {
    fn default() -> Self {
        Self {
            target_phase: LoadPhase::PrefetchNearbyObjects,
            since_revision: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarMapPhasedSnapshot {
    pub starmap_id: String,
    pub load_phase: LoadPhase,
    pub package_revision: u64,
    pub complete: bool,
    pub since_revision: u64,
    #[serde(default)]
    pub schema_version: u32,
    pub nodes: Vec<StarMapNode>,
    pub edges: Vec<StarMapEdge>,
    pub embeds: Vec<StarMapEmbed>,
    pub links: Vec<StarMapLink>,
    pub deleted_node_ids: Vec<String>,
    pub deleted_edge_ids: Vec<String>,
    pub deleted_embed_ids: Vec<String>,
    pub deleted_link_ids: Vec<String>,
    pub diagnostics: Vec<LoadDiagnostic>,
}

impl StarMapStore {
    pub fn to_starmap_graph(&self) -> StarMapGraph {
        StarMapGraph {
            schema_version: crate::starmap::types::CURRENT_GRAPH_SCHEMA_VERSION,
            starmap_id: self.starmap_id.clone(),
            nodes: self.nodes.values().cloned().collect(),
            edges: self.edges.values().cloned().collect(),
            embeds: self.embeds.values().cloned().collect(),
            links: self.links.values().cloned().collect(),
        }
    }

    // TODO(#597): 既有代码可读性技术债，待后续重构拆分
    #[allow(
        clippy::too_many_lines,
        clippy::cognitive_complexity,
        clippy::excessive_nesting
    )]
    pub fn get_phased_snapshot(
        &mut self,
        request: &PhasedSnapshotRequest,
    ) -> Result<StarMapPhasedSnapshot> {
        self.load_phased(request.target_phase)?;
        let complete = request.target_phase == LoadPhase::BackgroundFullLoad;
        let since_rev = request.since_revision;

        // Fix 5: since_revision > package_revision 是非法请求。
        if since_rev > self.package_revision {
            return Err(crate::error::Error::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "since_revision ({}) cannot exceed current package_revision ({})",
                    since_rev, self.package_revision
                ),
            )));
        }

        // Fix 5: 增量模式不再要求 complete（BackgroundFullLoad）。
        // 只要 since_revision > 0，所有 phase 都按 revision map 过滤。
        // since_revision == 0 走全量，保持首次拉取返回全部已加载对象的行为。
        let incremental = since_rev > 0;

        // 提取各对象 revision map 的引用，避免在过滤闭包中重复借用 self.graph_meta。
        let node_revs = self.graph_meta.as_ref().map(|m| &m.node_revisions);
        let edge_revs = self.graph_meta.as_ref().map(|m| &m.edge_revisions);
        let embed_revs = self.graph_meta.as_ref().map(|m| &m.embed_revisions);

        let nodes: Vec<StarMapNode> = if incremental {
            self.nodes
                .values()
                .filter(|n| node_revs.and_then(|r| r.get(&n.id)).copied().unwrap_or(0) > since_rev)
                .cloned()
                .collect()
        } else {
            self.nodes.values().cloned().collect()
        };
        let edges: Vec<StarMapEdge> = if incremental {
            self.edges
                .values()
                .filter(|e| edge_revs.and_then(|r| r.get(&e.id)).copied().unwrap_or(0) > since_rev)
                .cloned()
                .collect()
        } else {
            self.edges.values().cloned().collect()
        };
        let embeds: Vec<StarMapEmbed> = if incremental {
            self.embeds
                .values()
                .filter(|em| {
                    embed_revs
                        .and_then(|r| r.get(&em.instance_id))
                        .copied()
                        .unwrap_or(0)
                        > since_rev
                })
                .cloned()
                .collect()
        } else {
            self.embeds.values().cloned().collect()
        };
        // 链接投影始终全量包含：`since_rev` 只过滤 node/edge/embed。
        // 链接增量同步由 annotations 记录自身的 `updatedAtMs`（Metadata 同步）
        // 承担，`GraphMeta.link_revisions` 不再是链接增量依据。
        let mut links: Vec<StarMapLink> = self.links.values().cloned().collect();
        links.sort_by(|left, right| left.link_id.cmp(&right.link_id));

        let persistent_entries = self
            .graph_meta
            .as_ref()
            .map(|m| {
                m.deleted_since_last_sync
                    .entries_since(since_rev)
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        let deleted_node_ids: Vec<String> = self
            .deleted_node_ids
            .iter()
            .chain(
                persistent_entries
                    .iter()
                    .filter(|e| e.object_type == "node")
                    .map(|e| &e.object_id),
            )
            .cloned()
            .collect();
        let deleted_edge_ids: Vec<String> = self
            .deleted_edge_ids
            .iter()
            .chain(
                persistent_entries
                    .iter()
                    .filter(|e| e.object_type == "edge")
                    .map(|e| &e.object_id),
            )
            .cloned()
            .collect();
        let deleted_embed_ids: Vec<String> = self
            .deleted_embed_ids
            .iter()
            .chain(
                persistent_entries
                    .iter()
                    .filter(|e| e.object_type == "embed")
                    .map(|e| &e.object_id),
            )
            .cloned()
            .collect();
        // 链接 tombstone 的唯一持久事实在 annotations 仓库（deletedAtMs）。
        // 快照合并三方：本次未 flush 的本地删除、graph.json 传播日志、仓库记录。
        let mut deleted_link_set: std::collections::BTreeSet<String> = self
            .deleted_link_ids
            .iter()
            .chain(
                persistent_entries
                    .iter()
                    .filter(|e| e.object_type == "link")
                    .map(|e| &e.object_id),
            )
            .cloned()
            .collect();
        let link_store = self.annotation_store_for_canvas()?;
        for record in link_store.list_link_records()? {
            if record.deleted_at_ms.is_some()
                && super::link_repository::link_source_is_owned_by(&record, &self.starmap_id)
            {
                deleted_link_set.insert(record.link_id);
            }
        }
        let deleted_link_ids: Vec<String> = deleted_link_set.into_iter().collect();

        Ok(StarMapPhasedSnapshot {
            starmap_id: self.starmap_id.clone(),
            load_phase: request.target_phase,
            package_revision: self.package_revision,
            complete,
            since_revision: since_rev,
            schema_version: crate::starmap::types::CURRENT_GRAPH_SCHEMA_VERSION,
            nodes,
            edges,
            embeds,
            links,
            deleted_node_ids,
            deleted_edge_ids,
            deleted_embed_ids,
            deleted_link_ids,
            diagnostics: self.recovery_log.clone(),
        })
    }

    pub(super) fn update_graph_meta_file(
        &mut self,
        dirty: &FlushDirtySet,
    ) -> Result<(u64, std::path::PathBuf)> {
        // Candidate meta 模式：所有修改先在 clone 上做，写盘成功后才提交到 self。
        // 这样写盘失败时内存 GraphMeta 保持不变，不会出现半提交。
        if self.graph_meta.is_none() {
            self.reload_graph_meta_if_stale()?;
        }

        let mut candidate_meta = self.graph_meta.clone().unwrap_or_else(|| GraphMeta {
            schema_version: super::meta::CURRENT_SCHEMA_VERSION.to_string(),
            starmap_id: self.starmap_id.clone(),
            node_ids: Vec::new(),
            edge_ids: Vec::new(),
            embed_instance_ids: Vec::new(),
            link_ids: Vec::new(),
            edge_relation_index: Vec::new(),
            embed_host_index: Vec::new(),
            link_relation_index: Vec::new(),
            node_kind_counts: HashMap::new(),
            package_revision: self.package_revision,
            updated_at: crate::starmap::now_epoch(),
            deleted_since_last_sync: super::meta::DeletedSinceLastSync::default(),
            ..Default::default()
        });

        // 在 candidate_meta 上做 merge_memory_ids（增量合并 + deletion tombstone）。
        self.merge_memory_ids_into_graph_meta_on(&mut candidate_meta);

        let next_revision = self.package_revision.saturating_add(1);

        // 在 candidate_meta 上记录本次事务真正写过的对象 revision，
        // 并移除已删除对象的 revision。
        for node_id in &dirty.nodes {
            candidate_meta
                .node_revisions
                .insert(node_id.clone(), next_revision);
        }
        for edge_id in &dirty.edges {
            candidate_meta
                .edge_revisions
                .insert(edge_id.clone(), next_revision);
        }
        for instance_id in &dirty.embeds {
            candidate_meta
                .embed_revisions
                .insert(instance_id.clone(), next_revision);
        }
        for node_id in &dirty.deleted_nodes {
            candidate_meta.node_revisions.remove(node_id);
        }
        for edge_id in &dirty.deleted_edges {
            candidate_meta.edge_revisions.remove(edge_id);
        }
        for instance_id in &dirty.deleted_embeds {
            candidate_meta.embed_revisions.remove(instance_id);
        }

        // 链接增量由 annotations 记录自身的 `updatedAtMs` 承担，graph.json 不再
        // 参与链接增量判断，`link_revisions` 保持为空。
        candidate_meta.link_revisions.clear();

        // 构造要写入磁盘的 GraphMeta（更新 package_revision 和 updated_at）。
        let meta_to_write = GraphMeta {
            schema_version: candidate_meta.schema_version.clone(),
            starmap_id: candidate_meta.starmap_id.clone(),
            node_ids: candidate_meta.node_ids.clone(),
            edge_ids: candidate_meta.edge_ids.clone(),
            embed_instance_ids: candidate_meta.embed_instance_ids.clone(),
            link_ids: candidate_meta.link_ids.clone(),
            edge_relation_index: candidate_meta.edge_relation_index.clone(),
            embed_host_index: candidate_meta.embed_host_index.clone(),
            link_relation_index: candidate_meta.link_relation_index.clone(),
            node_kind_counts: candidate_meta.node_kind_counts.clone(),
            node_revisions: candidate_meta.node_revisions.clone(),
            edge_revisions: candidate_meta.edge_revisions.clone(),
            embed_revisions: candidate_meta.embed_revisions.clone(),
            link_revisions: candidate_meta.link_revisions.clone(),
            package_revision: next_revision,
            updated_at: crate::starmap::now_epoch(),
            deleted_since_last_sync: candidate_meta.deleted_since_last_sync.clone(),
        };

        let json = serde_json::to_string_pretty(&meta_to_write)?;
        let path = self.starmap_dir().join("graph.json");
        crate::storage::atomic_write_string(&path, &json)?;

        // 写盘成功后才提交内存状态。
        candidate_meta.package_revision = next_revision;
        candidate_meta.updated_at = meta_to_write.updated_at;
        self.graph_meta = Some(candidate_meta);
        self.package_revision = next_revision;

        let rel_path = std::path::PathBuf::from("starmaps")
            .join(&self.starmap_id)
            .join("graph.json");
        Ok((next_revision, rel_path))
    }

    /// 供测试触发的 merge wrapper：在 `graph_meta` 上执行增量合并。
    /// 生产路径 `update_graph_meta_file` 已直接调用 `merge_memory_ids_into_graph_meta_on`
    /// 在 candidate_meta 上操作；保留此 wrapper 供测试断言使用。
    #[cfg(test)]
    pub(super) fn merge_memory_ids_into_graph_meta(&mut self) {
        if let Some(mut meta) = self.graph_meta.take() {
            self.merge_memory_ids_into_graph_meta_on(&mut meta);
            self.graph_meta = Some(meta);
        }
    }

    #[allow(
        clippy::too_many_lines,
        clippy::cognitive_complexity,
        clippy::excessive_nesting,
        clippy::too_many_arguments,
        clippy::type_complexity
    )]
    pub(super) fn merge_memory_ids_into_graph_meta_on(&self, meta: &mut GraphMeta) {
        // 增量合并：保留磁盘上已有的对象 IDs，添加内存中新增的，移除已删除的。
        // 不能无条件从 scratch 重建，因为 store 可能只部分加载，或者磁盘上有
        // 其他 store 实例直接写入的对象（例如测试中局部 store 写入的 link）。
        // 从 scratch 会丢失这些对象。增量合并保留磁盘已有，添加内存新增，移除
        // 明确删除的（deleted_*_ids）。删除处理在 flush 中先删文件后清空 deleted_*_ids，
        // 因此调用方需保证 merge 在清空 deleted_*_ids 之前执行。

        // --- node_ids + node_kind_counts ---
        for node_id in self.nodes.keys() {
            if !meta.node_ids.contains(node_id) && !self.deleted_node_ids.contains(node_id) {
                meta.node_ids.push(node_id.clone());
            }
        }
        meta.node_ids
            .retain(|id| !self.deleted_node_ids.contains(id));
        // node_kind_counts: 仅在 fully loaded 时从 scratch 重建
        if self.current_load_phase >= Some(LoadPhase::BackgroundFullLoad) {
            meta.node_kind_counts.clear();
            for node in self.nodes.values() {
                *meta
                    .node_kind_counts
                    .entry(format!("{:?}", node.kind))
                    .or_insert(0u32) += 1;
            }
        }

        // --- edge_ids + edge_relation_index ---
        for edge in self.edges.values() {
            if self.deleted_edge_ids.contains(&edge.id) {
                continue;
            }
            if let Some(eri) = meta
                .edge_relation_index
                .iter_mut()
                .find(|eri| eri.edge_id == edge.id)
            {
                eri.from = edge.from.clone();
                eri.to = edge.to.clone();
            } else if !meta.edge_ids.contains(&edge.id) {
                meta.edge_ids.push(edge.id.clone());
                meta.edge_relation_index.push(EdgeRelationIndex {
                    edge_id: edge.id.clone(),
                    from: edge.from.clone(),
                    to: edge.to.clone(),
                });
            }
        }
        meta.edge_ids
            .retain(|id| !self.deleted_edge_ids.contains(id));
        meta.edge_relation_index
            .retain(|eri| !self.deleted_edge_ids.contains(&eri.edge_id));

        // --- embed_instance_ids + embed_host_index ---
        for embed in self.embeds.values() {
            if self.deleted_embed_ids.contains(&embed.instance_id) {
                continue;
            }
            if let Some(ehi) = meta
                .embed_host_index
                .iter_mut()
                .find(|ehi| ehi.instance_id == embed.instance_id)
            {
                ehi.host_path = embed.host_path.clone();
            } else if !meta.embed_instance_ids.contains(&embed.instance_id) {
                meta.embed_instance_ids.push(embed.instance_id.clone());
                meta.embed_host_index.push(EmbedHostIndex {
                    instance_id: embed.instance_id.clone(),
                    host_path: embed.host_path.clone(),
                });
            }
        }
        meta.embed_instance_ids
            .retain(|id| !self.deleted_embed_ids.contains(id));
        meta.embed_host_index
            .retain(|ehi| !self.deleted_embed_ids.contains(&ehi.instance_id));

        // --- link_ids + link_relation_index ---
        // 链接唯一持久化在 annotations 仓库：graph.json 的链接成员表和关系索引
        // 都只是派生缓存，直接按当前投影重算（加载路径已与仓库对齐）。
        let projected_links: Vec<StarMapLink> = self.links.values().cloned().collect();
        super::link_repository::derive_link_indexes(meta, projected_links.into_iter());

        // Update deleted_since_last_sync: add entries for newly deleted objects
        let next_rev = self.package_revision.saturating_add(1);
        for node_id in &self.deleted_node_ids {
            meta.deleted_since_last_sync
                .add_entry("node", node_id, next_rev);
        }
        for edge_id in &self.deleted_edge_ids {
            meta.deleted_since_last_sync
                .add_entry("edge", edge_id, next_rev);
        }
        for instance_id in &self.deleted_embed_ids {
            meta.deleted_since_last_sync
                .add_entry("embed", instance_id, next_rev);
        }
        for link_id in &self.deleted_link_ids {
            meta.deleted_since_last_sync
                .add_entry("link", link_id, next_rev);
        }

        // Remove deleted_since_last_sync entries for objects that are back in memory
        for node_id in self.nodes.keys() {
            meta.deleted_since_last_sync.remove_entry("node", node_id);
        }
        for edge_id in self.edges.keys() {
            meta.deleted_since_last_sync.remove_entry("edge", edge_id);
        }
        for instance_id in self.embeds.keys() {
            meta.deleted_since_last_sync
                .remove_entry("embed", instance_id);
        }
        for link_id in self.links.keys() {
            meta.deleted_since_last_sync.remove_entry("link", link_id);
        }
    }
}

/// 本轮对象增删的纯计算输入：只含最终对象事实，不依赖 Store 生命周期。
#[derive(Debug, Default)]
pub(crate) struct GraphMetaDelta {
    /// 最终仍存在的节点及类型（用于重建 nodeKindCounts）。
    pub nodes: Vec<(String, crate::starmap::types::StarMapNodeKind)>,
    pub deleted_node_ids: HashSet<String>,
    pub changed_node_ids: HashSet<String>,
    /// 最终仍存在的边（用于重建 edgeRelationIndex）。
    pub edges: Vec<crate::starmap::types::StarMapEdge>,
    pub deleted_edge_ids: HashSet<String>,
    pub changed_edge_ids: HashSet<String>,
    /// 最终仍存在的嵌入（用于重建 embedHostIndex）。
    pub embeds: Vec<crate::starmap::types::StarMapEmbed>,
    pub deleted_embed_ids: HashSet<String>,
    pub changed_embed_ids: HashSet<String>,
}

/// 把对象增删应用到 GraphMeta：成员、派生索引、revision、deletedSinceLastSync。
///
/// 这是 `merge_memory_ids_into_graph_meta_on` 的纯计算部分，供同步投影复用，
/// 不读写 Store 内存。
pub(crate) fn apply_graph_meta_delta(
    meta: &mut GraphMeta,
    delta: &GraphMetaDelta,
    next_revision: u64,
) {
    meta.node_kind_counts.clear();
    for (node_id, kind) in &delta.nodes {
        if !meta.node_ids.contains(node_id) {
            meta.node_ids.push(node_id.clone());
        }
        let key = format!("{kind:?}");
        *meta.node_kind_counts.entry(key).or_insert(0) += 1;
    }
    meta.node_ids
        .retain(|id| !delta.deleted_node_ids.contains(id));
    for id in &delta.deleted_node_ids {
        meta.node_revisions.remove(id);
    }
    for (node_id, _) in &delta.nodes {
        if delta.changed_node_ids.contains(node_id) || !meta.node_revisions.contains_key(node_id) {
            meta.node_revisions.insert(node_id.clone(), next_revision);
        }
        meta.deleted_since_last_sync.remove_entry("node", node_id);
    }

    for edge in &delta.edges {
        if !meta.edge_ids.contains(&edge.id) {
            meta.edge_ids.push(edge.id.clone());
        }
        if let Some(index) = meta
            .edge_relation_index
            .iter_mut()
            .find(|index| index.edge_id == edge.id)
        {
            index.from = edge.from.clone();
            index.to = edge.to.clone();
        } else {
            meta.edge_relation_index.push(EdgeRelationIndex {
                edge_id: edge.id.clone(),
                from: edge.from.clone(),
                to: edge.to.clone(),
            });
        }
        if delta.changed_edge_ids.contains(&edge.id)
            || !meta.edge_revisions.contains_key(&edge.id)
        {
            meta.edge_revisions.insert(edge.id.clone(), next_revision);
        }
        meta.deleted_since_last_sync.remove_entry("edge", &edge.id);
    }
    meta.edge_ids
        .retain(|id| !delta.deleted_edge_ids.contains(id));
    meta.edge_relation_index
        .retain(|index| !delta.deleted_edge_ids.contains(&index.edge_id));
    for id in &delta.deleted_edge_ids {
        meta.edge_revisions.remove(id);
        meta.deleted_since_last_sync.add_entry("edge", id, next_revision);
    }

    for embed in &delta.embeds {
        if !meta.embed_instance_ids.contains(&embed.instance_id) {
            meta.embed_instance_ids.push(embed.instance_id.clone());
        }
        if let Some(index) = meta
            .embed_host_index
            .iter_mut()
            .find(|index| index.instance_id == embed.instance_id)
        {
            index.host_path = embed.host_path.clone();
        } else {
            meta.embed_host_index.push(EmbedHostIndex {
                instance_id: embed.instance_id.clone(),
                host_path: embed.host_path.clone(),
            });
        }
        if delta.changed_embed_ids.contains(&embed.instance_id)
            || !meta.embed_revisions.contains_key(&embed.instance_id)
        {
            meta.embed_revisions
                .insert(embed.instance_id.clone(), next_revision);
        }
        meta.deleted_since_last_sync
            .remove_entry("embed", &embed.instance_id);
    }
    meta.embed_instance_ids
        .retain(|id| !delta.deleted_embed_ids.contains(id));
    meta.embed_host_index
        .retain(|index| !delta.deleted_embed_ids.contains(&index.instance_id));
    for id in &delta.deleted_embed_ids {
        meta.embed_revisions.remove(id);
        meta.deleted_since_last_sync
            .add_entry("embed", id, next_revision);
    }

    for id in &delta.deleted_node_ids {
        meta.deleted_since_last_sync.add_entry("node", id, next_revision);
    }
}
