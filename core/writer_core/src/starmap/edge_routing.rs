//! Shared, transient visual geometry for the relationships in one canvas.
//! Platforms resolve logical endpoints to *visible instance* IDs and pass
//! measured bounds in a single coordinate system. Nothing here changes a
//! relationship's identity or canonical endpoint paths.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};
use std::ops::{Add, Mul, Sub};

const LANE_GAP: f64 = 18.0;
const EDGE_CLEARANCE: f64 = 9.0;
const LABEL_CLEARANCE: f64 = 3.0;

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    Rect,
    Circle,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Anchor {
    pub id: String,
    pub center: Point,
    pub half_width: f64,
    pub half_height: f64,
    pub shape: Shape,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub label_width: f64,
    pub label_height: f64,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
pub struct RouteInput {
    pub anchors: Vec<Anchor>,
    pub edges: Vec<Edge>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
pub struct Route {
    pub id: String,
    pub points: Vec<Point>,
    /// Label center, in the same coordinate system as the path.
    pub label: Point,
}

impl Point {
    fn normal(self) -> Self {
        Self {
            x: -self.y,
            y: self.x,
        }
    }

    fn length(self) -> f64 {
        self.x.hypot(self.y)
    }

    fn unit(self) -> Self {
        let length = self.length();
        if length > 0.0 {
            self * (1.0 / length)
        } else {
            Self { x: 1.0, y: 0.0 }
        }
    }

    fn rotate(self, angle: f64) -> Self {
        let (sin, cos) = angle.sin_cos();
        self * cos + self.normal() * sin
    }
}

impl Add for Point {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            x: self.x + other.x,
            y: self.y + other.y,
        }
    }
}

impl Sub for Point {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
        }
    }
}

impl Mul<f64> for Point {
    type Output = Self;

    fn mul(self, scale: f64) -> Self {
        Self {
            x: self.x * scale,
            y: self.y * scale,
        }
    }
}

impl Anchor {
    fn valid(&self) -> bool {
        [
            self.center.x,
            self.center.y,
            self.half_width,
            self.half_height,
        ]
        .into_iter()
        .all(f64::is_finite)
            && self.half_width > 0.0
            && self.half_height > 0.0
    }

    /// Ray intersection; platform sends equal half-extents for a circle.
    /// Anisotropic extents are supported as an ellipse.
    fn port(&self, ray: Point) -> Point {
        let x = ray.x / self.half_width;
        let y = ray.y / self.half_height;
        let scale = match self.shape {
            Shape::Rect => x.abs().max(y.abs()),
            Shape::Circle => x.hypot(y),
        };
        self.center + ray * (1.0 / scale)
    }
}

#[derive(Clone, Copy)]
struct Bounds {
    min: Point,
    max: Point,
}

impl Bounds {
    fn around(center: Point, half_width: f64, half_height: f64) -> Self {
        let extents = Point {
            x: half_width,
            y: half_height,
        };
        Self {
            min: center - extents,
            max: center + extents,
        }
    }

    fn overlaps(self, other: Self) -> bool {
        self.min.x < other.max.x
            && self.max.x > other.min.x
            && self.min.y < other.max.y
            && self.max.y > other.min.y
    }

    fn inside(self, p: Point) -> bool {
        p.x > self.min.x && p.x < self.max.x && p.y > self.min.y && p.y < self.max.y
    }

    fn corners(self) -> [Point; 4] {
        [
            self.min,
            Point {
                x: self.max.x,
                y: self.min.y,
            },
            self.max,
            Point {
                x: self.min.x,
                y: self.max.y,
            },
        ]
    }

    /// Slab intersection with the *open interior*: boundary segments can be
    /// visibility edges, and the reserved clearance already pads each node.
    fn cuts(self, a: Point, b: Point) -> bool {
        let span = b - a;
        let mut enter: f64 = 0.0;
        let mut leave: f64 = 1.0;
        for (origin, direction, min, max) in [
            (a.x, span.x, self.min.x, self.max.x),
            (a.y, span.y, self.min.y, self.max.y),
        ] {
            if direction == 0.0 {
                if origin <= min || origin >= max {
                    return false;
                }
                continue;
            }
            let near = (min - origin) / direction;
            let far = (max - origin) / direction;
            enter = enter.max(near.min(far));
            leave = leave.min(near.max(far));
        }
        enter < leave
    }
}

#[derive(Clone, Copy)]
struct Frontier {
    vertex: usize,
    estimate: f64,
}

impl PartialEq for Frontier {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Frontier {}

impl PartialOrd for Frontier {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Frontier {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .estimate
            .total_cmp(&self.estimate)
            .then_with(|| other.vertex.cmp(&self.vertex))
    }
}

fn visible(a: Point, b: Point, obstacles: &[Bounds]) -> bool {
    !obstacles.iter().any(|obstacle| obstacle.cuts(a, b))
}

/// A* over the fixed rectangular-obstacle visibility graph. Keep the fast
/// path allocation-free for open canvases. Add only obstacles encountered
/// by candidate segments; if their presence changes the best detour, expand
/// the active set monotonically and run A* with the newly visible corners.
fn detour(a: Point, b: Point, obstacles: &[Bounds], result: &mut Vec<Point>) {
    if visible(a, b, obstacles) {
        result.push(b);
        return;
    }
    let mut active: Vec<_> = obstacles.iter().map(|o| o.cuts(a, b)).collect();
    loop {
        let relevant: Vec<_> = obstacles
            .iter()
            .zip(&active)
            .filter_map(|(o, selected)| selected.then_some(*o))
            .collect();
        let Some(path) = shortest_visible(a, b, &relevant) else {
            // Overlapping cards can enclose a port. Preserve the relationship
            // instead of replacing it with an absent label or an invisible edge.
            result.push(b);
            return;
        };
        let mut expanded = false;
        let mut previous = a;
        for &next in &path {
            for (o, selected) in obstacles.iter().zip(&mut active) {
                if !*selected && o.cuts(previous, next) {
                    *selected = true;
                    expanded = true;
                }
            }
            previous = next;
        }
        if !expanded {
            result.extend(path);
            return;
        }
    }
}

fn shortest_visible(a: Point, b: Point, obstacles: &[Bounds]) -> Option<Vec<Point>> {
    let mut vertices = vec![a, b];
    vertices.extend(
        obstacles
            .iter()
            .flat_map(|o| o.corners())
            .filter(|&p| !obstacles.iter().any(|o| o.inside(p))),
    );
    let mut distances = vec![f64::INFINITY; vertices.len()];
    let mut parent = vec![0; vertices.len()];
    let mut visited = vec![false; vertices.len()];
    let mut queue = BinaryHeap::new();
    distances[0] = 0.0;
    queue.push(Frontier {
        vertex: 0,
        estimate: (b - a).length(),
    });
    while let Some(Frontier { vertex, .. }) = queue.pop() {
        if visited[vertex] {
            continue;
        }
        if vertex == 1 {
            let mut path = vec![b];
            let mut predecessor = parent[1];
            while predecessor != 0 {
                path.push(vertices[predecessor]);
                predecessor = parent[predecessor];
            }
            path.reverse();
            return Some(path);
        }
        visited[vertex] = true;
        let current = vertices[vertex];
        for (next_vertex, &next) in vertices.iter().enumerate() {
            if visited[next_vertex] {
                continue;
            }
            let length = distances[vertex] + (next - current).length();
            if length < distances[next_vertex] && visible(current, next, obstacles) {
                distances[next_vertex] = length;
                parent[next_vertex] = vertex;
                queue.push(Frontier {
                    vertex: next_vertex,
                    estimate: length + (b - next).length(),
                });
            }
        }
    }
    None
}

fn route_waypoints(waypoints: &[Point], obstacles: &[Bounds]) -> Vec<Point> {
    let Some((&start, rest)) = waypoints.split_first() else {
        return Vec::new();
    };
    let mut result = vec![start];
    let mut previous = start;
    for (i, &next) in rest.iter().enumerate() {
        if previous == next {
            continue;
        }
        // Skip an optional lane waypoint hidden inside another card. Keep
        // the real ports and the outside endpoint tangents if unobstructed.
        if i + 1 < rest.len() && obstacles.iter().any(|o| o.inside(next)) {
            continue;
        }
        detour(previous, next, obstacles, &mut result);
        previous = next;
    }
    result.dedup();
    result
}

fn endpoints(
    a: &Anchor,
    b: &Anchor,
    lane: f64,
    normalized_lane: f64,
    a_port: PortFan,
    b_port: PortFan,
) -> Vec<Point> {
    let span = b.center - a.center;
    let direction = span.unit();
    let normal = direction.normal();
    if span.length() <= EDGE_CLEARANCE {
        let outward = Point { x: 0.0, y: -1.0 };
        let angular_lane = normalized_lane * 0.24;
        let left = outward.rotate(-0.7 + angular_lane);
        let right = outward.rotate(0.7 + angular_lane);
        let start = a.port(left);
        let end = b.port(right);
        let height = a.half_height.max(b.half_height) + 2.0 * LANE_GAP + lane;
        return vec![
            start,
            start + left * EDGE_CLEARANCE,
            a.center + outward * (height + a.half_width) - direction * height,
            b.center + outward * (height + b.half_width) + direction * height,
            end + right * EDGE_CLEARANCE,
            end,
        ];
    }

    let from_ray = direction.rotate(a_port.offset + normalized_lane * a_port.spread);
    let to_ray = (direction * -1.0).rotate(b_port.offset - normalized_lane * b_port.spread);
    let start = a.port(from_ray);
    let end = b.port(to_ray);
    if lane == 0.0 {
        return vec![start, end];
    }
    // Both edges in the opposite direction and same-direction edges share
    // this canonical normal; only the resulting traversal is reversed.
    let transition = (span.length() * 0.17).min(42.0);
    let offset = normal * lane;
    vec![
        start,
        start + from_ray * EDGE_CLEARANCE,
        start + direction * transition + offset,
        end - direction * transition + offset,
        end + to_ray * EDGE_CLEARANCE,
        end,
    ]
}

#[derive(Clone, Copy)]
struct PortFan {
    offset: f64,
    spread: f64,
}

impl Default for PortFan {
    fn default() -> Self {
        Self {
            offset: 0.0,
            spread: 0.54,
        }
    }
}

/// Reserve separate boundary sectors for different destinations when rays
/// leave the same visible instance. Pair-local lanes then fan out inside a
/// sector, including when several destinations are exactly collinear.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn port_fans<'a>(
    anchors: &BTreeMap<&'a str, &Anchor>,
    pairs: impl Iterator<Item = (&'a str, &'a str)>,
) -> BTreeMap<(&'a str, &'a str), PortFan> {
    let sector = std::f64::consts::TAU / 16.0;
    let mut exits: BTreeMap<&str, Vec<(&str, f64)>> = BTreeMap::new();
    for (a, b) in pairs {
        if a == b {
            continue;
        }
        let span = anchors[b].center - anchors[a].center;
        if span.length() <= EDGE_CLEARANCE {
            continue;
        }
        let angle = span.y.atan2(span.x).rem_euclid(std::f64::consts::TAU);
        let inbound = (angle + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU);
        exits.entry(a).or_default().push((b, angle));
        exits.entry(b).or_default().push((a, inbound));
    }
    let mut fans = BTreeMap::new();
    for (source, destinations) in exits {
        if destinations.len() == 1 {
            continue;
        }
        let mut sectors: BTreeMap<u8, Vec<(&str, f64)>> = BTreeMap::new();
        for (destination, angle) in destinations {
            // Sector 0 is centered on 0 (rather than starting at 0), so
            // perfectly horizontal edges don't jump between the wrap sides.
            let index = u8::try_from((angle / sector + 0.5).floor() as i64).unwrap_or(0) % 16;
            sectors.entry(index).or_default().push((destination, angle));
        }
        for (index, mut bucket) in sectors {
            let center = f64::from(index) * sector;
            // Unwrap relative to the sector center before sorting.
            for (_, angle) in &mut bucket {
                *angle = (*angle - center + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                    - std::f64::consts::PI;
            }
            bucket.sort_by(|l, r| l.1.total_cmp(&r.1).then_with(|| l.0.cmp(r.0)));
            let width = sector / bucket.len() as f64;
            for (i, (destination, relative)) in bucket.into_iter().enumerate() {
                let slot = -sector * 0.5 + (i as f64 + 0.5) * width;
                fans.insert(
                    (source, destination),
                    PortFan {
                        offset: slot - relative,
                        spread: width * 0.40,
                    },
                );
            }
        }
    }
    fans
}

fn position_at(points: &[Point], ratio: f64) -> (Point, Point) {
    let start = points.first().copied().unwrap_or_default();
    let total: f64 = points
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).length())
        .sum();
    let mut remaining = total * ratio;
    for pair in points.windows(2) {
        let span = pair[1] - pair[0];
        let length = span.length();
        if length == 0.0 {
            continue;
        }
        if remaining <= length {
            return (pair[0] + span * (remaining / length), span.unit().normal());
        }
        remaining -= length;
    }
    (start, Point { x: 0.0, y: 1.0 })
}

fn place_label(
    points: &[Point],
    edge: &Edge,
    card_bounds: &[Bounds],
    other_labels: &mut Vec<Bounds>,
) -> Point {
    let (middle, _) = position_at(points, 0.5);
    if !edge.label_width.is_finite()
        || !edge.label_height.is_finite()
        || edge.label_width <= 0.0
        || edge.label_height <= 0.0
    {
        return middle;
    }
    let hw = edge.label_width * 0.5 + LABEL_CLEARANCE;
    let hh = edge.label_height * 0.5 + LABEL_CLEARANCE;
    // Prefer the middle of the edge. If its measured rectangle does not fit,
    // try other locations on that same path before shifting beside the path.
    for level in [0.0, 1.0, -1.0, 2.0, -2.0, 3.0, -3.0, 4.0, -4.0] {
        for ratio in [0.5, 0.42, 0.58, 0.33, 0.67, 0.24, 0.76] {
            let (center, normal) = position_at(points, ratio);
            let clearance = normal.x.abs() * hw + normal.y.abs() * hh;
            let candidate = center + normal * (level * (clearance * 2.0 + LABEL_CLEARANCE));
            let bounds = Bounds::around(candidate, hw, hh);
            if !card_bounds
                .iter()
                .chain(other_labels.iter())
                .any(|b| b.overlaps(bounds))
            {
                other_labels.push(bounds);
                return candidate;
            }
        }
    }
    // Densely overlapping scenes need UI label LOD; never discard the edge.
    other_labels.push(Bounds::around(middle, hw, hh));
    middle
}

/// Choose a clear slot along the existing path. In a dense area the
/// midpoint stays available for an explicitly selected label, but does not
/// reserve space for labels that can still find a clear slot.
fn place_inline_label(
    points: &[Point],
    edge: &Edge,
    card_bounds: &[Bounds],
    other_labels: &mut Vec<Bounds>,
) -> (Point, bool) {
    let (middle, _) = position_at(points, 0.5);
    if !edge.label_width.is_finite()
        || !edge.label_height.is_finite()
        || edge.label_width <= 0.0
        || edge.label_height <= 0.0
    {
        return (middle, false);
    }
    let hw = edge.label_width * 0.5 + LABEL_CLEARANCE;
    let hh = edge.label_height * 0.5 + LABEL_CLEARANCE;
    for ratio in [0.5, 0.42, 0.58, 0.33, 0.67, 0.24, 0.76, 0.15, 0.85] {
        let (center, _) = position_at(points, ratio);
        let bounds = Bounds::around(center, hw, hh);
        if !card_bounds
            .iter()
            .chain(other_labels.iter())
            .any(|b| b.overlaps(bounds))
        {
            other_labels.push(bounds);
            return (center, true);
        }
    }
    (middle, false)
}

/// Route the full visible-edge batch. Stable visible IDs, not coordinates or
/// document target IDs, determine which relations share a channel group.
pub fn route(input: &RouteInput) -> Vec<Route> {
    route_batch(input, false)
        .into_iter()
        .map(|(route, _)| route)
        .collect()
}

/// Keep text centers on their own polyline. The boolean identifies whether
/// the label fits without colliding with a node or an earlier visible label.
pub fn route_with_inline_labels(input: &RouteInput) -> Vec<(Route, bool)> {
    route_batch(input, true)
}

#[allow(clippy::cast_precision_loss)]
fn route_batch(input: &RouteInput, inline_labels: bool) -> Vec<(Route, bool)> {
    let anchors: BTreeMap<_, _> = input
        .anchors
        .iter()
        .filter(|a| a.valid())
        .map(|a| (a.id.as_str(), a))
        .collect();
    let mut groups: BTreeMap<(&str, &str), Vec<&Edge>> = BTreeMap::new();
    for edge in &input.edges {
        let (from, to) = (edge.from.as_str(), edge.to.as_str());
        if !anchors.contains_key(from) || !anchors.contains_key(to) {
            continue;
        }
        let pair = if from <= to { (from, to) } else { (to, from) };
        groups.entry(pair).or_default().push(edge);
    }
    let card_bounds: Vec<_> = anchors
        .values()
        .map(|a| Bounds::around(a.center, a.half_width, a.half_height))
        .collect();
    let fans = port_fans(&anchors, groups.keys().copied());
    let mut labels = Vec::new();
    let mut result = Vec::with_capacity(input.edges.len());
    for ((a_id, b_id), mut edges) in groups {
        let (a, b) = (anchors[a_id], anchors[b_id]);
        let a_port = fans.get(&(a_id, b_id)).copied().unwrap_or_default();
        let b_port = fans.get(&(b_id, a_id)).copied().unwrap_or_default();
        edges.sort_by(|l, r| (l.from != a_id, &l.id).cmp(&(r.from != a_id, &r.id)));
        let half = (edges.len() - 1) as f64 * 0.5;
        let obstacles: Vec<_> = anchors
            .iter()
            .filter(|(&id, _)| id != a_id && id != b_id)
            .map(|(_, anchor)| {
                Bounds::around(
                    anchor.center,
                    anchor.half_width + EDGE_CLEARANCE,
                    anchor.half_height + EDGE_CLEARANCE,
                )
            })
            .collect();
        for (i, edge) in edges.into_iter().enumerate() {
            let index = i as f64;
            let centered = index - half;
            let level = if a_id == b_id || (b.center - a.center).length() <= EDGE_CLEARANCE {
                index
            } else {
                centered
            };
            let waypoints = endpoints(
                a,
                b,
                level * LANE_GAP,
                centered / half.max(1.0),
                a_port,
                b_port,
            );
            let mut points = route_waypoints(&waypoints, &obstacles);
            if points.len() < 2 {
                continue;
            }
            if edge.from != a_id {
                points.reverse();
            }
            let (label, fits) = if inline_labels {
                place_inline_label(&points, edge, &card_bounds, &mut labels)
            } else {
                (place_label(&points, edge, &card_bounds, &mut labels), true)
            };
            result.push((
                Route {
                    id: edge.id.clone(),
                    points,
                    label,
                },
                fits,
            ));
        }
    }
    result
}

#[cfg(test)]
mod tests;
