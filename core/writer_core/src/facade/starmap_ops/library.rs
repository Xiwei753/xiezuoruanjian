//! 全局/作品素材库 facade：目录管理、引用实例、复制与反向引用查询。

use super::*;

/// 复制星图时创建的对象及其新旧 ID 映射，供 API 层补全历史与贡献事件。
pub struct StarMapCopyResult {
    pub root: crate::starmap::StarMapMeta,
    pub starmaps: Vec<crate::starmap::StarMapMeta>,
    /// 本次复制预生成的全部新画布 ID；清理不依赖哪些 meta 已创建成功。
    pub created_starmap_ids: Vec<String>,
    /// `(starmap_id, instance_id)`，按实际创建顺序供贡献事件使用。
    pub nodes: Vec<(String, String)>,
    /// 本次复制预生成的全部共享本体 ID；即使实例尚未创建也必须能清理。
    pub created_asset_ids: Vec<String>,
    /// 本次复制预生成的全部画布实例 `(starmap_id, instance_id)`。
    pub created_instance_ids: Vec<(String, String)>,
    pub embeds: Vec<(String, String)>,
    pub edges: Vec<(String, String)>,
    pub links: Vec<(String, String)>,
    pub starmap_map: std::collections::HashMap<String, String>,
    pub node_maps: std::collections::HashMap<String, std::collections::HashMap<String, String>>,
    pub embed_maps: std::collections::HashMap<String, std::collections::HashMap<String, String>>,
    pub change_paths: Vec<std::path::PathBuf>,
}

pub enum StarMapAssetCopyResult {
    Node {
        asset: crate::starmap::types::StarMapAssetRef,
        definition: crate::starmap::types::StarMapNodeDefinition,
    },
    StarMap(StarMapCopyResult),
}

impl super::super::WriterCore {
    pub fn list_starmap_library(
        &self,
        scope: &crate::starmap::types::StarMapAssetScope,
    ) -> Result<(
        Vec<crate::starmap::types::StarMapLibraryEntry>,
        Vec<crate::starmap::types::StarMapLibraryFolder>,
    )> {
        crate::starmap::library::list_library(&self.app_data_root, scope)
    }

    pub fn create_starmap_library_folder(
        &self,
        scope: &crate::starmap::types::StarMapAssetScope,
        parent_folder_id: Option<String>,
        name: &str,
    ) -> Result<crate::starmap::types::StarMapLibraryFolder> {
        crate::starmap::library::create_folder(&self.app_data_root, scope, parent_folder_id, name)
    }

    pub fn move_starmap_library_entry(
        &self,
        entry_id: &str,
        scope: &crate::starmap::types::StarMapAssetScope,
        parent_folder_id: Option<String>,
    ) -> Result<crate::starmap::types::StarMapLibraryEntry> {
        crate::starmap::library::move_entry(&self.app_data_root, entry_id, scope, parent_folder_id)
    }

    /// 在宿主画布中创建星图引用（Embed），不改变目标星图的一级身份。
    pub fn add_starmap_reference(
        &self,
        host_starmap_id: &str,
        target_starmap_id: &str,
        position: crate::starmap::types::StarMapPoint,
        instance_id: Option<String>,
    ) -> Result<crate::starmap::types::StarMapEmbed> {
        let meta = crate::starmap::get_starmap(&self.app_data_root, target_starmap_id)?;
        crate::starmap::library::ensure_starmap_asset(&self.app_data_root, &meta)?;
        let now = crate::starmap::now_epoch();
        let embed = crate::starmap::types::StarMapEmbed {
            instance_id: instance_id.unwrap_or_else(
                crate::storage::journal::starmap_child_embed::new_embed_instance_id,
            ),
            target_starmap_id: target_starmap_id.to_string(),
            label: None,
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
        self.add_starmap_embed(host_starmap_id, embed)
    }

    /// 删除画布上的引用实例；素材本体与库归属不变。
    pub fn remove_starmap_instance(
        &self,
        starmap_id: &str,
        instance_id: &str,
        is_embed: bool,
    ) -> Result<()> {
        if is_embed {
            self.delete_starmap_embed(starmap_id, instance_id)?;
        } else {
            self.delete_starmap_node(starmap_id, instance_id)?;
        }
        Ok(())
    }

    /// 查询素材在全部作品/画布中的引用位置。
    pub fn list_starmap_asset_references(
        &self,
        target: &crate::starmap::types::StarMapAssetRef,
    ) -> Result<Vec<crate::starmap::types::StarMapAssetReference>> {
        use crate::starmap::types::{StarMapAssetKind, StarMapAssetReference};
        match target.kind {
            StarMapAssetKind::Node => {
                let instances = crate::starmap::library::instances_for_asset(
                    &self.app_data_root,
                    &target.asset_id,
                )?;
                if instances.is_empty() {
                    // 无引用时没有作品名称需要解析；删除入口仍会在写锁内确认零引用。
                    return Ok(Vec::new());
                }
                // 反向索引已给出实例所在的画布。只读取这些已登记画布的
                // meta，避免每个素材的查询都读取全工作区所有星图元数据。
                let referenced_starmaps: std::collections::HashSet<&str> = instances
                    .iter()
                    .map(|instance| instance.starmap_id.as_str())
                    .collect();
                let project_by_starmap = crate::starmap::load_index(&self.app_data_root)?
                    .starmap_ids
                    .into_iter()
                    .filter(|id| referenced_starmaps.contains(id.as_str()))
                    .map(|id| {
                        crate::starmap::get_starmap(&self.app_data_root, &id)
                            .map(|meta| (meta.starmap_id, meta.project_id))
                    })
                    .collect::<Result<std::collections::HashMap<_, _>>>()?;
                let mut refs = Vec::with_capacity(instances.len());
                for instance in instances {
                    // 作品归属以当前 StarmapMeta 为唯一权威；派生引用索引只定位
                    // 画布/实例，其中的 project_id 可能停留在绑定前的旧值。
                    // 仅在画布元数据缺失的旧数据上保留只读兼容回退。
                    let project_id = match project_by_starmap.get(&instance.starmap_id) {
                        Some(project_id) => project_id.clone(),
                        None => instance.project_id.clone(),
                    };
                    refs.push(StarMapAssetReference {
                        target: target.clone(),
                        project_id,
                        starmap_id: instance.starmap_id,
                        instance_id: instance.instance_id,
                        reference_type: "node".to_string(),
                    });
                }
                Ok(refs)
            }
            StarMapAssetKind::StarMap => Ok(crate::starmap::find_starmap_references(
                &self.app_data_root,
                &target.asset_id,
            )?
            .into_iter()
            .map(|reference| StarMapAssetReference {
                target: target.clone(),
                project_id: crate::starmap::get_starmap(
                    &self.app_data_root,
                    &reference.host_starmap_id,
                )
                .ok()
                .and_then(|meta| meta.project_id),
                starmap_id: reference.host_starmap_id,
                instance_id: reference.ref_id,
                reference_type: reference.ref_type,
            })
            .collect()),
        }
    }

    /// 把当前画布实例改绑到新的共享本体，并同步派生反向引用索引。
    ///
    /// 调用方负责先在同一来源事务内落盘新本体并登记回滚路径；本入口只改
    /// 已加载 Store 的实例身份，实际写盘由来源事务的 flush 完成。
    pub(crate) fn rebind_starmap_node_instance(
        &self,
        starmap_id: &str,
        instance_id: &str,
        definition: &crate::starmap::types::StarMapNodeDefinition,
    ) -> Result<crate::starmap::types::StarMapNode> {
        let mut stores = self
            .starmap_stores
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let store = stores.entry(starmap_id.to_string()).or_insert_with(|| {
            crate::starmap::store::StarMapStore::new(&self.app_data_root, starmap_id)
        });
        store.ensure_object_loaded(instance_id)?;
        let node = store.rebind_node_instance(instance_id, definition)?;
        let project_id = crate::starmap::get_starmap(&self.app_data_root, starmap_id)
            .ok()
            .and_then(|meta| meta.project_id);
        crate::starmap::library::record_node_reference(
            &self.app_data_root,
            starmap_id,
            project_id.as_deref(),
            instance_id,
            &definition.asset_id,
        )?;
        Ok(node)
    }

    /// 删除素材本体。存在画布引用时拒绝，由平台先展示引用位置。
    pub fn delete_starmap_library_asset(
        &self,
        target: &crate::starmap::types::StarMapAssetRef,
    ) -> Result<()> {
        self.delete_node_library_asset_prepared(target, |_| Ok(()))
            .map(|_| ())
    }

    /// 调用方持工作区写锁并在 tombstone/删除前登记精确文件；返回实际写入的归属对象。
    pub(crate) fn delete_node_library_asset_prepared(
        &self,
        target: &crate::starmap::types::StarMapAssetRef,
        prepare_entries: impl FnOnce(&[std::path::PathBuf]) -> Result<()>,
    ) -> Result<Vec<std::path::PathBuf>> {
        use crate::starmap::library;
        if target.kind != crate::starmap::types::StarMapAssetKind::Node {
            return Err(crate::error::Error::Other(
                "delete a starmap through delete_starmap so metadata and index stay consistent"
                    .to_string(),
            ));
        }
        library::confirm_unreferenced_node_asset(&self.app_data_root, &target.asset_id)?;
        let index = library::ensure_library_index(&self.app_data_root)?;
        let entry_paths: Vec<_> = index
            .entries
            .iter()
            .filter(|entry| &entry.target == target)
            .map(|entry| library::library_entry_rel_path(&entry.entry_id))
            .collect();
        prepare_entries(&entry_paths)?;
        library::delete_node_definition(&self.app_data_root, &target.asset_id)?;
        library::remove_entries_for_asset_from_index(&self.app_data_root, target, &index)
    }

    /// 复制素材为本体独立的新对象。节点复制内容；星图复制整张画布并重映射
    /// 节点实例、连线端点与内部嵌入。
    pub fn copy_starmap_library_asset(
        &self,
        target: &crate::starmap::types::StarMapAssetRef,
        scope: &crate::starmap::types::StarMapAssetScope,
        title: Option<String>,
        prepare_paths: &mut dyn FnMut(&[std::path::PathBuf]) -> Result<()>,
    ) -> Result<StarMapAssetCopyResult> {
        match target.kind {
            crate::starmap::types::StarMapAssetKind::Node => {
                let definition = crate::starmap::library::load_node_definition(
                    &self.app_data_root,
                    &target.asset_id,
                )?
                .ok_or_else(|| {
                    crate::error::Error::Other(format!("node asset not found: {}", target.asset_id))
                })?;
                let asset_id = format!("n_{}", uuid::Uuid::new_v4());
                let now = crate::starmap::now_epoch();
                let copied = crate::starmap::types::StarMapNodeDefinition {
                    asset_id: asset_id.clone(),
                    title: title.unwrap_or(definition.title),
                    created_at: now,
                    updated_at: now,
                    ..definition
                };
                prepare_paths(&[
                    crate::starmap::library::node_definition_abs_path(
                        &self.app_data_root,
                        &asset_id,
                    ),
                    crate::starmap::library::library_index_abs_path(&self.app_data_root),
                    crate::starmap::library::library_entries_dir(&self.app_data_root),
                    self.app_data_root.join("app-meta/sync/state.local.json"),
                ])?;
                crate::starmap::library::save_node_definition(&self.app_data_root, &copied)?;
                // 归属条目是独立对象文件；索引只是重建缓存。
                crate::starmap::library::ensure_library_entry_persisted(
                    &self.app_data_root,
                    scope,
                    crate::starmap::types::StarMapAssetRef::node(asset_id.clone()),
                    None,
                    crate::starmap::now_epoch(),
                )?;
                Ok(StarMapAssetCopyResult::Node {
                    asset: crate::starmap::types::StarMapAssetRef::node(asset_id),
                    definition: copied,
                })
            }
            crate::starmap::types::StarMapAssetKind::StarMap => {
                let copied =
                    self.copy_starmap_canvas(&target.asset_id, title, scope, prepare_paths)?;
                Ok(StarMapAssetCopyResult::StarMap(copied))
            }
        }
    }

    fn copy_starmap_canvas(
        &self,
        source_starmap_id: &str,
        title: Option<String>,
        scope: &crate::starmap::types::StarMapAssetScope,
        prepare_paths: &mut dyn FnMut(&[std::path::PathBuf]) -> Result<()>,
    ) -> Result<StarMapCopyResult> {
        let placeholder_root = crate::starmap::get_starmap(&self.app_data_root, source_starmap_id)?;
        let mut result = StarMapCopyResult {
            root: placeholder_root,
            starmaps: Vec::new(),
            created_starmap_ids: Vec::new(),
            nodes: Vec::new(),
            created_asset_ids: Vec::new(),
            created_instance_ids: Vec::new(),
            embeds: Vec::new(),
            edges: Vec::new(),
            links: Vec::new(),
            starmap_map: std::collections::HashMap::new(),
            node_maps: std::collections::HashMap::new(),
            embed_maps: std::collections::HashMap::new(),
            change_paths: Vec::new(),
        };
        let copied = self.copy_starmap_canvas_inner(
            source_starmap_id,
            title,
            scope,
            &mut result,
            prepare_paths,
        );
        if copied.is_err() {
            self.cleanup_failed_starmap_copy(&result);
        }
        let meta = copied?;
        result.root = meta;
        // 副本完整落盘后再汇总路径，确保 service 能一次性写入 Graph / 对象 /
        // 素材定义和索引的全部 Workspace 变更。
        result
            .change_paths
            .push(std::path::PathBuf::from("starmaps/index.json"));
        for meta in &result.starmaps {
            result
                .change_paths
                .push(crate::starmap::package_storage::graph_meta_rel_path(
                    &meta.starmap_id,
                ));
        }
        result
            .change_paths
            .push(crate::starmap::library::library_index_rel_path());
        result
            .change_paths
            .push(crate::starmap::library::reference_index_rel_path());
        result.change_paths.sort();
        result.change_paths.dedup();
        Ok(result)
    }

    fn copy_starmap_canvas_inner(
        &self,
        source_starmap_id: &str,
        title: Option<String>,
        scope: &crate::starmap::types::StarMapAssetScope,
        result: &mut StarMapCopyResult,
        prepare_paths: &mut dyn FnMut(&[std::path::PathBuf]) -> Result<()>,
    ) -> Result<crate::starmap::StarMapMeta> {
        use crate::starmap::semantic::StarMapTargetDetail;
        use crate::starmap::types::StarMapTargetPath;
        use std::collections::{HashMap, VecDeque};

        let source_meta = crate::starmap::get_starmap(&self.app_data_root, source_starmap_id)?;
        let new_root_title = title.unwrap_or_else(|| format!("{} 副本", source_meta.title));
        // 根身份是索引里显式登记的事实，不能靠 Embed 关系反推。复制起点
        // 必须成为新根图；其它被复制图保留其原有的根/嵌套身份。
        let source_root_ids = crate::starmap::load_index(&self.app_data_root)?
            .root_starmap_ids
            .into_iter()
            .collect::<std::collections::HashSet<_>>();

        // 先完整遍历源画布可达的全部子画布。复制必须覆盖所有内部引用，
        // 否则子图仍指向原对象，后续编辑会穿透到副本。
        let mut source_graphs = HashMap::new();
        let mut source_metas = HashMap::new();
        let mut order = Vec::new();
        let mut queue = VecDeque::from([source_starmap_id.to_string()]);
        while let Some(starmap_id) = queue.pop_front() {
            if source_graphs.contains_key(&starmap_id) {
                continue;
            }
            let meta = crate::starmap::get_starmap(&self.app_data_root, &starmap_id)?;
            let graph = self.get_starmap_graph(&starmap_id)?;
            for embed in &graph.embeds {
                if !source_graphs.contains_key(&embed.target_starmap_id) {
                    queue.push_back(embed.target_starmap_id.clone());
                }
            }
            source_metas.insert(starmap_id.clone(), meta);
            source_graphs.insert(starmap_id.clone(), graph);
            order.push(starmap_id);
        }

        let mut source_instance_assets: HashMap<(String, String), String> = HashMap::new();
        let mut asset_map: HashMap<String, String> = HashMap::new();
        for starmap_id in &order {
            let bindings = crate::starmap::library::instance_asset_bindings_for_starmap(
                &self.app_data_root,
                starmap_id,
            )?
            .into_iter()
            .collect::<HashMap<_, _>>();
            let graph = source_graphs
                .get(starmap_id)
                .ok_or_else(|| crate::Error::Other("graph collected with starmap".into()))?;
            for node in &graph.nodes {
                let asset_id = bindings
                    .get(&node.id)
                    .cloned()
                    .unwrap_or_else(|| node.id.clone());
                asset_map
                    .entry(asset_id.clone())
                    .or_insert_with(|| format!("n_{}", uuid::Uuid::new_v4()));
                source_instance_assets.insert((starmap_id.clone(), node.id.clone()), asset_id);
            }
        }
        result.created_asset_ids = asset_map.values().cloned().collect();
        result.created_asset_ids.sort();
        result.created_asset_ids.dedup();
        let mut copied_definitions = Vec::with_capacity(asset_map.len());
        for (source_asset_id, new_asset_id) in &asset_map {
            let definition = crate::starmap::library::load_node_definition(
                &self.app_data_root,
                source_asset_id,
            )?
            .ok_or_else(|| {
                crate::error::Error::Other(format!(
                    "node asset not found while copying starmap: {source_asset_id}"
                ))
            })?;
            let now = crate::starmap::now_epoch();
            copied_definitions.push(crate::starmap::types::StarMapNodeDefinition {
                asset_id: new_asset_id.clone(),
                portal: None,
                created_at: now,
                updated_at: now,
                ..definition
            });
        }

        let mut starmap_map = HashMap::new();
        for starmap_id in &order {
            starmap_map.insert(starmap_id.clone(), format!("sm_{}", uuid::Uuid::new_v4()));
        }
        result.created_starmap_ids = starmap_map.values().cloned().collect();
        result.created_starmap_ids.sort();
        result.created_starmap_ids.dedup();

        let mut node_maps: HashMap<String, HashMap<String, String>> = HashMap::new();
        let mut embed_maps: HashMap<String, HashMap<String, String>> = HashMap::new();
        for (starmap_id, graph) in &source_graphs {
            let nodes = graph
                .nodes
                .iter()
                .map(|node| (node.id.clone(), format!("n_{}", uuid::Uuid::new_v4())))
                .collect::<HashMap<_, _>>();
            let embeds = graph
                .embeds
                .iter()
                .map(|embed| {
                    (
                        embed.instance_id.clone(),
                        crate::storage::journal::starmap_child_embed::new_embed_instance_id(),
                    )
                })
                .collect::<HashMap<_, _>>();
            node_maps.insert(starmap_id.clone(), nodes);
            embed_maps.insert(starmap_id.clone(), embeds);
        }
        let mut created_instance_ids =
            Vec::with_capacity(node_maps.values().map(HashMap::len).sum());
        for (old_starmap_id, instances) in &node_maps {
            let Some(new_starmap_id) = starmap_map.get(old_starmap_id) else {
                return Err(crate::error::Error::Other(format!(
                    "copy starmap: missing target canvas mapping for {old_starmap_id}"
                )));
            };
            created_instance_ids.extend(
                instances
                    .values()
                    .map(|instance_id| (new_starmap_id.clone(), instance_id.clone())),
            );
        }
        result.created_instance_ids = created_instance_ids;
        result.created_instance_ids.sort();
        result.created_instance_ids.dedup();
        result.node_maps = node_maps.clone();
        result.embed_maps = embed_maps.clone();

        // 写入前先把本次会改动的已有索引和全新目标路径交给事务登记。
        // 新画布目录作为不存在根整体撤销，不备份任何旧画布内容。
        let starmaps_dir = self.app_data_root.join("starmaps");
        let mut prepare = vec![
            starmaps_dir.join("index.json"),
            crate::starmap::library::library_index_abs_path(&self.app_data_root),
            crate::starmap::library::reference_index_abs_path(&self.app_data_root),
            self.app_data_root.join("app-meta/sync/state.local.json"),
        ];
        for new_starmap_id in starmap_map.values() {
            prepare.push(crate::starmap::package_storage::starmap_pkg_dir(
                &self.app_data_root,
                new_starmap_id,
            ));
            prepare.push(starmaps_dir.join(format!("{new_starmap_id}.meta.json")));
        }
        for definition in &copied_definitions {
            prepare.push(crate::starmap::library::node_definition_abs_path(
                &self.app_data_root,
                &definition.asset_id,
            ));
        }
        prepare_paths(&prepare)?;

        // 共享本体先落盘；随后每个实例只引用新本体，保证副本内部仍共享，
        // 且与原图完全独立。
        for definition in &copied_definitions {
            crate::starmap::library::save_node_definition(&self.app_data_root, definition)?;
        }

        for starmap_id in &order {
            let source = source_metas
                .get(starmap_id)
                .ok_or_else(|| crate::Error::Other("source meta collected with graph".into()))?;
            let new_starmap_id = starmap_map
                .get(starmap_id)
                .ok_or_else(|| crate::Error::Other("copy map covers collected starmaps".into()))?
                .clone();
            let is_copy_root =
                starmap_id == source_starmap_id || source_root_ids.contains(starmap_id);
            let new_title = if starmap_id == source_starmap_id {
                new_root_title.clone()
            } else {
                source.title.clone()
            };
            let mut meta = if is_copy_root {
                crate::starmap::create_starmap_with_id(
                    &self.app_data_root,
                    &new_starmap_id,
                    &new_title,
                    &source.description,
                    Some(source.accent_color.as_str()),
                )?
            } else {
                crate::starmap::create_nested_starmap_with_id(
                    &self.app_data_root,
                    &new_starmap_id,
                    &new_title,
                    &source.description,
                    Some(source.accent_color.as_str()),
                )?
            };
            result.change_paths.push(std::path::PathBuf::from(format!(
                "starmaps/{new_starmap_id}.meta.json"
            )));
            let project_id = scope.project_id();
            if let Some(project_id) = project_id {
                crate::starmap::bind_starmap_to_project(
                    &self.app_data_root,
                    &new_starmap_id,
                    project_id,
                )?;
                meta.project_id = Some(project_id.to_string());
            }
            crate::starmap::library::assign_entry_scope(
                &self.app_data_root,
                crate::starmap::types::StarMapAssetRef::starmap(new_starmap_id.clone()),
                scope,
                None,
                starmap_id != source_starmap_id,
            )?;
            result.starmaps.push(meta.clone());
        }

        // 节点先不带 portal 写入，确保所有画布所有实例都已存在；portal 在
        // 第二轮统一重映射，避免环形/前向 portal 因目标实例尚未创建而失败。
        for starmap_id in &order {
            let new_starmap_id = starmap_map
                .get(starmap_id)
                .ok_or_else(|| crate::Error::Other("copy map covers collected starmaps".into()))?
                .clone();
            let graph = source_graphs
                .get(starmap_id)
                .ok_or_else(|| crate::Error::Other("graph collected with starmap".into()))?;
            let nodes = node_maps.get(starmap_id).ok_or_else(|| {
                crate::Error::Other("node map built for each copied starmap".into())
            })?;
            for node in &graph.nodes {
                let node_id = nodes
                    .get(&node.id)
                    .ok_or_else(|| crate::Error::Other("node id assigned".into()))?
                    .clone();
                let source_asset_id = source_instance_assets
                    .get(&(starmap_id.clone(), node.id.clone()))
                    .ok_or_else(|| {
                        crate::Error::Other("source asset collected for every node instance".into())
                    })?;
                let new_asset_id = asset_map.get(source_asset_id).ok_or_else(|| {
                    crate::Error::Other("new asset id assigned for every source asset".into())
                })?;
                self.add_starmap_node_reference(
                    &new_starmap_id,
                    new_asset_id,
                    node.position.clone(),
                    None,
                    Some(node_id.clone()),
                )?;
                result.nodes.push((new_starmap_id.clone(), node_id.clone()));
                result
                    .change_paths
                    .push(crate::starmap::package_storage::node_rel_path(
                        &new_starmap_id,
                        &node_id,
                    ));
                result
                    .change_paths
                    .push(crate::starmap::library::node_definition_rel_path(
                        new_asset_id,
                    ));
            }
        }

        for starmap_id in &order {
            let new_starmap_id = starmap_map
                .get(starmap_id)
                .ok_or_else(|| crate::Error::Other("copy map covers collected starmaps".into()))?
                .clone();
            let graph = source_graphs
                .get(starmap_id)
                .ok_or_else(|| crate::Error::Other("graph collected with starmap".into()))?;
            let nodes = node_maps.get(starmap_id).ok_or_else(|| {
                crate::Error::Other("node map built for each copied starmap".into())
            })?;
            for node in &graph.nodes {
                let Some(mut portal) = node.portal.clone() else {
                    continue;
                };
                let had_target = portal.destination_target.is_some();
                let mut path = StarMapTargetPath {
                    starmap_id: portal.destination_starmap_id.clone(),
                    segments: Vec::new(),
                    target: portal
                        .destination_target
                        .clone()
                        .unwrap_or(StarMapTargetDetail::Starmap),
                };
                remap_copy_path(
                    &mut path,
                    &starmap_map,
                    &node_maps,
                    &embed_maps,
                    &source_graphs,
                )?;
                portal.destination_starmap_id = path.starmap_id;
                portal.destination_target = if had_target { Some(path.target) } else { None };
                let patch = crate::starmap::types::StarMapNodePatch {
                    title: None,
                    kind: None,
                    payload: None,
                    content: None,
                    anchors: None,
                    portal: Some(Some(portal)),
                    position: None,
                    style: None,
                    provenance: None,
                };
                self.update_starmap_node(
                    &new_starmap_id,
                    nodes
                        .get(&node.id)
                        .ok_or_else(|| crate::Error::Other("node id assigned".into()))?,
                    patch,
                )?;
            }
        }

        // 嵌入实例的 ID 也必须重建，路径中的 EnterEmbed 才能指向副本内部。
        for starmap_id in &order {
            let new_starmap_id = starmap_map
                .get(starmap_id)
                .ok_or_else(|| crate::Error::Other("copy map covers collected starmaps".into()))?
                .clone();
            let graph = source_graphs
                .get(starmap_id)
                .ok_or_else(|| crate::Error::Other("graph collected with starmap".into()))?;
            let embeds = embed_maps.get(starmap_id).ok_or_else(|| {
                crate::Error::Other("embed map built for each copied starmap".into())
            })?;
            for embed in &graph.embeds {
                let mut copied = embed.clone();
                copied.instance_id = embeds
                    .get(&embed.instance_id)
                    .ok_or_else(|| crate::Error::Other("embed id assigned".into()))?
                    .clone();
                if let Some(mapped) = starmap_map.get(&embed.target_starmap_id) {
                    copied.target_starmap_id = mapped.clone();
                }
                remap_copy_path(
                    &mut copied.host_path,
                    &starmap_map,
                    &node_maps,
                    &embed_maps,
                    &source_graphs,
                )?;
                copied.created_at = crate::starmap::now_epoch();
                copied.updated_at = copied.created_at;
                let embed_id = copied.instance_id.clone();
                self.add_starmap_embed(&new_starmap_id, copied)?;
                result
                    .embeds
                    .push((new_starmap_id.clone(), embed_id.clone()));
                result
                    .change_paths
                    .push(crate::starmap::package_storage::embed_rel_path(
                        &new_starmap_id,
                        &embed_id,
                    ));
            }
        }

        for starmap_id in &order {
            let new_starmap_id = starmap_map
                .get(starmap_id)
                .ok_or_else(|| crate::Error::Other("copy map covers collected starmaps".into()))?
                .clone();
            let graph = source_graphs
                .get(starmap_id)
                .ok_or_else(|| crate::Error::Other("graph collected with starmap".into()))?;
            for edge in &graph.edges {
                let mut copied = edge.clone();
                copied.id = format!("edge_{}", uuid::Uuid::new_v4());
                remap_copy_path(
                    &mut copied.from,
                    &starmap_map,
                    &node_maps,
                    &embed_maps,
                    &source_graphs,
                )?;
                remap_copy_path(
                    &mut copied.to,
                    &starmap_map,
                    &node_maps,
                    &embed_maps,
                    &source_graphs,
                )?;
                copied.created_at = crate::starmap::now_epoch();
                copied.updated_at = copied.created_at;
                let edge_id = copied.id.clone();
                self.add_starmap_edge(&new_starmap_id, copied)?;
                result.edges.push((new_starmap_id.clone(), edge_id.clone()));
                result
                    .change_paths
                    .push(crate::starmap::package_storage::edge_rel_path(
                        &new_starmap_id,
                        &edge_id,
                    ));
            }
        }

        for starmap_id in &order {
            let new_starmap_id = starmap_map
                .get(starmap_id)
                .ok_or_else(|| crate::Error::Other("copy map covers collected starmaps".into()))?
                .clone();
            let graph = source_graphs
                .get(starmap_id)
                .ok_or_else(|| crate::Error::Other("graph collected with starmap".into()))?;
            for link in &graph.links {
                let mut copied = link.clone();
                copied.link_id = format!("link_{}", uuid::Uuid::new_v4());
                remap_copy_path(
                    &mut copied.source,
                    &starmap_map,
                    &node_maps,
                    &embed_maps,
                    &source_graphs,
                )?;
                remap_copy_path(
                    &mut copied.target,
                    &starmap_map,
                    &node_maps,
                    &embed_maps,
                    &source_graphs,
                )?;
                copied.created_at = crate::starmap::now_epoch();
                copied.updated_at = copied.created_at;
                let link_id = copied.link_id.clone();
                self.add_starmap_link(&new_starmap_id, copied)?;
                result.links.push((new_starmap_id.clone(), link_id.clone()));
                // 链接的唯一持久化写入在 annotations 仓库：change path 登记
                // 注解链接记录路径，而不再是 `starmaps/<id>/links/...`。
                result.change_paths.push(
                    crate::starmap::store::link_repository::annotation_link_rel_path(
                        &self.app_data_root,
                        &new_starmap_id,
                        &link_id,
                    )?,
                );
            }
        }

        let new_root_id = starmap_map
            .get(source_starmap_id)
            .ok_or_else(|| crate::Error::Other("root starmap copied".into()))?
            .clone();
        let meta = crate::starmap::get_starmap(&self.app_data_root, &new_root_id)?;
        result.starmap_map = starmap_map;
        crate::starmap::library::ensure_starmap_asset(&self.app_data_root, &meta)?;
        crate::starmap::library::assign_entry_scope(
            &self.app_data_root,
            crate::starmap::types::StarMapAssetRef::starmap(new_root_id.clone()),
            scope,
            None,
            false,
        )?;
        for meta in result.starmaps.iter() {
            self.flush_starmap_store(&meta.starmap_id)?;
        }
        Ok(meta)
    }

    fn cleanup_failed_starmap_copy(&self, result: &StarMapCopyResult) {
        // 共享本体是复制前预写的内容源，和实例身份完全不同。必须按新
        // asset_id 各清一次，不能拿 result.nodes 里的实例 ID 当本体 ID。
        for asset_id in &result.created_asset_ids {
            let _ = crate::starmap::library::delete_node_definition(&self.app_data_root, asset_id);
            let _ = crate::starmap::library::remove_entries_for_asset(
                &self.app_data_root,
                &crate::starmap::types::StarMapAssetRef::node(asset_id.clone()),
            );
        }
        for (starmap_id, instance_id) in &result.created_instance_ids {
            let _ = crate::starmap::library::remove_instance_record(
                &self.app_data_root,
                starmap_id,
                instance_id,
            );
        }
        // 计划中的新画布即使只在 meta 阶段失败也要清掉；删除整个包目录前
        // 不 flush 失败 Store，避免把半成品再次写回磁盘。
        for starmap_id in result.created_starmap_ids.iter().rev() {
            self.remove_starmap_store(starmap_id);
            let _ = crate::starmap::library::remove_starmap_instance_records(
                &self.app_data_root,
                starmap_id,
            );
            let _ = std::fs::remove_dir_all(crate::starmap::package_storage::starmap_pkg_dir(
                &self.app_data_root,
                starmap_id,
            ));
            let _ = std::fs::remove_file(
                self.app_data_root
                    .join("starmaps")
                    .join(format!("{starmap_id}.meta.json")),
            );
            let _ = crate::starmap::library::remove_entries_for_asset(
                &self.app_data_root,
                &crate::starmap::types::StarMapAssetRef::starmap(starmap_id.clone()),
            );
        }
        if !result.created_starmap_ids.is_empty() {
            if let Ok(mut index) = crate::starmap::load_index(&self.app_data_root) {
                index
                    .starmap_ids
                    .retain(|id| !result.created_starmap_ids.contains(id));
                index
                    .root_starmap_ids
                    .retain(|id| !result.created_starmap_ids.contains(id));
                index
                    .main_starmap_by_project
                    .retain(|_, id| !result.created_starmap_ids.contains(id));
                index.updated_at = crate::starmap::now_epoch();
                let _ = crate::starmap::save_index(&self.app_data_root, &index);
            }
        }
    }
}

fn remap_copy_path(
    path: &mut crate::starmap::types::StarMapTargetPath,
    starmap_map: &std::collections::HashMap<String, String>,
    node_maps: &std::collections::HashMap<String, std::collections::HashMap<String, String>>,
    embed_maps: &std::collections::HashMap<String, std::collections::HashMap<String, String>>,
    source_graphs: &std::collections::HashMap<String, crate::starmap::types::StarMapGraph>,
) -> Result<()> {
    let source_start = path.starmap_id.clone();
    let Some(new_start) = starmap_map.get(&source_start) else {
        // 指向副本外部的路径整体保持不变，外部宿主仍引用原对象。
        return Ok(());
    };
    path.starmap_id = new_start.clone();
    let mut current_source = source_start;
    for segment in &mut path.segments {
        let Some(graph) = source_graphs.get(&current_source) else {
            // 已进入外部画布，后续段不属于本次复制，保持原样。
            return Ok(());
        };
        match segment {
            crate::starmap::types::StarMapPathSegment::EnterEmbed { instance_id } => {
                let new_instance = embed_maps
                    .get(&current_source)
                    .and_then(|map| map.get(instance_id))
                    .cloned()
                    .ok_or_else(|| {
                        crate::error::Error::Other(format!(
                            "copy starmap: missing embed remap {current_source}/{instance_id}"
                        ))
                    })?;
                let target = graph
                    .embeds
                    .iter()
                    .find(|embed| &embed.instance_id == instance_id)
                    .map(|embed| embed.target_starmap_id.clone())
                    .ok_or_else(|| {
                        crate::error::Error::Other(format!(
                            "copy starmap: missing embed {current_source}/{instance_id}"
                        ))
                    })?;
                *instance_id = new_instance;
                current_source = target;
            }
            crate::starmap::types::StarMapPathSegment::EnterPortal { node_id } => {
                // Portal 段不是单纯的节点 ID 替换：解析器穿过 Portal 后，
                // 当前画布会切换为 portal.destination_starmap_id。复制时必须
                // 同步更新 current_source，后续 EnterEmbed 和终点才会在正确的
                // 目标图映射中继续解析。
                let source_node_id = node_id.clone();
                let portal_target = graph
                    .nodes
                    .iter()
                    .find(|node| node.id == source_node_id)
                    .and_then(|node| node.portal.as_ref())
                    .map(|portal| portal.destination_starmap_id.clone())
                    .ok_or_else(|| {
                        crate::error::Error::Other(format!(
                            "copy starmap: missing portal {current_source}/{source_node_id}"
                        ))
                    })?;
                let map = node_maps.get(&current_source).ok_or_else(|| {
                    crate::error::Error::Other(format!(
                        "copy starmap: missing node remap context {current_source}"
                    ))
                })?;
                *node_id = map.get(&source_node_id).cloned().ok_or_else(|| {
                    crate::error::Error::Other(format!(
                        "copy starmap: missing portal node remap {current_source}/{source_node_id}"
                    ))
                })?;
                current_source = portal_target;
            }
        }
    }
    remap_copy_target(&mut path.target, &current_source, node_maps)
}

fn remap_copy_target(
    target: &mut crate::starmap::semantic::StarMapTargetDetail,
    source_starmap_id: &str,
    node_maps: &std::collections::HashMap<String, std::collections::HashMap<String, String>>,
) -> Result<()> {
    use crate::starmap::semantic::StarMapTargetDetail;
    match target {
        StarMapTargetDetail::Node { node_id } | StarMapTargetDetail::Anchor { node_id, .. } => {
            if let Some(map) = node_maps.get(source_starmap_id) {
                *node_id = map.get(node_id).cloned().ok_or_else(|| {
                    crate::error::Error::Other(format!(
                        "copy starmap: missing target node remap {source_starmap_id}/{node_id}"
                    ))
                })?;
            }
        }
        StarMapTargetDetail::Starmap => {}
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod copy_path_tests {
    use super::remap_copy_path;
    use crate::starmap::semantic::{
        StarMapNodeContent, StarMapPortal, StarMapProvenance, StarMapTargetDetail,
    };
    use crate::starmap::types::reference::StarMapTargetPath;
    use crate::starmap::types::{
        StarMapEmbed, StarMapGraph, StarMapNode, StarMapNodeKind, StarMapNodeStyle,
        StarMapPathSegment, StarMapPoint,
    };
    use std::collections::HashMap;

    fn node(id: &str, portal: Option<StarMapPortal>) -> StarMapNode {
        StarMapNode {
            id: id.to_string(),
            asset_id: id.to_string(),
            title: id.to_string(),
            kind: StarMapNodeKind::Note,
            payload: None,
            content: StarMapNodeContent::Empty,
            anchors: vec![],
            portal,
            position: StarMapPoint::default(),
            style: StarMapNodeStyle::default(),
            provenance: StarMapProvenance::default(),
            created_at: 0,
            updated_at: 0,
            definition_revision: 0,
        }
    }

    fn graph(starmap_id: &str, nodes: Vec<StarMapNode>, embeds: Vec<StarMapEmbed>) -> StarMapGraph {
        StarMapGraph {
            starmap_id: starmap_id.to_string(),
            nodes,
            embeds,
            ..StarMapGraph::default()
        }
    }

    fn embed(instance_id: &str, host: &str, target: &str) -> StarMapEmbed {
        StarMapEmbed {
            instance_id: instance_id.to_string(),
            target_starmap_id: target.to_string(),
            label: None,
            position: StarMapPoint::default(),
            host_path: StarMapTargetPath {
                starmap_id: host.to_string(),
                segments: vec![],
                target: StarMapTargetDetail::Starmap,
            },
            provenance: StarMapProvenance::default(),
            created_at: 0,
            updated_at: 0,
        }
    }

    fn node_map(entries: &[(&str, &str)]) -> HashMap<String, String> {
        entries
            .iter()
            .map(|(old, new)| ((*old).to_string(), (*new).to_string()))
            .collect()
    }

    #[test]
    fn remap_copy_path_enters_portal_target_canvas_before_node_target() {
        let source_graphs = HashMap::from([
            (
                "A".to_string(),
                graph(
                    "A",
                    vec![node(
                        "p_old",
                        Some(StarMapPortal {
                            destination_starmap_id: "B".to_string(),
                            destination_target: None,
                        }),
                    )],
                    vec![],
                ),
            ),
            (
                "B".to_string(),
                graph("B", vec![node("b_old", None)], vec![]),
            ),
        ]);
        let mut path = StarMapTargetPath {
            starmap_id: "A".to_string(),
            segments: vec![StarMapPathSegment::EnterPortal {
                node_id: "p_old".to_string(),
            }],
            target: StarMapTargetDetail::Node {
                node_id: "b_old".to_string(),
            },
        };

        remap_copy_path(
            &mut path,
            &HashMap::from([
                ("A".to_string(), "A2".to_string()),
                ("B".to_string(), "B2".to_string()),
            ]),
            &HashMap::from([
                ("A".to_string(), node_map(&[("p_old", "p_new")])),
                ("B".to_string(), node_map(&[("b_old", "b_new")])),
            ]),
            &HashMap::new(),
            &source_graphs,
        )
        .unwrap();

        assert_eq!(path.starmap_id, "A2");
        assert_eq!(
            path.segments,
            vec![StarMapPathSegment::EnterPortal {
                node_id: "p_new".to_string()
            }]
        );
        assert_eq!(
            path.target,
            StarMapTargetDetail::Node {
                node_id: "b_new".to_string()
            }
        );
    }

    #[test]
    fn remap_copy_path_enters_portal_then_embed_before_anchor_target() {
        let source_graphs = HashMap::from([
            (
                "A".to_string(),
                graph(
                    "A",
                    vec![node(
                        "p_old",
                        Some(StarMapPortal {
                            destination_starmap_id: "B".to_string(),
                            destination_target: None,
                        }),
                    )],
                    vec![],
                ),
            ),
            (
                "B".to_string(),
                graph("B", vec![], vec![embed("e_old", "B", "C")]),
            ),
            (
                "C".to_string(),
                graph("C", vec![node("c_old", None)], vec![]),
            ),
        ]);
        let mut path = StarMapTargetPath {
            starmap_id: "A".to_string(),
            segments: vec![
                StarMapPathSegment::EnterPortal {
                    node_id: "p_old".to_string(),
                },
                StarMapPathSegment::EnterEmbed {
                    instance_id: "e_old".to_string(),
                },
            ],
            target: StarMapTargetDetail::Anchor {
                node_id: "c_old".to_string(),
                anchor_id: "anchor_1".to_string(),
            },
        };

        remap_copy_path(
            &mut path,
            &HashMap::from([
                ("A".to_string(), "A2".to_string()),
                ("B".to_string(), "B2".to_string()),
                ("C".to_string(), "C2".to_string()),
            ]),
            &HashMap::from([
                ("A".to_string(), node_map(&[("p_old", "p_new")])),
                ("B".to_string(), HashMap::new()),
                ("C".to_string(), node_map(&[("c_old", "c_new")])),
            ]),
            &HashMap::from([("B".to_string(), node_map(&[("e_old", "e_new")]))]),
            &source_graphs,
        )
        .unwrap();

        assert_eq!(path.starmap_id, "A2");
        assert_eq!(
            path.segments,
            vec![
                StarMapPathSegment::EnterPortal {
                    node_id: "p_new".to_string()
                },
                StarMapPathSegment::EnterEmbed {
                    instance_id: "e_new".to_string()
                },
            ]
        );
        assert_eq!(
            path.target,
            StarMapTargetDetail::Anchor {
                node_id: "c_new".to_string(),
                anchor_id: "anchor_1".to_string()
            }
        );
    }
}
