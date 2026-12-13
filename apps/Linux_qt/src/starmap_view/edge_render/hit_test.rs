//! 星图边的命中测试（world / 屏幕坐标）。
//!
//! 从 `edge_render.rs` 按职责拆分：本文件只负责点到线/箭头三角形的距离
//! 与命中选择；渲染批次计算仍在父模块，测试在 `tests.rs`。

use super::*;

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

pub(crate) fn hit_test_world<'a>(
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

pub(crate) fn hit_test_screen<'a>(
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
/// "点在箭头上却点不中"：世界兜底箭头长 `EDGE_ARROW_LENGTH_PX`、半角 30°，
/// 翼尖离主线可达 `7 * sin(30°) = 3.5 world`，远大于放大后的屏幕折算阈值。
pub(crate) fn distance_to_edge_render(x: f32, y: f32, r: &EdgeRender) -> f64 {
    let px = f64::from(x);
    let py = f64::from(y);
    let shaft = r
        .segments()
        .map(|(a, b)| point_to_segment_distance_f64(px, py, a.x, a.y, b.x, b.y))
        .fold(f64::MAX, f64::min);
    shaft.min(arrow_triangle_distance(px, py, r))
}

/// 点到箭头三角形的距离：在三角形内部为 0，否则取到三条边的最短距离。
pub(crate) fn arrow_triangle_distance(px: f64, py: f64, r: &EdgeRender) -> f64 {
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
pub(crate) fn point_to_segment_distance_f64(
    px: f64,
    py: f64,
    ax: f64,
    ay: f64,
    bx: f64,
    by: f64,
) -> f64 {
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

pub(crate) fn cross_f64(ux: f64, uy: f64, vx: f64, vy: f64) -> f64 {
    ux * vy - uy * vx
}

pub(crate) fn point_in_triangle_f64(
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
