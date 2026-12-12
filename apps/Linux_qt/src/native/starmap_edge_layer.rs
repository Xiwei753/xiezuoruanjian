// =============================================================================
// native/starmap_edge_layer.rs — 星图连线批量场景图图层（Issue #1029）
// =============================================================================
//
// 层级：Linux_qt 平台可视组件（QML 原生类型 `Sujian.StarMapEdgeLayer`）。
//
// 背景：旧实现为每条边创建一个全屏 Item + 两个 ShapePath，254 条边在每次
// 平移/缩放时都会各自重算 PathPolyline 并触发场景图重建。这里把“所有未选中边
// + 少量选中边”合并成两个 QSGGeometryNode。
//
// 评论修正（#1029 / #1031）：顶点只保存相对稳定 world anchor 的局部坐标与
// 线段方向；线宽固定为屏幕物理像素，箭头也按屏幕像素展开。平移/缩放只更新
// QSGTransformNode 矩阵与少量 uniform，不 allocate / memcpy 顶点。顶点只在
// 结构、节点位置、选择或锚点真正改变时重建，并分别记录 geometry/camera 统计。
//
// 线程约束：QML 属性在 GUI 线程写入；顶点数组只在同步阶段（GUI 线程被阻塞）
// 的 update_paint_node() 中读取。QSGNode / QSGGeometry / QSGMaterial 只在
// update_paint_node() 里创建或修改。
//
// 子模块（源码结构治理）：`diagnostics.rs` 保存渲染计数/资源状态快照与
// render_statistics_json()；`shaders.rs` 承载 C++ 材质、着色器与场景图更新
// 辅助函数。图层属性、顶点构建和 update_paint_node() 仍在本文件。
// =============================================================================

use cpp::cpp;
use qmetaobject::prelude::*;
use qmetaobject::scenegraph::{ContainerNode, SGNode};
use std::os::raw::c_void;
use std::sync::atomic::Ordering;

use crate::starmap_view::edge_render::{
    EdgeRender, EDGE_ARROW_HALF_WIDTH_PX, EDGE_ARROW_LENGTH_PX,
};

mod diagnostics;
mod shaders;

use diagnostics::{
    EdgeDiagnostics, EDGE_CAMERA_UPDATES, EDGE_DIAGNOSTICS, EDGE_GEOMETRY_UPDATES,
    EDGE_VERTEX_UPLOADS,
};
pub use diagnostics::render_statistics_json;

/// 星图连线批量图层（QML 类型 `Sujian.StarMapEdgeLayer`）。
#[derive(QObject, Default)]
pub struct StarMapEdgeLayer {
    base: qt_base_class!(trait QQuickItem),

    /// `EdgeRender` 数组 JSON（camelCase，与 Rust edge_render 输出一致）。
    edges_json: qt_property!(QString; ALIAS edgesJson WRITE set_edges_json),
    selected_edge_id: qt_property!(QString; ALIAS selectedEdgeId WRITE set_selected_edge_id),
    /// 当前画布被选中节点或入口的可见端点身份，例如 `node:<id>`。
    highlighted_anchor_id: qt_property!(QString; ALIAS highlightedAnchorId WRITE set_highlighted_anchor_id),
    zoom_level: qt_property!(f64; ALIAS zoomLevel WRITE set_zoom_level),
    pan_x: qt_property!(f64; ALIAS panX WRITE set_pan_x),
    pan_y: qt_property!(f64; ALIAS panY WRITE set_pan_y),
    anchor_x: qt_property!(f64; ALIAS anchorX WRITE set_anchor_x),
    anchor_y: qt_property!(f64; ALIAS anchorY WRITE set_anchor_y),
    reveal: qt_property!(f64; ALIAS reveal WRITE set_reveal),
    normal_width_px: qt_property!(f64; ALIAS normalWidthPx WRITE set_normal_width_px),
    selected_width_px: qt_property!(f64; ALIAS selectedWidthPx WRITE set_selected_width_px),
    normal_alpha: qt_property!(f64; ALIAS normalAlpha WRITE set_normal_alpha),
    selected_alpha: qt_property!(f64; ALIAS selectedAlpha WRITE set_selected_alpha),
    normal_color_hex: qt_property!(QString; ALIAS normalColorHex WRITE set_normal_color_hex),
    selected_color_hex: qt_property!(QString; ALIAS selectedColorHex WRITE set_selected_color_hex),

    edges: Vec<EdgeRender>,
    geometry_dirty: bool,
    cached_normal: Vec<f32>,
    cached_selected: Vec<f32>,
}

impl StarMapEdgeLayer {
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
        self.geometry_dirty = true;
        self.request_paint();
    }

    /// 结构 / 选择变化：下一次同步重新投影并上传可见顶点。
    fn invalidate_geometry(&mut self) {
        self.mark_geometry_dirty();
    }

    fn set_edges_json(&mut self, value: QString) {
        if self.edges_json == value {
            return;
        }
        self.edges_json = value.clone();
        let raw = value.to_string();
        self.edges = serde_json::from_str(&raw).unwrap_or_else(|err| {
            log::warn!("StarMapEdgeLayer invalid edges JSON: {err}");
            Vec::new()
        });
        self.invalidate_geometry();
    }

    fn set_selected_edge_id(&mut self, value: QString) {
        if self.selected_edge_id == value {
            return;
        }
        self.selected_edge_id = value;
        self.invalidate_geometry();
    }

    fn set_highlighted_anchor_id(&mut self, value: QString) {
        if self.highlighted_anchor_id != value {
            self.highlighted_anchor_id = value;
            self.invalidate_geometry();
        }
    }

    fn set_zoom_level(&mut self, value: f64) {
        if self.zoom_level == value {
            return;
        }
        self.zoom_level = value;
        self.request_paint();
    }

    fn set_pan_x(&mut self, value: f64) {
        if self.pan_x == value {
            return;
        }
        self.pan_x = value;
        self.request_paint();
    }

    fn set_pan_y(&mut self, value: f64) {
        if self.pan_y == value {
            return;
        }
        self.pan_y = value;
        self.request_paint();
    }

    fn set_anchor_x(&mut self, value: f64) {
        if self.anchor_x == value {
            return;
        }
        self.anchor_x = value;
        self.invalidate_geometry();
    }

    fn set_anchor_y(&mut self, value: f64) {
        if self.anchor_y == value {
            return;
        }
        self.anchor_y = value;
        self.invalidate_geometry();
    }

    fn set_reveal(&mut self, value: f64) {
        if self.reveal == value {
            return;
        }
        self.reveal = value;
        self.request_paint();
    }

    fn set_normal_width_px(&mut self, value: f64) {
        if self.normal_width_px == value {
            return;
        }
        self.normal_width_px = value;
        self.request_paint();
    }

    fn set_selected_width_px(&mut self, value: f64) {
        if self.selected_width_px == value {
            return;
        }
        self.selected_width_px = value;
        self.request_paint();
    }

    fn set_normal_alpha(&mut self, value: f64) {
        if self.normal_alpha == value {
            return;
        }
        self.normal_alpha = value;
        self.request_paint();
    }

    fn set_selected_alpha(&mut self, value: f64) {
        if self.selected_alpha == value {
            return;
        }
        self.selected_alpha = value;
        self.request_paint();
    }

    fn set_normal_color_hex(&mut self, value: QString) {
        if self.normal_color_hex == value {
            return;
        }
        self.normal_color_hex = value;
        self.request_paint();
    }

    fn set_selected_color_hex(&mut self, value: QString) {
        if self.selected_color_hex == value {
            return;
        }
        self.selected_color_hex = value;
        self.request_paint();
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

    fn sanitized_width_px(value: f64) -> f64 {
        if value.is_finite() {
            value.clamp(0.25, 16.0)
        } else {
            1.0
        }
    }

    /// 唯一顶点生成入口：世界端点保留 f64，只减去稳定 anchor 后转 f32。
    /// 相机变化不再重建这里；QSGTransformNode 用 f64 算出的 anchor 平移和
    /// zoom 缩放，shader 再把线段按屏幕像素展开。
    fn build_anchor_vertices(&self) -> (Vec<f32>, Vec<f32>) {
        let anchor_x = self.anchor_x;
        let anchor_y = self.anchor_y;
        if !anchor_x.is_finite() || !anchor_y.is_finite() {
            return (Vec::new(), Vec::new());
        }
        let selected_id = self.selected_edge_id.to_string();
        let highlighted_anchor = self.highlighted_anchor_id.to_string();
        let mut normal = Vec::with_capacity(self.edges.len() * 18);
        let mut selected = Vec::with_capacity(18);

        for edge in &self.edges {
            let target = if edge.is_highlighted(&selected_id, &highlighted_anchor) {
                &mut selected
            } else {
                &mut normal
            };

            for (a, b) in edge.segments() {
                let (sx0, sy0) = ((a.x - anchor_x) as f32, (a.y - anchor_y) as f32);
                let (sx1, sy1) = ((b.x - anchor_x) as f32, (b.y - anchor_y) as f32);
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let len = dx.hypot(dy);
                if !len.is_finite()
                    || len <= 1e-12
                    || ![sx0, sy0, sx1, sy1].iter().all(|value| value.is_finite())
                {
                    continue;
                }
                let (ufx, ufy) = ((dx / len) as f32, (dy / len) as f32);

                // 每个路径段由 shader 以固定屏幕像素展开。
                target.extend_from_slice(&[
                    sx0, sy0, ufx, ufy, -0.5, -1.0, 0.0, sx0, sy0, ufx, ufy, -0.5, 1.0, 0.0, sx1,
                    sy1, ufx, ufy, 0.5, 1.0, 0.0, sx0, sy0, ufx, ufy, -0.5, -1.0, 0.0, sx1, sy1,
                    ufx, ufy, 0.5, 1.0, 0.0, sx1, sy1, ufx, ufy, 0.5, -1.0, 0.0,
                ]);
            }
            let Some((ux, uy)) = edge.end_tangent() else {
                continue;
            };
            let (ufx, ufy) = (ux as f32, uy as f32);

            // 箭头：三个顶点都落在真实箭尖；aOffset 是屏幕像素偏移，
            // shader 用当前矩阵算出的屏幕方向展开固定大小三角形。
            let tip_x = edge.arrow_tip_x - anchor_x;
            let tip_y = edge.arrow_tip_y - anchor_y;
            if !tip_x.is_finite() || !tip_y.is_finite() {
                continue;
            }
            let (tx, ty) = (tip_x as f32, tip_y as f32);
            if !tx.is_finite() || !ty.is_finite() {
                continue;
            }
            let length = EDGE_ARROW_LENGTH_PX as f32;
            let half_width = EDGE_ARROW_HALF_WIDTH_PX as f32;
            target.extend_from_slice(&[
                tx,
                ty,
                ufx,
                ufy,
                0.0,
                0.0,
                1.0,
                tx,
                ty,
                ufx,
                ufy,
                -length,
                half_width,
                1.0,
                tx,
                ty,
                ufx,
                ufy,
                -length,
                -half_width,
                1.0,
            ]);
        }
        (normal, selected)
    }
}

impl QQuickItem for StarMapEdgeLayer {
    fn component_complete(&mut self) {
        let obj = self.get_cpp_object();
        if obj.is_null() {
            return;
        }
        // SAFETY: obj 是有效 QQuickItem 指针；ItemHasContents 启用 updatePaintNode。
        // qsb 已通过 qrc 注册，材质 shader 直接按资源路径加载。
        cpp!(unsafe [obj as "QQuickItem *"] {
            if (obj) {
                obj->setFlag(QQuickItem::ItemHasContents, true);
                obj->setClip(true);
            }
        });
        self.geometry_dirty = true;
        self.request_paint();
    }

    fn geometry_changed(&mut self, _new_geometry: QRectF, _old_geometry: QRectF) {
        // 顶点相对 world anchor，尺寸变化只影响 shader 的视口 uniform；
        // 不重建世界几何。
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

        // 唯一绘制路径：世界顶点只相对稳定 anchor 保存；相机变化只更新
        // QSGTransformNode 的 f64 平移/缩放与 shader uniform。
        let (width, height) = self.item_size();
        let zoom = if self.zoom_level.is_finite() && self.zoom_level > 0.0 {
            self.zoom_level
        } else {
            1.0
        };
        let geometry_dirty = self.geometry_dirty;
        if geometry_dirty {
            let (normal, selected) = self.build_anchor_vertices();
            self.cached_normal = normal;
            self.cached_selected = selected;
        }
        let normal_ptr = self.cached_normal.as_ptr();
        let selected_ptr = self.cached_selected.as_ptr();
        let normal_count = (self.cached_normal.len() / 7) as i32;
        let selected_count = (self.cached_selected.len() / 7) as i32;
        let normal_width_px = Self::sanitized_width_px(self.normal_width_px);
        let selected_width_px = Self::sanitized_width_px(self.selected_width_px);
        let normal_stroke_half = normal_width_px * 0.5;
        let selected_stroke_half = selected_width_px * 0.5;
        let (nr, ng, nb) = Self::color_parts(&self.normal_color_hex.to_string());
        let (sr, sg, sb) = Self::color_parts(&self.selected_color_hex.to_string());
        let reveal = if self.reveal.is_finite() {
            self.reveal.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let normal_alpha = if self.normal_alpha.is_finite() {
            self.normal_alpha.clamp(0.0, 1.0)
        } else {
            0.55
        } * reveal;
        let selected_alpha = if self.selected_alpha.is_finite() {
            self.selected_alpha.clamp(0.0, 1.0)
        } else {
            1.0
        } * reveal;
        // anchor 的屏幕位置 = pan + anchor × zoom；用 f64 计算后再交给
        // QSGTransformNode，避免把世界坐标乘进顶点缓冲。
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
        let qsg_matrix_zoom = zoom;
        if geometry_dirty {
            EDGE_GEOMETRY_UPDATES.fetch_add(1, Ordering::Relaxed);
            EDGE_VERTEX_UPLOADS.fetch_add(
                (normal_count.max(0) + selected_count.max(0)) as u64,
                Ordering::Relaxed,
            );
        } else {
            EDGE_CAMERA_UPDATES.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: raw 是本 item 渲染线程上的 paint node；两个顶点数组在调用期间
        // 保持有效，C++ 只在本函数内拷贝，不保留 Rust 指针。
        cpp!(unsafe [
            raw as "QSGNode *",
            tx as "double", ty as "double", qsg_matrix_zoom as "double",
            geometry_dirty as "bool",
            normal_ptr as "const float *",
            normal_count as "int",
            selected_ptr as "const float *",
            selected_count as "int",
            nr as "int", ng as "int", nb as "int", normal_alpha as "double",
            sr as "int", sg as "int", sb as "int", selected_alpha as "double",
            normal_stroke_half as "double", selected_stroke_half as "double",
            width as "double", height as "double"
        ] {
            sujian_starmap_edges_update(raw, tx, ty, qsg_matrix_zoom, geometry_dirty,
                                        normal_ptr, normal_count,
                                        selected_ptr, selected_count,
                                        nr, ng, nb, normal_alpha,
                                        sr, sg, sb, selected_alpha,
                                        normal_stroke_half, selected_stroke_half,
                                        width, height);
        });
        // SAFETY: raw 仍是本 item 的 paint node；只读几何/材质状态用于诊断。
        let debug_state = cpp!(unsafe [raw as "QSGNode *"] -> i64 as "qint64" {
            return sujian_edge_debug_state(raw);
        });
        let shader_bits = cpp!(unsafe [] -> i64 as "qint64" {
            return sujian_edge_shader_state_bits();
        });
        let geometry_flags = debug_state >> 40;
        let sample = self.edges.first();
        let sample_start_screen = sample
            .map(|edge| {
                (
                    edge.start_x * zoom + self.pan_x,
                    edge.start_y * zoom + self.pan_y,
                )
            })
            .unwrap_or((0.0, 0.0));
        let sample_end_screen = sample
            .map(|edge| {
                (
                    edge.end_x * zoom + self.pan_x,
                    edge.end_y * zoom + self.pan_y,
                )
            })
            .unwrap_or((0.0, 0.0));
        if let Ok(mut guard) = EDGE_DIAGNOSTICS.lock() {
            *guard = Some(EdgeDiagnostics {
                edge_render_count: self.edges.len(),
                normal_vertex_count: normal_count,
                selected_vertex_count: selected_count,
                normal_geometry_vertex_count: (debug_state & 0xfffff) as i32,
                selected_geometry_vertex_count: ((debug_state >> 20) & 0xfffff) as i32,
                normal_geometry_present: geometry_flags & 1 != 0,
                selected_geometry_present: geometry_flags & 2 != 0,
                normal_material_present: geometry_flags & 4 != 0,
                selected_material_present: geometry_flags & 8 != 0,
                viewport_x: width,
                viewport_y: height,
                stroke_half: normal_stroke_half,
                zoom,
                normal_width_px,
                selected_width_px,
                translate_x: tx,
                translate_y: ty,
                normal_color: format!("#{nr:02x}{ng:02x}{nb:02x}"),
                normal_alpha,
                selected_alpha,
                reveal,
                sample_edge_id: sample.map(|edge| edge.edge_id.clone()).unwrap_or_default(),
                sample_start_x: sample.map(|edge| edge.start_x).unwrap_or(0.0),
                sample_start_y: sample.map(|edge| edge.start_y).unwrap_or(0.0),
                sample_end_x: sample.map(|edge| edge.end_x).unwrap_or(0.0),
                sample_end_y: sample.map(|edge| edge.end_y).unwrap_or(0.0),
                sample_start_screen_x: sample_start_screen.0,
                sample_start_screen_y: sample_start_screen.1,
                sample_end_screen_x: sample_end_screen.0,
                sample_end_screen_y: sample_end_screen.1,
                clip_width: width,
                clip_height: height,
                shader_resource_exists: shader_bits & (1 << 0) != 0 && shader_bits & (1 << 1) != 0,
            });
        }
        self.geometry_dirty = false;
        // SAFETY: raw 是刚取回所有权的节点指针，交给 Qt 继续持有。
        unsafe { SGNode::from_raw(raw) }
    }
}
