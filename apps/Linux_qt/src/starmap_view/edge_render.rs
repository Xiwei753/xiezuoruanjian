//! # 星图边渲染计算（Linux 平台端）
//!
//! 根据节点位置和边参数计算箭头、偏移、标签位置等渲染几何。
//! 可见锚点由 Qt 布局解析；分组和路径由 Core 的共享纯几何计算。
//!
//! Core 已在「星图 Core 最终收口」中移出显示层职责，本文件随算法一同归到 Linux 平台端。

use serde::{Deserialize, Serialize};

use super::layout_types::{StarMapEmbedSceneRect, StarMapLayout};
use std::collections::BTreeMap;
use writer_core::starmap::edge_routing::{self, Anchor, Edge, Point, RouteInput, Shape};
use writer_core::starmap::types::reference::StarMapTargetPath;
use writer_core::starmap::types::StarMapGraph;

#[cfg(test)]
use super::hittest::{point_in_triangle, point_to_segment_distance};

const DEFAULT_ARROW_LENGTH: f64 = 10.0;
/// 边命中容差（屏幕像素）。线宽与箭头尺寸同样按屏幕像素定义，
/// 命中与显示必须使用同一组常量。
pub const EDGE_HIT_THRESHOLD_PX: f64 = 10.0;
/// 边箭头在屏幕上的固定尺寸；原生 QSG 与命中测试共用。
pub const EDGE_ARROW_LENGTH_PX: f64 = 7.0;
pub const EDGE_ARROW_HALF_WIDTH_PX: f64 = 4.0;
/// 边命中的兜底阈值（world 单位，仅供无缩放的 Rust 调用方/测试使用）。
/// UI 路径必须传"屏幕像素 ÷ effectiveScale"算出的阈值，不能吃这个固定值：
/// 相机范围放开到 1e-4~1e5 之后，固定 world 阈值在屏幕上会差好几个数量级。
const DEFAULT_HIT_THRESHOLD: f32 = 10.0;

/// 边端点锚点解析失败的诊断信息。
///
/// `compute_edge_renders_from_paths` 不再静默丢掉无法定位的端点，而是返回诊断，
/// 让平台端能向用户提示"这条边的 from/to 路径无法在当前画布上定位"。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EdgeAnchorDiagnostic {
    pub edge_id: String,
    pub endpoint: String, // "from" | "to"
    pub reason: EdgeAnchorDiagnosticReason,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum EdgeAnchorDiagnosticReason {
    /// 本地节点/锚点引用，但节点不存在于 graph 或 layout 中
    LocalNodeMissing,
    /// 跨层路径（起点星图不是当前画布的星图），当前画布无法直接定位
    CrossLayerPath,
    /// 路径终点不是 Node/Anchor（例如 Starmap/ChapterRange），没有几何锚点
    NonGeometricTarget,
    /// 第一段 EnterEmbed，但 embed 不存在于 graph 中
    EmbedMissing,
    /// 第一段 EnterPortal，但 portal 节点不存在于 graph 或 layout 中，或节点没有 portal
    PortalMissing,
}

/// 边渲染批结果：成功渲染的边 + 无法定位端点的诊断。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgeRenderBatch {
    pub renders: Vec<EdgeRender>,
    pub diagnostics: Vec<EdgeAnchorDiagnostic>,
}

/// 边渲染几何数据 — 平台端据此绘制箭头和标签。
///
/// 所有坐标为星图文档坐标（像素）。
/// `from_cx/cy`、`to_cx/cy`：端点形状中心点。
/// `start_x/y`、`end_x/y`：边线段起止点 = 各自形状（Node 矩形 / Embed 圆周）与
///   连线的真实边界交点，含双向偏移。
/// `arrow_tip/left/right`：箭头三角形的三个顶点。
/// `label_x/y`：落在实际折线上的标签定位点。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgeRender {
    pub edge_id: String,
    pub from_cx: f64,
    pub from_cy: f64,
    pub to_cx: f64,
    pub to_cy: f64,
    pub start_x: f64,
    pub start_y: f64,
    pub end_x: f64,
    pub end_y: f64,
    pub offset_x: f64,
    pub offset_y: f64,
    pub arrow_tip_x: f64,
    pub arrow_tip_y: f64,
    pub arrow_left_x: f64,
    pub arrow_left_y: f64,
    pub arrow_right_x: f64,
    pub arrow_right_y: f64,
    pub label_x: f64,
    pub label_y: f64,
    pub label: Option<String>,
    /// 未找到不重叠的位置时，仅在直接选中该边后显示标签。
    #[serde(default)]
    pub label_fits: bool,
    pub has_bidirectional: bool,
    #[serde(default)]
    pub points: Vec<PathPoint>,
    #[serde(default)]
    pub from_anchor_id: String,
    #[serde(default)]
    pub to_anchor_id: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PathPoint {
    pub x: f64,
    pub y: f64,
}

impl EdgeRender {
    /// Match an edge ID or either visible endpoint instance, regardless of direction.
    pub(crate) fn is_highlighted(&self, selected_edge_id: &str, anchor_id: &str) -> bool {
        (!selected_edge_id.is_empty() && self.edge_id == selected_edge_id)
            || (!anchor_id.is_empty()
                && (self.from_anchor_id == anchor_id || self.to_anchor_id == anchor_id))
    }

    pub fn segments(&self) -> impl DoubleEndedIterator<Item = (PathPoint, PathPoint)> + '_ {
        let legacy = (self.points.len() < 2).then_some((
            PathPoint {
                x: self.start_x,
                y: self.start_y,
            },
            PathPoint {
                x: self.end_x,
                y: self.end_y,
            },
        ));
        self.points.windows(2).map(|p| (p[0], p[1])).chain(legacy)
    }

    pub fn end_tangent(&self) -> Option<(f64, f64)> {
        self.segments().rev().find_map(|(a, b)| {
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let len = dx.hypot(dy);
            (len.is_finite() && len > 1e-12).then(|| (dx / len, dy / len))
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgeRenderParams {
    #[serde(default = "default_arrow_length")]
    pub arrow_length: f64,
}

fn default_arrow_length() -> f64 {
    DEFAULT_ARROW_LENGTH
}

impl Default for EdgeRenderParams {
    fn default() -> Self {
        Self {
            arrow_length: DEFAULT_ARROW_LENGTH,
        }
    }
}

/// 端点在当前画布上的可见几何：普通 Node 是矩形，Embed（含旧 Portal 归一）
/// 永远是正圆（`width == height`，半径 = 宽 / 2）。
///
/// 边端点的起止点只能由"形状 + 连线方向"求交得到，不能再用固定内缩常量猜边界。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EndpointShape {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub is_embed: bool,
}

impl EndpointShape {
    pub fn center(&self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
}

/// 解析边端点路径在当前画布上的可见锚点几何。
///
/// 这是边渲染的**唯一锚点解析入口**。平台端不应自己从 DTO 猜 node_id，
/// 必须通过此函数把 `StarMapTargetPath` 解析为画布上的形状（矩形或正圆）。
///
/// ## 解析规则
///
/// - **本地 Node/Anchor**（`path.starmap_id == graph.starmap_id && segments.is_empty()`）
///   -> 对应 node layout 矩形（宽高来自 layout；连线交点取矩形边界）。
/// - **深路径**（`path.starmap_id == graph.starmap_id && !segments.is_empty()`）
///   -> 根据第一段定位当前画布上的可见锚点：
///   - **EnterEmbed** -> 平台 scene geometry 的**圆盒**（`is_embed = true`）。
///     Core 只存 `StarMapEmbedDto.position`（左上角）不含宽高，显示锚点必须用
///     平台传入的 `embed_rects`，连线交点取圆周。
///   - **EnterPortal** -> 旧 portal 在 Linux UI 归一到正圆 Embed
///     （UI instanceId `legacy-portal:<nodeId>`）：有归一显示几何时按圆求交；
///     拿不到才退回 portal 所在 node 的 layout 矩形（且确认 node 有 portal）。
/// - **跨层路径**（`path.starmap_id != graph.starmap_id`）
///   -> `CrossLayerPath`，当前画布无法直接定位。
/// - **非几何 target**（Starmap/ChapterRange/Entity）-> `NonGeometricTarget`。
///
/// 返回 `Err(diagnostic)` 表示无法定位，调用方应收集诊断而非静默丢掉。
pub fn resolve_edge_endpoint_anchor(
    path: &StarMapTargetPath,
    graph: &StarMapGraph,
    layout: &StarMapLayout,
    embed_rects: &[StarMapEmbedSceneRect],
    endpoint: &str,
    edge_id: &str,
) -> Result<EndpointShape, EdgeAnchorDiagnostic> {
    use writer_core::starmap::semantic::StarMapTargetDetail;
    use writer_core::starmap::types::reference::StarMapPathSegment;

    let is_local = path.starmap_id == graph.starmap_id && path.segments.is_empty();

    if is_local {
        return match &path.target {
            StarMapTargetDetail::Node { node_id } | StarMapTargetDetail::Anchor { node_id, .. } => {
                // 旧 Portal 节点的可见身份是正圆 Embed（UI 归一到
                // "legacy-portal:<nodeId>"）：有归一显示几何时按圆求交，
                // 不能继续当普通矩形 Node 猜边界。
                let is_portal = graph
                    .nodes
                    .iter()
                    .find(|n| n.id == *node_id)
                    .map(|n| n.portal.is_some())
                    .unwrap_or(false);
                if is_portal {
                    let ui_instance_id = format!("legacy-portal:{}", node_id);
                    if let Some(r) = embed_rects.iter().find(|r| r.instance_id == ui_instance_id) {
                        return Ok(EndpointShape {
                            x: f64::from(r.x),
                            y: f64::from(r.y),
                            width: f64::from(r.width),
                            height: f64::from(r.height),
                            is_embed: true,
                        });
                    }
                    return node_layout_rect(node_id, layout, true).ok_or(EdgeAnchorDiagnostic {
                        edge_id: edge_id.to_string(),
                        endpoint: endpoint.to_string(),
                        reason: EdgeAnchorDiagnosticReason::LocalNodeMissing,
                    });
                }
                node_layout_rect(node_id, layout, false).ok_or(EdgeAnchorDiagnostic {
                    edge_id: edge_id.to_string(),
                    endpoint: endpoint.to_string(),
                    reason: EdgeAnchorDiagnosticReason::LocalNodeMissing,
                })
            }
            _ => Err(EdgeAnchorDiagnostic {
                edge_id: edge_id.to_string(),
                endpoint: endpoint.to_string(),
                reason: EdgeAnchorDiagnosticReason::NonGeometricTarget,
            }),
        };
    }

    // 起点星图不是当前画布的星图 —— 纯跨图引用，无法在当前画布定位。
    if path.starmap_id != graph.starmap_id {
        return Err(EdgeAnchorDiagnostic {
            edge_id: edge_id.to_string(),
            endpoint: endpoint.to_string(),
            reason: EdgeAnchorDiagnosticReason::CrossLayerPath,
        });
    }

    // 深路径：起点是当前 graph 且 segments 非空。
    // 根据第一段定位当前画布上的可见锚点。后续更深层穿越不在当前画布可见，
    // 但第一段的锚点可见，足以绘制边的端点。
    match &path.segments[0] {
        StarMapPathSegment::EnterEmbed { instance_id } => {
            // embed 锚点 = 平台 scene geometry 的圆盒。
            // Core 只存 `StarMapEmbedDto.position`（左上角）不含宽高，不能用来
            // 猜显示锚点。这里从平台传入的 `embed_rects` 按 instance_id 查显示
            // 包围盒，取圆心 + 半径，与 QML 拉线预览一致。
            embed_rects
                .iter()
                .find(|r| r.instance_id == *instance_id)
                .map(|r| EndpointShape {
                    x: f64::from(r.x),
                    y: f64::from(r.y),
                    width: f64::from(r.width),
                    height: f64::from(r.height),
                    is_embed: true,
                })
                .ok_or(EdgeAnchorDiagnostic {
                    edge_id: edge_id.to_string(),
                    endpoint: endpoint.to_string(),
                    reason: EdgeAnchorDiagnosticReason::EmbedMissing,
                })
        }
        StarMapPathSegment::EnterPortal { node_id } => {
            // portal 所在 node 的 layout 锚点；确认 node 确实有 portal。
            let node = graph.nodes.iter().find(|n| n.id == *node_id);
            if node.and_then(|n| n.portal.as_ref()).is_none() {
                return Err(EdgeAnchorDiagnostic {
                    edge_id: edge_id.to_string(),
                    endpoint: endpoint.to_string(),
                    reason: EdgeAnchorDiagnosticReason::PortalMissing,
                });
            }
            // 旧 Portal 在 Linux UI 已经按正圆 Embed 显示：优先用归一后的圆盒几何，
            // 不能继续当普通矩形 Node 猜边界。
            let ui_instance_id = format!("legacy-portal:{}", node_id);
            if let Some(r) = embed_rects.iter().find(|r| r.instance_id == ui_instance_id) {
                return Ok(EndpointShape {
                    x: f64::from(r.x),
                    y: f64::from(r.y),
                    width: f64::from(r.width),
                    height: f64::from(r.height),
                    is_embed: true,
                });
            }
            node_layout_rect(node_id, layout, false).ok_or(EdgeAnchorDiagnostic {
                edge_id: edge_id.to_string(),
                endpoint: endpoint.to_string(),
                reason: EdgeAnchorDiagnosticReason::PortalMissing,
            })
        }
    }
}

/// 查节点 layout 矩形。节点不存在于 layout 时返回 None。
fn node_layout_rect(
    node_id: &str,
    layout: &StarMapLayout,
    is_embed: bool,
) -> Option<EndpointShape> {
    layout
        .nodes
        .iter()
        .find(|n| n.node_id == node_id)
        .map(|n| EndpointShape {
            x: f64::from(n.x),
            y: f64::from(n.y),
            width: f64::from(n.width),
            height: f64::from(n.height),
            is_embed,
        })
}

// ── 端点边界求交（与 Harmony StarMapGeometry 的 edgeEndpointBoundaryPoint 同一语义）──

/// 从 `p` 沿单位方向 `dir` 前进，与端点形状边界的第一个交点。
///
/// Embed 是正圆（线 × 圆周求交），普通 Node 是矩形（线 × 矩形求交）；
/// 正式边与 QML 拉线预览必须使用同一语义，否则松手瞬间端点会跳。
/// 退化输入（无交点）时退回 `p`。
pub fn endpoint_boundary_point(
    shape: &EndpointShape,
    p: (f64, f64),
    dir: (f64, f64),
) -> (f64, f64) {
    if shape.is_embed {
        line_circle_entry(shape, p, dir)
    } else {
        line_rect_entry(shape, p, dir)
    }
}

/// 线 × 圆周：返回沿 `dir` 前进方向与圆的第一个交点（射线进入点）。
/// 半径取短边一半：Embed 是正方形圆盒（radius = 宽 / 2），非正方形只可能来自
/// 兜底几何，取内切圆避免把椭圆当成圆。
fn line_circle_entry(shape: &EndpointShape, p: (f64, f64), dir: (f64, f64)) -> (f64, f64) {
    let (cx, cy) = shape.center();
    let radius = shape.width.min(shape.height) / 2.0;
    let fx = p.0 - cx;
    let fy = p.1 - cy;
    let b = fx * dir.0 + fy * dir.1;
    let c = fx * fx + fy * fy - radius * radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return p;
    }
    let sq = disc.sqrt();
    let t1 = -b - sq;
    let t2 = -b + sq;
    let t = if t1 >= 0.0 { t1 } else { t2 };
    if t < 0.0 {
        return p;
    }
    (p.0 + t * dir.0, p.1 + t * dir.1)
}

/// 线 × 矩形：slab 裁剪取进入点（`p` 已在矩形内时取离开点）。
fn line_rect_entry(shape: &EndpointShape, p: (f64, f64), dir: (f64, f64)) -> (f64, f64) {
    let x1 = shape.x;
    let x2 = shape.x + shape.width;
    let y1 = shape.y;
    let y2 = shape.y + shape.height;

    let (tx_min, tx_max) = if dir.0.abs() > f64::EPSILON {
        let a = (x1 - p.0) / dir.0;
        let b = (x2 - p.0) / dir.0;
        if a < b {
            (a, b)
        } else {
            (b, a)
        }
    } else if p.0 < x1 || p.0 > x2 {
        return p;
    } else {
        (f64::NEG_INFINITY, f64::INFINITY)
    };
    let (ty_min, ty_max) = if dir.1.abs() > f64::EPSILON {
        let a = (y1 - p.1) / dir.1;
        let b = (y2 - p.1) / dir.1;
        if a < b {
            (a, b)
        } else {
            (b, a)
        }
    } else if p.1 < y1 || p.1 > y2 {
        return p;
    } else {
        (f64::NEG_INFINITY, f64::INFINITY)
    };

    let t_min = tx_min.max(ty_min);
    let t_max = tx_max.min(ty_max);
    if t_max < t_min.max(0.0) {
        return p;
    }
    let t = if t_min >= 0.0 { t_min } else { t_max };
    (p.0 + t * dir.0, p.1 + t * dir.1)
}

/// 已解析端点的边，用于渲染计算。
struct ResolvedEdge {
    id: String,
    from: EndpointShape,
    to: EndpointShape,
    from_id: String,
    to_id: String,
    label: Option<String>,
}

/// 路径后续段不可见。旧 Portal 的本地端点和穿越端点都按同一个实例分组。
fn visible_anchor_id(path: &StarMapTargetPath, graph: &StarMapGraph) -> String {
    use writer_core::starmap::semantic::StarMapTargetDetail;
    use writer_core::starmap::types::reference::StarMapPathSegment;
    match path.segments.first() {
        Some(StarMapPathSegment::EnterEmbed { instance_id }) => format!("embed:{instance_id}"),
        Some(StarMapPathSegment::EnterPortal { node_id }) => {
            format!("embed:legacy-portal:{node_id}")
        }
        None => match &path.target {
            StarMapTargetDetail::Node { node_id } | StarMapTargetDetail::Anchor { node_id, .. } => {
                if graph
                    .nodes
                    .iter()
                    .any(|n| n.id == *node_id && n.portal.is_some())
                {
                    format!("embed:legacy-portal:{node_id}")
                } else {
                    format!("node:{node_id}")
                }
            }
            _ => unreachable!("anchor identity requested only for a resolved endpoint"),
        },
    }
}

fn routing_anchor(id: String, shape: EndpointShape) -> Anchor {
    let (x, y) = shape.center();
    Anchor {
        id,
        center: Point { x, y },
        half_width: shape.width / 2.0,
        half_height: shape.height / 2.0,
        shape: if shape.is_embed {
            Shape::Circle
        } else {
            Shape::Rect
        },
    }
}

pub type LabelMetrics = BTreeMap<String, [f64; 2]>;

/// 基于路径锚点解析的边渲染批计算。
///
/// 对每条边，用 [`resolve_edge_endpoint_anchor`] 解析 from/to 端点。
/// 任一端点解析失败则记录诊断并跳过该边（不静默丢掉）。
/// 成功解析的边按原有几何算法渲染。
pub fn compute_edge_renders_from_paths(
    edges: &[writer_core::starmap::types::StarMapEdge],
    graph: &StarMapGraph,
    layout: &StarMapLayout,
    embed_rects: &[StarMapEmbedSceneRect],
    params: &EdgeRenderParams,
) -> EdgeRenderBatch {
    compute_measured_edge_renders(
        edges,
        graph,
        layout,
        embed_rects,
        params,
        &LabelMetrics::new(),
    )
}

pub fn compute_measured_edge_renders(
    edges: &[writer_core::starmap::types::StarMapEdge],
    graph: &StarMapGraph,
    layout: &StarMapLayout,
    embed_rects: &[StarMapEmbedSceneRect],
    params: &EdgeRenderParams,
    labels: &LabelMetrics,
) -> EdgeRenderBatch {
    let mut renders = Vec::new();
    let mut diagnostics = Vec::new();

    let mut resolved_edges: Vec<ResolvedEdge> = Vec::new();

    for edge in edges {
        let from = match resolve_edge_endpoint_anchor(
            &edge.from,
            graph,
            layout,
            embed_rects,
            "from",
            &edge.id,
        ) {
            Ok(p) => p,
            Err(d) => {
                diagnostics.push(d);
                continue;
            }
        };
        let to = match resolve_edge_endpoint_anchor(
            &edge.to,
            graph,
            layout,
            embed_rects,
            "to",
            &edge.id,
        ) {
            Ok(p) => p,
            Err(d) => {
                diagnostics.push(d);
                continue;
            }
        };
        resolved_edges.push(ResolvedEdge {
            id: edge.id.clone(),
            from_id: visible_anchor_id(&edge.from, graph),
            to_id: visible_anchor_id(&edge.to, graph),
            from,
            to,
            label: edge.label.clone(),
        });
    }

    let mut by_id = BTreeMap::new();
    let portal_ids: std::collections::BTreeSet<_> = graph
        .nodes
        .iter()
        .filter(|node| node.portal.is_some())
        .map(|node| node.id.as_str())
        .collect();
    for n in &layout.nodes {
        let id = format!("node:{}", n.node_id);
        if portal_ids.contains(n.node_id.as_str()) {
            continue; // 旧 Portal 的布局副本与归一 Embed 是同一个障碍
        }
        by_id.insert(
            id.clone(),
            routing_anchor(
                id,
                EndpointShape {
                    x: f64::from(n.x),
                    y: f64::from(n.y),
                    width: f64::from(n.width),
                    height: f64::from(n.height),
                    is_embed: false,
                },
            ),
        );
    }
    for e in embed_rects {
        let id = format!("embed:{}", e.instance_id);
        by_id.insert(
            id.clone(),
            routing_anchor(
                id,
                EndpointShape {
                    x: f64::from(e.x),
                    y: f64::from(e.y),
                    width: f64::from(e.width),
                    height: f64::from(e.height),
                    is_embed: true,
                },
            ),
        );
    }
    for edge in &resolved_edges {
        for (id, shape) in [(&edge.from_id, edge.from), (&edge.to_id, edge.to)] {
            by_id
                .entry(id.clone())
                .or_insert_with(|| routing_anchor(id.clone(), shape));
        }
    }
    compute_renders_from_resolved(
        &resolved_edges,
        by_id.into_values().collect(),
        labels,
        params,
        &mut renders,
    );

    EdgeRenderBatch {
        renders,
        diagnostics,
    }
}

/// 拉线候选边的固定渲染 id：只存在于预览计算里，不落库、不与其他边冲突。
pub const PROSPECTIVE_EDGE_ID: &str = "__preview__";

/// 候选边预览：把候选边临时追加到宿主图现有边表，复用正式边的全套几何
/// （Node 矩形 / Embed 圆周、旧 portal 归一、深路径投影、双向边偏移），
/// 只返回候选边自己的 render。
///
/// QML 拉线预览只需要把 prospective LCA 规划出的 from/to 路径交给这里：
/// 预览与松手后的正式边天然同源。已有反向边时，候选边会和正式边一样
/// 进入双向模式并带上 `bidirectional_offset`，预览不会在松手瞬间平移。
pub fn compute_prospective_edge_render(
    from_path: &StarMapTargetPath,
    to_path: &StarMapTargetPath,
    graph: &StarMapGraph,
    layout: &StarMapLayout,
    embed_rects: &[StarMapEmbedSceneRect],
    params: &EdgeRenderParams,
) -> Result<EdgeRender, EdgeAnchorDiagnostic> {
    compute_prospective_batch(
        from_path,
        to_path,
        graph,
        layout,
        embed_rects,
        params,
        &LabelMetrics::new(),
        PROSPECTIVE_EDGE_ID,
    )
    .map(|batch| batch.candidate)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProspectiveBatch {
    pub candidate: EdgeRender,
    pub existing: Vec<EdgeRender>,
}

pub fn compute_prospective_batch(
    from_path: &StarMapTargetPath,
    to_path: &StarMapTargetPath,
    graph: &StarMapGraph,
    layout: &StarMapLayout,
    embed_rects: &[StarMapEmbedSceneRect],
    params: &EdgeRenderParams,
    labels: &LabelMetrics,
    reserved_id: &str,
) -> Result<ProspectiveBatch, EdgeAnchorDiagnostic> {
    let candidate = writer_core::starmap::types::StarMapEdge {
        id: reserved_id.to_string(),
        from: from_path.clone(),
        to: to_path.clone(),
        kind: writer_core::starmap::types::StarMapEdgeKind::RelatedTo,
        label: None,
        payload: None,
        created_at: 0,
        updated_at: 0,
    };
    let mut edges = graph.edges.clone();
    edges.push(candidate);

    let mut batch =
        compute_measured_edge_renders(&edges, graph, layout, embed_rects, params, labels);
    let index = batch.renders.iter().position(|r| r.edge_id == reserved_id);
    match index {
        Some(i) => {
            let candidate = batch.renders.remove(i);
            Ok(ProspectiveBatch {
                candidate,
                existing: batch.renders,
            })
        }
        None => Err(batch
            .diagnostics
            .into_iter()
            .find(|d| d.edge_id == reserved_id)
            .unwrap_or(EdgeAnchorDiagnostic {
                edge_id: reserved_id.to_string(),
                endpoint: "from".to_string(),
                reason: EdgeAnchorDiagnosticReason::LocalNodeMissing,
            })),
    }
}

/// 从已解析端点的边列表计算渲染几何。
fn compute_renders_from_resolved(
    resolved_edges: &[ResolvedEdge],
    anchors: Vec<Anchor>,
    labels: &LabelMetrics,
    params: &EdgeRenderParams,
    renders: &mut Vec<EdgeRender>,
) {
    let by_id: BTreeMap<_, _> = resolved_edges
        .iter()
        .map(|edge| (edge.id.as_str(), edge))
        .collect();
    let pairs: std::collections::BTreeSet<_> = resolved_edges
        .iter()
        .map(|edge| (edge.from_id.as_str(), edge.to_id.as_str()))
        .collect();
    let input = RouteInput {
        anchors,
        edges: resolved_edges
            .iter()
            .map(|edge| {
                let [label_width, label_height] = labels.get(&edge.id).copied().unwrap_or([0., 0.]);
                Edge {
                    id: edge.id.clone(),
                    from: edge.from_id.clone(),
                    to: edge.to_id.clone(),
                    label_width,
                    label_height,
                }
            })
            .collect(),
    };
    for (route, label_fits) in edge_routing::route_with_inline_labels(&input) {
        let Some(edge) = by_id.get(route.id.as_str()) else {
            continue;
        };
        let Some(start) = route.points.first() else {
            continue;
        };
        let Some(end) = route.points.last() else {
            continue;
        };
        let (fx, fy) = edge.from.center();
        let (tx, ty) = edge.to.center();
        let angle = route
            .points
            .windows(2)
            .rev()
            .find_map(|p| {
                let dx = p[1].x - p[0].x;
                let dy = p[1].y - p[0].y;
                (dx.hypot(dy) > 1e-12).then(|| dy.atan2(dx))
            })
            .unwrap_or(0.);
        let half_spread = std::f64::consts::PI / 6.0;
        let al = params.arrow_length;
        renders.push(EdgeRender {
            edge_id: edge.id.clone(),
            from_cx: fx,
            from_cy: fy,
            to_cx: tx,
            to_cy: ty,
            start_x: start.x,
            start_y: start.y,
            end_x: end.x,
            end_y: end.y,
            offset_x: 0.,
            offset_y: 0.,
            arrow_tip_x: end.x,
            arrow_tip_y: end.y,
            arrow_left_x: end.x - al * (angle - half_spread).cos(),
            arrow_left_y: end.y - al * (angle - half_spread).sin(),
            arrow_right_x: end.x - al * (angle + half_spread).cos(),
            arrow_right_y: end.y - al * (angle + half_spread).sin(),
            label_x: route.label.x,
            label_y: route.label.y,
            label: edge.label.clone(),
            label_fits,
            has_bidirectional: edge.from_id != edge.to_id
                && pairs.contains(&(edge.to_id.as_str(), edge.from_id.as_str())),
            points: route
                .points
                .iter()
                .map(|p| PathPoint { x: p.x, y: p.y })
                .collect(),
            from_anchor_id: edge.from_id.clone(),
            to_anchor_id: edge.to_id.clone(),
        });
    }
}

pub fn hit_test_edge_renders(x: f32, y: f32, renders: &[EdgeRender]) -> Option<String> {
    hit_test_edge_renders_with_threshold(x, y, renders, DEFAULT_HIT_THRESHOLD)
}

pub fn hit_test_edge_renders_with_threshold(
    x: f32,
    y: f32,
    renders: &[EdgeRender],
    threshold: f32,
) -> Option<String> {
    hit_test_world(x, y, renders.iter(), threshold)
}

pub(super) fn hit_test_world<'a>(
    x: f32,
    y: f32,
    renders: impl Iterator<Item = &'a EdgeRender>,
    threshold: f32,
) -> Option<String> {
    let mut closest_dist = f64::MAX;
    let mut closest_id = None;
    let threshold = f64::from(threshold);

    for r in renders {
        let dist = distance_to_edge_render(x, y, r);
        if dist < threshold && dist < closest_dist {
            closest_dist = dist;
            closest_id = Some(r.edge_id.clone());
        }
    }

    closest_id
}

/// 屏幕空间边命中：与原生 QSG 顶点使用同一 f64 世界→视口投影、
/// 同一固定像素箭头尺寸和同一命中容差。世界几何仍只来自 `EdgeRender`。
pub fn hit_test_edge_renders_screen(
    x: f64,
    y: f64,
    zoom: f64,
    pan_x: f64,
    pan_y: f64,
    renders: &[EdgeRender],
    threshold_px: f64,
) -> Option<String> {
    hit_test_screen(x, y, zoom, pan_x, pan_y, renders.iter(), threshold_px)
}

pub(super) fn hit_test_screen<'a>(
    x: f64,
    y: f64,
    zoom: f64,
    pan_x: f64,
    pan_y: f64,
    renders: impl Iterator<Item = &'a EdgeRender>,
    threshold_px: f64,
) -> Option<String> {
    if !x.is_finite()
        || !y.is_finite()
        || !zoom.is_finite()
        || zoom <= 0.0
        || !pan_x.is_finite()
        || !pan_y.is_finite()
        || !threshold_px.is_finite()
        || threshold_px <= 0.0
    {
        return None;
    }

    let mut closest_dist = f64::MAX;
    let mut closest_id = None;

    for r in renders {
        let shaft = r
            .segments()
            .map(|(a, b)| {
                point_to_segment_distance_f64(
                    x,
                    y,
                    pan_x + a.x * zoom,
                    pan_y + a.y * zoom,
                    pan_x + b.x * zoom,
                    pan_y + b.y * zoom,
                )
            })
            .fold(f64::MAX, f64::min);

        let tip_x = pan_x + r.arrow_tip_x * zoom;
        let tip_y = pan_y + r.arrow_tip_y * zoom;
        let mut arrow = f64::MAX;
        if let Some((ux, uy)) = r
            .end_tangent()
            .filter(|_| tip_x.is_finite() && tip_y.is_finite())
        {
            let nx = -uy;
            let ny = ux;
            let base_x = tip_x - ux * EDGE_ARROW_LENGTH_PX;
            let base_y = tip_y - uy * EDGE_ARROW_LENGTH_PX;
            let left_x = base_x + nx * EDGE_ARROW_HALF_WIDTH_PX;
            let left_y = base_y + ny * EDGE_ARROW_HALF_WIDTH_PX;
            let right_x = base_x - nx * EDGE_ARROW_HALF_WIDTH_PX;
            let right_y = base_y - ny * EDGE_ARROW_HALF_WIDTH_PX;
            arrow = if point_in_triangle_f64(x, y, tip_x, tip_y, left_x, left_y, right_x, right_y) {
                0.0
            } else {
                point_to_segment_distance_f64(x, y, tip_x, tip_y, left_x, left_y)
                    .min(point_to_segment_distance_f64(
                        x, y, left_x, left_y, right_x, right_y,
                    ))
                    .min(point_to_segment_distance_f64(
                        x, y, right_x, right_y, tip_x, tip_y,
                    ))
            };
        }

        let dist = shaft.min(arrow);
        if dist < threshold_px && dist < closest_dist {
            closest_dist = dist;
            closest_id = Some(r.edge_id.clone());
        }
    }

    closest_id
}

/// 点到"画出来的边"的最短距离：箭杆 + 箭头三角形。
///
/// 箭头是边的一部分（QML 会 fill 出三角形），只测箭杆会在高倍缩放下出现
/// "点在箭头上却点不中"：箭头长 10 world、半角 30°，翼尖离主线可达
/// `10 * sin(30°) = 5 world`，远大于放大后的屏幕折算阈值。
fn distance_to_edge_render(x: f32, y: f32, r: &EdgeRender) -> f64 {
    let px = f64::from(x);
    let py = f64::from(y);
    let shaft = r
        .segments()
        .map(|(a, b)| point_to_segment_distance_f64(px, py, a.x, a.y, b.x, b.y))
        .fold(f64::MAX, f64::min);
    shaft.min(arrow_triangle_distance(px, py, r))
}

/// 点到箭头三角形的距离：在三角形内部为 0，否则取到三条边的最短距离。
fn arrow_triangle_distance(px: f64, py: f64, r: &EdgeRender) -> f64 {
    let (tx, ty) = (r.arrow_tip_x, r.arrow_tip_y);
    let (lx, ly) = (r.arrow_left_x, r.arrow_left_y);
    let (rx, ry) = (r.arrow_right_x, r.arrow_right_y);

    if point_in_triangle_f64(px, py, tx, ty, lx, ly, rx, ry) {
        return 0.0;
    }
    point_to_segment_distance_f64(px, py, tx, ty, lx, ly)
        .min(point_to_segment_distance_f64(px, py, lx, ly, rx, ry))
        .min(point_to_segment_distance_f64(px, py, rx, ry, tx, ty))
}

/// 边几何在生成处保持 f64；命中测试同样不能先落到 f32 再恢复。
fn point_to_segment_distance_f64(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let dx = bx - ax;
    let dy = by - ay;
    let len_sq = dx * dx + dy * dy;
    if len_sq < 1e-20 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let t = (((px - ax) * dx + (py - ay) * dy) / len_sq).clamp(0.0, 1.0);
    let proj_x = ax + t * dx;
    let proj_y = ay + t * dy;
    ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt()
}

fn cross_f64(ux: f64, uy: f64, vx: f64, vy: f64) -> f64 {
    ux * vy - uy * vx
}

fn point_in_triangle_f64(
    px: f64,
    py: f64,
    ax: f64,
    ay: f64,
    bx: f64,
    by: f64,
    cx: f64,
    cy: f64,
) -> bool {
    if cross_f64(bx - ax, by - ay, cx - ax, cy - ay).abs() < 1e-12 {
        return false;
    }
    let d1 = cross_f64(px - ax, py - ay, bx - ax, by - ay);
    let d2 = cross_f64(px - bx, py - by, cx - bx, cy - by);
    let d3 = cross_f64(px - cx, py - cy, ax - cx, ay - cy);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

#[cfg(test)]
mod tests;
