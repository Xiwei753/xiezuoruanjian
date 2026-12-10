use serde::{Deserialize, Serialize};

use std::collections::{HashMap, HashSet};

use crate::starmap::connections::{
    load_graph_edges, load_graph_embeds, route_aware_endpoint_matches, StarMapConnectionInfo,
};
use crate::starmap::graph::resolve::{resolve_status_to_error, GraphResolverContext};
use crate::starmap::navigation::{resolve_navigation_route, StarMapNavigationRoute};
use crate::starmap::semantic::StarMapTargetDetail;
use crate::starmap::types::reference::{StarMapPathSegment, StarMapTargetPath};
use crate::starmap::types::{StarMapEdge, StarMapEmbed, StarMapLink};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgeRelationIndex {
    pub edge_id: String,
    pub from: StarMapTargetPath,
    pub to: StarMapTargetPath,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbedHostIndex {
    pub instance_id: String,
    pub host_path: StarMapTargetPath,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkRelationIndex {
    pub link_id: String,
    pub source: StarMapTargetPath,
    pub target: StarMapTargetPath,
}

/// 提取路径终点引用的**本地图**节点 ID。
///
/// 只有当 `path.starmap_id == host_starmap_id` 且 `path.segments.is_empty()`
/// 时，路径终点的 Node/Anchor 才是"本地图节点引用"，返回其 `node_id`。
///
/// 跨层路径（`segments` 非空或 `starmap_id` 与宿主图不同）的终点 node_id
/// **绝不**返回——它属于另一张星图，把它当成本地 node_id 会破坏 relation_index
/// 的本地引用不变量，导致 `delete_node` 误删跨层引用、prefetch 错误加载等。
pub(crate) fn target_path_node_id<'a>(
    path: &'a StarMapTargetPath,
    host_starmap_id: &str,
) -> Option<&'a str> {
    if path.starmap_id != host_starmap_id || !path.segments.is_empty() {
        return None;
    }
    match &path.target {
        crate::starmap::semantic::StarMapTargetDetail::Node { node_id } => Some(node_id),
        crate::starmap::semantic::StarMapTargetDetail::Anchor { node_id, .. } => Some(node_id),
        _ => None,
    }
}

/// 提取路径**第一段** `EnterPortal` 引用的**本地图**节点 ID。
///
/// 路径起点固定是宿主图。当 `path.starmap_id == host_starmap_id` 且
/// `path.segments` 非空且第一段是 `EnterPortal { node_id }` 时，该
/// `node_id` 属于当前图（即被穿越的 portal 节点），返回它。
///
/// 后续 segment 已经进入别的图，不能拿同名 node_id 当本地图对象。
/// 空 segments 或第一段不是 `EnterPortal` 返回 `None`。
pub(super) fn first_segment_portal_node_id<'a>(
    path: &'a StarMapTargetPath,
    host_starmap_id: &str,
) -> Option<&'a str> {
    if path.starmap_id != host_starmap_id {
        return None;
    }
    match path.segments.first()? {
        crate::starmap::types::reference::StarMapPathSegment::EnterPortal { node_id } => {
            Some(node_id)
        }
        _ => None,
    }
}

/// 提取路径**第一段** `EnterEmbed` 引用的**本地图**嵌入实例 ID。
///
/// 路径起点固定是宿主图。当 `path.starmap_id == host_starmap_id` 且
/// `path.segments` 非空且第一段是 `EnterEmbed { instance_id }` 时，该
/// `instance_id` 属于当前图（即被穿越的 embed 实例），返回它。
///
/// 后续 segment 已经进入别的图，不能拿同名 instance_id 当本地图对象。
/// 空 segments 或第一段不是 `EnterEmbed` 返回 `None`。
pub(super) fn first_segment_embed_instance_id<'a>(
    path: &'a StarMapTargetPath,
    host_starmap_id: &str,
) -> Option<&'a str> {
    if path.starmap_id != host_starmap_id {
        return None;
    }
    match path.segments.first()? {
        crate::starmap::types::reference::StarMapPathSegment::EnterEmbed { instance_id } => {
            Some(instance_id)
        }
        _ => None,
    }
}

/// 提取边关系索引中引用的**本地图**节点 ID。
///
/// `host_starmap_id` 是该边所属星图的 ID。只有 from/to 路径的终点落在
/// `host_starmap_id` 本图（`starmap_id` 匹配且无 segments）时才返回 node_id。
pub(super) fn extract_eri_node_refs<'a>(
    eri: &'a EdgeRelationIndex,
    host_starmap_id: &str,
) -> Vec<&'a str> {
    let mut refs = Vec::new();
    if let Some(id) = target_path_node_id(&eri.from, host_starmap_id) {
        refs.push(id);
    }
    if let Some(id) = target_path_node_id(&eri.to, host_starmap_id) {
        refs.push(id);
    }
    refs
}

/// 提取嵌入宿主索引中引用的**本地图**节点 ID。
///
/// `host_starmap_id` 是该 embed 所属星图的 ID。只有 host_path 终点落在
/// `host_starmap_id` 本图时才返回 node_id。
pub(super) fn extract_ehi_node_refs<'a>(
    ehi: &'a EmbedHostIndex,
    host_starmap_id: &str,
) -> Vec<&'a str> {
    let mut refs = Vec::new();
    if let Some(id) = target_path_node_id(&ehi.host_path, host_starmap_id) {
        refs.push(id);
    }
    refs
}

/// 删除本地 node 或 embed 时需要级联删除的对象 ID 集合。
///
/// 由 `node_cascade_ids` / `embed_cascade_ids` 纯函数计算，
/// store 真实删除和 candidate 模拟删除都复用，避免两套逻辑漂移。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CascadeIds {
    pub edge_ids: Vec<String>,
    pub embed_ids: Vec<String>,
    pub link_ids: Vec<String>,
}

/// 计算删除本地 node 时需要级联删除的 edge/embed/link ID 集合。
///
/// 级联规则（对每条路径检查终点引用 OR 第一段 portal 引用）：
/// - edge: from 或 to 命中被删 node → 级联删 edge。
/// - embed: host_path 命中被删 node → 级联删 embed。
/// - link: source 或 target 命中被删 node → 级联删 link。
///
/// "命中"= `target_path_node_id(path, host) == Some(node_id)`（终点引用）
/// OR `first_segment_portal_node_id(path, host) == Some(node_id)`（第一段
/// portal 引用，即被穿越的 portal 节点就是被删 node）。
///
/// 纯函数：store 真实删除和 candidate 模拟删除都复用，保证两者产生相同
/// 的最终对象集合。
pub(super) fn node_cascade_ids<'a>(
    node_id: &str,
    host_starmap_id: &str,
    edges: impl Iterator<Item = &'a StarMapEdge>,
    embeds: impl Iterator<Item = &'a StarMapEmbed>,
    links: impl Iterator<Item = &'a StarMapLink>,
) -> CascadeIds {
    let mut result = CascadeIds::default();
    for e in edges {
        let from_target = target_path_node_id(&e.from, host_starmap_id);
        let to_target = target_path_node_id(&e.to, host_starmap_id);
        let from_first = first_segment_portal_node_id(&e.from, host_starmap_id);
        let to_first = first_segment_portal_node_id(&e.to, host_starmap_id);
        if from_target == Some(node_id)
            || to_target == Some(node_id)
            || from_first == Some(node_id)
            || to_first == Some(node_id)
        {
            result.edge_ids.push(e.id.clone());
        }
    }
    for em in embeds {
        let host_target = target_path_node_id(&em.host_path, host_starmap_id);
        let host_first = first_segment_portal_node_id(&em.host_path, host_starmap_id);
        if host_target == Some(node_id) || host_first == Some(node_id) {
            result.embed_ids.push(em.instance_id.clone());
        }
    }
    for l in links {
        let s_target = target_path_node_id(&l.source, host_starmap_id);
        let t_target = target_path_node_id(&l.target, host_starmap_id);
        let s_first = first_segment_portal_node_id(&l.source, host_starmap_id);
        let t_first = first_segment_portal_node_id(&l.target, host_starmap_id);
        if s_target == Some(node_id)
            || t_target == Some(node_id)
            || s_first == Some(node_id)
            || t_first == Some(node_id)
        {
            result.link_ids.push(l.link_id.clone());
        }
    }
    result
}

/// 计算删除本地 embed instance 时需要级联删除的 edge/embed/link ID 集合。
///
/// 级联规则（对每条路径检查第一段 embed 引用）：
/// - edge: from 或 to 第一段 `EnterEmbed` 命中被删 instance → 级联删 edge。
/// - embed: host_path 第一段 `EnterEmbed` 命中被删 instance → 级联删 embed
///   （排除被删 instance 自己，避免自删）。
/// - link: source 或 target 第一段 `EnterEmbed` 命中 → 级联删 link。
///
/// "命中"= `first_segment_embed_instance_id(path, host) == Some(instance_id)`。
/// 只看第一段：路径起点固定是宿主图，第一段对象才属于当前图；后续 segment
/// 已经进入别的图。
///
/// 纯函数：store 真实删除和 candidate 模拟删除都复用。
pub(super) fn embed_cascade_ids<'a>(
    instance_id: &str,
    host_starmap_id: &str,
    edges: impl Iterator<Item = &'a StarMapEdge>,
    embeds: impl Iterator<Item = &'a StarMapEmbed>,
    links: impl Iterator<Item = &'a StarMapLink>,
) -> CascadeIds {
    let mut result = CascadeIds::default();
    for e in edges {
        let from_first = first_segment_embed_instance_id(&e.from, host_starmap_id);
        let to_first = first_segment_embed_instance_id(&e.to, host_starmap_id);
        if from_first == Some(instance_id) || to_first == Some(instance_id) {
            result.edge_ids.push(e.id.clone());
        }
    }
    for em in embeds {
        // 排除被删 instance 自己：自引用的 embed 由 validate_graph 拒绝，
        // 但此处仍防御性跳过，避免级联误删自己。
        if em.instance_id == instance_id {
            continue;
        }
        let host_first = first_segment_embed_instance_id(&em.host_path, host_starmap_id);
        if host_first == Some(instance_id) {
            result.embed_ids.push(em.instance_id.clone());
        }
    }
    for l in links {
        let s_first = first_segment_embed_instance_id(&l.source, host_starmap_id);
        let t_first = first_segment_embed_instance_id(&l.target, host_starmap_id);
        if s_first == Some(instance_id) || t_first == Some(instance_id) {
            result.link_ids.push(l.link_id.clone());
        }
    }
    result
}

/// 统一级联删除起点：待删除的本地 Node 或 Embed 实例。
///
/// 由 [`cascade_closure_plan`] 接收，计算传递级联闭包——删除该对象后，
/// 因路径失效而连带删除的所有 Edge/Embed/Link。
#[derive(Debug, Clone)]
pub enum CascadeOrigin {
    /// 删除本地节点 `node_id`。
    Node(String),
    /// 删除本地嵌入实例 `instance_id`。
    Embed(String),
}

/// 统一级联闭包规划：计算删除 Node 或 Embed 后，传递级联会删除的全部对象。
///
/// 现有 [`node_cascade_ids`] / [`embed_cascade_ids`] 只做一次级联计算，
/// 不处理传递级联：删除 node n 会级联删 embed e，但如果 e 的删除又应该
/// 级联删其他 embed/edge（以其为第一段 `EnterEmbed` 的路径），旧实现不会继续扩展。
///
/// 本函数循环扩展直到不动点：对每个被删 Embed，继续计算它的
/// [`embed_cascade_ids`]，把新增的被删 Embed 加入待处理队列，直到没有新增。
/// 用 visited 集合防止无限循环。
///
/// 只有被删 Embed 会引起下一层级联——删除 Edge/Link 不会让其他
/// 对象的路径失效（它们只是路径的载体，不是路径入口）；删除 Embed 会让
/// 穿越它（第一段 `EnterEmbed`）的路径失效，因此需要继续扩展。
///
/// 输出 [`CascadeIds`] 包含本轮会删除的全部 Edge/Embed/Link ID
/// （不含 origin 本身）。纯函数：store 真实删除和 candidate 模拟删除都复用，
/// 保证两者产生相同的最终对象集合。
pub(super) fn cascade_closure_plan<'a>(
    origin: &CascadeOrigin,
    host_starmap_id: &str,
    edges: impl IntoIterator<Item = &'a StarMapEdge>,
    embeds: impl IntoIterator<Item = &'a StarMapEmbed>,
    links: impl IntoIterator<Item = &'a StarMapLink>,
) -> CascadeIds {
    use std::collections::HashSet;

    // 收集成 Vec 以支持多次迭代（循环扩展需要反复扫描）。
    let edges: Vec<&StarMapEdge> = edges.into_iter().collect();
    let embeds: Vec<&StarMapEmbed> = embeds.into_iter().collect();
    let links: Vec<&StarMapLink> = links.into_iter().collect();

    let mut edge_ids: HashSet<String> = HashSet::new();
    let mut embed_ids: HashSet<String> = HashSet::new();
    let mut link_ids: HashSet<String> = HashSet::new();

    // 已计算过 embed_cascade_ids 的被删 Embed，防止无限循环。
    let mut visited_embeds: HashSet<String> = HashSet::new();
    // 待处理的被删 Embed 队列。
    let mut pending_embeds: Vec<String> = Vec::new();

    // 合并一次级联结果中的 edge/link，返回该级联产生的 embed_ids
    // （调用方负责 embed_ids 去重和 pending_embeds 入队，避免闭包同时
    // 可变借用 pending_embeds 导致后续 pop 冲突）。
    let mut merge_non_embed = |cascade: CascadeIds| {
        for id in cascade.edge_ids {
            edge_ids.insert(id);
        }
        for id in cascade.link_ids {
            link_ids.insert(id);
        }
        cascade.embed_ids
    };

    // 第一步：根据 origin 计算直接级联。
    let direct = match origin {
        CascadeOrigin::Node(node_id) => node_cascade_ids(
            node_id,
            host_starmap_id,
            edges.iter().copied(),
            embeds.iter().copied(),
            links.iter().copied(),
        ),
        CascadeOrigin::Embed(instance_id) => embed_cascade_ids(
            instance_id,
            host_starmap_id,
            edges.iter().copied(),
            embeds.iter().copied(),
            links.iter().copied(),
        ),
    };
    for id in merge_non_embed(direct) {
        if embed_ids.insert(id.clone()) {
            pending_embeds.push(id);
        }
    }

    // 循环扩展：对每个被删 Embed 继续计算它的级联，直到不动点。
    while let Some(embed_id) = pending_embeds.pop() {
        if !visited_embeds.insert(embed_id.clone()) {
            continue;
        }
        let cascade = embed_cascade_ids(
            &embed_id,
            host_starmap_id,
            edges.iter().copied(),
            embeds.iter().copied(),
            links.iter().copied(),
        );
        for id in merge_non_embed(cascade) {
            if embed_ids.insert(id.clone()) {
                pending_embeds.push(id);
            }
        }
    }

    CascadeIds {
        edge_ids: edge_ids.into_iter().collect(),
        embed_ids: embed_ids.into_iter().collect(),
        link_ids: link_ids.into_iter().collect(),
    }
}

// ---------------------------------------------------------------------------
// 统一全图引用扫描 / 反向依赖索引
// ---------------------------------------------------------------------------

/// 跨画布引用的来源对象类型。
///
/// 标识引用来自哪种对象（Edge/Link/Embed）的哪个端点，
/// 用于删除保护时定位具体的外部依赖。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CrossCanvasRefSourceKind {
    /// Edge 的 from 端。
    EdgeFrom,
    /// Edge 的 to 端。
    EdgeTo,
    /// Link 的 source 端。
    LinkSource,
    /// Link 的 target 端。
    LinkTarget,
    /// Embed 的 host_path。
    EmbedHostPath,
}

/// 全类型跨画布引用信息：其他图中持有的、指向当前图目标的引用。
///
/// 由 `PathDependencyIndex::query_dependents` 的删除保护查询产出
///（见 `facade::starmap_ops::graph::collect_external_refs`），收录 Edge 两端、
/// Link 两端、Embed host_path 的路径引用，用于删除
/// Node（含 Anchor/Portal）、删除 Embed 以及修改 Portal/Embed 路由前的
/// 外部依赖检查，覆盖所有路径引用来源，确保跨图语义完整。
#[derive(Debug, Clone)]
pub struct AllCrossCanvasReferenceInfo {
    /// 引用所在的宿主星图 ID。
    pub owner_starmap_id: String,
    /// 引用来源类型（Edge/Link/Embed 的哪个端点）。
    pub source_kind: CrossCanvasRefSourceKind,
    /// 引用来源对象 ID（edge_id / link_id / instance_id）。
    pub source_id: String,
    /// 被引用的路径。
    pub referenced_path: StarMapTargetPath,
    pub label: Option<String>,
}

// ---------------------------------------------------------------------------
// 反向依赖索引（修改4：派生倒排表）
// ---------------------------------------------------------------------------

/// 路径依赖来源：产生某条依赖事实的具体引用对象。
///
/// 记入 [`PathDependencyIndex`] 的每条 entry 都携带完整来源信息，
/// 删除保护据此返回"具体宿主、引用类型、引用 ID"，而不只是布尔拒绝。
#[derive(Debug, Clone)]
pub struct PathDependencySource {
    /// 引用所在的宿主星图 ID（Edge/Link/Embed 所属图）。
    pub owner_starmap_id: String,
    /// 引用来源类型（Edge/Link/Embed 的哪个端点）。
    pub source_kind: CrossCanvasRefSourceKind,
    /// 引用来源对象 ID（edge_id / link_id / instance_id）。
    pub source_id: String,
    /// 被引用的路径。
    pub referenced_path: StarMapTargetPath,
    pub label: Option<String>,
    /// 仅当该来源路径终点为 `Anchor` 时有值，用于精确删除单个 anchor 的依赖检查。
    pub target_anchor_id: Option<String>,
}

/// 倒排表 key：`(host_starmap_id, kind, object_id)`。
type DependencyKey = (
    String,
    crate::starmap::graph::resolve::PathDependencyKind,
    String,
);

/// 来源反查 key：`(owner_starmap_id, source_kind, source_id)`。
type SourceKey = (String, CrossCanvasRefSourceKind, String);

/// 判断 `source` 是否与给定的 `(owner, kind, id)` 完全匹配。
///
/// 供 [`PathDependencyIndex::remove_source`] 的 `retain` 谓词使用，
/// 提取为独立函数以避免闭包嵌套过深。
fn is_same_source(
    s: &PathDependencySource,
    owner_starmap_id: &str,
    source_kind: &CrossCanvasRefSourceKind,
    source_id: &str,
) -> bool {
    s.owner_starmap_id == owner_starmap_id
        && &s.source_kind == source_kind
        && s.source_id == source_id
}

/// One rebuild-local snapshot of the persisted links, keyed by repository and
/// source canvas. A project can own hundreds of canvases, but each uses the
/// same annotations directory. Reading it once per canvas repeatedly opens and
/// deserializes every link; rebuilding the reverse index must read it once per
/// repository instead. Fully loaded graph overlays still win over disk.
#[derive(Default)]
struct IndexCanvasLinks {
    by_repository: HashMap<String, HashMap<String, Vec<StarMapLink>>>,
}

impl IndexCanvasLinks {
    fn load_for_canvas(
        &mut self,
        context: &GraphResolverContext,
        starmap_id: &str,
    ) -> crate::error::Result<Vec<StarMapLink>> {
        if let Some(graph) = context.overlays.get(starmap_id) {
            return Ok(graph.links.clone());
        }
        let store = super::link_repository::annotation_store_for_canvas_at(
            &context.app_data_root,
            starmap_id,
        )?;
        let canvases = match self.by_repository.entry(store.project_id().to_owned()) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let mut canvases: HashMap<String, Vec<StarMapLink>> = HashMap::new();
                for record in store.list_links()? {
                    let Some(owner) = record.source.starmap_id() else {
                        continue;
                    };
                    // project_object_link only projects a link for its source canvas.
                    // A target-only lookup cannot produce a projected link.
                    if let Some(link) = super::link_repository::project_object_link(owner, &record)
                    {
                        canvases.entry(owner.to_owned()).or_default().push(link);
                    }
                }
                entry.insert(canvases)
            }
        };
        Ok(canvases.get(starmap_id).cloned().unwrap_or_default())
    }
}

/// 反向依赖索引：按 `(host_starmap_id, kind, object_id)` 查询依赖该对象的路径来源。
///
/// 这是从星图真实数据派生的可重建查询结构，图对象仍是唯一事实来源。
/// 删除保护（节点/Embed/Portal/Anchor）与关联查询都走这**同一个**查询入口，
/// 不保留 facade/connections/relation_index 三套各自遍历全图的业务扫描。
///
/// 建索引用 [`PathDependencyIndex::build`]，查询用 [`PathDependencyIndex::query_dependents`]。
#[derive(Debug, Clone, Default)]
pub struct PathDependencyIndex {
    entries: std::collections::HashMap<DependencyKey, Vec<PathDependencySource>>,
    /// 来源反查表：`(owner_starmap_id, source_kind, source_id) → Vec<dependency-key>`。
    ///
    /// [`remove_source`] 据此精准定位受影响的倒排表 key，只在这些 key 的 Vec 中
    /// retain 移除该来源，不再遍历整个 `entries`。`add_path` /
    /// [`replace_source_facts`] 插入新 entry 时同步维护。
    source_to_keys: std::collections::HashMap<SourceKey, Vec<DependencyKey>>,
}

impl PathDependencyIndex {
    /// 从所有星图数据重建反向依赖索引。
    ///
    /// 遍历每张星图的 Edge 两端、Link 两端、Embed host_path，
    /// 对每条路径调用 [`extract_path_dependency_facts`] 提取全部依赖事实
    /// （途中穿越 + 终点），按 `(host_starmap_id, kind, object_id)` 入倒排表。
    ///
    /// 读取错误（磁盘 IO、JSON 解析、schema 版本不兼容）逐层用 `?` 传播，
    /// 不把读取失败伪装成"无依赖"。
    pub fn build(
        context: &GraphResolverContext,
        starmap_ids: &[String],
    ) -> crate::error::Result<PathDependencyIndex> {
        Self::build_internal(context, starmap_ids, None)
    }

    /// Cold Embed deletion only needs traversal dependencies for the affected instance IDs.
    /// The caller must not cache this partial index as a complete one.
    pub(crate) fn build_for_embed_deletion(
        context: &GraphResolverContext,
        starmap_ids: &[String],
        embed_ids: &HashSet<String>,
    ) -> crate::error::Result<PathDependencyIndex> {
        Self::build_internal(context, starmap_ids, Some(embed_ids))
    }

    fn build_internal(
        context: &GraphResolverContext,
        starmap_ids: &[String],
        embed_ids: Option<&HashSet<String>>,
    ) -> crate::error::Result<PathDependencyIndex> {
        let mut index = PathDependencyIndex::default();
        let mut canvas_links = IndexCanvasLinks::default();

        for starmap_id in starmap_ids {
            // Edge 两端
            for edge in load_graph_edges(context, starmap_id)? {
                index.add_path(
                    starmap_id,
                    CrossCanvasRefSourceKind::EdgeFrom,
                    &edge.id,
                    &edge.from,
                    &edge.label,
                    context,
                    embed_ids,
                )?;
                index.add_path(
                    starmap_id,
                    CrossCanvasRefSourceKind::EdgeTo,
                    &edge.id,
                    &edge.to,
                    &edge.label,
                    context,
                    embed_ids,
                )?;
            }

            // Link 两端（来自 annotations 链接投影，不读星图包内链接文件）
            for link in canvas_links.load_for_canvas(context, starmap_id)? {
                index.add_path(
                    starmap_id,
                    CrossCanvasRefSourceKind::LinkSource,
                    &link.link_id,
                    &link.source,
                    &link.label,
                    context,
                    embed_ids,
                )?;
                index.add_path(
                    starmap_id,
                    CrossCanvasRefSourceKind::LinkTarget,
                    &link.link_id,
                    &link.target,
                    &link.label,
                    context,
                    embed_ids,
                )?;
            }

            // Embed host_path
            for embed in load_graph_embeds(context, starmap_id)? {
                index.add_path(
                    starmap_id,
                    CrossCanvasRefSourceKind::EmbedHostPath,
                    &embed.instance_id,
                    &embed.host_path,
                    &embed.label,
                    context,
                    embed_ids,
                )?;
            }
        }

        Ok(index)
    }

    /// 把单条路径的依赖事实加入倒排表。
    fn add_path(
        &mut self,
        owner_starmap_id: &str,
        source_kind: CrossCanvasRefSourceKind,
        source_id: &str,
        path: &StarMapTargetPath,
        label: &Option<String>,
        context: &GraphResolverContext,
        embed_ids: Option<&HashSet<String>>,
    ) -> crate::error::Result<()> {
        let prefix;
        let checked_path = if let Some(ids) = embed_ids {
            let Some(last_match) = path.segments.iter().rposition(|segment| {
                matches!(segment, StarMapPathSegment::EnterEmbed { instance_id } if ids.contains(instance_id))
            }) else {
                return Ok(());
            };
            // Resolve the prefix to learn the actual owner of each instance. Do not
            // dereference a terminal node/anchor or a suffix after the last possible match.
            prefix = StarMapTargetPath {
                starmap_id: path.starmap_id.clone(),
                segments: path.segments[..=last_match].to_vec(),
                target: StarMapTargetDetail::Starmap,
            };
            &prefix
        } else {
            path
        };
        let facts =
            crate::starmap::graph::resolve::extract_path_dependency_facts(context, checked_path)?;
        self.insert_facts(owner_starmap_id, source_kind, source_id, path, label, facts);
        Ok(())
    }

    /// 根据已计算好的依赖事实插入倒排表 entry，同步维护 [`source_to_keys`]。
    ///
    /// 纯内存操作，不可失败。由 [`add_path`]（从磁盘提取事实）和
    /// [`replace_source_facts`]（接收外部预计算事实）复用，保证两条插入路径
    /// 产生完全相同的索引状态，不漂移成两套逻辑。
    fn insert_facts(
        &mut self,
        owner_starmap_id: &str,
        source_kind: CrossCanvasRefSourceKind,
        source_id: &str,
        path: &StarMapTargetPath,
        label: &Option<String>,
        facts: Vec<crate::starmap::graph::resolve::PathDependencyFact>,
    ) {
        let source_key = (
            owner_starmap_id.to_string(),
            source_kind.clone(),
            source_id.to_string(),
        );
        for fact in facts {
            let dep_key = (
                fact.host_starmap_id.clone(),
                fact.kind.clone(),
                fact.object_id.clone(),
            );
            self.entries
                .entry(dep_key.clone())
                .or_default()
                .push(PathDependencySource {
                    owner_starmap_id: owner_starmap_id.to_string(),
                    source_kind: source_kind.clone(),
                    source_id: source_id.to_string(),
                    referenced_path: path.clone(),
                    label: label.clone(),
                    target_anchor_id: fact.anchor_id.clone(),
                });
            self.source_to_keys
                .entry(source_key.clone())
                .or_default()
                .push(dep_key);
        }
    }

    /// 查询依赖指定对象的所有路径来源。
    ///
    /// 返回的切片借用 `self`。删除节点时同时查 `NodeTarget`、`AnchorTarget`、
    /// `PortalTraversal`；删除 Embed 时查 `EmbedTraversal`；修改 Portal 时查
    /// `PortalTraversal`；删除单个 Anchor 时查 `AnchorTarget` 并按 `target_anchor_id` 过滤。
    /// `CanvasEndpoint` 用于 `collect_candidate_edge_owners` 按最终画布 ID 收集
    /// Edge 来源，覆盖 Starmap / ChapterRange / Entity 等非 Node/Anchor
    /// 终点（问题1）。
    pub fn query_dependents(
        &self,
        host_starmap_id: &str,
        kind: &crate::starmap::graph::resolve::PathDependencyKind,
        object_id: &str,
    ) -> &[PathDependencySource] {
        match self.entries.get(&(
            host_starmap_id.to_string(),
            kind.clone(),
            object_id.to_string(),
        )) {
            Some(v) => v.as_slice(),
            None => &[],
        }
    }

    /// 查询依赖指定对象的所有路径来源（[`query_dependents`] 的语义别名）。
    ///
    /// 暴露给 facade 层的持久化索引接口，供删除保护和关联查询使用。
    pub fn dependents_of(
        &self,
        host_starmap_id: &str,
        kind: &crate::starmap::graph::resolve::PathDependencyKind,
        object_id: &str,
    ) -> &[PathDependencySource] {
        self.query_dependents(host_starmap_id, kind, object_id)
    }

    /// 按来源对象 `(owner_starmap_id, source_kind, source_id)` 移除该来源的所有依赖事实。
    ///
    /// 增删改操作后增量更新索引：先移除旧来源产生的全部 entry，再插入新来源
    /// 的 entry（见 [`add_or_replace_source`]）。避免每次从零扫描全库重建索引。
    ///
    /// 通过 [`source_to_keys`] 反查表精准定位受影响的倒排表 key，只在这些 key
    /// 的 Vec 中 retain 移除该来源，不再遍历整个 `entries`（问题4）。retain 后
    /// 变空的 key 在循环中即时 `remove`，不扫全表（问题3）。
    pub fn remove_source(
        &mut self,
        owner_starmap_id: &str,
        source_kind: &CrossCanvasRefSourceKind,
        source_id: &str,
    ) {
        let source_key = (
            owner_starmap_id.to_string(),
            source_kind.clone(),
            source_id.to_string(),
        );
        let Some(affected_keys) = self.source_to_keys.remove(&source_key) else {
            return;
        };
        for dep_key in affected_keys {
            // 先在借用作用域内 retain，记录是否变空；释放借用后再 remove，
            // 避免 `get_mut` 的可变借用与 `entries.remove` 冲突。
            let should_remove = if let Some(sources) = self.entries.get_mut(&dep_key) {
                sources.retain(|s| !is_same_source(s, owner_starmap_id, source_kind, source_id));
                sources.is_empty()
            } else {
                false
            };
            // 即时删除已空的 key，不扫全表（问题3）。
            if should_remove {
                self.entries.remove(&dep_key);
            }
        }
    }

    /// 两阶段更新的第一阶段：纯计算新路径产生的依赖事实，不修改索引。
    ///
    /// 调用 [`extract_path_dependency_facts`] 提取事实。可能失败（路径解析错误、
    /// 磁盘 IO、schema 不兼容），失败时索引保持不变——这是两阶段接口相对
    /// [`add_or_replace_source`] 的核心优势：facade 层可以先写 Store 再调
    /// [`replace_source_facts`]，prepare 失败时 Store 与索引不会分叉（问题2）。
    ///
    /// 虽然不读 `self`，但作为方法暴露以保持两阶段接口 `(prepare, replace)` 的
    /// 对称调用形式。
    pub fn prepare_source_facts(
        &self,
        path: &StarMapTargetPath,
        context: &GraphResolverContext,
    ) -> crate::error::Result<Vec<crate::starmap::graph::resolve::PathDependencyFact>> {
        crate::starmap::graph::resolve::extract_path_dependency_facts(context, path)
    }

    /// 两阶段更新的第二阶段：用预计算的事实替换该来源的全部依赖事实。
    ///
    /// 只更新内存哈希，**不可失败**（返回 `()`）。先移除该来源的所有旧 entry
    /// （通过 [`remove_source`] + [`source_to_keys`] 精准定位），再根据 `facts`
    /// 插入新 entry（通过 [`insert_facts`] 同步维护反查表）。
    ///
    /// 与 [`prepare_source_facts`] 配合使用：facade 层先 prepare 得到 facts，
    /// 成功后写 Store，再调本方法更新索引。prepare 失败时索引和 Store 都不变。
    pub fn replace_source_facts(
        &mut self,
        owner_starmap_id: &str,
        source_kind: CrossCanvasRefSourceKind,
        source_id: &str,
        path: &StarMapTargetPath,
        label: &Option<String>,
        facts: Vec<crate::starmap::graph::resolve::PathDependencyFact>,
    ) {
        self.remove_source(owner_starmap_id, &source_kind, source_id);
        self.insert_facts(owner_starmap_id, source_kind, source_id, path, label, facts);
    }

    /// 先按 `(owner, kind, source_id)` 移除该来源的所有旧依赖事实，再插入新依赖事实。
    ///
    /// 增删改操作后增量更新索引的统一入口：Edge/Link/Embed 的 from/to/
    /// source/host_path 变更后，先用本方法移除旧路径产生的全部 entry，再插入
    /// 新路径的 entry。避免每次从零扫描全库重建索引。
    ///
    /// 内部走两阶段 [`prepare_source_facts`] + [`replace_source_facts`]：
    /// prepare 失败时索引保持不变（旧 entry 不丢失），读取错误通过 `?` 向上
    /// 传播，不吞成"无依赖"（问题2）。
    pub fn add_or_replace_source(
        &mut self,
        owner_starmap_id: &str,
        source_kind: CrossCanvasRefSourceKind,
        source_id: &str,
        path: &StarMapTargetPath,
        label: &Option<String>,
        context: &GraphResolverContext,
    ) -> crate::error::Result<()> {
        let facts = self.prepare_source_facts(path, context)?;
        self.replace_source_facts(owner_starmap_id, source_kind, source_id, path, label, facts);
        Ok(())
    }

    /// 基于索引查询与特定画布相关的所有连接（问题4）。
    ///
    /// 语义等价于“加载所有相关祖先图后逐边匹配”的旧扫描实现（该旧实现已被
    /// 本索引查询取代并从 `connections` 模块删除）：
    /// 返回当前画布的所有 Edge，以及存于祖先图但至少一端 route-aware 落在
    /// 当前画布的 Edge。区别在于本方法从反向依赖索引获取候选 Edge 来源，
    /// 只加载索引表明与当前画布相关的祖先图，而非逐 Edge 加载所有祖先图。
    ///
    /// ## 算法
    ///
    /// 1. 解析 route 得到当前画布与祖先链。
    /// 2. 从索引收集候选祖先图集合：倒排表中 `host_starmap_id == current`
    ///    的 entry（路径穿越/指向当前画布对象）的 Edge 来源所在图。
    /// 3. 当前图：加载全部边并加入结果。
    /// 4. 祖先图：仅当在候选集合中才加载，对每条边做 route-aware 匹配
    ///    （复用 [`route_aware_endpoint_matches`]），匹配的加入结果。
    ///
    /// 候选集合是保守上界——索引的 `host == current` 只表示路径经过当前画布
    /// 对象，不保证 segments 后缀与 route 一致；route-aware 匹配做精确过滤。
    /// 这样既避免遍历所有祖先图，又保证结果与全表扫描完全一致。
    ///
    /// 读取失败（磁盘 IO、JSON 解析、schema 版本不兼容）时返回 `Err`，
    /// 不把读取失败伪装成"没有连接"。
    pub fn query_connections_for_canvas(
        &self,
        route: &StarMapNavigationRoute,
        context: &GraphResolverContext,
    ) -> crate::error::Result<Vec<StarMapConnectionInfo>> {
        let location = resolve_navigation_route(context, route).map_err(resolve_status_to_error)?;
        let current_starmap_id = &location.current_starmap_id;
        let last_idx = location.traversed_starmap_ids.len().saturating_sub(1);

        // 从索引收集候选祖先图：倒排表中 host == current 的 Edge 来源所在图。
        // 这些图持有路径穿越/指向当前画布对象的边，是唯一可能与当前画布相关
        // 的祖先图；不在候选集合中的祖先图无需加载边文件。
        let candidate_owners = self.collect_candidate_edge_owners(current_starmap_id);

        let mut results = Vec::new();

        for (i, ancestor_starmap_id) in location.traversed_starmap_ids.iter().enumerate() {
            let is_current_canvas = i == last_idx;
            // 当前图：总是加载（包含所有边）。祖先图：仅当索引表明它有边
            // 指向/穿越当前画布才加载，避免遍历所有祖先图。
            if !is_current_canvas && !candidate_owners.contains(ancestor_starmap_id) {
                continue;
            }

            let edges = load_graph_edges(context, ancestor_starmap_id)?;
            results.extend(Self::collect_connections_from_edges(
                &edges,
                ancestor_starmap_id,
                is_current_canvas,
                route,
                i,
            ));
        }

        Ok(results)
    }

    /// 按终点 target 查询指向该 target 的所有连接（索引版）。
    ///
    /// 替代逐 Edge 加载所有祖先图的旧扫描实现。
    ///
    /// 先解析 route 得到当前画布与祖先链，再从索引收集候选祖先图
    ///（CanvasEndpoint + 按 target 类型的 NodeTarget/AnchorTarget），
    /// 只加载当前图与候选祖先图的边文件，对每条边做 route-aware 匹配
    ///（复用 [`route_aware_endpoint_matches`]，带 `Some(target)` 精确过滤）。
    ///
    /// 候选集合是保守上界——索引只表示路径经过/指向当前画布对象，
    /// 不保证 segments 后缀与 route 一致；route-aware 匹配做精确过滤。
    ///
    /// 读取错误通过 `?` 向上传播，不吞成"没有连接"。
    pub fn query_connections_for_target(
        &self,
        route: &StarMapNavigationRoute,
        target: &StarMapTargetDetail,
        context: &GraphResolverContext,
    ) -> crate::error::Result<Vec<StarMapConnectionInfo>> {
        let location = resolve_navigation_route(context, route).map_err(resolve_status_to_error)?;
        let current_starmap_id = &location.current_starmap_id;
        let last_idx = location.traversed_starmap_ids.len().saturating_sub(1);

        // 从索引收集候选祖先图：CanvasEndpoint + 按 target 类型的 NodeTarget/AnchorTarget
        let candidate_owners =
            self.collect_candidate_edge_owners_for_target(current_starmap_id, target);

        let mut results = Vec::new();

        for (i, ancestor_starmap_id) in location.traversed_starmap_ids.iter().enumerate() {
            let is_current_canvas = i == last_idx;
            // 当前图：总是加载。祖先图：仅当索引表明它有边指向/穿越当前画布才加载。
            if !is_current_canvas && !candidate_owners.contains(ancestor_starmap_id) {
                continue;
            }

            let edges = load_graph_edges(context, ancestor_starmap_id)?;
            results.extend(Self::collect_connections_from_edges_for_target(
                &edges,
                ancestor_starmap_id,
                route,
                i,
                target,
            ));
        }

        Ok(results)
    }

    /// 从一组边收集连接信息（target 查询版）。
    ///
    /// 对每条边做 route-aware 匹配（带 `Some(target)` 精确过滤），
    /// from 或 to 匹配的加入结果。
    fn collect_connections_from_edges_for_target(
        edges: &[StarMapEdge],
        ancestor_starmap_id: &str,
        route: &StarMapNavigationRoute,
        route_start_idx: usize,
        target: &StarMapTargetDetail,
    ) -> Vec<StarMapConnectionInfo> {
        let route_from_ancestor = &route.segments[route_start_idx..];
        let mut results = Vec::new();
        for edge in edges {
            let from_matches = route_aware_endpoint_matches(
                &edge.from,
                ancestor_starmap_id,
                route_from_ancestor,
                Some(target),
            );
            let to_matches = route_aware_endpoint_matches(
                &edge.to,
                ancestor_starmap_id,
                route_from_ancestor,
                Some(target),
            );
            if from_matches || to_matches {
                results.push(Self::edge_to_connection_info(edge, ancestor_starmap_id));
            }
        }
        results
    }

    /// 从倒排表收集候选祖先图：`host_starmap_id == current` 的 Edge 来源所在图。
    ///
    /// 这些图持有路径穿越/指向当前画布对象的边，是唯一可能与当前画布相关
    /// 的祖先图；不在候选集合中的祖先图无需加载边文件。
    ///
    /// 实现用 `CanvasEndpoint` 定点查询（`query_dependents`）做 O(1) 命中，
    /// 不再遍历 `self.entries` 全表。`CanvasEndpoint` 事实由
    /// `extract_path_dependency_facts` 在路径成功到达终点画布时产出，
    /// `host_starmap_id` 和 `object_id` 均为最终画布 ID，覆盖
    /// Starmap / ChapterRange / Entity 等非 Node/Anchor 终点。
    fn collect_candidate_edge_owners(&self, current_starmap_id: &str) -> HashSet<String> {
        let mut owners: HashSet<String> = HashSet::new();
        // 用 CanvasEndpoint 定点查询，O(1) 命中，不遍历全表（问题3）。
        // CanvasEndpoint 事实由 extract_path_dependency_facts 在路径成功到达终点画布时产出，
        // host_starmap_id 和 object_id 均为最终画布 ID。
        // 覆盖 Starmap / ChapterRange / Entity 等非 Node/Anchor 终点。
        let sources = self.query_dependents(
            current_starmap_id,
            &crate::starmap::graph::resolve::PathDependencyKind::CanvasEndpoint,
            current_starmap_id,
        );
        owners.extend(
            sources
                .iter()
                .filter(|s| {
                    matches!(
                        s.source_kind,
                        CrossCanvasRefSourceKind::EdgeFrom | CrossCanvasRefSourceKind::EdgeTo
                    )
                })
                .map(|s| s.owner_starmap_id.clone()),
        );
        owners
    }

    /// 从倒排表收集候选祖先图（target 查询版）：按目标端点来源键精确索引到 Edge ID。
    ///
    /// `query_connections_for_target` 使用。候选集合是保守上界——
    /// route-aware 匹配做精确过滤，不漏线。
    ///
    /// ## 精确索引（issue #902 第八轮复核性能优化）
    ///
    /// 不再先无条件合并整张画布的所有 `CanvasEndpoint` Edge owners。改为按目标
    /// 端点来源键定点提取候选：
    ///
    /// - `Node` / `Anchor` 终点：`extract_path_dependency_facts` 在对象存在时会
    ///   同时产出 `NodeTarget`/`AnchorTarget` 与 `CanvasEndpoint` 事实。此处只用
    ///   `NodeTarget`/`AnchorTarget` 定点查询，候选集合是 `CanvasEndpoint` 候选
    ///   的子集，后续 route-aware 匹配（带 `Some(target)` 精确过滤）结果完全一致，
    ///   但避免在大图上读取任何曾经连到该画布的祖先图全部 Edge。
    /// - `Starmap` / `ChapterRange` / `Entity` 终点：只产出
    ///   `CanvasEndpoint` 事实（无对应精确 kind），仍合并该画布的所有
    ///   `CanvasEndpoint` Edge owners。
    fn collect_candidate_edge_owners_for_target(
        &self,
        current_starmap_id: &str,
        target: &crate::starmap::semantic::StarMapTargetDetail,
    ) -> HashSet<String> {
        use crate::starmap::graph::resolve::PathDependencyKind;

        // 按目标端点来源键精确索引到 Edge ID。
        let (kind, object_id) = match target {
            StarMapTargetDetail::Node { node_id } => {
                (PathDependencyKind::NodeTarget, node_id.as_str())
            }
            StarMapTargetDetail::Anchor { node_id, .. } => {
                (PathDependencyKind::AnchorTarget, node_id.as_str())
            }
            // Starmap / ChapterRange / Entity 终点只产出 CanvasEndpoint
            // 事实（无对应精确 kind），合并该画布的所有 CanvasEndpoint Edge owners。
            _ => return self.collect_candidate_edge_owners(current_starmap_id),
        };

        // 精确查询：只收集指向该 Node/Anchor 的边的来源图，
        // 不读取指向当前画布其他对象的边（大图性能优化）。
        let sources = self.query_dependents(current_starmap_id, &kind, object_id);
        sources
            .iter()
            .filter(|s| {
                matches!(
                    s.source_kind,
                    CrossCanvasRefSourceKind::EdgeFrom | CrossCanvasRefSourceKind::EdgeTo
                )
            })
            .map(|s| s.owner_starmap_id.clone())
            .collect()
    }

    /// 从一组边收集连接信息。
    ///
    /// 当前画布的边全部加入结果；祖先图的边需通过 route-aware 匹配过滤。
    fn collect_connections_from_edges(
        edges: &[StarMapEdge],
        ancestor_starmap_id: &str,
        is_current_canvas: bool,
        route: &StarMapNavigationRoute,
        route_start_idx: usize,
    ) -> Vec<StarMapConnectionInfo> {
        let mut results = Vec::new();
        for edge in edges {
            if is_current_canvas {
                results.push(Self::edge_to_connection_info(edge, ancestor_starmap_id));
                continue;
            }

            let route_from_ancestor = &route.segments[route_start_idx..];
            let from_in_canvas = route_aware_endpoint_matches(
                &edge.from,
                ancestor_starmap_id,
                route_from_ancestor,
                None,
            );
            let to_in_canvas = route_aware_endpoint_matches(
                &edge.to,
                ancestor_starmap_id,
                route_from_ancestor,
                None,
            );
            if from_in_canvas || to_in_canvas {
                results.push(Self::edge_to_connection_info(edge, ancestor_starmap_id));
            }
        }
        results
    }

    /// 将一条边转换为 [`StarMapConnectionInfo`]。
    fn edge_to_connection_info(
        edge: &StarMapEdge,
        owner_starmap_id: &str,
    ) -> StarMapConnectionInfo {
        StarMapConnectionInfo {
            owner_starmap_id: owner_starmap_id.to_string(),
            edge_id: edge.id.clone(),
            from: edge.from.clone(),
            to: edge.to.clone(),
            kind: edge.kind.clone(),
            label: edge.label.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::starmap::graph::resolve::{PathDependencyFact, PathDependencyKind};
    use crate::starmap::navigation::StarMapNavigationRoute;
    use crate::starmap::semantic::{StarMapProvenance, StarMapTargetDetail};
    use crate::starmap::types::reference::{StarMapPathSegment, StarMapTargetPath};
    use crate::starmap::types::{
        StarMapEdge, StarMapEdgeKind, StarMapEmbed, StarMapGraph, StarMapPoint,
    };

    #[test]
    fn cold_index_reuses_one_disk_snapshot_per_annotation_repository() {
        use crate::annotations::{AnnotationStore, LinkOrigin, LinkTarget, ObjectLink};
        use crate::object_ref::ObjectRef;

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let ids: Vec<_> = (0..32)
            .map(|i| {
                crate::starmap::create_starmap(root, &format!("Graph {i}"), "", None)
                    .unwrap()
                    .starmap_id
            })
            .collect();
        let store = AnnotationStore::global(root);
        std::fs::create_dir_all(store.links_dir()).unwrap();
        for (i, canvas) in ids.iter().enumerate() {
            for n in 0..16 {
                let record = ObjectLink {
                    link_id: format!("l{i}_{n}"),
                    source: ObjectRef::NodeInstance {
                        starmap_id: canvas.clone(),
                        object_id: format!("n{n}"),
                    },
                    target: LinkTarget::CanvasNavigation(StarMapTargetPath {
                        starmap_id: ids[(i + 1) % ids.len()].clone(),
                        segments: Vec::new(),
                        target: StarMapTargetDetail::Starmap,
                    }),
                    origin: LinkOrigin::Manual,
                    label: None,
                    created_at_ms: 1,
                    updated_at_ms: 1,
                    deleted_at_ms: (n == 15).then_some(1),
                };
                std::fs::write(
                    store.links_dir().join(format!("{}.json", record.link_id)),
                    serde_json::to_vec(&record).unwrap(),
                )
                .unwrap();
            }
        }
        let context = GraphResolverContext {
            app_data_root: root.to_owned(),
            overlays: HashMap::new(),
        };

        // Compare to the pre-change read path. Timing is reported, not used as
        // a flaky wall-clock assertion; results and number of repositories are.
        let start = std::time::Instant::now();
        let old: Vec<Vec<_>> = ids
            .iter()
            .map(|id| {
                store
                    .list_links_for_starmap(id)
                    .unwrap()
                    .into_iter()
                    .filter_map(|record| {
                        super::super::link_repository::project_object_link(id, &record)
                    })
                    .map(|link| link.link_id)
                    .collect()
            })
            .collect();
        let old_elapsed = start.elapsed();

        let start = std::time::Instant::now();
        let mut snapshot = IndexCanvasLinks::default();
        let new: Vec<Vec<_>> = ids
            .iter()
            .map(|id| {
                snapshot
                    .load_for_canvas(&context, id)
                    .unwrap()
                    .into_iter()
                    .map(|link| link.link_id)
                    .collect()
            })
            .collect();
        let new_elapsed = start.elapsed();
        assert_eq!(new, old);
        assert!(new.iter().all(|ids| ids.len() == 15));
        assert_eq!(snapshot.by_repository.len(), 1);
        eprintln!("32 canvases, 512 link records: {old_elapsed:?} before; {new_elapsed:?} after");

        // An already loaded canvas must use its in-memory projection even when
        // another canvas has initialized the disk snapshot.
        let mut context = context;
        context
            .overlays
            .insert(ids[0].clone(), StarMapGraph::default());
        assert!(snapshot
            .load_for_canvas(&context, &ids[0])
            .unwrap()
            .is_empty());
    }

    /// 问题1：CanvasEndpoint 漏线修复。
    ///
    /// 路径 `A/[EnterEmbed(e→B)]/Starmap` 的终点是 Starmap（非 Node/Anchor），
    /// 修复前 `extract_path_dependency_facts` 不产出 CanvasEndpoint 事实，
    /// `collect_candidate_edge_owners(B)` 找不到图 A 的 Edge 来源，edge1 被漏掉。
    /// 修复后产出 CanvasEndpoint(host=B)，候选集合包含 A，edge1 被正确收集。
    #[test]
    fn canvas_endpoint_fixes_missed_edge_to_starmap_target() {
        // 图 A：一个 Edge（to 端穿越 embed e 到图 B 的 Starmap 终点）+ embed e
        let edge_to = StarMapTargetPath {
            starmap_id: "A".to_string(),
            segments: vec![StarMapPathSegment::EnterEmbed {
                instance_id: "e".to_string(),
            }],
            target: StarMapTargetDetail::Starmap,
        };
        let edge_from = StarMapTargetPath {
            starmap_id: "A".to_string(),
            segments: vec![],
            target: StarMapTargetDetail::Starmap,
        };
        let edge = StarMapEdge {
            id: "edge1".to_string(),
            from: edge_from,
            to: edge_to,
            kind: StarMapEdgeKind::References,
            label: None,
            payload: None,
            created_at: 0,
            updated_at: 0,
        };
        let embed = StarMapEmbed {
            instance_id: "e".to_string(),
            target_starmap_id: "B".to_string(),
            label: None,
            position: StarMapPoint::default(),
            host_path: StarMapTargetPath {
                starmap_id: "A".to_string(),
                segments: vec![],
                target: StarMapTargetDetail::Starmap,
            },
            provenance: StarMapProvenance::default(),
            created_at: 0,
            updated_at: 0,
        };
        let graph_a = StarMapGraph {
            starmap_id: "A".to_string(),
            nodes: vec![],
            edges: vec![edge],
            embeds: vec![embed],
            links: vec![],
            ..Default::default()
        };
        let graph_b = StarMapGraph {
            starmap_id: "B".to_string(),
            ..Default::default()
        };

        let mut overlays = std::collections::HashMap::new();
        overlays.insert("A".to_string(), graph_a);
        overlays.insert("B".to_string(), graph_b);
        let context = GraphResolverContext {
            app_data_root: std::path::PathBuf::new(),
            overlays,
        };

        // 构建反向依赖索引
        let index = PathDependencyIndex::build(&context, &["A".to_string(), "B".to_string()])
            .expect("build index should succeed");

        // 导航路由：A → EnterEmbed(e) → B
        let route = StarMapNavigationRoute {
            root_starmap_id: "A".to_string(),
            segments: vec![StarMapPathSegment::EnterEmbed {
                instance_id: "e".to_string(),
            }],
        };

        // 查询画布 B 的连接：应包含图 A 的 edge1
        let connections = index
            .query_connections_for_canvas(&route, &context)
            .expect("query should succeed");

        assert!(
            connections.iter().any(|c| c.edge_id == "edge1"),
            "CanvasEndpoint 修复后，to 端为 Starmap 终点的 Edge 不应被漏掉；\
             实际得到 {:?}",
            connections
                .iter()
                .map(|c| c.edge_id.clone())
                .collect::<Vec<_>>()
        );
    }

    /// 问题1 补充：CanvasEndpoint 也覆盖 ChapterRange 终点。
    ///
    /// 路径 `A/[EnterEmbed(e→B)]/ChapterRange` 的终点是 ChapterRange（非 Node/Anchor），
    /// 同样依赖 CanvasEndpoint 事实让 `collect_candidate_edge_owners` 找到图 A。
    #[test]
    fn canvas_endpoint_covers_chapter_range_target() {
        let edge_to = StarMapTargetPath {
            starmap_id: "A".to_string(),
            segments: vec![StarMapPathSegment::EnterEmbed {
                instance_id: "e".to_string(),
            }],
            target: StarMapTargetDetail::ChapterRange {
                project_id: None,
                volume_id: None,
                chapter_id: "ch1".to_string(),
                range_start: Some(0),
                range_end: Some(10),
            },
        };
        let edge_from = StarMapTargetPath {
            starmap_id: "A".to_string(),
            segments: vec![],
            target: StarMapTargetDetail::Starmap,
        };
        let edge = StarMapEdge {
            id: "edge-cr".to_string(),
            from: edge_from,
            to: edge_to,
            kind: StarMapEdgeKind::References,
            label: None,
            payload: None,
            created_at: 0,
            updated_at: 0,
        };
        let embed = StarMapEmbed {
            instance_id: "e".to_string(),
            target_starmap_id: "B".to_string(),
            label: None,
            position: StarMapPoint::default(),
            host_path: StarMapTargetPath {
                starmap_id: "A".to_string(),
                segments: vec![],
                target: StarMapTargetDetail::Starmap,
            },
            provenance: StarMapProvenance::default(),
            created_at: 0,
            updated_at: 0,
        };
        let graph_a = StarMapGraph {
            starmap_id: "A".to_string(),
            nodes: vec![],
            edges: vec![edge],
            embeds: vec![embed],
            links: vec![],
            ..Default::default()
        };
        let graph_b = StarMapGraph {
            starmap_id: "B".to_string(),
            ..Default::default()
        };

        let mut overlays = std::collections::HashMap::new();
        overlays.insert("A".to_string(), graph_a);
        overlays.insert("B".to_string(), graph_b);
        let context = GraphResolverContext {
            app_data_root: std::path::PathBuf::new(),
            overlays,
        };

        let index = PathDependencyIndex::build(&context, &["A".to_string(), "B".to_string()])
            .expect("build index should succeed");

        let route = StarMapNavigationRoute {
            root_starmap_id: "A".to_string(),
            segments: vec![StarMapPathSegment::EnterEmbed {
                instance_id: "e".to_string(),
            }],
        };

        let connections = index
            .query_connections_for_canvas(&route, &context)
            .expect("query should succeed");

        assert!(
            connections.iter().any(|c| c.edge_id == "edge-cr"),
            "CanvasEndpoint 应覆盖 ChapterRange 终点，edge-cr 不应被漏掉"
        );
    }

    /// 问题3：remove_source 即时删除空 key，不扫全表。
    ///
    /// 两个来源（edge1/edge2）指向同一个 dep_key。移除 edge1 后 dep_key 仍在
    /// （edge2 还在）；移除 edge2 后 dep_key 应被即时删除，entries 不残留空 Vec。
    #[test]
    fn remove_source_immediately_deletes_empty_key() {
        let path = StarMapTargetPath {
            starmap_id: "A".to_string(),
            segments: vec![],
            target: StarMapTargetDetail::Starmap,
        };
        let facts = vec![PathDependencyFact {
            host_starmap_id: "A".to_string(),
            kind: PathDependencyKind::CanvasEndpoint,
            object_id: "A".to_string(),
            anchor_id: None,
        }];

        let mut index = PathDependencyIndex::default();
        // 两个来源指向同一个 dep_key (A, CanvasEndpoint, A)
        index.insert_facts(
            "A",
            CrossCanvasRefSourceKind::EdgeFrom,
            "edge1",
            &path,
            &None,
            facts.clone(),
        );
        index.insert_facts(
            "A",
            CrossCanvasRefSourceKind::EdgeTo,
            "edge2",
            &path,
            &None,
            facts,
        );

        let dep_key = (
            "A".to_string(),
            PathDependencyKind::CanvasEndpoint,
            "A".to_string(),
        );

        // 移除 edge1：dep_key 还在（edge2 仍在）
        index.remove_source("A", &CrossCanvasRefSourceKind::EdgeFrom, "edge1");
        assert!(
            index.entries.contains_key(&dep_key),
            "移除一个来源后，仍有其他来源的 dep_key 不应被删除"
        );
        assert_eq!(
            index.entries.get(&dep_key).map(|v| v.len()),
            Some(1),
            "移除 edge1 后应只剩 edge2 的来源"
        );

        // 移除 edge2：dep_key 应被即时删除
        index.remove_source("A", &CrossCanvasRefSourceKind::EdgeTo, "edge2");
        assert!(
            !index.entries.contains_key(&dep_key),
            "移除最后一个来源后，空 dep_key 应被即时删除，不残留空 Vec"
        );
        assert!(
            index.entries.iter().all(|(_, v)| !v.is_empty()),
            "entries 中不应残留任何空 Vec"
        );
    }

    /// issue #902 第八轮复核精确索引测试的共享夹具。
    ///
    /// 构造三张图：
    /// - 图 A：embed `eA→B`，边 `edge-starmap` 的 to 端穿越 embed 到达画布 B 的
    ///   `Starmap` 终点（到达 B 但**不**指向 Node X）。
    /// - 图 M：embed `eM→B`，边 `edge-to-node` 的 to 端穿越 embed 到达画布 B 的
    ///   `Node(X)`。
    /// - 图 B：含节点 X（让 `NodeTarget` 事实产出）。
    ///
    /// 返回 `(context, index)`。两条边都"到达画布 B"，但只有 `edge-to-node`
    /// 指向 Node X；这是区分"全画布合并"与"精确索引"的关键。
    fn build_precise_index_fixture() -> (GraphResolverContext, PathDependencyIndex) {
        // 图 A：embed eA→B，边 edge-starmap 指向 B 的 Starmap 终点
        let edge_starmap = StarMapEdge {
            id: "edge-starmap".to_string(),
            from: StarMapTargetPath {
                starmap_id: "A".to_string(),
                segments: vec![],
                target: StarMapTargetDetail::Starmap,
            },
            to: StarMapTargetPath {
                starmap_id: "A".to_string(),
                segments: vec![StarMapPathSegment::EnterEmbed {
                    instance_id: "eA".to_string(),
                }],
                target: StarMapTargetDetail::Starmap,
            },
            kind: StarMapEdgeKind::References,
            label: None,
            payload: None,
            created_at: 0,
            updated_at: 0,
        };
        let embed_a = StarMapEmbed {
            instance_id: "eA".to_string(),
            target_starmap_id: "B".to_string(),
            label: None,
            position: StarMapPoint::default(),
            host_path: StarMapTargetPath {
                starmap_id: "A".to_string(),
                segments: vec![],
                target: StarMapTargetDetail::Starmap,
            },
            provenance: StarMapProvenance::default(),
            created_at: 0,
            updated_at: 0,
        };
        let graph_a = StarMapGraph {
            starmap_id: "A".to_string(),
            nodes: vec![],
            edges: vec![edge_starmap],
            embeds: vec![embed_a],
            links: vec![],
            ..Default::default()
        };

        // 图 M：embed eM→B，边 edge-to-node 指向 B 的 Node(X)
        let edge_to_node = StarMapEdge {
            id: "edge-to-node".to_string(),
            from: StarMapTargetPath {
                starmap_id: "M".to_string(),
                segments: vec![],
                target: StarMapTargetDetail::Starmap,
            },
            to: StarMapTargetPath {
                starmap_id: "M".to_string(),
                segments: vec![StarMapPathSegment::EnterEmbed {
                    instance_id: "eM".to_string(),
                }],
                target: StarMapTargetDetail::Node {
                    node_id: "X".to_string(),
                },
            },
            kind: StarMapEdgeKind::References,
            label: None,
            payload: None,
            created_at: 0,
            updated_at: 0,
        };
        let embed_m = StarMapEmbed {
            instance_id: "eM".to_string(),
            target_starmap_id: "B".to_string(),
            label: None,
            position: StarMapPoint::default(),
            host_path: StarMapTargetPath {
                starmap_id: "M".to_string(),
                segments: vec![],
                target: StarMapTargetDetail::Starmap,
            },
            provenance: StarMapProvenance::default(),
            created_at: 0,
            updated_at: 0,
        };
        let graph_m = StarMapGraph {
            starmap_id: "M".to_string(),
            nodes: vec![],
            edges: vec![edge_to_node],
            embeds: vec![embed_m],
            links: vec![],
            ..Default::default()
        };

        // 图 B：含节点 X（让 NodeTarget 事实产出）
        let node_x = crate::starmap::types::StarMapNode {
            id: "X".to_string(),
            asset_id: "X".to_string(),
            title: "X".to_string(),
            kind: crate::starmap::types::StarMapNodeKind::Concept,
            payload: None,
            content: crate::starmap::semantic::StarMapNodeContent::Empty,
            anchors: vec![],
            portal: None,
            position: StarMapPoint::default(),
            style: crate::starmap::types::StarMapNodeStyle::default(),
            provenance: StarMapProvenance::default(),
            created_at: 0,
            updated_at: 0,
            definition_revision: 0,
        };
        let graph_b = StarMapGraph {
            starmap_id: "B".to_string(),
            nodes: vec![node_x],
            ..Default::default()
        };

        let mut overlays = std::collections::HashMap::new();
        overlays.insert("A".to_string(), graph_a);
        overlays.insert("M".to_string(), graph_m);
        overlays.insert("B".to_string(), graph_b);
        let context = GraphResolverContext {
            app_data_root: std::path::PathBuf::new(),
            overlays,
        };

        let index = PathDependencyIndex::build(
            &context,
            &["A".to_string(), "M".to_string(), "B".to_string()],
        )
        .expect("build index should succeed");
        (context, index)
    }

    /// issue #902 第八轮复核：Node target 精确索引，不无条件合并整张画布的
    /// CanvasEndpoint Edge owners。
    ///
    /// 查询 target=Node(X) 时：
    /// - 修改前：先合并 CanvasEndpoint(B) 命中 {A, M}，候选含 A（浪费加载
    ///   图 A 的边文件，即便 A 的边不指向 X）。
    /// - 修改后：只用 NodeTarget(X) 精确查询，候选 = {M}，不含 A。
    ///
    /// route-aware 匹配结果一致（都只返回 edge-to-node），但修改后跳过加载
    /// 图 A 的边文件——大图性能优化。
    #[test]
    fn precise_index_for_node_target_skips_canvas_only_owners() {
        let (context, index) = build_precise_index_fixture();

        let node_target = StarMapTargetDetail::Node {
            node_id: "X".to_string(),
        };

        // 精确索引：Node(X) 候选只含 M（指向 X 的边所在图），不含 A
        //（A 的边只到达 B 的 Starmap 终点，不指向 X）。
        let owners = index.collect_candidate_edge_owners_for_target("B", &node_target);
        assert!(
            owners.contains("M"),
            "Node(X) 候选应包含指向 X 的边所在图 M；实际 {:?}",
            owners
        );
        assert!(
            !owners.contains("A"),
            "Node(X) 精确索引不应包含只有 CanvasEndpoint 边的图 A；实际 {:?}",
            owners
        );

        // route：M → EnterEmbed(eM) → B，查 target=Node(X)
        let route = StarMapNavigationRoute {
            root_starmap_id: "M".to_string(),
            segments: vec![StarMapPathSegment::EnterEmbed {
                instance_id: "eM".to_string(),
            }],
        };
        let connections = index
            .query_connections_for_target(&route, &node_target, &context)
            .expect("query should succeed");
        let edge_ids: Vec<_> = connections.iter().map(|c| c.edge_id.clone()).collect();
        assert_eq!(
            edge_ids,
            vec!["edge-to-node".to_string()],
            "Node(X) 查询应只返回 edge-to-node"
        );
    }

    /// issue #902 第八轮复核：Starmap target 仍合并整张画布的 CanvasEndpoint
    /// Edge owners（Starmap/ChapterRange/Entity 终点无精确 kind）。
    ///
    /// 复用同一夹具，查询 target=Starmap 时候选应同时含 A 和 M——两条边都
    /// "到达画布 B"，CanvasEndpoint 是这类终点唯一的索引来源。
    #[test]
    fn precise_index_for_starmap_target_still_merges_canvas_endpoint() {
        let (_context, index) = build_precise_index_fixture();

        let owners =
            index.collect_candidate_edge_owners_for_target("B", &StarMapTargetDetail::Starmap);
        assert!(
            owners.contains("A") && owners.contains("M"),
            "Starmap target 应合并 CanvasEndpoint，候选含 A 和 M；实际 {:?}",
            owners
        );
    }

    // -----------------------------------------------------------------------
    // 索引化连接查询：route-aware 行为回归
    //
    // 原 connections.rs 中非索引的 list_connections_for_target /
    // list_connections_for_canvas 已被 PathDependencyIndex 索引查询取代并删除，
    // 其健壮性用例迁移到此处，用真实索引入口 query_connections_for_canvas /
    // query_connections_for_target 覆盖相同语义，不留下无测试的旧扫描路径。
    // -----------------------------------------------------------------------

    fn index_context(graphs: Vec<StarMapGraph>) -> (GraphResolverContext, PathDependencyIndex) {
        let ids: Vec<String> = graphs.iter().map(|g| g.starmap_id.clone()).collect();
        let mut overlays = std::collections::HashMap::new();
        for g in graphs {
            overlays.insert(g.starmap_id.clone(), g);
        }
        let context = GraphResolverContext {
            app_data_root: std::path::PathBuf::from("/tmp/test_starmap_relations"),
            overlays,
        };
        let index = PathDependencyIndex::build(&context, &ids).expect("build index should succeed");
        (context, index)
    }

    fn test_node(node_id: &str) -> crate::starmap::types::StarMapNode {
        crate::starmap::types::StarMapNode {
            id: node_id.to_string(),
            asset_id: node_id.to_string(),
            title: node_id.to_string(),
            kind: crate::starmap::types::StarMapNodeKind::Note,
            payload: None,
            content: crate::starmap::semantic::StarMapNodeContent::Empty,
            anchors: vec![],
            portal: None,
            position: StarMapPoint::default(),
            style: Default::default(),
            provenance: StarMapProvenance::default(),
            created_at: 0,
            updated_at: 0,
            definition_revision: 0,
        }
    }

    fn test_embed(host: &str, instance_id: &str, target: &str) -> StarMapEmbed {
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

    fn test_edge(id: &str, from: StarMapTargetPath, to: StarMapTargetPath) -> StarMapEdge {
        StarMapEdge {
            id: id.to_string(),
            from,
            to,
            kind: StarMapEdgeKind::RelatedTo,
            label: None,
            payload: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    fn test_path(
        starmap_id: &str,
        segments: Vec<StarMapPathSegment>,
        target: StarMapTargetDetail,
    ) -> StarMapTargetPath {
        StarMapTargetPath {
            starmap_id: starmap_id.to_string(),
            segments,
            target,
        }
    }

    fn enter_embed(instance_id: &str) -> StarMapPathSegment {
        StarMapPathSegment::EnterEmbed {
            instance_id: instance_id.to_string(),
        }
    }

    fn node_target(node_id: &str) -> StarMapTargetDetail {
        StarMapTargetDetail::Node {
            node_id: node_id.to_string(),
        }
    }

    fn route_via(instance_id: &str) -> StarMapNavigationRoute {
        StarMapNavigationRoute {
            root_starmap_id: "sm_A".to_string(),
            segments: vec![enter_embed(instance_id)],
        }
    }

    /// 当前画布内的边：target 查询应返回。
    #[test]
    fn index_target_query_returns_local_edge() {
        let graph_a = StarMapGraph {
            starmap_id: "sm_A".to_string(),
            embeds: vec![test_embed("sm_A", "e1", "sm_B")],
            ..Default::default()
        };
        let graph_b = StarMapGraph {
            starmap_id: "sm_B".to_string(),
            nodes: vec![test_node("b1"), test_node("b2")],
            edges: vec![test_edge(
                "edge_local",
                test_path("sm_B", vec![], node_target("b1")),
                test_path("sm_B", vec![], node_target("b2")),
            )],
            ..Default::default()
        };
        let (context, index) = index_context(vec![graph_a, graph_b]);

        let conns = index
            .query_connections_for_target(&route_via("e1"), &node_target("b1"), &context)
            .expect("query should succeed");

        assert_eq!(conns.len(), 1);
        assert_eq!(conns[0].edge_id, "edge_local");
        assert_eq!(conns[0].owner_starmap_id, "sm_B");
    }

    /// 祖先图指向当前画布的边：target 查询应返回。
    #[test]
    fn index_target_query_returns_ancestor_edge() {
        let graph_a = StarMapGraph {
            starmap_id: "sm_A".to_string(),
            nodes: vec![test_node("a")],
            embeds: vec![test_embed("sm_A", "e1", "sm_B")],
            edges: vec![test_edge(
                "edge_cross",
                test_path("sm_A", vec![], node_target("a")),
                test_path("sm_A", vec![enter_embed("e1")], node_target("b")),
            )],
            ..Default::default()
        };
        let graph_b = StarMapGraph {
            starmap_id: "sm_B".to_string(),
            nodes: vec![test_node("b")],
            ..Default::default()
        };
        let (context, index) = index_context(vec![graph_a, graph_b]);

        let conns = index
            .query_connections_for_target(&route_via("e1"), &node_target("b"), &context)
            .expect("query should succeed");

        assert_eq!(conns.len(), 1);
        assert_eq!(conns[0].edge_id, "edge_cross");
        assert_eq!(conns[0].owner_starmap_id, "sm_A");
    }

    /// 没有任何边指向目标时返回空，而不是报错或伪造连接。
    #[test]
    fn index_target_query_no_connections() {
        let graph_a = StarMapGraph {
            starmap_id: "sm_A".to_string(),
            embeds: vec![test_embed("sm_A", "e1", "sm_B")],
            ..Default::default()
        };
        let graph_b = StarMapGraph {
            starmap_id: "sm_B".to_string(),
            nodes: vec![test_node("b")],
            ..Default::default()
        };
        let (context, index) = index_context(vec![graph_a, graph_b]);

        let conns = index
            .query_connections_for_target(&route_via("e1"), &node_target("b"), &context)
            .expect("query should succeed");
        assert!(conns.is_empty());
    }

    /// 当前画布的所有本地边：canvas 查询应全部返回。
    #[test]
    fn index_canvas_query_returns_local_edges() {
        let graph_a = StarMapGraph {
            starmap_id: "sm_A".to_string(),
            embeds: vec![test_embed("sm_A", "e1", "sm_B")],
            ..Default::default()
        };
        let graph_b = StarMapGraph {
            starmap_id: "sm_B".to_string(),
            nodes: vec![test_node("b1"), test_node("b2"), test_node("b3")],
            edges: vec![
                test_edge(
                    "edge1",
                    test_path("sm_B", vec![], node_target("b1")),
                    test_path("sm_B", vec![], node_target("b2")),
                ),
                test_edge(
                    "edge2",
                    test_path("sm_B", vec![], node_target("b2")),
                    test_path("sm_B", vec![], node_target("b3")),
                ),
            ],
            ..Default::default()
        };
        let (context, index) = index_context(vec![graph_a, graph_b]);

        let conns = index
            .query_connections_for_canvas(&route_via("e1"), &context)
            .expect("query should succeed");
        let ids: Vec<&str> = conns.iter().map(|c| c.edge_id.as_str()).collect();
        assert_eq!(conns.len(), 2);
        assert!(ids.contains(&"edge1"));
        assert!(ids.contains(&"edge2"));
    }

    /// canvas 查询同时包含本地边与祖先图落在当前画布的边。
    #[test]
    fn index_canvas_query_includes_ancestor_edge() {
        let graph_a = StarMapGraph {
            starmap_id: "sm_A".to_string(),
            nodes: vec![test_node("a")],
            embeds: vec![test_embed("sm_A", "e1", "sm_B")],
            edges: vec![test_edge(
                "edge_cross",
                test_path("sm_A", vec![], node_target("a")),
                test_path("sm_A", vec![enter_embed("e1")], node_target("b")),
            )],
            ..Default::default()
        };
        let graph_b = StarMapGraph {
            starmap_id: "sm_B".to_string(),
            nodes: vec![test_node("b")],
            edges: vec![test_edge(
                "edge_local",
                test_path("sm_B", vec![], node_target("b")),
                test_path("sm_B", vec![], node_target("b")),
            )],
            ..Default::default()
        };
        let (context, index) = index_context(vec![graph_a, graph_b]);

        let conns = index
            .query_connections_for_canvas(&route_via("e1"), &context)
            .expect("query should succeed");
        let ids: Vec<&str> = conns.iter().map(|c| c.edge_id.as_str()).collect();
        assert_eq!(conns.len(), 2);
        assert!(ids.contains(&"edge_cross"));
        assert!(ids.contains(&"edge_local"));
    }

    /// canvas 查询排除祖先图内部与当前画布无关的边。
    #[test]
    fn index_canvas_query_excludes_unrelated_ancestor_edge() {
        let graph_a = StarMapGraph {
            starmap_id: "sm_A".to_string(),
            nodes: vec![test_node("a"), test_node("a2")],
            embeds: vec![test_embed("sm_A", "e1", "sm_B")],
            edges: vec![test_edge(
                "edge_local_a",
                test_path("sm_A", vec![], node_target("a")),
                test_path("sm_A", vec![], node_target("a2")),
            )],
            ..Default::default()
        };
        let graph_b = StarMapGraph {
            starmap_id: "sm_B".to_string(),
            nodes: vec![test_node("b")],
            ..Default::default()
        };
        let (context, index) = index_context(vec![graph_a, graph_b]);

        let conns = index
            .query_connections_for_canvas(&route_via("e1"), &context)
            .expect("query should succeed");
        assert!(conns.is_empty());
    }

    /// 同一星图被多个 Embed 嵌入时，target 查询按进入实例区分访问上下文。
    #[test]
    fn index_target_query_distinguishes_embed_instances() {
        let graph_a = StarMapGraph {
            starmap_id: "sm_A".to_string(),
            nodes: vec![test_node("a")],
            embeds: vec![
                test_embed("sm_A", "e1", "sm_B"),
                test_embed("sm_A", "e2", "sm_B"),
            ],
            edges: vec![test_edge(
                "edge_via_e1",
                test_path("sm_A", vec![], node_target("a")),
                test_path("sm_A", vec![enter_embed("e1")], node_target("b")),
            )],
            ..Default::default()
        };
        let graph_b = StarMapGraph {
            starmap_id: "sm_B".to_string(),
            nodes: vec![test_node("b")],
            ..Default::default()
        };
        let (context, index) = index_context(vec![graph_a, graph_b]);

        // 经 e2 进入 B：edge_via_e1 只属于 e1 的访问上下文，不应可见。
        let via_e2 = index
            .query_connections_for_target(&route_via("e2"), &node_target("b"), &context)
            .expect("query should succeed");
        assert!(via_e2.is_empty());

        // 经 e1 进入 B：应找到 edge_via_e1。
        let via_e1 = index
            .query_connections_for_target(&route_via("e1"), &node_target("b"), &context)
            .expect("query should succeed");
        assert_eq!(via_e1.len(), 1);
        assert_eq!(via_e1[0].edge_id, "edge_via_e1");
    }
}
