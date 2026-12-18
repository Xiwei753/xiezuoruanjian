//! 选区圆角网格生成。
//!
//! 选区由若干视觉行的水平条带组成。相邻且水平有重叠的条带合成一个
//! y 单调的阶梯形状，再对每个拐角（包括阶梯的内凹圆角和凸起圆角）
//! 做统一的圆角处理，最后按水平切片三角化。

use cpp::cpp;

cpp! {{
    #include <QtCore/QUrl>
    #include <QtQml/qqml.h>
}}

const EPS: f64 = 1.0e-6;
/// 相邻视觉行允许的纵向误差（与 renderer 的选区连续性判定一致）。
const CONTIGUOUS_TOLERANCE: f64 = 0.5;

#[derive(Clone, Copy, Debug)]
pub(crate) struct SelectionBand {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

#[derive(Clone, Copy, Debug)]
struct Point {
    x: f64,
    y: f64,
}

impl Point {
    fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

impl PartialEq for Point {
    fn eq(&self, other: &Self) -> bool {
        (self.x - other.x).abs() <= EPS && (self.y - other.y).abs() <= EPS
    }
}

fn cross(a: Point, b: Point, c: Point) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

fn distance(a: Point, b: Point) -> f64 {
    ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt()
}

fn direction(from: Point, to: Point) -> Option<(f64, f64)> {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let len = (dx * dx + dy * dy).sqrt();
    if len <= EPS {
        None
    } else {
        Some((dx / len, dy / len))
    }
}

/// 去掉连续重复点和共线的中间点，只在真正的拐角处保留顶点。
fn collapse_chain(points: &mut Vec<Point>) {
    points.dedup_by(|a, b| *a == *b);
    let mut changed = true;
    while changed && points.len() >= 3 {
        changed = false;
        let mut i = 1;
        while i + 1 < points.len() {
            if cross(points[i - 1], points[i], points[i + 1]).abs() <= EPS {
                points.remove(i);
                changed = true;
            } else {
                i += 1;
            }
        }
    }
}

/// 按边界行进方向对折线拐角做圆角；首尾两端的进出方向与相邻边长由调用方给出。
fn round_chain(
    points: &[Point],
    first_incoming: (f64, f64),
    first_incoming_len: f64,
    last_outgoing: (f64, f64),
    last_outgoing_len: f64,
    radius: f64,
) -> Vec<Point> {
    let mut out = Vec::new();
    if points.is_empty() {
        return out;
    }
    let last_index = points.len() - 1;
    for (index, vertex) in points.iter().copied().enumerate() {
        let incoming = if index == 0 {
            first_incoming
        } else {
            direction(points[index - 1], vertex).unwrap_or((0.0, 0.0))
        };
        let outgoing = if index == last_index {
            last_outgoing
        } else {
            direction(vertex, points[index + 1]).unwrap_or((0.0, 0.0))
        };
        let incoming_len = if index == 0 {
            first_incoming_len
        } else {
            distance(points[index - 1], vertex)
        };
        let outgoing_len = if index == last_index {
            last_outgoing_len
        } else {
            distance(vertex, points[index + 1])
        };
        let r = radius.min(incoming_len * 0.5).min(outgoing_len * 0.5);
        if r <= 0.05 || incoming == (0.0, 0.0) || outgoing == (0.0, 0.0) {
            out.push(vertex);
            continue;
        }

        let t1 = Point::new(vertex.x - incoming.0 * r, vertex.y - incoming.1 * r);
        let t2 = Point::new(vertex.x + outgoing.0 * r, vertex.y + outgoing.1 * r);
        let center = Point::new(t1.x + outgoing.0 * r, t1.y + outgoing.1 * r);
        let start = (t1.y - center.y).atan2(t1.x - center.x);
        let end = (t2.y - center.y).atan2(t2.x - center.x);
        let mut delta = end - start;
        while delta > std::f64::consts::PI {
            delta -= std::f64::consts::TAU;
        }
        while delta < -std::f64::consts::PI {
            delta += std::f64::consts::TAU;
        }
        let segments = ((r * 1.6).ceil() as usize).clamp(2, 12);
        for step in 0..=segments {
            let angle = start + delta * (step as f64) / (segments as f64);
            out.push(Point::new(
                center.x + angle.cos() * r,
                center.y + angle.sin() * r,
            ));
        }
    }
    out.dedup_by(|a, b| *a == *b);
    out
}

fn x_at(p: Point, q: Point, y: f64) -> f64 {
    let dy = q.y - p.y;
    if dy.abs() <= EPS {
        p.x
    } else {
        p.x + (q.x - p.x) * (y - p.y) / dy
    }
}

/// 将上下走向的两条边界链（都按从上到下排列）三角化成水平梯形切片。
fn triangulate_chains(left: &[Point], right: &[Point], out: &mut Vec<f32>) {
    if left.len() < 2 || right.len() < 2 {
        return;
    }
    let mut levels: Vec<f64> = Vec::with_capacity(left.len() + right.len());
    levels.extend(left.iter().map(|p| p.y));
    levels.extend(right.iter().map(|p| p.y));
    levels.sort_unstable_by(f64::total_cmp);
    levels.dedup_by(|a, b| (*a - *b).abs() <= EPS);

    let mut li = 0usize;
    let mut ri = 0usize;
    for slab in levels.windows(2) {
        let y0 = slab[0];
        let y1 = slab[1];
        if y1 - y0 <= EPS {
            continue;
        }
        let mid = (y0 + y1) * 0.5;
        while li + 1 < left.len() && left[li + 1].y <= mid {
            li += 1;
        }
        while ri + 1 < right.len() && right[ri + 1].y <= mid {
            ri += 1;
        }
        if li + 1 >= left.len() || ri + 1 >= right.len() {
            continue;
        }
        let l0 = x_at(left[li], left[li + 1], y0);
        let l1 = x_at(left[li], left[li + 1], y1);
        let r0 = x_at(right[ri], right[ri + 1], y0);
        let r1 = x_at(right[ri], right[ri + 1], y1);
        if l0 > r0 + EPS && l1 > r1 + EPS {
            // 两条边界异常交叉，跳过该切片以免生成反面遮挡。
            continue;
        }
        out.extend_from_slice(&[
            l0 as f32, y0 as f32, r0 as f32, y0 as f32, l1 as f32, y1 as f32, r0 as f32,
            y0 as f32, r1 as f32, y1 as f32, l1 as f32, y1 as f32,
        ]);
    }
}

fn build_group_triangles(group: &[SelectionBand], corner_radius: f64, out: &mut Vec<f32>) {
    if group.is_empty() {
        return;
    }
    let top_width = (group[0].right - group[0].left).max(0.0);
    let bottom_width = (group[group.len() - 1].right - group[group.len() - 1].left).max(0.0);

    // 右边界：从上到下。
    let mut right = Vec::with_capacity(group.len() * 2 + 1);
    right.push(Point::new(group[0].right, group[0].top));
    for (index, band) in group.iter().enumerate() {
        right.push(Point::new(band.right, band.bottom));
        if let Some(next) = group.get(index + 1) {
            if (next.right - band.right).abs() > EPS {
                right.push(Point::new(next.right, band.bottom));
            }
        }
    }
    // 左边界先按从上到下收集，再反转为边界的实际行进方向（从下到上）。
    let mut left = Vec::with_capacity(group.len() * 2 + 1);
    left.push(Point::new(group[0].left, group[0].top));
    for (index, band) in group.iter().enumerate() {
        left.push(Point::new(band.left, band.bottom));
        if let Some(next) = group.get(index + 1) {
            if (next.left - band.left).abs() > EPS {
                left.push(Point::new(next.left, band.bottom));
            }
        }
    }
    collapse_chain(&mut right);
    collapse_chain(&mut left);
    left.reverse();

    let rounded_right = round_chain(
        &right,
        (1.0, 0.0),
        top_width,
        (-1.0, 0.0),
        bottom_width,
        corner_radius,
    );
    let mut rounded_left = round_chain(
        &left,
        (-1.0, 0.0),
        bottom_width,
        (1.0, 0.0),
        top_width,
        corner_radius,
    );
    rounded_left.reverse();

    triangulate_chains(&rounded_left, &rounded_right, out);
}

/// 把选区条带转成三角形顶点序列（x, y 交替，单位与输入一致）。
pub(crate) fn build_selection_triangles(
    bands: &[SelectionBand],
    corner_radius: f64,
    out: &mut Vec<f32>,
) {
    if bands.is_empty() {
        return;
    }
    let radius = corner_radius.max(0.0);
    let mut start = 0usize;
    while start < bands.len() {
        let mut end = start + 1;
        while end < bands.len() {
            let prev = &bands[end - 1];
            let next = &bands[end];
            let contiguous = (next.top - prev.bottom).abs() <= CONTIGUOUS_TOLERANCE;
            let overlap = prev.right.min(next.right) - prev.left.max(next.left);
            if contiguous && overlap > EPS {
                end += 1;
            } else {
                break;
            }
        }
        build_group_triangles(&bands[start..end], radius, out);
        start = end;
    }
}

/// 注册 QML 侧选中文字全局样式单例（qml/SelectionStyle.qml）。
pub fn register_selection_style() {
    cpp!(unsafe [] {
        qmlRegisterSingletonType(QUrl(QStringLiteral("qrc:/SelectionStyle.qml")),
                                 "Sujian", 1, 0, "SelectionStyle");
    });
}
