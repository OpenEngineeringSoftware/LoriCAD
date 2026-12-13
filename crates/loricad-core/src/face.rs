//! 3D faces seen from above.
//!
//! A DXF or DWG 3DFACE has three or four corners, each with a height, and
//! flags that hide some of its edges. LoriCAD is 2D, so what it keeps is the
//! plan view of the visible edges: a closed polyline for a whole face, an open
//! one when some edges are hidden, a line for a face standing on edge, and
//! nothing when it collapses to a point.

use crate::{Entity, Point};

/// One edge of the face in plan.
struct Edge {
    from: Point,
    to: Point,
    visible: bool,
}

/// The plan view of a face whose corners (in order, the fourth equal to the
/// third for a triangle) are `corners`, with `hidden` the flags of DXF code 70
/// (1: first edge hidden, 2: second, 4: third, 8: fourth). `None` when the
/// face has no extent in plan or all its edges are hidden.
///
/// When the visible edges are not one run along the outline (two opposite
/// edges shown), the whole outline is returned, since one polyline cannot
/// show them apart.
pub fn plan_outline(corners: [[f64; 2]; 4], hidden: u8) -> Option<Entity> {
    let at = corners.map(|c| Point::new(c[0], c[1]));
    if corners.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    let mut edges: Vec<Edge> = Vec::with_capacity(4);
    for i in 0..4 {
        let (from, to) = (at[i], at[(i + 1) % 4]);
        let visible = hidden & (1 << i) == 0;
        if from == to {
            continue;
        }
        // An edge seen along itself (a wall) is drawn twice: keep one.
        match edges
            .iter_mut()
            .find(|e| (e.from == from && e.to == to) || (e.from == to && e.to == from))
        {
            Some(same) => same.visible |= visible,
            None => edges.push(Edge { from, to, visible }),
        }
    }
    let shown = edges.iter().filter(|e| e.visible).count();
    match (edges.len(), shown) {
        (_, 0) | (0, _) => None,
        (1, _) => Some(Entity::Line {
            start: edges[0].from,
            end: edges[0].to,
        }),
        (n, s) if s == n => Some(polyline(edges.iter().map(|e| e.from).collect(), n > 2)),
        (n, s) => {
            // The run of visible edges, starting after a hidden one.
            let start = (0..n).find(|&i| edges[i].visible && !edges[(i + n - 1) % n].visible)?;
            let run: Vec<&Edge> = (0..s).map(|k| &edges[(start + k) % n]).collect();
            if run.iter().all(|e| e.visible) {
                let mut points: Vec<Point> = run.iter().map(|e| e.from).collect();
                points.push(run[s - 1].to);
                Some(polyline(points, false))
            } else {
                Some(polyline(edges.iter().map(|e| e.from).collect(), true))
            }
        }
    }
}

/// The plan view of a mesh face with any number of corners (all its edges
/// shown): a closed polyline, a line for a face seen edge-on, `None` for a
/// face over one point. Corners that repeat the one before are dropped.
pub fn plan_polygon(corners: &[[f64; 2]]) -> Option<Entity> {
    if corners.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    let mut points: Vec<Point> = Vec::with_capacity(corners.len());
    for c in corners {
        let at = Point::new(c[0], c[1]);
        if points.last() != Some(&at) {
            points.push(at);
        }
    }
    if points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    match points.len() {
        0 | 1 => None,
        2 => Some(Entity::Line {
            start: points[0],
            end: points[1],
        }),
        _ => Some(polyline(points, true)),
    }
}

fn polyline(points: Vec<Point>, closed: bool) -> Entity {
    Entity::Polyline {
        points,
        closed,
        bulges: Vec::new(),
        widths: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: [[f64; 2]; 4] = [[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]];

    fn points(e: &Entity) -> (Vec<(f64, f64)>, bool) {
        match e {
            Entity::Polyline { points, closed, .. } => {
                (points.iter().map(|p| (p.x, p.y)).collect(), *closed)
            }
            other => panic!("not a polyline: {other:?}"),
        }
    }

    #[test]
    fn a_quad_is_a_closed_polyline() {
        let (p, closed) = points(&plan_outline(SQUARE, 0).unwrap());
        assert!(closed);
        assert_eq!(p, [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)]);
    }

    #[test]
    fn a_triangle_repeats_its_third_corner() {
        let t = [[0.0, 0.0], [4.0, 0.0], [2.0, 3.0], [2.0, 3.0]];
        let (p, closed) = points(&plan_outline(t, 0).unwrap());
        assert!(closed);
        assert_eq!(p, [(0.0, 0.0), (4.0, 0.0), (2.0, 3.0)]);
    }

    #[test]
    fn a_hidden_edge_leaves_an_open_run() {
        // The diagonal of a split quad: edge 4 (corner 4 back to corner 1) hidden.
        let (p, closed) = points(&plan_outline(SQUARE, 8).unwrap());
        assert!(!closed);
        assert_eq!(p, [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)]);
        // Edge 2 hidden: the run starts after it.
        let (p, closed) = points(&plan_outline(SQUARE, 2).unwrap());
        assert!(!closed);
        assert_eq!(p, [(4.0, 3.0), (0.0, 3.0), (0.0, 0.0), (4.0, 0.0)]);
    }

    #[test]
    fn opposite_edges_shown_fall_back_to_the_whole_outline() {
        let (p, closed) = points(&plan_outline(SQUARE, 2 | 8).unwrap());
        assert!(closed);
        assert_eq!(p.len(), 4);
    }

    #[test]
    fn all_edges_hidden_has_no_outline() {
        assert!(plan_outline(SQUARE, 15).is_none());
    }

    #[test]
    fn a_wall_seen_edge_on_is_a_line() {
        let wall = [[0.0, 0.0], [5.0, 0.0], [5.0, 0.0], [0.0, 0.0]];
        let line = plan_outline(wall, 0).unwrap();
        assert!(matches!(line, Entity::Line { start, end }
            if start == Point::new(0.0, 0.0) && end == Point::new(5.0, 0.0)));
    }

    #[test]
    fn a_face_over_one_point_has_no_outline() {
        assert!(plan_outline([[1.0, 1.0]; 4], 0).is_none());
    }

    #[test]
    fn a_polygon_drops_repeats_and_collapses_to_a_line() {
        let hex = [
            [0.0, 0.0],
            [2.0, 0.0],
            [3.0, 1.0],
            [2.0, 2.0],
            [0.0, 2.0],
            [-1.0, 1.0],
        ];
        let (p, closed) = points(&plan_polygon(&hex).unwrap());
        assert!(closed);
        assert_eq!(p.len(), 6);
        let wall = [[0.0, 0.0], [5.0, 0.0], [5.0, 0.0], [0.0, 0.0]];
        assert!(matches!(plan_polygon(&wall), Some(Entity::Line { .. })));
        assert!(plan_polygon(&[[1.0, 1.0]; 5]).is_none());
        assert!(plan_polygon(&[[f64::NAN, 0.0]; 3]).is_none());
    }

    #[test]
    fn a_non_finite_corner_has_no_outline() {
        let mut bad = SQUARE;
        bad[1][0] = f64::NAN;
        assert!(plan_outline(bad, 0).is_none());
    }
}
