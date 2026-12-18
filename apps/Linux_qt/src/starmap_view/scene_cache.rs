// =============================================================================
// starmap_view/scene_cache.rs — 星图场景显示缓存（Linux 平台端）
// =============================================================================
//
// 层级：Linux_qt 平台层显示几何缓存。
//
// 职责：
//   一张活动画布只保留一份已解析的 graph / 节点布局 / Embed 包围盒 / 边几何。
//   拖拽节点时只把被拖动对象的临时位置作为 override 传入，后端不再每帧把整张
//   graph + 全部节点 + 全部 Embed 序列化后重新解析；节点/边命中测试也直接查
//   这份内存索引，不再从 QML 往返 JSON。
//
// 归属：
//   - 缓存只属于显示层，不复制 Core 业务状态。结构/位置变化由 QML 在
//     loadGraph / 落盘成功后显式 sync；缓存不自行写 Core。
//   - 边几何仍由 edge_render 计算，命中仍由 hittest 计算；本文件只做组合与
//     生命周期管理，不新增第二套算法。
// =============================================================================

use std::collections::BTreeSet;

use writer_core::starmap::types::StarMapGraph;

use super::edge_render::{self, EdgeRender, EdgeRenderParams};
use super::hittest;
use super::layout_types::{StarMapEmbedSceneRect, StarMapLayout, StarMapLayoutNode};

/// 节点圆角兜底值：与 Kirigami.Units.cornerRadius 默认值（5）一致；
/// 该字段只是序列化兜底，界面圆角以 QML token 为准。
const DEFAULT_NODE_RADIUS: f32 = 5.0;

#[cfg(test)]
mod tests;

/// 拖拽中的临时位置。只有被拖动物体本身改变，其余对象复用缓存布局。
#[derive(Debug, Clone, PartialEq)]
pub enum SceneMoveOverride {
    Node { id: String, x: f32, y: f32 },
    Embed { id: String, x: f32, y: f32 },
}

#[derive(Default)]
pub struct SceneCache {
    graph: Option<StarMapGraph>,
    pub(crate) generation: u64,
    layout: StarMapLayout,
    embeds: Vec<StarMapEmbedSceneRect>,
    edge_renders: Vec<EdgeRender>,
    last_move: Option<SceneMoveOverride>,
    routed: bool,
    display: SceneDisplay,
}

#[derive(Clone, Default, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct SceneDisplay {
    label_metrics: edge_render::LabelMetrics,
    read_only_edge_ids: BTreeSet<String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct NodePos {
    id: String,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SceneGraph {
    #[serde(flatten)]
    graph: writer_core::api::types::StarMapGraphDto,
    #[serde(default)]
    display: SceneDisplay,
}

impl SceneCache {
    fn is_empty(&self) -> bool {
        self.graph.is_none()
    }

    /// 结构 / 位置 / 尺寸快照变化时重建显示缓存。
    ///
    /// `nodes_json` / `embeds_json` 与 compute_edge_renders 的 scene geometry
    /// 输入完全同形，避免 QML 侧为缓存再拼一份几何。
    pub fn sync(
        &mut self,
        graph_json: &str,
        nodes_json: &str,
        embeds_json: &str,
    ) -> Result<(), String> {
        let input: SceneGraph =
            serde_json::from_str(graph_json).map_err(|e| format!("Invalid graph JSON: {e}"))?;
        let graph = <StarMapGraph as std::convert::TryFrom<_>>::try_from(input.graph)
            .map_err(|e| e.to_string())?;

        let nodes: Vec<NodePos> =
            serde_json::from_str(nodes_json).map_err(|e| format!("Invalid nodes JSON: {}", e))?;
        let layout = StarMapLayout {
            kind: super::layout_types::StarMapLayoutKind::Freeform,
            nodes: nodes
                .into_iter()
                .map(|n| StarMapLayoutNode {
                    node_id: n.id,
                    x: n.x,
                    y: n.y,
                    width: n.width,
                    height: n.height,
                    radius: DEFAULT_NODE_RADIUS,
                    collapsed: false,
                    z_index: 0,
                    scale: 1.0,
                    depth: 0.0,
                    focus_weight: 1.0,
                    orbit_group: None,
                })
                .collect(),
        };
        let embeds: Vec<StarMapEmbedSceneRect> =
            serde_json::from_str(embeds_json).map_err(|e| format!("Invalid embeds JSON: {}", e))?;

        self.graph = Some(graph);
        self.layout = layout;
        self.embeds = embeds;
        self.edge_renders.clear();
        self.last_move = None;
        self.routed = false;
        self.display = input.display;
        Ok(())
    }

    /// Frozen input for a released move; do not copy the previous edge output.
    pub(crate) fn routing_snapshot(&self) -> Self {
        Self {
            graph: self.graph.clone(),
            generation: self.generation,
            layout: self.layout.clone(),
            embeds: self.embeds.clone(),
            display: self.display.clone(),
            ..Self::default()
        }
    }

    /// Update the committed layout in the worker; no drag override is retained.
    pub(crate) fn apply_saved_move(&mut self, movement: SceneMoveOverride) {
        match movement {
            SceneMoveOverride::Node { id, x, y } => {
                if let Some(node) = self.layout.nodes.iter_mut().find(|node| node.node_id == id) {
                    node.x = x;
                    node.y = y;
                }
            }
            SceneMoveOverride::Embed { id, x, y } => {
                if let Some(embed) = self.embeds.iter_mut().find(|embed| embed.instance_id == id) {
                    embed.x = x;
                    embed.y = y;
                }
            }
        }
        self.routed = false;
    }

    /// 相机变化复用路由。移动改变了端点和障碍，按同一批次重路由；
    /// 同组边、受遮挡边和相关标签都按新几何重新排布。
    pub fn edge_renders(&mut self, move_override: Option<&SceneMoveOverride>) -> Vec<EdgeRender> {
        let Some(graph) = self.graph.as_ref() else {
            return Vec::new();
        };
        if self.routed && move_override == self.last_move.as_ref() {
            return self.edge_renders.clone();
        }

        let mut layout = self.layout.clone();
        let mut embeds = self.embeds.clone();
        match move_override {
            Some(SceneMoveOverride::Node { id, x, y }) => {
                if let Some(node) = layout.nodes.iter_mut().find(|n| &n.node_id == id) {
                    node.x = *x;
                    node.y = *y;
                }
            }
            Some(SceneMoveOverride::Embed { id, x, y }) => {
                if let Some(embed) = embeds.iter_mut().find(|e| &e.instance_id == id) {
                    embed.x = *x;
                    embed.y = *y;
                }
            }
            None => {}
        }
        let batch = edge_render::compute_measured_edge_renders(
            &graph.edges,
            graph,
            &layout,
            &embeds,
            &EdgeRenderParams::default(),
            &self.display.label_metrics,
        );
        if !batch.diagnostics.is_empty() {
            log::debug!("scene_cache edge diagnostics: {:?}", batch.diagnostics);
        }
        self.edge_renders = batch.renders.clone();
        self.last_move = move_override.cloned();
        self.routed = true;
        batch.renders
    }

    pub fn hit_node(&self, x: f32, y: f32) -> Option<String> {
        hittest::hit_test_nodes(x, y, &self.layout.nodes).map(|hit| hit.id)
    }

    pub fn hit_edge(&self, x: f32, y: f32, threshold: f32) -> Option<String> {
        // 命中必须基于当前显示几何。拖拽中 QML 会先刷新 edge_renders，
        // 所以这里直接用最近一次计算结果。
        edge_render::hit_test_world(x, y, self.editable_edges(), threshold)
    }

    /// 屏幕空间命中：投影、固定像素箭头与原生 QSG 共用同一套规则。
    pub fn hit_edge_screen(
        &self,
        x: f64,
        y: f64,
        zoom: f64,
        pan_x: f64,
        pan_y: f64,
        threshold_px: f64,
    ) -> Option<String> {
        edge_render::hit_test_screen(
            x,
            y,
            zoom,
            pan_x,
            pan_y,
            self.editable_edges(),
            threshold_px,
        )
    }

    fn editable_edges(&self) -> impl Iterator<Item = &EdgeRender> {
        self.edge_renders
            .iter()
            .filter(|r| !self.display.read_only_edge_ids.contains(&r.edge_id))
    }

    pub fn prospective_edge_render(
        &self,
        from_path_json: &str,
        to_path_json: &str,
        reserved_id: &str,
    ) -> Result<Option<edge_render::ProspectiveBatch>, String> {
        let Some(graph) = self.graph.as_ref() else {
            return Err("Star map scene cache is not initialized".to_string());
        };
        let from_path = super::bridge::decode_render_target_path(from_path_json, "from")?;
        let to_path = super::bridge::decode_render_target_path(to_path_json, "to")?;
        match edge_render::compute_prospective_batch(
            &from_path,
            &to_path,
            graph,
            &self.layout,
            &self.embeds,
            &EdgeRenderParams::default(),
            &self.display.label_metrics,
            reserved_id,
        ) {
            Ok(render) => Ok(Some(render)),
            Err(diag) => {
                log::debug!("scene_cache prospective diagnostic: {:?}", diag);
                Ok(None)
            }
        }
    }

    /// 清空缓存（切图 / 结构变化导致旧索引失效时）。
    pub fn invalidate(&mut self) {
        self.graph = None;
        self.layout = StarMapLayout::default();
        self.embeds.clear();
        self.edge_renders.clear();
        self.last_move = None;
        self.routed = false;
        self.display = SceneDisplay::default();
    }

    pub fn is_ready(&self) -> bool {
        !self.is_empty()
    }
}
