//! The order viewports are drawn in on screen.
//!
//! A clipped viewport is drawn through the box of its outline, and the part
//! of the box outside the outline is then painted in the paper's colour
//! (`window::cover_outside`). Drawn in stack order, that paint would hide a
//! lower viewport showing in the box even where the two do not overlap. So a
//! lower viewport whose frame reaches into a higher clipped viewport's box
//! but not into its outline is drawn after it. Where they truly overlap the
//! stack order stays: the higher one is drawn last.

use loricad_core::{Bounds, Document, LayoutId, Point, Viewport, ViewportId};

/// The valid viewports of `layout` in the order they are drawn.
pub(super) fn viewports_in_paint_order(
    document: &Document,
    layout: LayoutId,
) -> Vec<(ViewportId, &Viewport)> {
    let valid: Vec<(ViewportId, &Viewport)> = document
        .viewports(layout)
        .into_iter()
        .filter(|(_, v)| v.is_valid())
        .collect();
    let placed: Vec<Placed> = valid
        .iter()
        .map(|(_, vp)| {
            let (window, outline) = document.viewport_window(layout, vp);
            Placed {
                frame: window.paper_bounds(),
                // A viewport that is off draws nothing, so covers nothing.
                outline: outline.filter(|_| vp.on),
            }
        })
        .collect();
    paint_order(&placed).into_iter().map(|i| valid[i]).collect()
}

/// A viewport's place on the sheet, in paper millimetres.
pub(super) struct Placed {
    /// Its rectangle, or the box of its outline.
    pub frame: Bounds,
    /// The outline of a clipped viewport.
    pub outline: Option<Vec<Point>>,
}

/// The indices of `stack` (bottom first) in the order they are drawn.
pub(super) fn paint_order(stack: &[Placed]) -> Vec<usize> {
    let n = stack.len();
    // after[i]: the viewports that must be drawn after `i`.
    let mut after = vec![Vec::new(); n];
    let mut before = vec![0usize; n];
    for low in 0..n {
        for high in low + 1..n {
            let (a, b) = (&stack[low], &stack[high]);
            if !a.frame.intersects(&b.frame) {
                continue;
            }
            let slip_under = b
                .outline
                .as_deref()
                .is_some_and(|o| !rect_touches_polygon(&a.frame, o));
            let (first, last) = if slip_under { (high, low) } else { (low, high) };
            after[first].push(last);
            before[last] += 1;
        }
    }
    // The lowest ready viewport first, so the stack order holds where
    // nothing asks otherwise.
    let mut order = Vec::with_capacity(n);
    let mut done = vec![false; n];
    while let Some(next) = (0..n).find(|&i| !done[i] && before[i] == 0) {
        done[next] = true;
        order.push(next);
        for &j in &after[next] {
            before[j] -= 1;
        }
    }
    if order.len() < n {
        // The rules disagree (a loop): keep the stack order.
        return (0..n).collect();
    }
    order
}

/// Whether the rectangle `r` and the closed polygon `polygon` share any
/// point, edges included.
pub(super) fn rect_touches_polygon(r: &Bounds, polygon: &[Point]) -> bool {
    let inside_rect =
        |p: &Point| p.x >= r.min.x && p.x <= r.max.x && p.y >= r.min.y && p.y <= r.max.y;
    if polygon.iter().any(inside_rect) {
        return true;
    }
    let corners = [
        r.min,
        Point::new(r.max.x, r.min.y),
        r.max,
        Point::new(r.min.x, r.max.y),
    ];
    if corners.iter().any(|c| inside_polygon(polygon, *c)) {
        return true;
    }
    let n = polygon.len();
    (0..n).any(|i| {
        let (p, q) = (polygon[i], polygon[(i + 1) % n]);
        (0..4).any(|k| segments_cross(p, q, corners[k], corners[(k + 1) % 4]))
    })
}

/// Whether `p` is inside the closed polygon (ray casting).
fn inside_polygon(polygon: &[Point], p: Point) -> bool {
    let mut inside = false;
    let mut j = polygon.len().wrapping_sub(1);
    for (i, a) in polygon.iter().enumerate() {
        let b = polygon[j];
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Whether segments `ab` and `cd` share a point.
fn segments_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let side = |p: Point, q: Point, r: Point| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let within = |p: Point, q: Point, r: Point| {
        r.x >= p.x.min(q.x) && r.x <= p.x.max(q.x) && r.y >= p.y.min(q.y) && r.y <= p.y.max(q.y)
    };
    let (d1, d2) = (side(c, d, a), side(c, d, b));
    let (d3, d4) = (side(a, b, c), side(a, b, d));
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    {
        return true;
    }
    (d1 == 0.0 && within(c, d, a))
        || (d2 == 0.0 && within(c, d, b))
        || (d3 == 0.0 && within(a, b, c))
        || (d4 == 0.0 && within(a, b, d))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Bounds {
        Bounds::from_points(Point::new(x0, y0), Point::new(x1, y1))
    }

    fn poly(points: &[(f64, f64)]) -> Vec<Point> {
        points.iter().map(|&(x, y)| Point::new(x, y)).collect()
    }

    /// An L whose missing quarter is the top right of 0..100.
    fn ell() -> Vec<Point> {
        poly(&[
            (0.0, 0.0),
            (100.0, 0.0),
            (100.0, 50.0),
            (50.0, 50.0),
            (50.0, 100.0),
            (0.0, 100.0),
        ])
    }

    fn diamond() -> Vec<Point> {
        poly(&[(50.0, 0.0), (100.0, 50.0), (50.0, 100.0), (0.0, 50.0)])
    }

    #[test]
    fn a_corner_of_the_polygon_in_the_rectangle_touches() {
        assert!(rect_touches_polygon(&rect(40.0, 40.0, 60.0, 60.0), &ell()));
    }

    #[test]
    fn a_rectangle_inside_the_polygon_touches() {
        assert!(rect_touches_polygon(&rect(10.0, 10.0, 20.0, 20.0), &ell()));
    }

    #[test]
    fn edges_that_cross_touch() {
        // A thin bar across the diamond's middle: no corner of either is
        // inside the other.
        assert!(rect_touches_polygon(
            &rect(-10.0, 49.0, 110.0, 51.0),
            &diamond()
        ));
    }

    #[test]
    fn a_rectangle_in_the_missing_part_does_not_touch() {
        assert!(!rect_touches_polygon(
            &rect(60.0, 60.0, 120.0, 120.0),
            &ell()
        ));
        assert!(!rect_touches_polygon(
            &rect(80.0, 80.0, 120.0, 120.0),
            &diamond()
        ));
    }

    fn placed(frame: Bounds, outline: Option<Vec<Point>>) -> Placed {
        Placed { frame, outline }
    }

    #[test]
    fn a_viewport_in_the_box_but_not_the_outline_is_drawn_after_it() {
        // The user's case: a rectangle at the top right whose bottom left
        // corner lies in the box of a clipped viewport above it, not in its
        // outline.
        let stack = [
            placed(rect(60.0, 60.0, 150.0, 120.0), None),
            placed(rect(0.0, 0.0, 100.0, 100.0), Some(ell())),
        ];
        assert_eq!(paint_order(&stack), vec![1, 0]);
    }

    #[test]
    fn viewports_that_truly_overlap_keep_the_stack_order() {
        let stack = [
            placed(rect(40.0, 40.0, 150.0, 120.0), None),
            placed(rect(0.0, 0.0, 100.0, 100.0), Some(ell())),
        ];
        assert_eq!(paint_order(&stack), vec![0, 1]);
    }

    #[test]
    fn apart_viewports_keep_the_stack_order() {
        let stack = [
            placed(rect(200.0, 0.0, 300.0, 100.0), None),
            placed(rect(0.0, 0.0, 100.0, 100.0), Some(ell())),
            placed(rect(0.0, 150.0, 100.0, 200.0), None),
        ];
        assert_eq!(paint_order(&stack), vec![0, 1, 2]);
    }

    #[test]
    fn the_moved_viewport_still_goes_under_one_it_truly_overlaps() {
        // 0 slips past the clipped 1, and must still be drawn before 2,
        // which overlaps it for real.
        let stack = [
            placed(rect(60.0, 60.0, 150.0, 120.0), None),
            placed(rect(0.0, 0.0, 100.0, 100.0), Some(ell())),
            placed(rect(120.0, 100.0, 200.0, 200.0), None),
        ];
        assert_eq!(paint_order(&stack), vec![1, 0, 2]);
    }
}
