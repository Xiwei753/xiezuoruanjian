use crate::error::{Error, Result};

use super::super::types::*;
use super::super::StarMapStore;

impl StarMapStore {
    pub fn load_full(&mut self) -> Result<StarMapStoreResult> {
        self.load_full_objects(true)
    }

    /// 引用扫描使用临时 Store：声明的对象仍全部严格读取，引用保护由调用方
    /// 按穿越路径检查；不再额外生成 UI 的孤儿和悬空诊断。
    /// 多张图依次复用同一个实例绑定视图，加载期间修复的记录也一并移交。
    pub(crate) fn load_for_reference_scan(
        &mut self,
        node_bindings: &mut Option<crate::starmap::migration::nodes::NodeObjectBindings>,
    ) -> Result<()> {
        self.node_object_bindings = node_bindings.take();
        let result = self.load_full_objects(false);
        *node_bindings = self.node_object_bindings.take();
        result.map(|_| ())
    }

    #[allow(
        clippy::too_many_lines,
        clippy::cognitive_complexity,
        clippy::excessive_nesting,
        clippy::too_many_arguments,
        clippy::type_complexity
    )]
    fn load_full_objects(&mut self, diagnose: bool) -> Result<StarMapStoreResult> {
        self.recovery_log.clear();
        let mut diagnostics = Vec::new();

        self.load_recovery_from_disk();

        let graph_dir = self.starmap_dir();
        let graph_json_path = graph_dir.join("graph.json");

        match super::phased::load_current_graph_meta(&graph_json_path, &self.starmap_id) {
            Ok(Some(meta)) => {
                self.graph_meta = Some(meta);
            }
            Ok(None) => {
                // graph.json 不存在：允许新空图，保持空图，不调 scan_objects_from_disk。
            }
            Err(Error::UnsupportedVersion { version }) => {
                return Err(Error::UnsupportedVersion { version });
            }
            Err(e) => {
                // JSON corrupt / IO read failed：fail-closed 直接返回 Err，
                // 不再记 Corrupt diagnostic 后继续 scan_objects_from_disk。
                return Err(e);
            }
        }

        let node_ids = self
            .graph_meta
            .as_ref()
            .map(|m| m.node_ids.clone())
            .unwrap_or_default();

        for node_id in &node_ids {
            if !self.nodes.contains_key(node_id) {
                let node = self.try_load_node(node_id)?;
                self.nodes.insert(node_id.clone(), node);
            }
        }

        let edge_ids = self
            .graph_meta
            .as_ref()
            .map(|m| m.edge_ids.clone())
            .unwrap_or_default();

        for edge_id in &edge_ids {
            if !self.edges.contains_key(edge_id) {
                let edge = self.try_load_edge(edge_id)?;
                self.edges.insert(edge_id.clone(), edge);
            }
        }

        let embed_ids = self
            .graph_meta
            .as_ref()
            .map(|m| m.embed_instance_ids.clone())
            .unwrap_or_default();

        for instance_id in &embed_ids {
            if !self.embeds.contains_key(instance_id) {
                let embed = self.try_load_embed(instance_id)?;
                self.embeds.insert(instance_id.clone(), embed);
            }
        }

        // 链接唯一持久化在 annotations 仓库：集合以仓库为准全量重建投影，
        // 不再逐个读 `links/` 文件。`GraphMeta.link_ids` 只是派生缓存。
        self.reload_canvas_links_with_version()?;

        // 收死最终成员集合：非 dirty 的内存对象如果不在 GraphMeta 成员列表里，
        // 视为 orphan（partial cache 残留或磁盘 revision 切换留下的旧对象），移除。
        // dirty 对象保留：刚被 CRUD 修改、还没 flush 的合法对象（如刚 add 的 node
        // 还没进 GraphMeta.node_ids，但它在 dirty_nodes 里）。
        // 这样 to_starmap_graph() 只返回 GraphMeta 声明的完整集合 + dirty 对象，不含 orphan。
        // 链接投影来自注解仓库，本身就是完整集合，不参与 orphan 收死。
        {
            let declared_node_ids: std::collections::HashSet<String> = self
                .graph_meta
                .as_ref()
                .map(|m| m.node_ids.iter().cloned().collect())
                .unwrap_or_default();
            let declared_edge_ids: std::collections::HashSet<String> = self
                .graph_meta
                .as_ref()
                .map(|m| m.edge_ids.iter().cloned().collect())
                .unwrap_or_default();
            let declared_embed_ids: std::collections::HashSet<String> = self
                .graph_meta
                .as_ref()
                .map(|m| m.embed_instance_ids.iter().cloned().collect())
                .unwrap_or_default();

            self.nodes
                .retain(|id, _| self.dirty_nodes.contains(id) || declared_node_ids.contains(id));
            self.edges
                .retain(|id, _| self.dirty_edges.contains(id) || declared_edge_ids.contains(id));
            self.embeds
                .retain(|id, _| self.dirty_embeds.contains(id) || declared_embed_ids.contains(id));
        }

        if diagnose {
            self.detect_dangling_references(&mut diagnostics);
            self.detect_orphan_objects(&mut diagnostics);
        }

        self.package_revision = self
            .graph_meta
            .as_ref()
            .map(|m| m.package_revision)
            .unwrap_or(0);

        self.current_load_phase = Some(LoadPhase::BackgroundFullLoad);

        diagnostics.append(&mut self.recovery_log);
        self.recovery_log = diagnostics.clone();

        Ok(StarMapStoreResult {
            diagnostics,
            loaded_node_count: self.nodes.len(),
            loaded_edge_count: self.edges.len(),
            loaded_embed_count: self.embeds.len(),
            loaded_link_count: self.links.len(),
        })
    }
}
