//! Non-rectangular viewports (AutoCAD's clipped viewports): a closed object
//! on the sheet (a polyline, circle, ellipse or closed spline) whose shape a
//! viewport shows model space through.
//!
//! The viewport keeps only the object's id (`Viewport::clip`), so reshaping
//! the object reshapes the window. While the object is gone, on another
//! sheet or no usable shape, the viewport is its rectangle again. The
//! window's box is the outline's box; the view itself (scale, twist, where
//! model space lies on the sheet) does not depend on the outline.

use std::f64::consts::TAU;

mod edit;
pub use edit::OutlineProblem;

use crate::layout::{LayoutId, Viewport, ViewportId};
use crate::xref_clip::inside;
use crate::{arc, bulge, Bounds, Document, Entity, Point};

/// How closely a curved outline is followed, in sheet millimetres.
const TOLERANCE_MM: f64 = 0.01;

/// Most corners an outline may have once flattened.
const MAX_POINTS: usize = 20_000;

/// The closed shape of an object as a polygon in its own coordinates (the
/// first corner not repeated), or `None` for an object that encloses no
/// area, crosses itself or is not a closed shape.
pub fn closed_outline(entity: &Entity, tolerance: f64) -> Option<Vec<Point>> {
    let mut points = match entity {
        Entity::Polyline {
            points,
            closed: true,
            bulges,
            ..
        } if points.len() >= 2 => bulge::flatten_path(points, bulges, true, tolerance),
        Entity::Rectangle { min, max } => vec![
            *min,
            Point::new(max.x, min.y),
            *max,
            Point::new(min.x, max.y),
        ],
        Entity::Circle { center, radius } => {
            arc::flatten(*center, radius.abs(), 0.0, TAU, tolerance)
        }
        Entity::Ellipse(e) if e.is_full() => e.flatten(tolerance).ok()?,
        Entity::Spline(s) if s.closed => s.flatten(tolerance).ok()?,
        _ => return None,
    };
    let same = |a: &Point, b: &Point| (a.x - b.x).abs() <= 1e-9 && (a.y - b.y).abs() <= 1e-9;
    points.dedup_by(|a, b| same(&*a, &*b));
    while points.len() > 1 && same(&points[0], &points[points.len() - 1]) {
        points.pop();
    }
    if points.len() < 3
        || points.len() > MAX_POINTS
        || points.iter().any(|p| !p.x.is_finite() || !p.y.is_finite())
    {
        return None;
    }
    let bounds = bounds_of(&points)?;
    let size = (bounds.max.x - bounds.min.x).hypot(bounds.max.y - bounds.min.y);
    if signed_area(&points).abs() <= 1e-9 * (size * size).max(1.0) {
        return None;
    }
    // Circles, ellipses and rectangles cannot cross themselves; a polyline or
    // spline can. Very fine outlines are not tested (the test is quadratic).
    let may_cross = matches!(entity, Entity::Polyline { .. } | Entity::Spline(_));
    if may_cross && points.len() <= 400 && !crate::outline::polygon_is_simple(&points) {
        return None;
    }
    Some(points)
}

impl Document {
    /// The outline a viewport of `layout` shows model space through, on the
    /// sheet, or `None` when it is its rectangle.
    pub fn viewport_outline(&self, layout: LayoutId, viewport: &Viewport) -> Option<Vec<Point>> {
        let object = self.object(viewport.clip?)?;
        if object.layout != Some(layout) {
            return None;
        }
        closed_outline(&object.entity, TOLERANCE_MM)
    }

    /// The viewport as it is shown: for a clipped one, the same view
    /// through the box of its outline, and the outline. Painting and
    /// plotting cut to the box, then to the outline.
    pub fn viewport_window(
        &self,
        layout: LayoutId,
        viewport: &Viewport,
    ) -> (Viewport, Option<Vec<Point>>) {
        match self.viewport_outline(layout, viewport) {
            Some(outline) => match bounds_of(&outline) {
                Some(frame) => (viewport.reframed(frame), Some(outline)),
                None => (viewport.clone(), None),
            },
            None => (viewport.clone(), None),
        }
    }

    /// The top viewport of `layout` that is on and whose window (its outline
    /// when it has one) holds the sheet point.
    pub fn viewport_at(&self, layout: LayoutId, p: Point) -> Option<ViewportId> {
        self.viewports(layout)
            .into_iter()
            .rev()
            .filter(|(_, v)| v.on && v.is_valid())
            .find(|(_, v)| match self.viewport_outline(layout, v) {
                Some(outline) => inside(p, &outline),
                None => v.contains_paper(p),
            })
            .map(|(id, _)| id)
    }
}

/// Twice the signed area of the polygon (positive counter-clockwise).
pub(crate) fn signed_area(points: &[Point]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum()
}

pub(crate) fn bounds_of(points: &[Point]) -> Option<Bounds> {
    let (first, rest) = points.split_first()?;
    Some(
        rest.iter()
            .fold(Bounds::from_points(*first, *first), |b, p| {
                b.union(Bounds::from_points(*p, *p))
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Attributes, LayerId, PlotSettings};

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    /// An L: a 100 square less its top right quarter.
    fn ell() -> Vec<Point> {
        vec![
            p(0.0, 0.0),
            p(100.0, 0.0),
            p(100.0, 50.0),
            p(50.0, 50.0),
            p(50.0, 100.0),
            p(0.0, 100.0),
        ]
    }

    fn polyline(points: Vec<Point>, closed: bool) -> Entity {
        Entity::Polyline {
            points,
            closed,
            bulges: Vec::new(),
            widths: Vec::new(),
        }
    }

    #[test]
    fn closed_shapes_have_an_outline_and_open_or_crossing_ones_do_not() {
        assert_eq!(closed_outline(&polyline(ell(), true), 0.01), Some(ell()));
        assert_eq!(closed_outline(&polyline(ell(), false), 0.01), None);
        let bow = vec![p(0.0, 0.0), p(10.0, 10.0), p(10.0, 0.0), p(0.0, 10.0)];
        assert_eq!(closed_outline(&polyline(bow, true), 0.01), None);
        let flat = vec![p(0.0, 0.0), p(5.0, 0.0), p(10.0, 0.0)];
        assert_eq!(closed_outline(&polyline(flat, true), 0.01), None);
        let circle = Entity::Circle {
            center: p(10.0, 10.0),
            radius: 5.0,
        };
        let round = closed_outline(&circle, 0.01).unwrap();
        assert!(round.len() > 20);
        assert!(round
            .iter()
            .all(|q| ((q.x - 10.0).hypot(q.y - 10.0) - 5.0).abs() < 1e-6));
        // A repeated closing corner is dropped.
        let mut again = ell();
        again.push(p(0.0, 0.0));
        assert_eq!(closed_outline(&polyline(again, true), 0.01), Some(ell()));
    }

    fn sheet() -> (Document, LayoutId, crate::EntityId) {
        let mut doc = Document::default();
        let layout = doc.allocate_layout_id();
        doc.set_layouts(vec![crate::Layout {
            id: layout,
            name: "A".into(),
            width: 297.0,
            height: 210.0,
            plot: PlotSettings::for_layout(297.0, 210.0),
            paper_frozen: Vec::new(),
        }]);
        let border = doc.allocate_id();
        doc.push(crate::Object::new(
            border,
            polyline(ell(), true),
            Attributes::on_layer(LayerId(0)),
            Some(layout),
        ));
        let mut vp = Viewport::framing(p(50.0, 50.0), 100.0, 100.0, None);
        vp.clip = Some(border);
        doc.push_viewport(layout, vp);
        (doc, layout, border)
    }

    fn first(doc: &Document, layout: LayoutId) -> Viewport {
        doc.viewports(layout)[0].1.clone()
    }

    #[test]
    fn a_clipped_viewport_is_found_only_inside_its_outline() {
        let (doc, id, _) = sheet();
        assert!(doc.viewport_at(id, p(25.0, 75.0)).is_some());
        assert_eq!(doc.viewport_at(id, p(75.0, 75.0)), None);
    }

    #[test]
    fn a_missing_or_foreign_outline_leaves_the_rectangle() {
        let (mut doc, id, border) = sheet();
        let vp = first(&doc, id);
        assert!(doc.viewport_outline(id, &vp).is_some());
        assert_eq!(doc.viewport_outline(LayoutId(99), &vp), None);
        doc.remove(border);
        assert_eq!(doc.viewport_outline(id, &vp), None);
        assert!(doc.viewport_at(id, p(75.0, 75.0)).is_some());
    }

    #[test]
    fn the_window_is_the_outline_box_and_the_view_does_not_move() {
        let (doc, id, _) = sheet();
        let mut vp = first(&doc, id);
        vp.width = 40.0;
        vp.scale = 0.5;
        vp.twist = 0.3;
        let (window, outline) = doc.viewport_window(id, &vp);
        assert!(outline.is_some());
        assert!((window.width - 100.0).abs() < 1e-9 && (window.height - 100.0).abs() < 1e-9);
        let model = p(12.0, -7.0);
        let (a, b) = (vp.model_to_paper(model), window.model_to_paper(model));
        assert!((a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9);
    }
}
