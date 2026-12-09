// =============================================================================
// starmap_tree_model.rs — 星图导航树数据源
// =============================================================================
//
// 层级：Linux_qt 平台端（Rust ↔ Qt 桥接层）
// 职责：给 StarMapNavigationTree.qml 提供导航树数据：
//   - 根层只来自当前工作区传入的 rootStarmapId，不再混入其它独立星图；
//   - 子层在该星图第一次展开时调用 `get_starmap_graph_json()`，把 Embed /
//     旧 Portal 实例和普通节点都转成子行；
//   - 每一行都带完整路由（rootStarmapId + segments）；可导航行用 routeKey，
//     所有对象行另带 objectKey，避免同一容器下的多个节点共用索引键。
//
// 边界：
//   - 模型只读 Core 数据，不缓存第二套星图业务状态；新建 / 重命名 / 删除仍由
//     Workspace 调 starmapBackend 完成，成功后调用 refresh()。
//   - 层级不设人为上限；每次展开只懒加载当前分支的下一层。
//   - QML 自己用 `visible_rows_json()` 的扁平数组喂 ListView，不使用 Qt 模型
//     基类；这里只保留普通 QObject 的六个业务方法。
// =============================================================================

use super::*;
use crate::backend::AppRef;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::pin::Pin;
use writer_core::api::types::{StarMapGraphDto, StarMapMetaDto};

fn qstring(value: &str) -> qmetaobject::QString {
    qmetaobject::QString::from(value)
}

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    #[namespace = "rust::cxxqtlib1"]
    unsafe extern "C++" {
        include!("cxx-qt-lib/common.h");
        #[rust_name = "starmap_tree_model_new"]
        fn make_unique() -> UniquePtr<StarmapTreeModel>;
    }

    extern "RustQt" {
        #[qobject]
        type StarmapTreeModel = super::StarmapTreeModelRust;

        #[qsignal]
        fn load_failed(self: Pin<&mut StarmapTreeModel>, message: QString);

        /// 设置当前工作区根星图。切到另一个根会丢弃旧根的行与展开状态。
        #[qinvokable]
        fn set_root_starmap_id(self: Pin<&mut StarmapTreeModel>, root_starmap_id: &QString);
        /// 重新读取根星图；成功返回 true，失败发 `load_failed` 并保留当前树。
        #[qinvokable]
        fn refresh(self: Pin<&mut StarmapTreeModel>) -> bool;
        #[qinvokable]
        fn ensure_children_loaded(self: &StarmapTreeModel, route_key: &QString) -> bool;
        /// 当前已展开的可导航 routeKey 列表（JSON 数组），刷新后恢复分支使用。
        #[qinvokable]
        fn expanded_keys_json(self: &StarmapTreeModel) -> QString;
        /// 按当前展开状态深度优先展开的扁平行快照（JSON 数组）。
        #[qinvokable]
        fn visible_rows_json(self: &StarmapTreeModel) -> QString;
        #[qinvokable]
        fn set_expanded(self: &StarmapTreeModel, route_key: &QString, expanded: bool);
    }
}

const ROLE_TITLE: i32 = 257;
const ROLE_STARMAP_ID: i32 = 258;
const ROLE_ROOT_STARMAP_ID: i32 = 259;
const ROLE_ROUTE_SEGMENTS: i32 = 260;
const ROLE_ROUTE_KEY: i32 = 261;
const ROLE_HAS_CHILDREN: i32 = 262;
const ROLE_EXPANDED: i32 = 263;
const ROLE_ROW_KIND: i32 = 264;
const ROLE_PARENT_STARMAP_ID: i32 = 265;
const ROLE_INSTANCE_ID: i32 = 266;
const ROLE_NODE_ID: i32 = 267;
const ROLE_REVISION: i32 = 268;
const ROLE_DEPTH: i32 = 269;
const ROLE_OBJECT_KEY: i32 = 270;
const ROLE_OBJECT_ID: i32 = 271;
const ROLE_ASSET_ID: i32 = 272;

const QT_DISPLAY_ROLE: i32 = 0;
const QT_EDIT_ROLE: i32 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
enum RouteSegment {
    Embed { instance_id: String },
    Portal { node_id: String },
}

impl RouteSegment {
    fn key_part(&self) -> String {
        match self {
            Self::Embed { instance_id } => format!("enterEmbed:{instance_id}"),
            Self::Portal { node_id } => format!("enterPortal:{node_id}"),
        }
    }

    fn to_json_value(&self) -> serde_json::Value {
        match self {
            Self::Embed { instance_id } => serde_json::json!({
                "type": "enterEmbed",
                "instanceId": instance_id,
                "nodeId": serde_json::Value::Null,
            }),
            Self::Portal { node_id } => serde_json::json!({
                "type": "enterPortal",
                "instanceId": serde_json::Value::Null,
                "nodeId": node_id,
            }),
        }
    }
}

fn route_key(root_starmap_id: &str, segments: &[RouteSegment]) -> String {
    let parts: Vec<String> = segments.iter().map(RouteSegment::key_part).collect();
    format!("{root_starmap_id}|{}", parts.join("/"))
}

fn segments_json(segments: &[RouteSegment]) -> String {
    let values: Vec<serde_json::Value> = segments.iter().map(RouteSegment::to_json_value).collect();
    serde_json::to_string(&values).unwrap_or_else(|_| "[]".to_string())
}

/// 对象身份由“所在容器路由 + 行类型 + 对象 ID”组成。
///
/// routeKey 只描述可进入的画布；同一画布里的多个普通节点必须用 objectKey
/// 区分，否则 TreeView 的 currentIndex / 高亮会落到同一行。
fn object_key(container_route_key: &str, kind: RowKind, object_id: &str) -> String {
    format!("{container_route_key}|{}:{object_id}", kind.as_str())
}

/// 子项状态：未探测、确定有子项、确定为空。不能把“未加载”当成有子项，
/// 否则叶子节点会先出现可展开箭头。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChildrenState {
    Unknown,
    Present,
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowKind {
    Root,
    Embed,
    Portal,
    Node,
}

impl RowKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Root => "root",
            Self::Embed => "embed",
            Self::Portal => "portal",
            Self::Node => "node",
        }
    }

    fn is_navigable(self) -> bool {
        !matches!(self, Self::Node)
    }
}

struct TreeRow {
    title: String,
    /// 打开这一行后实际进入的星图 ID。
    starmap_id: String,
    root_starmap_id: String,
    segments: Vec<RouteSegment>,
    /// 子行所属的容器星图（父行实际加载的星图）；根行为空。
    parent_starmap_id: String,
    kind: RowKind,
    node_kind: Option<writer_core::api::types::StarMapNodeKindDto>,
    /// 行所代表对象自身的 ID：根星图 ID / Embed 实例 ID / 节点 ID。
    object_id: String,
    /// 共享素材 ID：星图本体 ID 或节点本体 ID；旧数据回退为实例 ID。
    asset_id: String,
    /// 唯一对象键：容器 routeKey + 行类型 + object_id。
    object_key: String,
    revision: u64,
    depth: i32,
    children: Vec<usize>,
    children_state: ChildrenState,
    expanded: bool,
}

impl TreeRow {
    fn route_key(&self) -> String {
        route_key(&self.root_starmap_id, &self.segments)
    }

    fn instance_id(&self) -> String {
        if self.kind == RowKind::Embed {
            self.object_id.clone()
        } else {
            String::new()
        }
    }

    fn node_id(&self) -> String {
        if matches!(self.kind, RowKind::Portal | RowKind::Node) {
            self.object_id.clone()
        } else {
            String::new()
        }
    }
}

#[derive(Default)]
struct TreeState {
    rows: Vec<TreeRow>,
    root_ids: Vec<usize>,
    /// 只索引可导航画布（root / embed / portal），普通节点不能进入。
    index_by_route: HashMap<String, usize>,
    titles: HashMap<String, String>,
    /// 当前工作区唯一的根星图 ID。
    root_starmap_id: String,
}

struct ChildSpec {
    kind: RowKind,
    node_kind: Option<writer_core::api::types::StarMapNodeKindDto>,
    title: String,
    starmap_id: String,
    segment: Option<RouteSegment>,
    object_id: String,
    asset_id: String,
    created_at: u64,
    revision: u64,
}

/// 星图导航树业务状态：不再依赖 Qt 模型基类，QML 用扁平 JSON 渲染。
#[derive(Default)]
pub struct StarmapTreeModelRust {
    app: AppRef,
    state: RefCell<TreeState>,
}

impl StarmapTreeModelRust {
    pub(crate) fn new_backend(app: AppRef) -> cxx::UniquePtr<qobject::StarmapTreeModel> {
        let mut backend = qobject::starmap_tree_model_new();
        backend.pin_mut().rust_mut().app = app;
        backend
    }

    /// 读取星图元信息 / 图内容的统一入口：把 `AppBorrowError` 转成可展示的错误。
    fn starmap_json(&self, starmap_id: &str) -> Result<String, String> {
        self.app
            .with_app(|app| app.get_starmap_json(qstring(starmap_id)))
            .map(|value| value.to_string())
            .map_err(|_| "星图后端不可用".to_string())
    }

    fn starmap_graph_json(&self, starmap_id: &str) -> Result<String, String> {
        self.app
            .with_app(|app| app.get_starmap_graph_json(qstring(starmap_id)))
            .map(|value| value.to_string())
            .map_err(|_| "星图后端不可用".to_string())
    }

    fn envelope_error_message(raw: &str) -> String {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
            let text = raw.trim();
            return if text.is_empty() {
                "星图读取失败".to_string()
            } else {
                text.to_string()
            };
        };
        ["rawError", "message", "errorCode"]
            .iter()
            .find_map(|key| value.get(*key).and_then(serde_json::Value::as_str))
            .map(str::to_string)
            .unwrap_or_else(|| "星图读取失败".to_string())
    }

    fn envelope_data(raw: &str) -> Option<serde_json::Value> {
        let value: serde_json::Value = serde_json::from_str(raw).ok()?;
        if value.get("success").and_then(serde_json::Value::as_bool) != Some(true) {
            return None;
        }
        value.get("data").cloned()
    }

    fn title_for_starmap(&self, starmap_id: &str) -> Option<String> {
        if let Some(title) = self.state.borrow().titles.get(starmap_id) {
            return Some(title.clone());
        }
        let raw = self.starmap_json(starmap_id).ok()?;
        let data = Self::envelope_data(&raw)?;
        let meta: StarMapMetaDto = serde_json::from_value(data).ok()?;
        let title = meta.title;
        self.state
            .borrow_mut()
            .titles
            .insert(starmap_id.to_string(), title.clone());
        Some(title)
    }

    fn node_at_route(&self, key: &str) -> Option<usize> {
        self.state.borrow().index_by_route.get(key).copied()
    }

    /// 根元信息和根 graph 都可读时才替换目录；同一根的失败保留旧树。
    fn refresh_internal(&self) -> Result<(), String> {
        let root_id = self.state.borrow().root_starmap_id.clone();
        if root_id.is_empty() {
            self.reset_tree(None);
            return Ok(());
        }
        let raw = self.starmap_json(&root_id)?;
        let data = Self::envelope_data(&raw).ok_or_else(|| Self::envelope_error_message(&raw))?;
        let meta: StarMapMetaDto =
            serde_json::from_value(data).map_err(|error| format!("星图元信息解析失败：{error}"))?;

        // 在新目录里预装根子项，读取失败时仍保留原来的行、展开状态与路由索引。
        let root_key = route_key(&meta.starmap_id, &[]);
        let next = Self {
            app: self.app.clone(),
            state: RefCell::new(TreeState {
                root_starmap_id: root_id,
                ..TreeState::default()
            }),
        };
        next.reset_tree(Some(meta));
        if !next.ensure_children_loaded_internal(&root_key) {
            return Err("星图读取失败".to_string());
        }
        self.state.replace(next.state.into_inner());
        Ok(())
    }

    fn reset_tree(&self, root_meta: Option<StarMapMetaDto>) {
        let mut state = self.state.borrow_mut();
        state.rows.clear();
        state.root_ids.clear();
        state.index_by_route.clear();
        state.titles.clear();
        let Some(meta) = root_meta else {
            return;
        };
        let node_id = state.rows.len();
        let root_id = meta.starmap_id;
        let root_route_key = route_key(&root_id, &[]);
        let root_object_key = object_key(&root_route_key, RowKind::Root, &root_id);
        state.titles.insert(root_id.clone(), meta.title.clone());
        state.rows.push(TreeRow {
            title: meta.title,
            starmap_id: root_id.clone(),
            root_starmap_id: root_id.clone(),
            segments: Vec::new(),
            parent_starmap_id: String::new(),
            kind: RowKind::Root,
            node_kind: None,
            object_id: root_id.clone(),
            asset_id: root_id.clone(),
            object_key: root_object_key,
            revision: meta.updated_at,
            depth: 0,
            children: Vec::new(),
            children_state: ChildrenState::Unknown,
            expanded: false,
        });
        state.root_ids.push(node_id);
        state.index_by_route.insert(root_route_key, node_id);
    }

    fn load_child_specs(&self, starmap_id: &str) -> Option<Vec<ChildSpec>> {
        let container_starmap_id = starmap_id.to_string();
        let raw = self.starmap_graph_json(starmap_id).ok()?;
        let mut data = Self::envelope_data(&raw)?;
        let missing_definitions: HashSet<String> = data
            .get_mut("missingNodeDefinitionIds")
            .and_then(|ids| serde_json::from_value(ids.take()).ok())
            .unwrap_or_default();
        data.get_mut("graph")
            .map(serde_json::Value::take)
            .and_then(|graph| serde_json::from_value::<StarMapGraphDto>(graph).ok())
            .map(|graph| {
                let asset_by_instance: HashMap<String, String> = graph
                    .asset_bindings
                    .into_iter()
                    .map(|binding| (binding.instance_id, binding.asset_id))
                    .collect();
                let mut children = Vec::new();
                for embed in graph.embeds {
                    let target_starmap_id = embed.target_starmap_id;
                    let asset_id = target_starmap_id.clone();
                    let instance_id = embed.instance_id;
                    let title = embed
                        .label
                        .filter(|label| !label.trim().is_empty())
                        .or_else(|| self.title_for_starmap(&target_starmap_id))
                        .unwrap_or_else(|| target_starmap_id.clone());
                    children.push(ChildSpec {
                        kind: RowKind::Embed,
                        node_kind: None,
                        title,
                        starmap_id: target_starmap_id,
                        segment: Some(RouteSegment::Embed {
                            instance_id: instance_id.clone(),
                        }),
                        object_id: instance_id,
                        asset_id,
                        created_at: embed.created_at,
                        revision: embed.updated_at,
                    });
                }
                for node in graph.nodes {
                    let asset_id = asset_by_instance
                        .get(&node.id)
                        .cloned()
                        .unwrap_or_else(|| node.id.clone());
                    if let Some(portal) = node.portal {
                        let target_starmap_id = portal.destination_starmap_id;
                        let title = if node.title.trim().is_empty() {
                            self.title_for_starmap(&target_starmap_id)
                                .unwrap_or_else(|| target_starmap_id.clone())
                        } else {
                            node.title
                        };
                        children.push(ChildSpec {
                            kind: RowKind::Portal,
                            node_kind: None,
                            title,
                            starmap_id: target_starmap_id,
                            segment: Some(RouteSegment::Portal {
                                node_id: node.id.clone(),
                            }),
                            object_id: node.id,
                            asset_id,
                            created_at: node.created_at,
                            revision: node.updated_at,
                        });
                    } else {
                        let title = if missing_definitions.contains(&node.id) {
                            "节点内容缺失".to_string()
                        } else if node.title.trim().is_empty() {
                            "未命名节点".to_string()
                        } else {
                            node.title
                        };
                        children.push(ChildSpec {
                            kind: RowKind::Node,
                            node_kind: Some(node.kind),
                            title,
                            starmap_id: container_starmap_id.clone(),
                            segment: None,
                            object_id: node.id,
                            asset_id,
                            created_at: node.created_at,
                            revision: node.updated_at,
                        });
                    }
                }
                // 目录顺序不依赖 Core 快照的枚举顺序或对象的编辑时间。
                children.sort_unstable_by(|a, b| {
                    a.created_at
                        .cmp(&b.created_at)
                        .then_with(|| a.object_id.cmp(&b.object_id))
                });
                children
            })
    }

    fn ensure_children_loaded_internal(&self, key: &str) -> bool {
        let Some(node_id) = self.node_at_route(key) else {
            return false;
        };
        let (
            depth,
            children_state,
            children_loaded,
            starmap_id,
            root_starmap_id,
            segments,
            parent_starmap_id,
            kind,
        ) = {
            let state = self.state.borrow();
            let Some(row) = state.rows.get(node_id) else {
                return false;
            };
            (
                row.depth,
                row.children_state,
                !row.children.is_empty(),
                row.starmap_id.clone(),
                row.root_starmap_id.clone(),
                row.segments.clone(),
                row.starmap_id.clone(),
                row.kind,
            )
        };
        if kind == RowKind::Node {
            return true;
        }
        // `row_has_children` 探测真实 graph 后只缓存 Present/Empty，不会插入
        // 子行；因此 Present 但 children 为空时仍然必须在这里真正加载一次。
        if children_state == ChildrenState::Empty
            || (children_state == ChildrenState::Present && children_loaded)
        {
            return true;
        }

        let Some(specs) = self.load_child_specs(&starmap_id) else {
            return false;
        };

        if specs.is_empty() {
            let mut state = self.state.borrow_mut();
            if let Some(row) = state.rows.get_mut(node_id) {
                row.children_state = ChildrenState::Empty;
            }
            drop(state);
            return true;
        }

        let parent_route_key = route_key(&root_starmap_id, &segments);
        {
            let mut state = self.state.borrow_mut();
            let mut child_ids = Vec::with_capacity(specs.len());
            for spec in specs {
                let child_id = state.rows.len();
                let mut child_segments = segments.clone();
                if let Some(segment) = spec.segment {
                    child_segments.push(segment);
                }
                let child_route_key = route_key(&root_starmap_id, &child_segments);
                let child_object_key = object_key(&parent_route_key, spec.kind, &spec.object_id);
                state.rows.push(TreeRow {
                    title: spec.title,
                    starmap_id: spec.starmap_id,
                    root_starmap_id: root_starmap_id.clone(),
                    segments: child_segments,
                    parent_starmap_id: parent_starmap_id.clone(),
                    kind: spec.kind,
                    node_kind: spec.node_kind,
                    object_id: spec.object_id,
                    asset_id: spec.asset_id,
                    object_key: child_object_key.clone(),
                    revision: spec.revision,
                    depth: depth + 1,
                    children: Vec::new(),
                    children_state: if spec.kind == RowKind::Node {
                        ChildrenState::Empty
                    } else {
                        ChildrenState::Unknown
                    },
                    expanded: false,
                });
                if spec.kind.is_navigable() {
                    state.index_by_route.insert(child_route_key, child_id);
                }
                child_ids.push(child_id);
            }
            if let Some(row) = state.rows.get_mut(node_id) {
                row.children = child_ids;
                row.children_state = ChildrenState::Present;
                // 装载孩子只代表模型已有子项，不代表用户在 TreeView 里展开了
                // 该行；展开状态必须由 QML 的 expand/collapse 动作显式同步。
            }
        }
        true
    }
}

impl StarmapTreeModelRust {
    /// 切换根星图：换根时旧根的行、展开状态与路由索引都属于上一棵树，
    /// 必须在读取新根之前丢掉，否则读新根失败时会显示旧根的目录。
    pub(crate) fn set_root_starmap_id(&mut self, root_starmap_id: &str) {
        {
            let mut state = self.state.borrow_mut();
            if state.root_starmap_id == root_starmap_id {
                return;
            }
            state.root_starmap_id = root_starmap_id.to_string();
            state.rows.clear();
            state.root_ids.clear();
            state.index_by_route.clear();
            state.titles.clear();
        }
    }

    pub(crate) fn refresh(&self) -> Result<(), String> {
        self.refresh_internal()
    }

    pub(crate) fn ensure_children_loaded(&self, route_key: &str) -> bool {
        self.ensure_children_loaded_internal(route_key)
    }

    pub(crate) fn expanded_keys_json(&self) -> String {
        let keys: Vec<String> = self
            .state
            .borrow()
            .rows
            .iter()
            .filter(|row| row.expanded && row.kind.is_navigable() && !row.children.is_empty())
            .map(TreeRow::route_key)
            .collect();
        serde_json::to_string(&keys).unwrap_or_else(|_| "[]".to_string())
    }

    pub(crate) fn visible_rows_json(&self) -> String {
        fn push_row(state: &TreeState, node_id: usize, out: &mut Vec<serde_json::Value>) {
            let Some(row) = state.rows.get(node_id) else {
                return;
            };
            let has_children =
                row.kind.is_navigable() && row.children_state != ChildrenState::Empty;
            out.push(serde_json::json!({
                "title": row.title,
                "rowKind": row.kind.as_str(),
                "nodeKind": row.node_kind,
                "depth": row.depth,
                "routeKey": row.route_key(),
                "rootStarmapId": row.root_starmap_id,
                "routeSegments": segments_json(&row.segments),
                "objectKey": row.object_key,
                "objectId": row.object_id,
                "starmapId": row.starmap_id,
                "parentStarmapId": row.parent_starmap_id,
                "instanceId": row.instance_id(),
                "nodeId": row.node_id(),
                "revision": row.revision,
                "assetId": row.asset_id,
                "hasChildren": has_children,
                "expanded": row.expanded,
            }));
            if !row.expanded {
                return;
            }
            for child_id in &row.children {
                push_row(state, *child_id, out);
            }
        }

        let state = self.state.borrow();
        let mut rows = Vec::new();
        for root_id in &state.root_ids {
            push_row(&state, *root_id, &mut rows);
        }
        serde_json::to_string(&rows).unwrap_or_else(|_| "[]".to_string())
    }

    pub(crate) fn set_expanded(&self, route_key: &str, expanded: bool) {
        let Some(node_id) = self.node_at_route(route_key) else {
            return;
        };
        let mut state = self.state.borrow_mut();
        if let Some(row) = state.rows.get_mut(node_id) {
            row.expanded = expanded;
        }
    }
}

impl qobject::StarmapTreeModel {
    fn set_root_starmap_id(mut self: Pin<&mut Self>, root_starmap_id: &QString) {
        let text: String = root_starmap_id.into();
        self.as_mut().rust_mut().set_root_starmap_id(&text);
    }

    fn refresh(mut self: Pin<&mut Self>) -> bool {
        match self.as_mut().rust().refresh() {
            Ok(()) => true,
            // 同一根读取失败：保留当前树，把真实错误交给 QML 提示。
            Err(message) => {
                self.as_mut().load_failed(message.into());
                false
            }
        }
    }

    fn ensure_children_loaded(self: &Self, route_key: &QString) -> bool {
        let key: String = route_key.into();
        self.rust().ensure_children_loaded(&key)
    }

    fn expanded_keys_json(self: &Self) -> QString {
        self.rust().expanded_keys_json().into()
    }

    fn visible_rows_json(self: &Self) -> QString {
        self.rust().visible_rows_json().into()
    }

    fn set_expanded(self: &Self, route_key: &QString, expanded: bool) {
        let key: String = route_key.into();
        self.rust().set_expanded(&key, expanded);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;
    use serde_json::Value;

    #[test]
    fn root_graph_refresh_failure_retains_directory_until_retry_succeeds() {
        let workspace = tempfile::tempdir().expect("test workspace");
        let app = AppRef::default();
        let opened = app
            .with_app_mut(|backend| {
                backend.open_data_root_for_tests(workspace.path().to_str().expect("UTF-8 path"))
            })
            .expect("open app workspace");
        assert!(
            StarmapTreeModelRust::envelope_data(&opened.to_string()).is_some(),
            "{opened}"
        );
        let core = app
            .with_app(|backend| backend.core_api())
            .expect("access app")
            .expect("open Core");
        let root = core
            .create_starmap("Directory", "", None)
            .expect("root map");
        let other = core.create_starmap("Other", "", None).expect("another map");
        let first_node = crate::starmap_bridge::create_starmap_node(
            &core,
            &root.starmap_id,
            "First",
            "Note",
            0.0,
            0.0,
        );
        assert!(
            StarmapTreeModelRust::envelope_data(&first_node).is_some(),
            "{first_node}"
        );

        let mut model = StarmapTreeModelRust {
            app,
            state: RefCell::default(),
        };
        model.set_root_starmap_id(&root.starmap_id);
        model.refresh().expect("initial directory");
        let key = route_key(&root.starmap_id, &[]);
        model.set_expanded(&key, true);
        let before = model.visible_rows_json();
        let expanded = model.expanded_keys_json();
        let rows: Vec<Value> = serde_json::from_str(&before).expect("rows");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1]["title"], "First");

        // 只在合成工作区注入锁文件打开失败：元信息仍可读，读取 graph 会失败。
        let lock = workspace.path().join("workspace.write.lock");
        std::fs::remove_file(&lock).expect("remove idle test lock");
        std::fs::create_dir(&lock).expect("inject lock open failure");
        assert!(core.get_starmap(&root.starmap_id).is_ok());
        assert!(core.get_starmap_graph(&root.starmap_id).is_err());
        let failed = model.refresh();
        assert_eq!(
            model.visible_rows_json(),
            before,
            "failed refresh erased the directory"
        );
        assert_eq!(model.expanded_keys_json(), expanded);
        assert!(failed.is_err());

        std::fs::remove_dir(&lock).expect("restore test lock");
        let second_node = crate::starmap_bridge::create_starmap_node(
            &core,
            &root.starmap_id,
            "Second",
            "Note",
            10.0,
            0.0,
        );
        assert!(
            StarmapTreeModelRust::envelope_data(&second_node).is_some(),
            "{second_node}"
        );
        model.refresh().expect("same root is readable after retry");
        model.set_expanded(&key, true);
        let rows: Vec<Value> = serde_json::from_str(&model.visible_rows_json()).expect("rows");
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().any(|row| row["title"] == "Second"));

        // 换根后不能显示前一个星图；真实空图也不应被当成读取失败。
        std::fs::remove_file(&lock).expect("remove idle test lock");
        std::fs::create_dir(&lock).expect("inject lock open failure");
        model.set_root_starmap_id(&other.starmap_id);
        assert!(model.refresh().is_err());
        assert_eq!(model.visible_rows_json(), "[]");
        std::fs::remove_dir(lock).expect("restore test lock");
        model.refresh().expect("empty map is readable after retry");
        let rows: Vec<Value> = serde_json::from_str(&model.visible_rows_json()).expect("rows");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["title"], "Other");
        assert_eq!(rows[0]["hasChildren"], false);
    }
}
