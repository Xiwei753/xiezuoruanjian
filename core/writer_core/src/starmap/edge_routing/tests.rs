use super::*;

fn anchor(id: &str, x: f64, y: f64, shape: Shape) -> Anchor {
    Anchor {
        id: id.into(),
        center: Point { x, y },
        half_width: 22.0,
        half_height: 22.0,
        shape,
    }
}

fn edge(id: &str, from: &str, to: &str) -> Edge {
    Edge {
        id: id.into(),
        from: from.into(),
        to: to.into(),
        label_width: 48.0,
        label_height: 18.0,
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn mixed_directions_use_distinct_ports_and_labels_in_stable_order() {
    let mut input = RouteInput {
        anchors: vec![
            anchor("embed:a", 0.0, 0.0, Shape::Circle),
            anchor("embed:b", 250.0, 0.0, Shape::Circle),
        ],
        edges: vec![
            edge("two", "embed:a", "embed:b"),
            edge("reverse", "embed:b", "embed:a"),
            edge("one", "embed:a", "embed:b"),
            edge("three", "embed:a", "embed:b"),
        ],
    };
    let routes = route(&input);
    assert_eq!(routes.len(), 4);
    assert_eq!(
        routes.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        vec!["one", "three", "two", "reverse"]
    );
    for (i, r) in routes.iter().enumerate() {
        let (a, b) = if r.id == "reverse" {
            (250.0, 0.0)
        } else {
            (0.0, 250.0)
        };
        assert!(near((r.points[0] - Point { x: a, y: 0.0 }).length(), 22.0));
        assert!(near(
            (r.points[r.points.len() - 1] - Point { x: b, y: 0.0 }).length(),
            22.0
        ));
        for other in &routes[..i] {
            let r_start = if r.id == "reverse" {
                r.points[r.points.len() - 1]
            } else {
                r.points[0]
            };
            assert_ne!(r_start, other.points[0]);
            assert!(!Bounds::around(r.label, 24.0, 9.0).overlaps(Bounds::around(
                other.label,
                24.0,
                9.0
            )));
        }
    }
    input.edges.reverse();
    input.anchors.reverse();
    assert_eq!(routes, route(&input));
}

#[test]
fn visibility_graph_routes_around_foreign_card() {
    let input = RouteInput {
        anchors: vec![
            anchor("a", 0.0, 0.0, Shape::Rect),
            anchor("b", 270.0, 0.0, Shape::Circle),
            anchor("blocker", 130.0, 0.0, Shape::Rect),
        ],
        edges: vec![edge("road", "a", "b")],
    };
    let routes = route(&input);
    assert_eq!(routes.len(), 1);
    let points = &routes[0].points;
    assert_eq!(points[0], Point { x: 22.0, y: 0.0 });
    assert_eq!(points[points.len() - 1], Point { x: 248.0, y: 0.0 });
    assert!(points.len() >= 4);
    let blocked = Bounds::around(input.anchors[2].center, 22.0, 22.0);
    assert!(points
        .windows(2)
        .all(|pair| !blocked.cuts(pair[0], pair[1])));
}

#[test]
fn different_visible_instances_share_no_ports_even_for_collinear_fanout() {
    let input = RouteInput {
        anchors: vec![
            anchor("node:a", 0.0, 0.0, Shape::Rect),
            anchor("embed:copy1", 200.0, 0.0, Shape::Circle),
            anchor("embed:copy2", 450.0, 0.0, Shape::Circle),
        ],
        edges: vec![
            edge("to_copy1", "node:a", "embed:copy1"),
            edge("to_copy2", "node:a", "embed:copy2"),
            edge("from_copy2", "embed:copy2", "node:a"),
        ],
    };
    let routes = route(&input);
    assert_eq!(routes.len(), 3);
    let starts: Vec<_> = routes
        .iter()
        .map(|r| {
            if r.id == "from_copy2" {
                r.points[r.points.len() - 1]
            } else {
                r.points[0]
            }
        })
        .collect();
    assert!(starts.iter().all(|p| near(p.x, 22.0)));
    for (i, p) in starts.iter().enumerate() {
        assert!(!starts[..i].contains(p));
    }
}

#[test]
fn each_loop_keeps_two_distinct_border_ports() {
    let input = RouteInput {
        anchors: vec![anchor("embed:a", 0.0, 0.0, Shape::Circle)],
        edges: vec![
            edge("one", "embed:a", "embed:a"),
            edge("two", "embed:a", "embed:a"),
        ],
    };
    let routes = route(&input);
    assert_eq!(routes.len(), 2);
    assert_ne!(routes[0].points, routes[1].points);
    for r in &routes {
        assert!(r.points.len() >= 5);
        let start = r.points[0];
        let end = r.points[r.points.len() - 1];
        assert_ne!(start, end);
        assert!(near(start.length(), 22.0) && near(end.length(), 22.0));
    }
}

#[test]
fn inline_labels_keep_their_owner_path_and_yield_when_too_crowded() {
    let mut long = edge("too-wide", "a", "b");
    long.label_width = 1400.0;
    let input = RouteInput {
        anchors: vec![
            anchor("a", 0.0, 0.0, Shape::Rect),
            anchor("b", 400.0, 0.0, Shape::Rect),
        ],
        edges: vec![long, edge("short", "a", "b"), edge("reverse", "b", "a")],
    };
    let legacy = route(&input);
    let routed = route_with_inline_labels(&input);
    assert_eq!(routed.len(), legacy.len());
    for ((inline, fits), original) in routed.iter().zip(legacy.iter()) {
        assert_eq!(inline.id, original.id);
        assert_eq!(inline.points, original.points);
        assert!((0..=100).any(|i| {
            let point = position_at(&inline.points, f64::from(i) / 100.0).0;
            (point - inline.label).length() < 1e-9
        }));
        assert_eq!(*fits, inline.id != "too-wide");
    }
}
