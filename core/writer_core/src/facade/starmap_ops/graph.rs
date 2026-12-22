//! 星图 graph / 节点 / 边 / 嵌入 / 内部链接的 facade 方法。
//!
//! 与 `starmap_ops.rs` 属于同一个 `WriterCore` 类型，只是按关注点拆成两个固有
//! `impl`：星图本身的增删改查与 store 生命周期在 `starmap_ops.rs`，图数据操作
//! 在这里。Rust 允许同一类型的固有 `impl` 分散在同 crate 的多个模块中。

use super::patch::{
    apply_deletion_to_graph, apply_edge_patch_to_graph, apply_embed_patch_to_graph,
    apply_link_patch_to_graph, apply_node_patch_to_graph,
};
use super::*;

/// 跨画布连线创建结果：宿主星图 ID 和真正写入 Store 的 Edge。
///
/// 由 facade 的 [`WriterCore::create_cross_canvas_edge`] 返回。
/// `owner_starmap_id` 是 Edge 实际持久化所在的宿主星图，
/// `edge` 是完整写入的 `StarMapEdge`（含生成的 `id`、`from`/`to` 路径、时间戳）。
/// 平台端可直接用返回的 `edge.id` 对原始边做后续修改/删除。
#[derive(Debug, Clone)]
pub struct CreateCrossCanvasEdgeResult {
    pub owner_starmap_id: String,
    pub edge: crate::starmap::types::StarMapEdge,
}

/// 为首页拖放选择未被宿主节点或 Embed 占用的初始坐标。
fn first_free_embed_position(
    graph: &crate::starmap::types::StarMapGraph,
) -> crate::starmap::types::StarMapPoint {
    const COLUMN_STEP: f64 = 320.0;
    const ROW_STEP: f64 = 220.0;
    const POSITION_TOLERANCE: f64 = 1.0;
    // 占用判定按“同一个落点”比较：首页网格的行列间距远大于容差，所以
    // 这里等价于判断候选坐标是否已经落在某个节点/嵌入的位置上。
    let is_occupied = |candidate: &crate::starmap::types::StarMapPoint| {
        graph
            .embeds
            .iter()
            .map(|embed| &embed.position)
            .chain(graph.nodes.iter().map(|node| &node.position))
            .any(|position| {
                (position.x - candidate.x).abs() <= POSITION_TOLERANCE
                    && (position.y - candidate.y).abs() <= POSITION_TOLERANCE
            })
    };
    for row in 0..100 {
        for column in 0..4 {
            let candidate = crate::starmap::types::StarMapPoint {
                x: f64::from(column) * COLUMN_STEP,
                y: f64::from(row) * ROW_STEP,
            };
            if !is_occupied(&candidate) {
                return candidate;
            }
        }
    }
    // 兜底而不是正常路径：100 行 × 4 列的首页网格全部被占满时，旧实现返回
    // `StarMapPoint::default()`，即 (0,0)，必然和已有对象完全重合。这里把新
    // 嵌入放到所有现有节点/嵌入的最低点下方空出一行，x 仍从 0 开始：结果只由
    // 图本身决定，同一张图重复拖放不会漂移，也不会和任何现有位置重合。
    let lowest_y = graph
        .embeds
        .iter()
        .map(|embed| embed.position.y)
        .chain(graph.nodes.iter().map(|node| node.position.y))
        .reduce(f64::max);
    let mut fallback = crate::starmap::types::StarMapPoint {
        x: 0.0,
        y: lowest_y.map_or(0.0, |lowest| lowest + ROW_STEP),
    };
    // 最低点再加一行已经高于所有现有位置，正常数据一次就空出；这里仍逐行
    // 下移并限制次数，只是防 f64 精度已经无法再加 ROW_STEP 的异常坐标把
    // 调用方卡死。
    let max_attempts = graph.nodes.len() + graph.embeds.len();
    for _ in 0..=max_attempts {
        if !is_occupied(&fallback) {
            break;
        }
        fallback.y += ROW_STEP;
    }
    fallback
}

/// Portal 目的地或 anchor ID 集合是否变化。
///
/// 只有改变路径解析结果的身份变更才需要结构校验与索引失效；
/// 标题/正文/样式/位置等普通编辑不扫描完整图。
fn node_patch_changes_structure(
    node: &crate::starmap::types::StarMapNode,
    patch: &crate::starmap::types::StarMapNodePatch,
) -> bool {
    let portal_changed = match &patch.portal {
        None => false,
        Some(None) => node.portal.is_some(),
        Some(Some(next)) => match &node.portal {
            None => true,
            Some(current) => {
                current.destination_starmap_id != next.destination_starmap_id
                    || current.destination_target != next.destination_target
            }
        },
    };
    let anchors_changed = patch.anchors.as_ref().is_some_and(|anchors| {
        let old_ids: std::collections::HashSet<&str> = node
            .anchors
            .iter()
            .map(|anchor| anchor.anchor_id.as_str())
            .collect();
        let new_ids: std::collections::HashSet<&str> = anchors
            .iter()
            .map(|anchor| anchor.anchor_id.as_str())
            .collect();
        old_ids != new_ids
    });
    portal_changed || anchors_changed
}

impl super::super::WriterCore {
    /// Project immediate embed targets without creating a canvas snapshot.
    pub(crate) fn starmap_child_ids(&self, starmap_id: &str) -> Result<Vec<String>> {
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(store) = stores.get_mut(starmap_id) {
            return store.read_child_starmap_ids();
        }
        StarMapStore::new(&self.app_data_root, starmap_id).read_child_starmap_ids()
    }

    /// Totals for a root cover: include embedded content once per document.
    /// Ordinary navigation links never pull in another document's contents.
    pub(crate) fn starmap_cover_counts(&self, root: &str) -> Result<(usize, usize, usize)> {
        self.get_starmap(root)?;
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut pending = vec![root.to_owned()];
        let mut visited = std::collections::HashSet::new();
        let (mut nodes, mut edges, mut links) = (0, 0, 0);
        while let Some(id) = pending.pop() {
            if !visited.insert(id.clone()) {
                continue;
            }
            if let Some(store) = stores.get_mut(&id) {
                self.ensure_starmap_loaded(store)?;
                nodes += store.node_count();
                edges += store.edge_count();
                links += store.link_count();
                pending.extend(
                    store
                        .all_embeds()
                        .map(|embed| embed.target_starmap_id.clone()),
                );
            } else {
                let ((n, e, l), children) =
                    StarMapStore::new(&self.app_data_root, &id).read_cover_parts()?;
                nodes += n;
                edges += e;
                links += l;
                pending.extend(children);
            }
        }
        Ok((nodes, edges, links))
    }

    pub fn get_starmap_graph(
        &self,
        starmap_id: &str,
    ) -> Result<crate::starmap::types::StarMapGraph> {
        self.get_starmap_graph_with_revision(starmap_id)
            .map(|(graph, _)| graph)
    }

    /// 同时返回图的 package revision，平台端用 `starmapId + revision` 作为
    /// 图数据缓存身份。
    pub fn get_starmap_graph_with_revision(
        &self,
        starmap_id: &str,
    ) -> Result<(crate::starmap::types::StarMapGraph, u64)> {
        self.read_starmap_graph(starmap_id, false)
            .map(|(graph, revision, _missing)| (graph, revision))
    }

    /// Qt display needs to distinguish absent shared content from a real title.
    pub(crate) fn read_starmap_canvas_graph(
        &self,
        starmap_id: &str,
    ) -> Result<(crate::starmap::types::StarMapGraph, u64, Vec<String>)> {
        self.read_starmap_graph(starmap_id, true)
    }

    /// Checks the loaded canvas without creating a graph snapshot or resolving asset bindings.
    #[cfg(feature = "harmony-ffi")]
    pub(crate) fn starmap_object_exists(
        &self,
        starmap_id: &str,
        object: crate::starmap::types::StarMapObjectId<'_>,
    ) -> Result<bool> {
        use crate::starmap::types::StarMapObjectId;

        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let store = stores
            .entry(starmap_id.to_string())
            .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
        self.ensure_starmap_loaded(store)?;
        Ok(match object {
            StarMapObjectId::Node(id) => store.get_node(id).is_some(),
            StarMapObjectId::Edge(id) => store.get_edge(id).is_some(),
            StarMapObjectId::Embed(id) => store.get_embed(id).is_some(),
            StarMapObjectId::Link(id) => store.get_link(id).is_some(),
        })
    }

    /// Reads only instance labels, preserving request order and the same loaded
    /// node/embed projection as a graph read, without cloning a graph snapshot.
    #[cfg(feature = "harmony-ffi")]
    pub(crate) fn starmap_instance_titles(
        &self,
        starmap_id: &str,
        objects: &[crate::starmap::types::StarMapObjectId<'_>],
    ) -> Result<Vec<String>> {
        use crate::starmap::types::StarMapObjectId;

        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let store = stores
            .entry(starmap_id.to_string())
            .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
        self.ensure_starmap_loaded(store)?;
        Ok(objects
            .iter()
            .map(|object| match object {
                StarMapObjectId::Node(id) => store
                    .get_node(id)
                    .map(|node| node.title.clone())
                    .unwrap_or_default(),
                StarMapObjectId::Embed(id) => store
                    .get_embed(id)
                    .and_then(|embed| embed.label.clone())
                    .unwrap_or_default(),
                _ => String::new(),
            })
            .collect())
    }

    fn read_starmap_graph(
        &self,
        starmap_id: &str,
        include_missing_definitions: bool,
    ) -> Result<(crate::starmap::types::StarMapGraph, u64, Vec<String>)> {
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let store = stores
            .entry(starmap_id.to_string())
            .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
        self.ensure_starmap_loaded(store)?;
        let graph = store.to_starmap_graph();
        let missing_definitions = if include_missing_definitions {
            graph
                .nodes
                .iter()
                // Avoid an extra file check for every ordinary node. A literal
                // title equal to its asset ID is still verified against Core.
                .filter(|node| node.title == node.resolved_asset_id())
                .filter(|node| store.node_definition_state(&node.id).is_provisional())
                .map(|node| node.id.clone())
                .collect()
        } else {
            Vec::new()
        };
        Ok((graph, store.package_revision(), missing_definitions))
    }

    pub fn add_starmap_node(
        &self,
        starmap_id: &str,
        node: crate::starmap::types::StarMapNode,
        default_x: f64,
        default_y: f64,
    ) -> Result<crate::starmap::types::StarMapNode> {
        self.add_starmap_node_inner(starmap_id, node, default_x, default_y, None)
    }

    /// 把库中已有节点素材放入画布，创建独立实例。
    pub fn add_starmap_node_reference(
        &self,
        starmap_id: &str,
        asset_id: &str,
        position: crate::starmap::types::StarMapPoint,
        title: Option<String>,
        instance_id: Option<String>,
    ) -> Result<crate::starmap::types::StarMapNode> {
        let definition =
            crate::starmap::library::load_node_definition(&self.app_data_root, asset_id)?
                .ok_or_else(|| {
                    crate::error::Error::Other(format!("node asset not found: {asset_id}"))
                })?;
        let now = crate::starmap::now_epoch();
        let instance_id = instance_id.unwrap_or_else(|| format!("n_{}", uuid::Uuid::new_v4()));
        let mut node = crate::starmap::types::StarMapNode {
            id: instance_id,
            asset_id: asset_id.to_string(),
            title: title.unwrap_or_else(|| definition.title.clone()),
            kind: definition.kind.clone(),
            payload: definition.payload.clone(),
            content: definition.content.clone(),
            anchors: definition.anchors.clone(),
            portal: definition.portal.clone(),
            position: position.clone(),
            style: definition.style.clone(),
            provenance: definition.provenance.clone(),
            created_at: now,
            updated_at: now,
            definition_revision: definition.revision(),
        };
        if node.title.is_empty() {
            node.title = "未命名节点".to_string();
        }
        self.add_starmap_node_inner(
            starmap_id,
            node,
            position.x,
            position.y,
            Some(asset_id.to_string()),
        )
    }

    fn add_starmap_node_inner(
        &self,
        starmap_id: &str,
        node: crate::starmap::types::StarMapNode,
        default_x: f64,
        default_y: f64,
        shared_asset_id: Option<String>,
    ) -> Result<crate::starmap::types::StarMapNode> {
        crate::starmap::library::ensure_library_index(&self.app_data_root)?;
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        {
            let store = stores
                .entry(starmap_id.to_string())
                .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
            self.ensure_starmap_loaded(store)?;
        }

        // 先把 default_x/default_y 合进 node.position，再用同一个 node 做校验和写入。
        // 这样 validator 检查的就是真正要写入的同一份数据，不会出现 DTO 自带 position
        // 校验通过但 default_x=NaN 被写进 node.position 的情况。
        let mut node = node;
        node.position = crate::starmap::types::StarMapPoint {
            x: default_x,
            y: default_y,
        };

        // 先在 candidate graph 上模拟 add，跑 validate_graph，再真正改 Store。
        let candidate = {
            let store = Self::get_store_or_err(&stores, starmap_id)?;
            let mut g = store.to_starmap_graph();
            g.nodes.push(node.clone());
            g
        };
        validation::validate_graph(
            &self.build_resolver_context_from_stores(&stores, &candidate),
            &candidate,
        )?;

        let asset_id = shared_asset_id.unwrap_or_else(|| node.id.clone());
        node.asset_id = asset_id.clone();
        let project_id = crate::starmap::get_starmap(&self.app_data_root, starmap_id)
            .ok()
            .and_then(|meta| meta.project_id);
        // 新节点：首次创建素材本体与库归属；已有素材（放入引用）不再写索引。
        let definition =
            crate::starmap::library::load_node_definition(&self.app_data_root, &asset_id)?
                .unwrap_or_else(|| {
                    crate::starmap::types::StarMapNodeDefinition::from_node(asset_id.clone(), &node)
                });
        crate::starmap::library::create_node_asset(
            &self.app_data_root,
            project_id.as_deref(),
            &asset_id,
            &definition,
        )?;
        node.definition_revision = definition.revision();
        let store = Self::get_store_mut_or_err(&mut stores, starmap_id)?;
        store.set_node_asset(&node.id, &asset_id);
        let result = store.add_node(node.clone());
        store.enqueue_save(SaveQueueEntry::Node);
        store.enqueue_save(SaveQueueEntry::GraphMeta);
        crate::starmap::library::place_node_instance(
            &self.app_data_root,
            starmap_id,
            project_id.as_deref(),
            &result.id,
            &asset_id,
        )?;
        Ok(result)
    }

    pub fn update_starmap_node(
        &self,
        starmap_id: &str,
        node_id: &str,
        patch: crate::starmap::types::StarMapNodePatch,
    ) -> Result<crate::starmap::types::StarMapNode> {
        self.update_starmap_node_with_revisions(starmap_id, node_id, patch, None, None)
    }

    /// 节点编辑：把共享内容修改与实例移动路由到各自的权威记录。
    ///
    /// Issue #1060：
    /// - 只移动 → `move_node_instance(expected_instance_revision)`，不加载整图、
    ///   不跑 `validate_graph`、不写库索引；
    /// - 改标题/内容/样式/portal/anchors → `update_node_definition(expected_definition_revision)`，
    ///   只写素材本体，实例 revision 不动；
    /// - 混合编辑 → 两边分别校验各自的 expected revision，同一事务内提交；
    /// - 只有 portal 目的地或 anchor ID 集合变化才做结构校验与索引失效。
    pub fn update_starmap_node_with_revisions(
        &self,
        starmap_id: &str,
        node_id: &str,
        patch: crate::starmap::types::StarMapNodePatch,
        expected_definition_revision: Option<u64>,
        expected_instance_revision: Option<u64>,
    ) -> Result<crate::starmap::types::StarMapNode> {
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        {
            let store = stores
                .entry(starmap_id.to_string())
                .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
            // 只加载当前对象；普通内容/位置编辑不扫描整图。
            store.ensure_object_loaded(node_id)?;
        }

        let definition_patch = crate::starmap::types::NodeDefinitionPatch::from_command(&patch);
        let instance_patch = crate::starmap::types::NodeInstancePatch::from_command(&patch);
        if definition_patch.is_empty() && instance_patch.is_empty() {
            let store = Self::get_store_or_err(&stores, starmap_id)?;
            return store.get_node(node_id).cloned().ok_or_else(|| {
                crate::error::Error::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "Node not found",
                ))
            });
        }

        let needs_structural_check = {
            let store = Self::get_store_or_err(&stores, starmap_id)?;
            let node = store.get_node(node_id).ok_or_else(|| {
                crate::error::Error::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "Node not found",
                ))
            })?;
            node_patch_changes_structure(node, &patch)
        };

        // Portal/Anchor 身份变更才加载完整图、检查外部路径依赖并跑结构校验。
        let needs_index_invalidation = if needs_structural_check {
            {
                let store = Self::get_store_mut_or_err(&mut stores, starmap_id)?;
                self.ensure_starmap_loaded(store)?;
            }
            let candidate = {
                let store = Self::get_store_or_err(&stores, starmap_id)?;
                let mut g = store.to_starmap_graph();
                apply_node_patch_to_graph(&mut g, node_id, &patch)?;
                g
            };
            let (old_node, new_node) = {
                let store = Self::get_store_or_err(&stores, starmap_id)?;
                let old_node = store.get_node(node_id).cloned().ok_or_else(|| {
                    crate::error::Error::Io(std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        "Node not found",
                    ))
                })?;
                let new_node = candidate
                    .nodes
                    .iter()
                    .find(|n| n.id == node_id)
                    .cloned()
                    .ok_or_else(|| {
                        crate::error::Error::Io(std::io::Error::new(
                            std::io::ErrorKind::NotFound,
                            "Node not found",
                        ))
                    })?;
                (old_node, new_node)
            };
            self.check_external_dependencies_for_node_update(
                &stores, starmap_id, node_id, &old_node, &new_node,
            )?;
            validation::validate_graph(
                &self.build_resolver_context_from_stores(&stores, &candidate),
                &candidate,
            )?;
            true
        } else {
            false
        };

        // 混合编辑：两个 expected revision 都在写盘前核对（定义读本体文件，
        // 实例以磁盘持久 revision 为准），任何一项不匹配都不会留下半提交。
        {
            let store = Self::get_store_mut_or_err(&mut stores, starmap_id)?;
            store.check_node_write_revisions(
                node_id,
                expected_definition_revision,
                expected_instance_revision,
            )?;
        }

        let mut result = {
            let store = Self::get_store_mut_or_err(&mut stores, starmap_id)?;
            if definition_patch.is_empty() {
                store.current_node_view(node_id)?
            } else {
                store.update_node_definition(
                    node_id,
                    &definition_patch,
                    expected_definition_revision,
                )?
            }
        };

        if !instance_patch.is_empty() {
            {
                let store = Self::get_store_mut_or_err(&mut stores, starmap_id)?;
                result = store.update_node_instance(
                    node_id,
                    &instance_patch,
                    expected_instance_revision,
                )?;
                store.enqueue_save(SaveQueueEntry::Node);
                store.enqueue_save(SaveQueueEntry::GraphMeta);
            }
        }

        // 共享内容只写素材本体；已加载画布更新内存视图，画布文件只保存实例。
        if !definition_patch.is_empty() {
            let asset_id = result.asset_id.clone();
            let definition =
                crate::starmap::library::load_node_definition(&self.app_data_root, &asset_id)?
                    .ok_or_else(|| {
                        crate::error::Error::Other(format!(
                            "shared node definition missing after update: {asset_id}"
                        ))
                    })?;
            for loaded_store in stores.values_mut() {
                loaded_store.apply_shared_node_definition(&definition);
            }
        }

        // Portal/Anchor 变更会改变路径解析结果，失效持久化索引。
        if needs_index_invalidation {
            self.invalidate_path_dependency_index();
        }

        Ok(result)
    }

    pub fn delete_starmap_node(
        &self,
        starmap_id: &str,
        node_id: &str,
    ) -> Result<crate::starmap::store::DeletedStarmapObjects> {
        self.delete_starmap_object(
            starmap_id,
            crate::starmap::store::CascadeOrigin::Node(node_id.to_string()),
        )
    }

    pub fn add_starmap_edge(
        &self,
        starmap_id: &str,
        edge: crate::starmap::types::StarMapEdge,
    ) -> Result<crate::starmap::types::StarMapEdge> {
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        {
            let store = stores
                .entry(starmap_id.to_string())
                .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
            self.ensure_starmap_loaded(store)?;
        }

        let candidate = {
            let store = Self::get_store_or_err(&stores, starmap_id)?;
            let mut g = store.to_starmap_graph();
            g.edges.push(edge.clone());
            g
        };
        validation::validate_graph(
            &self.build_resolver_context_from_stores(&stores, &candidate),
            &candidate,
        )?;

        // 两阶段索引更新（问题2）：先 prepare from/to 的事实（可失败，不修改
        // 任何状态）。成功后才写 Store；写 Store 后 replace（不可失败）。
        // prepare 失败时 Store 和索引都不变，不会分叉。
        let context = self.build_resolver_context(&stores);
        use crate::starmap::graph::resolve::extract_path_dependency_facts;
        use crate::starmap::store::relation_index::CrossCanvasRefSourceKind;
        let from_facts = extract_path_dependency_facts(&context, &edge.from)?;
        let to_facts = extract_path_dependency_facts(&context, &edge.to)?;

        let store = Self::get_store_mut_or_err(&mut stores, starmap_id)?;
        let result = store.add_edge(edge)?;
        store.enqueue_save(SaveQueueEntry::Edge);
        store.enqueue_save(SaveQueueEntry::GraphMeta);

        // replace（不可失败）：用预计算的事实一次性替换该来源的全部索引 entry。
        self.replace_source_facts_in_path_dependency_index(
            starmap_id,
            CrossCanvasRefSourceKind::EdgeFrom,
            &result.id,
            &result.from,
            &result.label,
            from_facts,
        );
        self.replace_source_facts_in_path_dependency_index(
            starmap_id,
            CrossCanvasRefSourceKind::EdgeTo,
            &result.id,
            &result.to,
            &result.label,
            to_facts,
        );

        Ok(result)
    }

    pub fn update_starmap_edge(
        &self,
        starmap_id: &str,
        edge_id: &str,
        patch: crate::starmap::types::StarMapEdgePatch,
    ) -> Result<crate::starmap::types::StarMapEdge> {
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        {
            let store = stores
                .entry(starmap_id.to_string())
                .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
            self.ensure_starmap_loaded(store)?;
            store.ensure_edge_loaded(edge_id)?;
        }

        let candidate = {
            let store = Self::get_store_or_err(&stores, starmap_id)?;
            let mut g = store.to_starmap_graph();
            apply_edge_patch_to_graph(&mut g, edge_id, &patch)?;
            g
        };
        validation::validate_graph(
            &self.build_resolver_context_from_stores(&stores, &candidate),
            &candidate,
        )?;

        // 两阶段索引更新（问题2）：先 prepare from/to 的事实（可失败，不修改状态）。
        // 用 candidate 中 patch 应用后的 edge 路径，与写 Store 后 result 的路径一致。
        let context = self.build_resolver_context(&stores);
        use crate::starmap::graph::resolve::extract_path_dependency_facts;
        use crate::starmap::store::relation_index::CrossCanvasRefSourceKind;
        let updated_edge = candidate
            .edges
            .iter()
            .find(|e| e.id == edge_id)
            .ok_or_else(|| {
                crate::error::Error::Other(format!(
                    "internal error: updated edge not found in candidate: {}",
                    edge_id
                ))
            })?;
        let from_facts = extract_path_dependency_facts(&context, &updated_edge.from)?;
        let to_facts = extract_path_dependency_facts(&context, &updated_edge.to)?;

        let store = Self::get_store_mut_or_err(&mut stores, starmap_id)?;
        let result = store.update_edge(edge_id, &patch)?;
        store.enqueue_save(SaveQueueEntry::Edge);
        store.enqueue_save(SaveQueueEntry::GraphMeta);

        // replace（不可失败）：用预计算的事实一次性替换索引 entry。
        self.replace_source_facts_in_path_dependency_index(
            starmap_id,
            CrossCanvasRefSourceKind::EdgeFrom,
            &result.id,
            &result.from,
            &result.label,
            from_facts,
        );
        self.replace_source_facts_in_path_dependency_index(
            starmap_id,
            CrossCanvasRefSourceKind::EdgeTo,
            &result.id,
            &result.to,
            &result.label,
            to_facts,
        );

        Ok(result)
    }

    pub fn delete_starmap_edge(&self, starmap_id: &str, edge_id: &str) -> Result<()> {
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let store = stores
            .entry(starmap_id.to_string())
            .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
        self.ensure_starmap_loaded(store)?;
        store.ensure_edge_loaded(edge_id)?;
        store.delete_edge(edge_id)?;
        store.enqueue_save(SaveQueueEntry::DeleteEdge);
        store.enqueue_save(SaveQueueEntry::GraphMeta);

        // 增量更新持久化路径依赖索引：移除被删 Edge 的 from/to 两端依赖事实。
        use crate::starmap::store::relation_index::CrossCanvasRefSourceKind;
        self.remove_source_from_path_dependency_index(
            starmap_id,
            &CrossCanvasRefSourceKind::EdgeFrom,
            edge_id,
        );
        self.remove_source_from_path_dependency_index(
            starmap_id,
            &CrossCanvasRefSourceKind::EdgeTo,
            edge_id,
        );

        Ok(())
    }

    pub fn add_starmap_embed(
        &self,
        starmap_id: &str,
        embed: crate::starmap::types::StarMapEmbed,
    ) -> Result<crate::starmap::types::StarMapEmbed> {
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        {
            let store = stores
                .entry(starmap_id.to_string())
                .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
            self.ensure_starmap_loaded(store)?;
        }

        let candidate = {
            let store = Self::get_store_or_err(&stores, starmap_id)?;
            let mut g = store.to_starmap_graph();
            g.embeds.push(embed.clone());
            g
        };
        validation::validate_graph(
            &self.build_resolver_context_from_stores(&stores, &candidate),
            &candidate,
        )?;

        // 两阶段索引更新（问题2）：先 prepare host_path 的事实（可失败，不修改状态）。
        let context = self.build_resolver_context(&stores);
        use crate::starmap::graph::resolve::extract_path_dependency_facts;
        use crate::starmap::store::relation_index::CrossCanvasRefSourceKind;
        let host_path_facts = extract_path_dependency_facts(&context, &embed.host_path)?;

        let store = Self::get_store_mut_or_err(&mut stores, starmap_id)?;
        let result = store.add_embed(embed)?;
        store.enqueue_save(SaveQueueEntry::Embed);
        store.enqueue_save(SaveQueueEntry::GraphMeta);

        // replace（不可失败）：用预计算的事实更新索引。
        self.replace_source_facts_in_path_dependency_index(
            starmap_id,
            CrossCanvasRefSourceKind::EmbedHostPath,
            &result.instance_id,
            &result.host_path,
            &result.label,
            host_path_facts,
        );

        Ok(result)
    }

    /// 将一个已存在的星图嵌入宿主星图，并把它从一级星图列表移出。
    ///
    /// Embed 与根身份更新都由同一 Workspace 写锁保护；同一星图仍可被多处
    /// Embed 指向，只有第一次嵌入会改变根身份。
    pub fn embed_existing_root_starmap(
        &self,
        host_starmap_id: &str,
        child_starmap_id: &str,
        position: crate::starmap::types::StarMapPoint,
    ) -> Result<crate::starmap::types::StarMapEmbed> {
        if host_starmap_id == child_starmap_id {
            return Err(crate::error::Error::Other(
                "cannot embed a starmap into itself".to_string(),
            ));
        }
        let child = crate::starmap::get_starmap(&self.app_data_root, child_starmap_id)?;
        // 首页拖放没有画布坐标：跳过宿主节点与现有 Embed 占用的坐标。
        let position = if position.x == 0.0 && position.y == 0.0 {
            let host = self.get_starmap_graph(host_starmap_id)?;
            first_free_embed_position(&host)
        } else {
            position
        };
        let now = crate::starmap::now_epoch();
        let embed = crate::starmap::types::StarMapEmbed {
            instance_id: crate::storage::journal::starmap_child_embed::new_embed_instance_id(),
            target_starmap_id: child.starmap_id.clone(),
            label: Some(child.title),
            position,
            host_path: crate::starmap::types::StarMapTargetPath {
                starmap_id: host_starmap_id.to_string(),
                segments: Vec::new(),
                target: crate::starmap::semantic::StarMapTargetDetail::Starmap,
            },
            provenance: crate::starmap::semantic::StarMapProvenance::default(),
            created_at: now,
            updated_at: now,
        };

        let created = self.add_starmap_embed(host_starmap_id, embed)?;
        if let Err(error) =
            crate::starmap::set_starmap_root(&self.app_data_root, child_starmap_id, false)
        {
            // 根身份写失败时回滚刚写入的 Embed，避免出现“没有根入口但已嵌入”。
            let _ = self.delete_starmap_embed(host_starmap_id, &created.instance_id);
            let _ = self.flush_starmap_store(host_starmap_id);
            return Err(error);
        }
        Ok(created)
    }

    pub fn update_starmap_embed(
        &self,
        starmap_id: &str,
        instance_id: &str,
        patch: crate::starmap::types::StarMapEmbedPatch,
    ) -> Result<crate::starmap::types::StarMapEmbed> {
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        {
            let store = stores
                .entry(starmap_id.to_string())
                .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
            self.ensure_starmap_loaded(store)?;
            store.ensure_embed_loaded(instance_id)?;
        }

        let candidate = {
            let store = Self::get_store_or_err(&stores, starmap_id)?;
            let mut g = store.to_starmap_graph();
            apply_embed_patch_to_graph(&mut g, instance_id, &patch)?;
            g
        };
        validation::validate_graph(
            &self.build_resolver_context_from_stores(&stores, &candidate),
            &candidate,
        )?;

        // 两阶段索引更新（问题2）：先 prepare host_path 的事实（可失败，不修改状态）。
        // 用 candidate 中 patch 应用后的 embed host_path。
        let context = self.build_resolver_context(&stores);
        use crate::starmap::graph::resolve::extract_path_dependency_facts;
        use crate::starmap::store::relation_index::CrossCanvasRefSourceKind;
        let updated_embed = candidate
            .embeds
            .iter()
            .find(|e| e.instance_id == instance_id)
            .ok_or_else(|| {
                crate::error::Error::Other(format!(
                    "internal error: updated embed not found in candidate: {}",
                    instance_id
                ))
            })?;
        let host_path_facts = extract_path_dependency_facts(&context, &updated_embed.host_path)?;

        let store = Self::get_store_mut_or_err(&mut stores, starmap_id)?;
        let result = store.update_embed(instance_id, &patch)?;
        store.enqueue_save(SaveQueueEntry::Embed);
        store.enqueue_save(SaveQueueEntry::GraphMeta);

        // replace（不可失败）：用预计算的事实更新索引。
        self.replace_source_facts_in_path_dependency_index(
            starmap_id,
            CrossCanvasRefSourceKind::EmbedHostPath,
            &result.instance_id,
            &result.host_path,
            &result.label,
            host_path_facts,
        );

        Ok(result)
    }

    pub fn delete_starmap_embed(
        &self,
        starmap_id: &str,
        instance_id: &str,
    ) -> Result<crate::starmap::store::DeletedStarmapObjects> {
        self.delete_starmap_object(
            starmap_id,
            crate::starmap::store::CascadeOrigin::Embed(instance_id.to_string()),
        )
    }

    /// 删除前预览会真正删除的对象集合（含传递级联与链接墓碑）。
    ///
    /// 调用方在删除前用它登记回滚路径与变更事实：链接墓碑在 store 删除时
    /// 立即写 annotations 仓库，因此必须在执行前拿到链接路径并登记。
    pub fn preview_starmap_deletion(
        &self,
        starmap_id: &str,
        origin: crate::starmap::store::CascadeOrigin,
    ) -> Result<crate::starmap::store::DeletedStarmapObjects> {
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        {
            let store = stores
                .entry(starmap_id.to_string())
                .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
            self.ensure_starmap_loaded(store)?;
            match &origin {
                crate::starmap::store::CascadeOrigin::Node(node_id) => {
                    store.ensure_object_loaded(node_id)?;
                }
                crate::starmap::store::CascadeOrigin::Embed(instance_id) => {
                    store.ensure_embed_loaded(instance_id)?;
                }
            }
        }
        let store = Self::get_store_or_err(&stores, starmap_id)?;
        let cascade = store.cascade_closure_plan(&origin);
        Ok(crate::starmap::store::DeletedStarmapObjects::from_cascade(
            &origin, &cascade,
        ))
    }

    /// 统一删除流程：先得到完整删除集合，再做一次依赖检查，最后执行同一份删除计划。
    ///
    /// `delete_starmap_node` 和 `delete_starmap_embed` 共享这套规划/检查/执行逻辑，
    /// 避免一种删除安全、另一种还会留下孤儿路径。
    ///
    /// 流程：
    /// 1. 完整加载 store，确保级联计算看到全部对象。
    /// 2. 用 `cascade_closure_plan` 计算传递级联闭包（含被删 Embed 引起的下一层级联）。
    /// 3. 跨图引用检查：对每个被删 Node 查询 NodeTarget/AnchorTarget/PortalTraversal，
    ///    对每个被删 Embed 查询 EmbedTraversal。只拦截外部跨图依赖
    ///    （`owner_starmap_id != starmap_id`），本图自引用由本地级联处理。
    /// 4. candidate 模拟删除（含传递级联）+ `validate_graph`。
    /// 5. 执行 store 删除（内部复用同一 `cascade_closure_plan`）。
    fn delete_starmap_object(
        &self,
        starmap_id: &str,
        origin: crate::starmap::store::CascadeOrigin,
    ) -> Result<crate::starmap::store::DeletedStarmapObjects> {
        use crate::starmap::store::CascadeOrigin;

        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        {
            let store = stores
                .entry(starmap_id.to_string())
                .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
            // 级联删除需要完整加载，否则会漏掉跨对象的引用关系。
            self.ensure_starmap_loaded(store)?;
            match &origin {
                CascadeOrigin::Node(node_id) => store.ensure_object_loaded(node_id)?,
                CascadeOrigin::Embed(instance_id) => store.ensure_embed_loaded(instance_id)?,
            }
        }

        // 统一级联闭包规划：循环扩展被删 Embed 的下一层级联，直到不动点。
        let cascade = {
            let store = Self::get_store_or_err(&stores, starmap_id)?;
            store.cascade_closure_plan(&origin)
        };

        // 跨图引用检查：对所有被删对象（Node + 级联删除的 Embed）检查外部依赖。
        // 旧实现只检查被点中的对象本身，不检查级联删除的其他对象——
        // 比如删 node n 级联删 embed e，但不查 e 的 EmbedTraversal，导致外部路径被破坏。
        self.check_cross_canvas_references_for_delete(&stores, starmap_id, &origin, &cascade)?;

        // 先在 candidate graph 上模拟删除（含传递级联），跑 validate_graph，再真正改 Store。
        let candidate = {
            let store = Self::get_store_or_err(&stores, starmap_id)?;
            let mut g = store.to_starmap_graph();
            apply_deletion_to_graph(&mut g, &origin, &cascade);
            g
        };
        validation::validate_graph(
            &self.build_resolver_context_from_stores(&stores, &candidate),
            &candidate,
        )?;

        // 执行删除。store.delete_node/delete_embed 内部复用同一 cascade_closure_plan，
        // 保证与 candidate 模拟产生相同的最终对象集合；返回真正删除的对象
        // 集合（含级联 edge/embed 与已写 tombstone 的链接），供调用方登记
        // 同一份变更事实与写事务。
        let store = Self::get_store_mut_or_err(&mut stores, starmap_id)?;
        let deleted = match &origin {
            CascadeOrigin::Node(node_id) => {
                let deleted = store.delete_node(node_id)?;
                store.enqueue_save(SaveQueueEntry::DeleteNode);
                deleted
            }
            CascadeOrigin::Embed(instance_id) => store.delete_embed(instance_id)?,
        };
        store.enqueue_save(SaveQueueEntry::DeleteEmbed);
        store.enqueue_save(SaveQueueEntry::DeleteEdge);
        // 级联删除的链接已在 store.delete_node/delete_embed 内直接写
        // annotations tombstone；没有包内链接文件需要进入删除队列。
        store.enqueue_save(SaveQueueEntry::GraphMeta);

        // 删除画布引用只移除实例归属，素材本体与其他画布的引用保持不变。
        if let CascadeOrigin::Node(node_id) = &origin {
            crate::starmap::library::remove_instance_record(
                &self.app_data_root,
                starmap_id,
                node_id,
            )?;
        }

        // 增量更新持久化路径依赖索引：移除所有被删来源的依赖事实。
        // 避免下次查询时从零扫描全库重建索引。
        use crate::starmap::store::relation_index::CrossCanvasRefSourceKind;
        for eid in &cascade.edge_ids {
            self.remove_source_from_path_dependency_index(
                starmap_id,
                &CrossCanvasRefSourceKind::EdgeFrom,
                eid,
            );
            self.remove_source_from_path_dependency_index(
                starmap_id,
                &CrossCanvasRefSourceKind::EdgeTo,
                eid,
            );
        }
        // 被删 Embed：origin embed + 级联删除的 embed_ids
        if let CascadeOrigin::Embed(instance_id) = &origin {
            self.remove_source_from_path_dependency_index(
                starmap_id,
                &CrossCanvasRefSourceKind::EmbedHostPath,
                instance_id,
            );
        }
        for iid in &cascade.embed_ids {
            self.remove_source_from_path_dependency_index(
                starmap_id,
                &CrossCanvasRefSourceKind::EmbedHostPath,
                iid,
            );
        }
        for lid in &cascade.link_ids {
            self.remove_source_from_path_dependency_index(
                starmap_id,
                &CrossCanvasRefSourceKind::LinkSource,
                lid,
            );
            self.remove_source_from_path_dependency_index(
                starmap_id,
                &CrossCanvasRefSourceKind::LinkTarget,
                lid,
            );
        }
        Ok(deleted)
    }

    pub fn add_starmap_link(
        &self,
        starmap_id: &str,
        link: crate::starmap::types::StarMapLink,
    ) -> Result<crate::starmap::types::StarMapLink> {
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        {
            let store = stores
                .entry(starmap_id.to_string())
                .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
            self.ensure_starmap_loaded(store)?;
        }

        let candidate = {
            let store = Self::get_store_or_err(&stores, starmap_id)?;
            let mut g = store.to_starmap_graph();
            g.links.push(link.clone());
            g
        };
        validation::validate_graph(
            &self.build_resolver_context_from_stores(&stores, &candidate),
            &candidate,
        )?;

        // 两阶段索引更新（问题2）：先 prepare source/target 的事实（可失败，不修改状态）。
        let context = self.build_resolver_context(&stores);
        use crate::starmap::graph::resolve::extract_path_dependency_facts;
        use crate::starmap::store::relation_index::CrossCanvasRefSourceKind;
        let source_facts = extract_path_dependency_facts(&context, &link.source)?;
        let target_facts = extract_path_dependency_facts(&context, &link.target)?;

        let store = Self::get_store_mut_or_err(&mut stores, starmap_id)?;
        // 链接直接写入 annotations 仓库（唯一持久化所有者），只把派生的
        // GraphMeta 缓存标记为待写。
        let result = store.add_link(link)?;
        store.enqueue_save(SaveQueueEntry::GraphMeta);

        // replace（不可失败）：用预计算的事实更新索引。
        self.replace_source_facts_in_path_dependency_index(
            starmap_id,
            CrossCanvasRefSourceKind::LinkSource,
            &result.link_id,
            &result.source,
            &result.label,
            source_facts,
        );
        self.replace_source_facts_in_path_dependency_index(
            starmap_id,
            CrossCanvasRefSourceKind::LinkTarget,
            &result.link_id,
            &result.target,
            &result.label,
            target_facts,
        );

        Ok(result)
    }

    pub fn update_starmap_link(
        &self,
        starmap_id: &str,
        link_id: &str,
        patch: crate::starmap::types::StarMapLinkPatch,
    ) -> Result<crate::starmap::types::StarMapLink> {
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        {
            let store = stores
                .entry(starmap_id.to_string())
                .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
            self.ensure_starmap_loaded(store)?;
            store.ensure_link_loaded(link_id)?;
        }

        let candidate = {
            let store = Self::get_store_or_err(&stores, starmap_id)?;
            let mut g = store.to_starmap_graph();
            apply_link_patch_to_graph(&mut g, link_id, &patch)?;
            g
        };
        validation::validate_graph(
            &self.build_resolver_context_from_stores(&stores, &candidate),
            &candidate,
        )?;

        // 两阶段索引更新（问题2）：先 prepare source/target 的事实（可失败，不修改状态）。
        // 用 candidate 中 patch 应用后的 link 路径。
        let context = self.build_resolver_context(&stores);
        use crate::starmap::graph::resolve::extract_path_dependency_facts;
        use crate::starmap::store::relation_index::CrossCanvasRefSourceKind;
        let updated_link = candidate
            .links
            .iter()
            .find(|l| l.link_id == link_id)
            .ok_or_else(|| {
                crate::error::Error::Other(format!(
                    "internal error: updated link not found in candidate: {}",
                    link_id
                ))
            })?;
        let source_facts = extract_path_dependency_facts(&context, &updated_link.source)?;
        let target_facts = extract_path_dependency_facts(&context, &updated_link.target)?;

        let store = Self::get_store_mut_or_err(&mut stores, starmap_id)?;
        // 链接直接写入 annotations 仓库，只把派生的 GraphMeta 缓存标记为待写。
        let result = store.update_link(link_id, &patch)?;
        store.enqueue_save(SaveQueueEntry::GraphMeta);

        // replace（不可失败）：用预计算的事实更新索引。
        self.replace_source_facts_in_path_dependency_index(
            starmap_id,
            CrossCanvasRefSourceKind::LinkSource,
            &result.link_id,
            &result.source,
            &result.label,
            source_facts,
        );
        self.replace_source_facts_in_path_dependency_index(
            starmap_id,
            CrossCanvasRefSourceKind::LinkTarget,
            &result.link_id,
            &result.target,
            &result.label,
            target_facts,
        );

        Ok(result)
    }

    pub fn delete_starmap_link(&self, starmap_id: &str, link_id: &str) -> Result<()> {
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let store = stores
            .entry(starmap_id.to_string())
            .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
        self.ensure_starmap_loaded(store)?;
        store.ensure_link_loaded(link_id)?;
        // delete_link 已写 annotations tombstone；没有包内链接文件需要删除。
        store.delete_link(link_id)?;
        store.enqueue_save(SaveQueueEntry::GraphMeta);

        // 增量更新持久化路径依赖索引：移除被删 Link 的 source/target 两端依赖事实。
        use crate::starmap::store::relation_index::CrossCanvasRefSourceKind;
        self.remove_source_from_path_dependency_index(
            starmap_id,
            &CrossCanvasRefSourceKind::LinkSource,
            link_id,
        );
        self.remove_source_from_path_dependency_index(
            starmap_id,
            &CrossCanvasRefSourceKind::LinkTarget,
            link_id,
        );

        Ok(())
    }

    pub fn list_starmap_links(
        &self,
        starmap_id: &str,
    ) -> Result<crate::starmap::store::ListWithDiagnostics<crate::starmap::types::StarMapLink>>
    {
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let store = stores
            .entry(starmap_id.to_string())
            .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
        self.ensure_starmap_loaded(store)?;
        store.list_links_with_diagnostics()
    }

    pub fn get_starmap_phased_snapshot(
        &self,
        starmap_id: &str,
        request: &crate::starmap::store::PhasedSnapshotRequest,
    ) -> Result<crate::starmap::store::StarMapPhasedSnapshot> {
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let store = stores
            .entry(starmap_id.to_string())
            .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
        // 分阶段快照不走全量加载，但链接投影仍须按仓库版本刷新，
        // 避免返回旧链接/已删除端点。
        if store.refresh_link_projection()? {
            self.invalidate_path_dependency_index();
        }
        store.get_phased_snapshot(request)
    }

    /// 确认星图删除 tombstone 已被同步方持久化，清理 `deleted_at_revision <=
    /// acknowledged_revision` 的 tombstone。清理结果在下次 flush 时写回磁盘。
    pub fn ack_starmap_deletions(
        &self,
        starmap_id: &str,
        acknowledged_revision: u64,
    ) -> Result<()> {
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let store = stores
            .entry(starmap_id.to_string())
            .or_insert_with(|| StarMapStore::new(&self.app_data_root, starmap_id));
        store.acknowledge_deletions(acknowledged_revision)
    }

    /// 原子组合操作：创建子星图并嵌入父图（crash-safe）。
    ///
    /// 使用 journal 事务确保 crash-safe：
    /// 1. 先生成确定的 child_starmap_id
    /// 2. 写 pending journal（原子写盘）
    /// 3. 用确定 ID 创建 child meta/index
    /// 4. 在 host Store 写 Embed
    /// 5. flush host Store，确认 Embed 已落盘
    ///
    /// **不** complete/cleanup journal——把 tx_id 返回给调用方，
    /// 由调用方在 `record_workspace_change_set_history` 成功后
    /// 调 `ack_child_embed_history` 推进 journal 到 Completed 并清理。
    ///
    /// 返回 `(StarMapMeta, StarMapEmbed, WorkspaceChangeSet, tx_id)`，
    /// WorkspaceChangeSet 包含 child meta 路径、starmap index 路径、host Embed/graph meta 路径。
    pub fn create_starmap_child_embed(
        &self,
        host_starmap_id: &str,
        title: &str,
        position: crate::starmap::types::StarMapPoint,
    ) -> Result<(
        crate::starmap::StarMapMeta,
        crate::starmap::types::StarMapEmbed,
        crate::storage::workspace_git::WorkspaceChangeSet,
        String,
    )> {
        let child_starmap_id = format!("sm_{}", uuid::Uuid::new_v4());
        let embed_instance_id =
            crate::storage::journal::starmap_child_embed::new_embed_instance_id();
        let journal_tx_id = crate::storage::journal::starmap_child_embed::new_journal_token();
        self.create_starmap_child_embed_with_id(
            host_starmap_id,
            &child_starmap_id,
            &embed_instance_id,
            &journal_tx_id,
            title,
            position,
        )
    }

    /// 独立 facade 入口使用子嵌入 journal 恢复，不依赖 API 的来源事务。
    pub fn create_starmap_child_embed_with_id(
        &self,
        host_starmap_id: &str,
        child_starmap_id: &str,
        embed_instance_id: &str,
        journal_tx_id: &str,
        title: &str,
        position: crate::starmap::types::StarMapPoint,
    ) -> Result<(
        crate::starmap::StarMapMeta,
        crate::starmap::types::StarMapEmbed,
        crate::storage::workspace_git::WorkspaceChangeSet,
        String,
    )> {
        // Step 2: 写 pending journal（原子写盘）
        let mut tx = crate::storage::journal::StarMapChildEmbedTransaction::new_with_ids(
            host_starmap_id,
            child_starmap_id,
            journal_tx_id,
            embed_instance_id,
            title,
            position.clone(),
            &self.app_data_root,
        );
        tx.prepare()?;

        let (child_meta, created_embed) = self.stage_starmap_child_embed(
            host_starmap_id,
            child_starmap_id,
            embed_instance_id,
            None,
            title,
            position,
            || tx.mark_child_created(),
        )?;
        let change_set = Self::child_embed_change_set(
            &child_meta.starmap_id,
            self.flush_starmap_store(host_starmap_id)?,
        );
        tx.mark_embed_added_with_changes(change_set.clone())?;
        Ok((
            child_meta,
            created_embed,
            change_set,
            tx.tx_id().to_string(),
        ))
    }

    /// 创建子图并暂存宿主 Embed。调用方负责提供恢复边界，并在提交前 flush 宿主。
    pub(crate) fn stage_starmap_child_embed(
        &self,
        host_starmap_id: &str,
        child_starmap_id: &str,
        embed_instance_id: &str,
        library_entry_id: Option<&str>,
        title: &str,
        position: crate::starmap::types::StarMapPoint,
        on_child_created: impl FnOnce() -> Result<()>,
    ) -> Result<(
        crate::starmap::StarMapMeta,
        crate::starmap::types::StarMapEmbed,
    )> {
        let child_meta = crate::starmap::create_nested_starmap_with_asset_entry(
            &self.app_data_root,
            child_starmap_id,
            title,
            "",
            None,
            library_entry_id,
        )?;
        on_child_created()?;

        let now = crate::starmap::now_epoch();
        let embed = crate::starmap::types::StarMapEmbed {
            instance_id: embed_instance_id.to_string(),
            target_starmap_id: child_meta.starmap_id.clone(),
            label: Some(title.to_string()),
            position,
            host_path: crate::starmap::types::StarMapTargetPath {
                starmap_id: host_starmap_id.to_string(),
                segments: Vec::new(),
                target: crate::starmap::semantic::StarMapTargetDetail::Starmap,
            },
            provenance: crate::starmap::semantic::StarMapProvenance::default(),
            created_at: now,
            updated_at: now,
        };

        let created_embed = self.add_starmap_embed(host_starmap_id, embed)?;
        Ok((child_meta, created_embed))
    }

    pub(crate) fn child_embed_change_set(
        child_starmap_id: &str,
        host_changed_paths: Vec<std::path::PathBuf>,
    ) -> crate::storage::workspace_git::WorkspaceChangeSet {
        use std::path::PathBuf;

        host_changed_paths.into_iter().fold(
            crate::storage::workspace_git::WorkspaceChangeSet::new()
                .add_upsert(PathBuf::from(format!(
                    "starmaps/{child_starmap_id}.meta.json"
                )))
                .add_upsert(PathBuf::from("starmaps/index.json")),
            |changes, path| changes.add_upsert(path),
        )
    }

    pub fn find_starmap_references(
        &self,
        target_starmap_id: &str,
    ) -> Result<Vec<crate::starmap::StarMapReference>> {
        crate::starmap::find_starmap_references(&self.app_data_root, target_starmap_id)
    }

    /// 创建跨画布边并真正写入宿主图 Store（事务操作）。
    ///
    /// 同一次写操作内完成：
    /// 1. 解析两端 `StarMapEndpointSelection`（route + target），确认对象存在。
    /// 2. 调用 [`plan_cross_canvas_edge`] 求共同宿主图、`edge_id`、`from`/`to` 路径。
    /// 3. 构造完整 `StarMapEdge`（含 `kind`、`label`、`payload`、时间戳）。
    /// 4. 在 candidate graph 上模拟添加并跑 `validate_graph`。
    /// 5. 调用既有 `store.add_edge` 写入宿主图 Store，进入 Edge + GraphMeta 保存链。
    ///
    /// 返回 [`CreateCrossCanvasEdgeResult`]（`owner_starmap_id` + 完整 `edge`），
    /// 供平台端后续修改/删除原始边。**不**让 UI 自己拿规划结果再分两步拼装写入。
    ///
    /// [`plan_cross_canvas_edge`]: crate::starmap::connections::plan_cross_canvas_edge
    pub fn create_cross_canvas_edge(
        &self,
        from: crate::starmap::connections::StarMapEndpointSelection,
        to: crate::starmap::connections::StarMapEndpointSelection,
        kind: crate::starmap::types::StarMapEdgeKind,
        label: Option<String>,
        payload: Option<serde_json::Value>,
    ) -> Result<CreateCrossCanvasEdgeResult> {
        self.create_cross_canvas_edge_inner(from, to, kind, label, payload, None)
    }

    /// 写入由调用方已规划好的跨画布边，不再重复 plan。
    pub fn create_cross_canvas_edge_planned(
        &self,
        from: crate::starmap::connections::StarMapEndpointSelection,
        to: crate::starmap::connections::StarMapEndpointSelection,
        kind: crate::starmap::types::StarMapEdgeKind,
        label: Option<String>,
        payload: Option<serde_json::Value>,
        planned: (
            String,
            crate::starmap::types::reference::StarMapTargetPath,
            crate::starmap::types::reference::StarMapTargetPath,
        ),
    ) -> Result<CreateCrossCanvasEdgeResult> {
        self.create_cross_canvas_edge_inner(from, to, kind, label, payload, Some(planned))
    }

    fn create_cross_canvas_edge_inner(
        &self,
        from: crate::starmap::connections::StarMapEndpointSelection,
        to: crate::starmap::connections::StarMapEndpointSelection,
        kind: crate::starmap::types::StarMapEdgeKind,
        label: Option<String>,
        payload: Option<serde_json::Value>,
        planned: Option<(
            String,
            crate::starmap::types::reference::StarMapTargetPath,
            crate::starmap::types::reference::StarMapTargetPath,
        )>,
    ) -> Result<CreateCrossCanvasEdgeResult> {
        let root_starmap_id = from.route.root_starmap_id.clone();
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());

        // 确保 root starmap 完全加载，plan 能看到尚未 flush 的 Embed/Portal 变更。
        {
            let store = stores
                .entry(root_starmap_id.clone())
                .or_insert_with(|| StarMapStore::new(&self.app_data_root, &root_starmap_id));
            self.ensure_starmap_loaded(store)?;
        }

        // 1. plan：调用方已经规划时直接复用，避免同一操作跨画布边 plan 两次。
        let (edge_id, from_path, to_path) = match planned {
            Some(planned) => planned,
            None => {
                let context = self.build_resolver_context(&stores);
                crate::starmap::connections::plan_cross_canvas_edge(&context, &from, &to).map_err(
                    |e| {
                        crate::error::Error::Other(format!(
                            "create_cross_canvas_edge: plan failed: {e:?}"
                        ))
                    },
                )?
            }
        };

        // plan 保证 from_path/to_path 的 starmap_id 都是宿主图 ID。
        let owner_starmap_id = from_path.starmap_id.clone();

        // 确保宿主图 Store 完全加载，以便 candidate 模拟和写入看到完整图数据。
        {
            let store = stores
                .entry(owner_starmap_id.clone())
                .or_insert_with(|| StarMapStore::new(&self.app_data_root, &owner_starmap_id));
            self.ensure_starmap_loaded(store)?;
        }

        // 2. 构造完整 StarMapEdge。
        let now = crate::starmap::now_epoch();
        let edge = crate::starmap::types::StarMapEdge {
            id: edge_id,
            from: from_path,
            to: to_path,
            kind,
            label,
            payload,
            created_at: now,
            updated_at: now,
        };

        // 3. candidate 模拟 + validate_graph。
        let candidate = {
            let store = Self::get_store_or_err(&stores, &owner_starmap_id)?;
            let mut g = store.to_starmap_graph();
            g.edges.push(edge.clone());
            g
        };
        validation::validate_graph(
            &self.build_resolver_context_from_stores(&stores, &candidate),
            &candidate,
        )?;

        // 两阶段索引更新（问题2）：先 prepare from/to 的事实（可失败，不修改状态）。
        let context = self.build_resolver_context(&stores);
        use crate::starmap::graph::resolve::extract_path_dependency_facts;
        use crate::starmap::store::relation_index::CrossCanvasRefSourceKind;
        let from_facts = extract_path_dependency_facts(&context, &edge.from)?;
        let to_facts = extract_path_dependency_facts(&context, &edge.to)?;

        // 4. 真正写入宿主图 Store，进入 Edge + GraphMeta 保存链。
        let store = Self::get_store_mut_or_err(&mut stores, &owner_starmap_id)?;
        let written_edge = store.add_edge(edge)?;
        store.enqueue_save(SaveQueueEntry::Edge);
        store.enqueue_save(SaveQueueEntry::GraphMeta);

        // replace（不可失败）：用预计算的事实更新索引。
        self.replace_source_facts_in_path_dependency_index(
            &owner_starmap_id,
            CrossCanvasRefSourceKind::EdgeFrom,
            &written_edge.id,
            &written_edge.from,
            &written_edge.label,
            from_facts,
        );
        self.replace_source_facts_in_path_dependency_index(
            &owner_starmap_id,
            CrossCanvasRefSourceKind::EdgeTo,
            &written_edge.id,
            &written_edge.to,
            &written_edge.label,
            to_facts,
        );

        Ok(CreateCrossCanvasEdgeResult {
            owner_starmap_id,
            edge: written_edge,
        })
    }

    // -----------------------------------------------------------------------
    // 跨图引用检查（删除保护）
    //
    // 统一检查函数走同一个 PathDependencyIndex 查询入口，对所有被删对象
    // （含级联删除的 Embed）做一次完整检查，不再各自遍历全图、手写匹配逻辑。
    // -----------------------------------------------------------------------

    /// 检查删除 Node 或 Embed 前是否存在跨图引用（含级联删除的对象）。
    ///
    /// 旧实现只检查被点中的对象本身：
    /// - `check_cross_canvas_references_for_node_delete` 只查被删节点的
    ///   NodeTarget/AnchorTarget/PortalTraversal，不查级联删除的 Embed。
    /// - `check_cross_canvas_references_for_embed_delete` 只查被删 Embed 本身。
    ///
    /// 本方法对完整删除集合做一次检查：
    /// - 对每个被删 Node 查询 NodeTarget/AnchorTarget/PortalTraversal
    /// - 对每个被删 Embed（含 origin Embed 和级联删除的 Embed）查询 EmbedTraversal
    ///
    /// 只拦截外部跨图依赖（`owner_starmap_id != starmap_id`）；
    /// 本图自引用（`owner_starmap_id == starmap_id`）由本地级联删除处理，跳过。
    /// 读取错误（磁盘 IO、schema 不兼容等）通过 `?` 向上传播，不吞成"无引用"。
    fn check_cross_canvas_references_for_delete(
        &self,
        stores: &std::collections::HashMap<String, StarMapStore>,
        starmap_id: &str,
        origin: &crate::starmap::store::CascadeOrigin,
        cascade: &crate::starmap::store::CascadeIds,
    ) -> Result<()> {
        use crate::starmap::graph::resolve::PathDependencyKind;

        // 包含本次入口和本地图级联删除的入口。冷缓存下不需要为不相关的
        // 节点或锚点读素材，但仍须检查全工作区的关系来源。
        let mut deleted_embed_ids = cascade
            .embed_ids
            .iter()
            .cloned()
            .collect::<std::collections::HashSet<_>>();
        if let crate::starmap::store::CascadeOrigin::Embed(instance_id) = origin {
            deleted_embed_ids.insert(instance_id.clone());
        }
        let index_guard = match origin {
            crate::starmap::store::CascadeOrigin::Node(_) => {
                self.get_or_init_path_dependency_index(stores)?
            }
            crate::starmap::store::CascadeOrigin::Embed(_) => self
                .path_dependency_index
                .lock()
                .unwrap_or_else(|e| e.into_inner()),
        };
        let partial;
        let dep_index = match (index_guard.as_ref(), origin) {
            (Some(index), _) => index,
            (None, crate::starmap::store::CascadeOrigin::Embed(_)) => {
                let context = self.build_resolver_context(stores);
                let idx = crate::starmap::load_index(&self.app_data_root)?;
                partial = crate::starmap::store::PathDependencyIndex::build_for_embed_deletion(
                    &context,
                    &idx.starmap_ids,
                    &deleted_embed_ids,
                )?;
                &partial
            }
            (None, crate::starmap::store::CascadeOrigin::Node(_)) => {
                return Err(crate::error::Error::Other(
                    "path dependency index initialization failed".to_string(),
                ));
            }
        };

        let mut refs = Vec::new();

        // 被删 Node：查询 NodeTarget/AnchorTarget/PortalTraversal。
        // 删除节点连带删除其所有锚点，且节点本身可能是 Portal 入口，
        // 因此同时检查三类外部依赖。
        if let crate::starmap::store::CascadeOrigin::Node(node_id) = origin {
            for kind in [
                PathDependencyKind::NodeTarget,
                PathDependencyKind::AnchorTarget,
                PathDependencyKind::PortalTraversal,
            ] {
                refs.extend(collect_external_refs(dep_index, starmap_id, &kind, node_id));
            }
        }

        // 入口 ID 在使用处还要核对所属画布，避免同 ID 的其他宿主误报。
        for embed_id in &deleted_embed_ids {
            refs.extend(collect_external_refs(
                dep_index,
                starmap_id,
                &PathDependencyKind::EmbedTraversal,
                embed_id,
            ));
        }

        if !refs.is_empty() {
            return Err(crate::error::Error::Other(format!(
                "Cannot delete {:?} in '{}': cross-canvas references exist: {:?}",
                origin,
                starmap_id,
                refs.iter()
                    .map(|r| format!(
                        "(owner={}, kind={:?}, source={}, path={:?})",
                        r.owner_starmap_id, r.source_kind, r.source_id, r.referenced_path
                    ))
                    .collect::<Vec<_>>()
            )));
        }

        Ok(())
    }

    /// 检查更新节点时是否破坏了外部图持有的路径依赖（修改1）。
    ///
    /// 只在 Portal 身份（destination）改变或 Anchor 被删除时检查：
    /// - Portal 删除/目标改变：查询所有穿越该 Portal 的外部路径（`PortalTraversal`）
    /// - Anchor 删除：查询所有终点落在该 anchor 的外部路径（`AnchorTarget`）
    ///
    /// title/position/style 等不影响目标身份的变更不触发检查。
    /// 存在依赖时返回具体宿主、引用类型、引用 ID，不允许先改再让外部路径悬空。
    fn check_external_dependencies_for_node_update(
        &self,
        stores: &std::collections::HashMap<String, StarMapStore>,
        starmap_id: &str,
        node_id: &str,
        old_node: &crate::starmap::types::StarMapNode,
        new_node: &crate::starmap::types::StarMapNode,
    ) -> Result<()> {
        use crate::starmap::graph::resolve::PathDependencyKind;

        // Portal 身份改变 = destination_starmap_id 或 destination_target 变化。
        // 新增 Portal（None→Some）不破坏既有外部路径，无需检查。
        let portal_changed = match (&old_node.portal, &new_node.portal) {
            (None, None) | (None, Some(_)) => false,
            (Some(_), None) => true,
            (Some(o), Some(n)) => {
                o.destination_starmap_id != n.destination_starmap_id
                    || o.destination_target != n.destination_target
            }
        };

        // 被删除的 anchor：旧有新无。anchor_id 改变即视为删除旧 anchor。
        let removed_anchor_ids: Vec<String> = old_node
            .anchors
            .iter()
            .filter(|a| {
                !new_node
                    .anchors
                    .iter()
                    .any(|na| na.anchor_id == a.anchor_id)
            })
            .map(|a| a.anchor_id.clone())
            .collect();

        if !portal_changed && removed_anchor_ids.is_empty() {
            return Ok(());
        }

        // 使用 WriterCore 持有的持久化路径依赖索引，不再每次从零扫描全库 build。
        let index_guard = self.get_or_init_path_dependency_index(stores)?;
        let dep_index = index_guard.as_ref().ok_or_else(|| {
            crate::error::Error::Other("path dependency index initialization failed".to_string())
        })?;

        let mut refs = Vec::new();
        if portal_changed {
            for dep in dep_index
                .query_dependents(starmap_id, &PathDependencyKind::PortalTraversal, node_id)
                .iter()
                .filter(|dep| dep.owner_starmap_id != starmap_id)
            {
                refs.push(format!(
                    "(owner={}, kind=PortalTraversal, source={}, path={:?})",
                    dep.owner_starmap_id, dep.source_id, dep.referenced_path
                ));
            }
        }
        for removed_anchor_id in &removed_anchor_ids {
            for dep in dep_index
                .query_dependents(starmap_id, &PathDependencyKind::AnchorTarget, node_id)
                .iter()
                .filter(|dep| dep.owner_starmap_id != starmap_id)
                .filter(|dep| dep.target_anchor_id.as_deref() == Some(removed_anchor_id.as_str()))
            {
                refs.push(format!(
                    "(owner={}, kind=AnchorTarget(anchor={}), source={}, path={:?})",
                    dep.owner_starmap_id, removed_anchor_id, dep.source_id, dep.referenced_path
                ));
            }
        }

        if !refs.is_empty() {
            return Err(crate::error::Error::Other(format!(
                "Cannot update node '{}': external dependencies would dangle: {:?}",
                node_id, refs
            )));
        }

        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 跨图引用检查 - 模块级辅助函数
// ---------------------------------------------------------------------------

/// 收集依赖指定对象的外部（非本图）路径引用。
///
/// 查询 `PathDependencyIndex` 并过滤掉宿主图等于 `starmap_id` 的本图自引用
/// （本图级联删除/validate_graph 已处理），只返回外部跨图依赖。
fn collect_external_refs(
    dep_index: &crate::starmap::store::relation_index::PathDependencyIndex,
    starmap_id: &str,
    kind: &crate::starmap::graph::resolve::PathDependencyKind,
    object_id: &str,
) -> Vec<crate::starmap::store::relation_index::AllCrossCanvasReferenceInfo> {
    use crate::starmap::store::relation_index::AllCrossCanvasReferenceInfo;

    dep_index
        .query_dependents(starmap_id, kind, object_id)
        .iter()
        .filter(|dep| dep.owner_starmap_id != starmap_id)
        .map(|dep| AllCrossCanvasReferenceInfo {
            owner_starmap_id: dep.owner_starmap_id.clone(),
            source_kind: dep.source_kind.clone(),
            source_id: dep.source_id.clone(),
            referenced_path: dep.referenced_path.clone(),
            label: dep.label.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node_at(id: &str, x: f64, y: f64) -> crate::starmap::types::StarMapNode {
        crate::starmap::types::StarMapNode {
            id: id.to_string(),
            asset_id: id.to_string(),
            title: id.to_string(),
            kind: crate::starmap::types::StarMapNodeKind::Character,
            payload: None,
            content: crate::starmap::semantic::StarMapNodeContent::Empty,
            anchors: Vec::new(),
            portal: None,
            position: crate::starmap::types::StarMapPoint { x, y },
            style: crate::starmap::types::StarMapNodeStyle::default(),
            provenance: crate::starmap::semantic::StarMapProvenance::default(),
            created_at: 0,
            updated_at: 0,
            definition_revision: 0,
        }
    }

    /// 首页网格 100 行 × 4 列全占满时，兜底坐标落在所有现有对象下方，
    /// 不再退回 (0,0) 与已有对象完全重合。
    #[test]
    fn full_home_grid_falls_back_below_lowest_object() {
        let mut graph = crate::starmap::types::StarMapGraph::default();
        for row in 0..100 {
            for column in 0..4 {
                graph.nodes.push(node_at(
                    &format!("n_{row}_{column}"),
                    f64::from(column) * 320.0,
                    f64::from(row) * 220.0,
                ));
            }
        }

        let position = first_free_embed_position(&graph);

        assert_eq!(position.x, 0.0);
        // 网格最低一行是 y = 99 * 220 = 21780，兜底再让出一行。
        assert_eq!(position.y, 22000.0);
        assert!(
            graph.nodes.iter().all(|node| node.position != position),
            "兜底坐标不能与任何现有对象完全重合"
        );
    }

    /// 网格有空位时仍走原有布局路径，不会多让出一行。
    #[test]
    fn free_home_grid_slot_keeps_original_position() {
        let mut graph = crate::starmap::types::StarMapGraph::default();
        graph.nodes.push(node_at("n_origin", 0.0, 0.0));

        assert_eq!(
            first_free_embed_position(&graph),
            crate::starmap::types::StarMapPoint { x: 320.0, y: 0.0 }
        );
    }
}
