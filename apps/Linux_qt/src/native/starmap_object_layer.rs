// =============================================================================
// native/starmap_object_layer.rs — 星图节点卡片 / 子图圆壳批量场景图图层
// =============================================================================
//
// Issue #1035：节点卡片和子图入口圆壳不再各自创建 QML 矩形 / clip / Loader
// 子树，也不再按视口交集改写 delegate 尺寸。这里把所有普通节点卡片与入口
// 圆壳合并成少量 QSGGeometryNode：
//   - 顶点保存相对稳定 world anchor 的完整对象矩形（f64 → f32 局部坐标）；
//   - 相机平移 / 缩放只更新一个 QSGTransformNode 矩阵和少量 uniform；
//   - 展开进度（圆点 → 完整卡片）只改 shader 的有效半宽 / 圆角，不重建顶点；
//   - 选中 / 编辑 / 拖动的对象单独放入第 5 个动态批次；成员变化只重建静态
//     批次一次，之后拖动只重传这 6 个顶点，编辑透明度只改它的材质 uniform。
// 文字仍由 QML 实时矢量排版，且整层共用一个 world anchor 相机变换。
//
// 子模块（源码结构治理）：`diagnostics.rs` 保存渲染计数/资源状态快照与
// render_statistics_json()；`shaders.rs` 承载 C++ 材质、着色器与场景图更新
// 辅助函数；`geometry.rs` 构建静态/动态批次顶点。图层属性与 update_paint_node()
// 仍在本文件。
// =============================================================================

use cpp::cpp;
use qmetaobject::prelude::*;
use qmetaobject::scenegraph::{ContainerNode, SGNode};
use std::os::raw::c_void;
use std::sync::atomic::Ordering;

use serde::Deserialize;

mod diagnostics;
mod geometry;
mod shaders;

pub use diagnostics::render_statistics_json;
use diagnostics::{
    ObjectDiagnostics, OBJECT_ACTIVE_GEOMETRY_UPDATES, OBJECT_ACTIVE_VERTEX_UPLOADS,
    OBJECT_CAMERA_UPDATES, OBJECT_DIAGNOSTICS, OBJECT_GEOMETRY_UPDATES,
    OBJECT_STATIC_GEOMETRY_UPDATES, OBJECT_STATIC_VERTEX_UPLOADS, OBJECT_TEXT_CREATED,
    OBJECT_TEXT_DESTROYED, OBJECT_VERTEX_UPLOADS, OBJECT_ZOOM_FRAME_COUNT,
    OBJECT_ZOOM_FRAME_MAX_US, OBJECT_ZOOM_FRAME_TOTAL_US,
};

const FLOATS_PER_VERTEX: usize = 8;

#[derive(Clone, Deserialize)]
struct NodeRect {
    id: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Clone, Deserialize)]
struct EmbedRect {
    #[serde(rename = "instanceId")]
    id: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// 星图对象批量图层（QML 类型 `Sujian.StarMapObjectLayer`）。
#[derive(QObject, Default)]
pub struct StarMapObjectLayer {
    base: qt_base_class!(trait QQuickItem),

    nodes_json: qt_property!(QString; ALIAS nodesJson WRITE set_nodes_json),
    embeds_json: qt_property!(QString; ALIAS embedsJson WRITE set_embeds_json),
    selected_kind: qt_property!(QString; ALIAS selectedKind WRITE set_selected_kind),
    selected_id: qt_property!(QString; ALIAS selectedId WRITE set_selected_id),
    editing_kind: qt_property!(QString; ALIAS editingKind WRITE set_editing_kind),
    editing_id: qt_property!(QString; ALIAS editingId WRITE set_editing_id),
    editing_progress: qt_property!(f64; ALIAS editingProgress WRITE set_editing_progress),
    drag_kind: qt_property!(QString; ALIAS dragKind WRITE set_drag_kind),
    drag_id: qt_property!(QString; ALIAS dragId WRITE set_drag_id),
    drag_x: qt_property!(f64; ALIAS dragX WRITE set_drag_x),
    drag_y: qt_property!(f64; ALIAS dragY WRITE set_drag_y),
    zoom_level: qt_property!(f64; ALIAS zoomLevel WRITE set_zoom_level),
    pan_x: qt_property!(f64; ALIAS panX WRITE set_pan_x),
    pan_y: qt_property!(f64; ALIAS panY WRITE set_pan_y),
    anchor_x: qt_property!(f64; ALIAS anchorX WRITE set_anchor_x),
    anchor_y: qt_property!(f64; ALIAS anchorY WRITE set_anchor_y),
    reveal: qt_property!(f64; ALIAS reveal WRITE set_reveal),
    reveal_dot_radius_px: qt_property!(f64; ALIAS revealDotRadiusPx WRITE set_reveal_dot_radius_px),
    corner_radius: qt_property!(f64; ALIAS cornerRadius WRITE set_corner_radius),
    visible_text_count: qt_property!(i32; ALIAS visibleTextCount WRITE set_visible_text_count),
    node_fill_hex: qt_property!(QString; ALIAS nodeFillHex WRITE set_node_fill_hex),
    node_border_hex: qt_property!(QString; ALIAS nodeBorderHex WRITE set_node_border_hex),
    selected_border_hex: qt_property!(QString; ALIAS selectedBorderHex WRITE set_selected_border_hex),
    embed_fill_hex: qt_property!(QString; ALIAS embedFillHex WRITE set_embed_fill_hex),
    embed_border_hex: qt_property!(QString; ALIAS embedBorderHex WRITE set_embed_border_hex),
    node_border_px: qt_property!(f64; ALIAS nodeBorderPx WRITE set_node_border_px),
    node_selected_border_px: qt_property!(f64; ALIAS nodeSelectedBorderPx WRITE set_node_selected_border_px),
    embed_border_px: qt_property!(f64; ALIAS embedBorderPx WRITE set_embed_border_px),
    embed_selected_border_px: qt_property!(f64; ALIAS embedSelectedBorderPx WRITE set_embed_selected_border_px),
    outline_only: qt_property!(bool; ALIAS outlineOnly WRITE set_outline_only),

    note_text_created: qt_method!(fn(&mut self)),
    note_text_destroyed: qt_method!(fn(&mut self)),
    note_zoom_frame: qt_method!(fn(&mut self, duration_ms: f64)),

    nodes: Vec<NodeRect>,
    embeds: Vec<EmbedRect>,
    static_geometry_dirty: bool,
    active_geometry_dirty: bool,
    camera_dirty: bool,
    cached_node_normal: Vec<f32>,
    cached_node_selected: Vec<f32>,
    cached_embed_normal: Vec<f32>,
    cached_embed_selected: Vec<f32>,
    cached_active: Vec<f32>,
}

impl StarMapObjectLayer {
    fn request_paint(&mut self) {
        let obj = self.get_cpp_object();
        if obj.is_null() {
            return;
        }
        // SAFETY: obj 是本组件 QQuickItem 的 C++ 指针；update() 只安排场景图同步。
        cpp!(unsafe [obj as "QQuickItem *"] {
            if (obj)
                obj->update();
        });
    }

    fn mark_geometry_dirty(&mut self) {
        self.static_geometry_dirty = true;
        self.active_geometry_dirty = true;
        self.request_paint();
    }

    fn mark_active_geometry_dirty(&mut self) {
        self.active_geometry_dirty = true;
        self.request_paint();
    }

    fn mark_camera_dirty(&mut self) {
        self.camera_dirty = true;
        self.request_paint();
    }

    fn set_nodes_json(&mut self, value: QString) {
        if self.nodes_json == value {
            return;
        }
        self.nodes_json = value.clone();
        self.nodes = serde_json::from_str(&value.to_string()).unwrap_or_else(|err| {
            log::warn!("StarMapObjectLayer invalid nodes JSON: {err}");
            Vec::new()
        });
        self.mark_geometry_dirty();
    }

    fn set_embeds_json(&mut self, value: QString) {
        if self.embeds_json == value {
            return;
        }
        self.embeds_json = value.clone();
        self.embeds = serde_json::from_str(&value.to_string()).unwrap_or_else(|err| {
            log::warn!("StarMapObjectLayer invalid embeds JSON: {err}");
            Vec::new()
        });
        self.mark_geometry_dirty();
    }

    fn set_selected_kind(&mut self, value: QString) {
        if self.selected_kind == value {
            return;
        }
        self.selected_kind = value;
        self.mark_geometry_dirty();
    }

    fn set_selected_id(&mut self, value: QString) {
        if self.selected_id == value {
            return;
        }
        self.selected_id = value;
        self.mark_geometry_dirty();
    }

    fn set_editing_kind(&mut self, value: QString) {
        if self.editing_kind == value {
            return;
        }
        self.editing_kind = value;
        self.mark_geometry_dirty();
    }

    fn set_editing_id(&mut self, value: QString) {
        if self.editing_id == value {
            return;
        }
        self.editing_id = value;
        self.mark_geometry_dirty();
    }

    fn set_editing_progress(&mut self, value: f64) {
        if self.editing_progress == value {
            return;
        }
        self.editing_progress = value;
        // 编辑透明度是活动批次的材质参数，只重传这一个对象的 uniform，不重建几何。
        self.request_paint();
    }

    fn set_drag_kind(&mut self, value: QString) {
        if self.drag_kind == value {
            return;
        }
        self.drag_kind = value;
        self.mark_geometry_dirty();
    }

    fn set_drag_id(&mut self, value: QString) {
        if self.drag_id == value {
            return;
        }
        self.drag_id = value;
        self.mark_geometry_dirty();
    }

    fn set_drag_x(&mut self, value: f64) {
        if self.drag_x == value {
            return;
        }
        self.drag_x = value;
        self.mark_active_geometry_dirty();
    }

    fn set_drag_y(&mut self, value: f64) {
        if self.drag_y == value {
            return;
        }
        self.drag_y = value;
        self.mark_active_geometry_dirty();
    }

    fn set_zoom_level(&mut self, value: f64) {
        if self.zoom_level == value {
            return;
        }
        self.zoom_level = value;
        self.mark_camera_dirty();
    }

    fn set_pan_x(&mut self, value: f64) {
        if self.pan_x == value {
            return;
        }
        self.pan_x = value;
        self.mark_camera_dirty();
    }

    fn set_pan_y(&mut self, value: f64) {
        if self.pan_y == value {
            return;
        }
        self.pan_y = value;
        self.mark_camera_dirty();
    }

    fn set_anchor_x(&mut self, value: f64) {
        if self.anchor_x == value {
            return;
        }
        self.anchor_x = value;
        self.camera_dirty = true;
        self.mark_geometry_dirty();
    }

    fn set_anchor_y(&mut self, value: f64) {
        if self.anchor_y == value {
            return;
        }
        self.anchor_y = value;
        self.camera_dirty = true;
        self.mark_geometry_dirty();
    }

    fn set_reveal(&mut self, value: f64) {
        if self.reveal == value {
            return;
        }
        self.reveal = value;
        self.request_paint();
    }

    fn set_reveal_dot_radius_px(&mut self, value: f64) {
        if self.reveal_dot_radius_px == value {
            return;
        }
        self.reveal_dot_radius_px = value;
        self.request_paint();
    }

    fn set_corner_radius(&mut self, value: f64) {
        if self.corner_radius == value {
            return;
        }
        self.corner_radius = value;
        self.mark_geometry_dirty();
    }

    fn set_visible_text_count(&mut self, value: i32) {
        self.visible_text_count = value.max(0);
    }

    fn set_node_fill_hex(&mut self, value: QString) {
        if self.node_fill_hex == value {
            return;
        }
        self.node_fill_hex = value;
        self.request_paint();
    }

    fn set_node_border_hex(&mut self, value: QString) {
        if self.node_border_hex == value {
            return;
        }
        self.node_border_hex = value;
        self.request_paint();
    }

    fn set_selected_border_hex(&mut self, value: QString) {
        if self.selected_border_hex == value {
            return;
        }
        self.selected_border_hex = value;
        self.request_paint();
    }

    fn set_embed_fill_hex(&mut self, value: QString) {
        if self.embed_fill_hex == value {
            return;
        }
        self.embed_fill_hex = value;
        self.request_paint();
    }

    fn set_embed_border_hex(&mut self, value: QString) {
        if self.embed_border_hex == value {
            return;
        }
        self.embed_border_hex = value;
        self.request_paint();
    }

    fn set_node_border_px(&mut self, value: f64) {
        if self.node_border_px == value {
            return;
        }
        self.node_border_px = value;
        self.request_paint();
    }

    fn set_node_selected_border_px(&mut self, value: f64) {
        if self.node_selected_border_px == value {
            return;
        }
        self.node_selected_border_px = value;
        self.request_paint();
    }

    fn set_embed_border_px(&mut self, value: f64) {
        if self.embed_border_px == value {
            return;
        }
        self.embed_border_px = value;
        self.request_paint();
    }

    fn set_embed_selected_border_px(&mut self, value: f64) {
        if self.embed_selected_border_px == value {
            return;
        }
        self.embed_selected_border_px = value;
        self.request_paint();
    }

    fn set_outline_only(&mut self, value: bool) {
        if self.outline_only == value {
            return;
        }
        self.outline_only = value;
        self.request_paint();
    }

    fn note_text_created(&mut self) {
        OBJECT_TEXT_CREATED.fetch_add(1, Ordering::Relaxed);
    }

    fn note_text_destroyed(&mut self) {
        OBJECT_TEXT_DESTROYED.fetch_add(1, Ordering::Relaxed);
    }

    fn note_zoom_frame(&mut self, duration_ms: f64) {
        if !duration_ms.is_finite() || duration_ms < 0.0 {
            return;
        }
        let micros = (duration_ms * 1000.0).round() as u64;
        OBJECT_ZOOM_FRAME_COUNT.fetch_add(1, Ordering::Relaxed);
        OBJECT_ZOOM_FRAME_TOTAL_US.fetch_add(micros, Ordering::Relaxed);
        OBJECT_ZOOM_FRAME_MAX_US.fetch_max(micros, Ordering::Relaxed);
    }

    fn item_size(&self) -> (f64, f64) {
        let obj = self.get_cpp_object();
        if obj.is_null() {
            return (0.0, 0.0);
        }
        // SAFETY: obj 是有效的 QQuickItem 指针；只读 width()/height()。
        let w = cpp!(unsafe [obj as "QQuickItem *"] -> f64 as "double" {
            return obj ? obj->width() : 0.0;
        });
        let h = cpp!(unsafe [obj as "QQuickItem *"] -> f64 as "double" {
            return obj ? obj->height() : 0.0;
        });
        (w, h)
    }

    fn color_parts(hex: &str) -> (i32, i32, i32) {
        let color = qmetaobject::QColor::from_name(hex);
        (color.red(), color.green(), color.blue())
    }

    fn sanitized_px(value: f64, fallback: f64) -> f64 {
        if value.is_finite() {
            value.clamp(0.25, 8.0)
        } else {
            fallback
        }
    }

    fn sanitized_radius(value: f64) -> f64 {
        if value.is_finite() {
            value.clamp(0.0, 4096.0)
        } else {
            6.0
        }
    }

    fn editing_alpha(&self, kind: &str, id: &str) -> f32 {
        let editing_kind = self.editing_kind.to_string();
        let editing_id = self.editing_id.to_string();
        if editing_kind == kind && editing_id == id {
            let progress = if self.editing_progress.is_finite() {
                self.editing_progress.clamp(0.0, 1.0)
            } else {
                0.0
            };
            (1.0 - progress) as f32
        } else {
            1.0
        }
    }

    fn is_selected(&self, kind: &str, id: &str) -> bool {
        let selected_kind = self.selected_kind.to_string();
        let selected_id = self.selected_id.to_string();
        (selected_kind == kind && selected_id == id)
            || (self.editing_kind.to_string() == kind && self.editing_id.to_string() == id)
    }

    fn dragged_position(&self, kind: &str, id: &str, x: f64, y: f64) -> (f64, f64) {
        if self.drag_kind.to_string() == kind && self.drag_id.to_string() == id {
            (self.drag_x, self.drag_y)
        } else {
            (x, y)
        }
    }

    /// 活动对象优先级：正在编辑 > 正在拖动 > 当前选中。它从静态批次中排除，
    /// 由第 5 个动态批次单独提交。
    fn active_identity(&self) -> Option<(String, String)> {
        let candidates = [
            (&self.editing_kind, &self.editing_id),
            (&self.drag_kind, &self.drag_id),
            (&self.selected_kind, &self.selected_id),
        ];
        for (kind, id) in candidates {
            let kind = kind.to_string();
            let id = id.to_string();
            if !kind.is_empty() && !id.is_empty() {
                return Some((kind, id));
            }
        }
        None
    }

    fn is_active(active: Option<(&str, &str)>, kind: &str, id: &str) -> bool {
        match active {
            Some((active_kind, active_id)) => active_kind == kind && active_id == id,
            None => false,
        }
    }
}

impl QQuickItem for StarMapObjectLayer {
    fn component_complete(&mut self) {
        let obj = self.get_cpp_object();
        if obj.is_null() {
            return;
        }
        // SAFETY: obj 是有效 QQuickItem 指针；ItemHasContents 启用 updatePaintNode。
        cpp!(unsafe [obj as "QQuickItem *"] {
            if (obj) {
                obj->setFlag(QQuickItem::ItemHasContents, true);
                obj->setClip(true);
            }
        });
        self.static_geometry_dirty = true;
        self.active_geometry_dirty = true;
        self.camera_dirty = true;
        self.request_paint();
    }

    fn geometry_changed(&mut self, _new_geometry: QRectF, _old_geometry: QRectF) {
        self.camera_dirty = true;
        self.request_paint();
    }

    fn update_paint_node(&mut self, node: SGNode<ContainerNode>) -> SGNode<ContainerNode> {
        let mut raw = node.into_raw();
        if raw.is_null() {
            // SAFETY: 空占位节点由父节点回收。
            raw = cpp!(unsafe [] -> *mut c_void as "QSGNode *" {
                QSGNode *placeholder = new QSGNode;
                placeholder->setFlag(QSGNode::OwnedByParent);
                return placeholder;
            });
        }

        let (width, height) = self.item_size();
        let zoom = if self.zoom_level.is_finite() && self.zoom_level > 0.0 {
            self.zoom_level
        } else {
            1.0
        };
        let active_identity = self.active_identity();
        let active_key = active_identity
            .as_ref()
            .map(|(kind, id)| (kind.as_str(), id.as_str()));
        let static_geometry_dirty = self.static_geometry_dirty;
        let active_geometry_dirty = self.active_geometry_dirty || static_geometry_dirty;
        if static_geometry_dirty {
            let (node_normal, node_selected, embed_normal, embed_selected) =
                self.build_static_vertices(active_key);
            self.cached_node_normal = node_normal;
            self.cached_node_selected = node_selected;
            self.cached_embed_normal = embed_normal;
            self.cached_embed_selected = embed_selected;
        }
        if active_geometry_dirty {
            self.cached_active = self.build_active_vertices(active_key);
        }
        let node_normal_count = (self.cached_node_normal.len() / FLOATS_PER_VERTEX) as i32;
        let node_selected_count = (self.cached_node_selected.len() / FLOATS_PER_VERTEX) as i32;
        let embed_normal_count = (self.cached_embed_normal.len() / FLOATS_PER_VERTEX) as i32;
        let embed_selected_count = (self.cached_embed_selected.len() / FLOATS_PER_VERTEX) as i32;
        let active_count = (self.cached_active.len() / FLOATS_PER_VERTEX) as i32;

        let (nfr, nfg, nfb) = Self::color_parts(&self.node_fill_hex.to_string());
        let (efr, efg, efb) = Self::color_parts(&self.embed_fill_hex.to_string());
        let (sr, sg, sb) = Self::color_parts(&self.selected_border_hex.to_string());
        let (nbr, nbg, nbb) = Self::color_parts(&self.node_border_hex.to_string());
        let (ebr, ebg, ebb) = Self::color_parts(&self.embed_border_hex.to_string());
        let node_border_px = Self::sanitized_px(self.node_border_px, 1.0);
        let node_selected_border_px = Self::sanitized_px(self.node_selected_border_px, 2.0);
        let embed_border_px = Self::sanitized_px(self.embed_border_px, 2.0);
        let embed_selected_border_px = Self::sanitized_px(self.embed_selected_border_px, 3.0);
        let reveal = if self.reveal.is_finite() {
            self.reveal.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let dot_px = if self.reveal_dot_radius_px.is_finite() {
            self.reveal_dot_radius_px.max(0.0)
        } else {
            4.0
        };
        let dot_world_radius = dot_px / zoom;
        let (tx, ty) = if self.anchor_x.is_finite()
            && self.anchor_y.is_finite()
            && self.pan_x.is_finite()
            && self.pan_y.is_finite()
        {
            (
                self.pan_x + self.anchor_x * zoom,
                self.pan_y + self.anchor_y * zoom,
            )
        } else {
            (0.0, 0.0)
        };

        if static_geometry_dirty {
            let static_vertices = (node_normal_count.max(0)
                + node_selected_count.max(0)
                + embed_normal_count.max(0)
                + embed_selected_count.max(0)) as u64;
            OBJECT_GEOMETRY_UPDATES.fetch_add(1, Ordering::Relaxed);
            OBJECT_STATIC_GEOMETRY_UPDATES.fetch_add(1, Ordering::Relaxed);
            OBJECT_VERTEX_UPLOADS.fetch_add(static_vertices, Ordering::Relaxed);
            OBJECT_STATIC_VERTEX_UPLOADS.fetch_add(static_vertices, Ordering::Relaxed);
        }
        if active_geometry_dirty {
            let active_vertices = active_count.max(0) as u64;
            OBJECT_GEOMETRY_UPDATES.fetch_add(1, Ordering::Relaxed);
            OBJECT_ACTIVE_GEOMETRY_UPDATES.fetch_add(1, Ordering::Relaxed);
            OBJECT_VERTEX_UPLOADS.fetch_add(active_vertices, Ordering::Relaxed);
            OBJECT_ACTIVE_VERTEX_UPLOADS.fetch_add(active_vertices, Ordering::Relaxed);
        }
        if self.camera_dirty {
            OBJECT_CAMERA_UPDATES.fetch_add(1, Ordering::Relaxed);
            self.camera_dirty = false;
        }

        let active_kind = active_identity
            .as_ref()
            .map(|(kind, _)| kind.as_str())
            .unwrap_or("");
        let active_id = active_identity
            .as_ref()
            .map(|(_, id)| id.as_str())
            .unwrap_or("");
        let active_selected = self.is_selected(active_kind, active_id);
        let active_is_embed = active_kind == "embed";
        let (afr, afg, afb) = if active_is_embed {
            (efr, efg, efb)
        } else {
            (nfr, nfg, nfb)
        };
        let (abr, abg, abb) = if active_selected {
            (sr, sg, sb)
        } else if active_is_embed {
            (ebr, ebg, ebb)
        } else {
            (nbr, nbg, nbb)
        };
        let active_border_px = if active_selected {
            if active_is_embed {
                embed_selected_border_px
            } else {
                node_selected_border_px
            }
        } else if active_is_embed {
            embed_border_px
        } else {
            node_border_px
        };
        let active_alpha = self.editing_alpha(active_kind, active_id) as f64;

        let node_normal_ptr = self.cached_node_normal.as_ptr();
        let node_selected_ptr = self.cached_node_selected.as_ptr();
        let embed_normal_ptr = self.cached_embed_normal.as_ptr();
        let embed_selected_ptr = self.cached_embed_selected.as_ptr();
        let active_ptr = self.cached_active.as_ptr();
        let static_fill_alpha = if self.outline_only { 0.0f64 } else { 1.0f64 };
        let node_alpha = static_fill_alpha;
        let embed_alpha = static_fill_alpha;
        let selected_alpha = 1.0f64;
        let node_border_alpha = 1.0f64;
        let embed_border_alpha = 1.0f64;
        // SAFETY: raw 是本 item 渲染线程上的 paint node；静态与活动顶点数组在
        // 调用期间保持有效，C++ 只在本函数内拷贝，不保留 Rust 指针。
        cpp!(unsafe [
            raw as "QSGNode *",
            tx as "double", ty as "double", zoom as "double",
            static_geometry_dirty as "bool",
            node_normal_ptr as "const float *", node_normal_count as "int",
            node_selected_ptr as "const float *", node_selected_count as "int",
            embed_normal_ptr as "const float *", embed_normal_count as "int",
            embed_selected_ptr as "const float *", embed_selected_count as "int",
            nfr as "int", nfg as "int", nfb as "int", node_alpha as "double",
            efr as "int", efg as "int", efb as "int", embed_alpha as "double",
            sr as "int", sg as "int", sb as "int", selected_alpha as "double",
            nbr as "int", nbg as "int", nbb as "int", node_border_alpha as "double",
            ebr as "int", ebg as "int", ebb as "int", embed_border_alpha as "double",
            node_border_px as "double", node_selected_border_px as "double",
            embed_border_px as "double", embed_selected_border_px as "double",
            width as "double", height as "double",
            reveal as "double", dot_world_radius as "double",
            active_geometry_dirty as "bool",
            active_ptr as "const float *", active_count as "int",
            afr as "int", afg as "int", afb as "int", active_alpha as "double",
            abr as "int", abg as "int", abb as "int",
            active_border_px as "double"
        ] {
            sujian_starmap_objects_update(
                raw, tx, ty, zoom, static_geometry_dirty,
                node_normal_ptr, node_normal_count,
                node_selected_ptr, node_selected_count,
                embed_normal_ptr, embed_normal_count,
                embed_selected_ptr, embed_selected_count,
                nfr, nfg, nfb, node_alpha,
                efr, efg, efb, embed_alpha,
                sr, sg, sb, selected_alpha,
                nbr, nbg, nbb, node_border_alpha,
                ebr, ebg, ebb, embed_border_alpha,
                node_border_px, node_selected_border_px,
                embed_border_px, embed_selected_border_px,
                width, height, reveal, dot_world_radius);
            sujian_starmap_objects_update_active(
                raw, active_geometry_dirty,
                active_ptr, active_count,
                afr, afg, afb, active_alpha,
                abr, abg, abb, active_alpha,
                active_border_px, width, height, zoom, reveal,
                dot_world_radius);
        });

        // SAFETY: raw 仍是本 item 的 paint node；只读几何状态用于诊断。
        let debug_state = cpp!(unsafe [raw as "QSGNode *"] -> i64 as "qint64" {
            return sujian_object_debug_state(raw);
        });
        let shader_bits = cpp!(unsafe [] -> i64 as "qint64" {
            return sujian_object_shader_state_bits();
        });
        let sample = self.nodes.first();
        if let Ok(mut guard) = OBJECT_DIAGNOSTICS.lock() {
            *guard = Some(ObjectDiagnostics {
                node_count: self.nodes.len(),
                embed_count: self.embeds.len(),
                node_normal_vertex_count: node_normal_count,
                node_selected_vertex_count: node_selected_count,
                embed_normal_vertex_count: embed_normal_count,
                embed_selected_vertex_count: embed_selected_count,
                node_normal_geometry_present: (debug_state >> 60) & 1 != 0,
                node_selected_geometry_present: (debug_state >> 61) & 1 != 0,
                embed_normal_geometry_present: (debug_state >> 62) & 1 != 0,
                embed_selected_geometry_present: (debug_state >> 63) & 1 != 0,
                active_vertex_count: active_count,
                active_kind: active_kind.to_string(),
                active_id: active_id.to_string(),
                visible_text_count: self.visible_text_count,
                anchor_x: self.anchor_x,
                anchor_y: self.anchor_y,
                zoom,
                translate_x: tx,
                translate_y: ty,
                reveal,
                corner_radius: self.corner_radius,
                sample_node_id: sample.map(|node| node.id.clone()).unwrap_or_default(),
                sample_node_x: sample.map(|node| node.x).unwrap_or(0.0),
                sample_node_y: sample.map(|node| node.y).unwrap_or(0.0),
                sample_node_width: sample.map(|node| node.width).unwrap_or(0.0),
                sample_node_height: sample.map(|node| node.height).unwrap_or(0.0),
                shader_resource_exists: shader_bits & (1 << 0) != 0 && shader_bits & (1 << 1) != 0,
            });
        }
        self.static_geometry_dirty = false;
        self.active_geometry_dirty = false;
        // SAFETY: raw 是刚取回所有权的节点指针，交给 Qt 继续持有。
        unsafe { SGNode::from_raw(raw) }
    }
}
