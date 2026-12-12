//! 星图对象图层的静态/动态批次顶点构建。
//!
//! 从 `starmap_object_layer.rs` 按职责拆分：本文件只负责把节点卡片与子图
//! 圆壳的 world 矩形展开成 QSG 顶点（6 顶点/对象）；图层属性、场景图更新
//! 与诊断仍在父模块和 `diagnostics.rs` / `shaders.rs`。

use super::*;

impl StarMapObjectLayer {
    /// 静态批次只保存非活动对象的完整 world 矩形；相机变化不重建这里。
    pub(super) fn build_static_vertices(
        &self,
        active: Option<(&str, &str)>,
    ) -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>) {
        let anchor_x = self.anchor_x;
        let anchor_y = self.anchor_y;
        if !anchor_x.is_finite() || !anchor_y.is_finite() {
            return (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        }
        let corner = Self::sanitized_radius(self.corner_radius);
        let node_count = self.nodes.len();
        let embed_count = self.embeds.len();
        let mut node_normal = Vec::with_capacity(node_count * 48);
        let mut node_selected = Vec::with_capacity(48);
        let mut embed_normal = Vec::with_capacity(embed_count * 48);
        let mut embed_selected = Vec::with_capacity(48);

        for node in &self.nodes {
            if Self::is_active(active, "node", &node.id) {
                continue;
            }
            let (x, y) = self.dragged_position("node", &node.id, node.x, node.y);
            if !x.is_finite() || !y.is_finite() {
                continue;
            }
            let selected = self.is_selected("node", &node.id);
            let target = if selected {
                &mut node_selected
            } else {
                &mut node_normal
            };
            Self::push_rounded_rect(
                target,
                x,
                y,
                node.width,
                node.height,
                anchor_x,
                anchor_y,
                corner,
                1.0,
                false,
            );
        }

        for embed in &self.embeds {
            if Self::is_active(active, "embed", &embed.id) {
                continue;
            }
            let (x, y) = self.dragged_position("embed", &embed.id, embed.x, embed.y);
            if !x.is_finite() || !y.is_finite() {
                continue;
            }
            let selected = self.is_selected("embed", &embed.id);
            let target = if selected {
                &mut embed_selected
            } else {
                &mut embed_normal
            };
            Self::push_rounded_rect(
                target,
                x,
                y,
                embed.width,
                embed.height,
                anchor_x,
                anchor_y,
                corner,
                1.0,
                true,
            );
        }

        (node_normal, node_selected, embed_normal, embed_selected)
    }

    /// 当前选中 / 编辑 / 拖动的单个对象。拖动坐标和编辑透明度变化都只更新
    /// 这一小段顶点或材质，不会触碰静态批次。
    pub(super) fn build_active_vertices(&self, active: Option<(&str, &str)>) -> Vec<f32> {
        let Some((kind, id)) = active else {
            return Vec::new();
        };
        let anchor_x = self.anchor_x;
        let anchor_y = self.anchor_y;
        if !anchor_x.is_finite() || !anchor_y.is_finite() {
            return Vec::new();
        }
        let corner = Self::sanitized_radius(self.corner_radius);
        let mut vertices = Vec::with_capacity(48);
        if kind == "node" {
            if let Some(node) = self.nodes.iter().find(|node| node.id == id) {
                let (x, y) = self.dragged_position(kind, id, node.x, node.y);
                Self::push_rounded_rect(
                    &mut vertices,
                    x,
                    y,
                    node.width,
                    node.height,
                    anchor_x,
                    anchor_y,
                    corner,
                    1.0,
                    false,
                );
            }
        } else if kind == "embed" {
            if let Some(embed) = self.embeds.iter().find(|embed| embed.id == id) {
                let (x, y) = self.dragged_position(kind, id, embed.x, embed.y);
                Self::push_rounded_rect(
                    &mut vertices,
                    x,
                    y,
                    embed.width,
                    embed.height,
                    anchor_x,
                    anchor_y,
                    corner,
                    1.0,
                    true,
                );
            }
        }
        vertices
    }

    fn push_rounded_rect(
        target: &mut Vec<f32>,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        anchor_x: f64,
        anchor_y: f64,
        corner: f64,
        alpha: f32,
        circle: bool,
    ) {
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            return;
        }
        let half_w = width * 0.5;
        let half_h = height * 0.5;
        let center_x = x + half_w - anchor_x;
        let center_y = y + half_h - anchor_y;
        if !center_x.is_finite() || !center_y.is_finite() {
            return;
        }
        let radius = if circle {
            half_w.min(half_h)
        } else {
            corner.min(half_w.min(half_h))
        } as f32;
        let (cx, cy) = (center_x as f32, center_y as f32);
        let (hw, hh) = (half_w as f32, half_h as f32);
        if !cx.is_finite() || !cy.is_finite() || !hw.is_finite() || !hh.is_finite() {
            return;
        }
        // 两个三角形。第 0 个 position 属性必须是完整矩形角点，Qt Scene Graph
        // 才能按真实物体范围计算批次 bounds；aCorner 仍用于 shader 内还原中心、
        // 计算 SDF 与抗锯齿扩边。
        for (corner_x, corner_y) in [
            (-1.0f32, -1.0f32),
            (1.0, -1.0),
            (-1.0, 1.0),
            (1.0, -1.0),
            (1.0, 1.0),
            (-1.0, 1.0),
        ] {
            target.extend_from_slice(&[
                cx + corner_x * hw,
                cy + corner_y * hh,
                hw,
                hh,
                corner_x,
                corner_y,
                radius,
                alpha,
            ]);
        }
    }
}
