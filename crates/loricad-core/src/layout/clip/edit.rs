//! Giving a viewport an outline or taking it away (VPCLIP, and MVIEW's
//! Object and Polygonal options): which objects may clip a viewport, the
//! window that results, and which viewport a click designates.

use super::{bounds_of, closed_outline, TOLERANCE_MM};
use crate::layout::{LayoutId, Viewport, ViewportId};
use crate::{Bounds, Document, Entity, EntityId, Point};

/// Why an object cannot clip a viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutlineProblem {
    /// Not a closed shape: a line, an open polyline, a text…
    NotClosed,
    /// A closed shape that crosses itself or encloses no area.
    Crossing,
    /// Not on this layout's sheet (in model space or on another layout).
    NotOnSheet,
    /// Already the outline of another viewport.
    InUse,
}

/// The kinds of object a viewport can take the shape of.
fn closed_kind(entity: &Entity) -> bool {
    match entity {
        Entity::Polyline { closed, .. } => *closed,
        Entity::Rectangle { .. } | Entity::Circle { .. } => true,
        Entity::Ellipse(e) => e.is_full(),
        Entity::Spline(s) => s.closed,
        _ => false,
    }
}

impl Document {
    /// The box of the window `object` would give a viewport of `layout`, or
    /// why it cannot clip one. `viewport` is the viewport being clipped (its
    /// own outline may clip it again); `None` for a new one.
    pub fn viewport_clip_frame(
        &self,
        layout: LayoutId,
        object: EntityId,
        viewport: Option<ViewportId>,
    ) -> Result<Bounds, OutlineProblem> {
        let found = self.object(object).ok_or(OutlineProblem::NotClosed)?;
        if found.layout != Some(layout) {
            return Err(OutlineProblem::NotOnSheet);
        }
        let in_use = self
            .all_viewports()
            .any(|(_, id, v)| v.clip == Some(object) && Some(id) != viewport);
        if in_use {
            return Err(OutlineProblem::InUse);
        }
        let Some(outline) = closed_outline(&found.entity, TOLERANCE_MM) else {
            return Err(if closed_kind(&found.entity) {
                OutlineProblem::Crossing
            } else {
                OutlineProblem::NotClosed
            });
        };
        // The object's own box is exact (the flattened outline's falls a
        // little short of a curve), except a spline's, which is that of its
        // control points.
        match found.entity {
            Entity::Spline(_) => bounds_of(&outline).ok_or(OutlineProblem::Crossing),
            _ => Ok(found.entity.bounds()),
        }
    }

    /// `viewport` (the viewport `id` of `layout`, or a new one) clipped by
    /// `object`: its window becomes the object's box and model space stays
    /// where it is on the sheet.
    pub fn clipped_viewport(
        &self,
        layout: LayoutId,
        id: Option<ViewportId>,
        viewport: &Viewport,
        object: EntityId,
    ) -> Result<Viewport, OutlineProblem> {
        let frame = self.viewport_clip_frame(layout, object, id)?;
        Ok(Viewport {
            clip: Some(object),
            ..viewport.reframed(frame)
        })
    }

    /// `viewport` of `layout` made rectangular again: the box of the outline
    /// it showed (its rectangle when that outline is gone), with the same
    /// view.
    pub fn unclipped_viewport(
        &self,
        layout: LayoutId,
        id: ViewportId,
        viewport: &Viewport,
    ) -> Viewport {
        let frame = viewport
            .clip
            .and_then(|outline| self.viewport_clip_frame(layout, outline, Some(id)).ok());
        let window = frame.map_or_else(|| viewport.clone(), |f| viewport.reframed(f));
        Viewport {
            clip: None,
            ..window
        }
    }

    /// The viewport a click at `p` on the sheet of `layout` designates: the
    /// top one whose window holds the point, else the one whose edge (its
    /// outline's, for a clipped one) passes nearest, within `margin`. Unlike
    /// [`Self::viewport_at`], a viewport that is off can be designated by its
    /// edge.
    pub fn viewport_designated(
        &self,
        layout: LayoutId,
        p: Point,
        margin: f64,
    ) -> Option<ViewportId> {
        if let Some(id) = self.viewport_at(layout, p) {
            return Some(id);
        }
        self.viewports(layout)
            .into_iter()
            .filter(|(_, v)| v.is_valid())
            .map(|(id, v)| (id, self.edge_distance(layout, v, p)))
            .filter(|(_, d)| *d <= margin)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    /// How far `p` is from the edge of the viewport's window.
    fn edge_distance(&self, layout: LayoutId, viewport: &Viewport, p: Point) -> f64 {
        let corners = self.viewport_outline(layout, viewport).unwrap_or_else(|| {
            let b = viewport.paper_bounds();
            vec![
                b.min,
                Point::new(b.max.x, b.min.y),
                b.max,
                Point::new(b.min.x, b.max.y),
            ]
        });
        let n = corners.len();
        (0..n)
            .map(|i| segment_distance(p, corners[i], corners[(i + 1) % n]))
            .fold(f64::INFINITY, f64::min)
    }
}

/// Distance from `p` to the segment from `a` to `b`.
fn segment_distance(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Attributes, LayerId, PlotSettings};

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn polyline(points: Vec<Point>, closed: bool, bulges: Vec<f64>) -> Entity {
        Entity::Polyline {
            points,
            closed,
            bulges,
            widths: Vec::new(),
        }
    }

    fn add(doc: &mut Document, entity: Entity, layout: Option<LayoutId>) -> EntityId {
        let id = doc.allocate_id();
        doc.push(crate::Object::new(
            id,
            entity,
            Attributes::on_layer(LayerId(0)),
            layout,
        ));
        id
    }

    /// Two sheets; the first with a 100 × 60 viewport at (100, 100) showing
    /// model space at 1:2, the second empty.
    fn sheets() -> (Document, LayoutId, LayoutId) {
        let mut doc = Document::default();
        let (first, second) = (doc.allocate_layout_id(), doc.allocate_layout_id());
        let mut vp = Viewport::framing(p(100.0, 100.0), 100.0, 60.0, None);
        vp.scale = 0.5;
        vp.view_center = p(30.0, 40.0);
        let sheet = |id, name: &str| crate::Layout {
            id,
            name: name.into(),
            width: 297.0,
            height: 210.0,
            plot: PlotSettings::for_layout(297.0, 210.0),
            paper_frozen: Vec::new(),
        };
        doc.set_layouts(vec![sheet(first, "A"), sheet(second, "B")]);
        doc.push_viewport(first, vp);
        (doc, first, second)
    }

    fn viewport_id(doc: &Document, layout: LayoutId) -> ViewportId {
        doc.viewports(layout)[0].0
    }

    fn viewport(doc: &Document, layout: LayoutId) -> Viewport {
        doc.viewports(layout)[0].1.clone()
    }

    fn same(a: Point, b: Point) -> bool {
        (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
    }

    #[test]
    fn a_circle_reframes_the_window_and_model_space_stays_put() {
        let (mut doc, layout, _) = sheets();
        let circle = Entity::Circle {
            center: p(90.0, 110.0),
            radius: 40.0,
        };
        let id = add(&mut doc, circle, Some(layout));
        let before = viewport(&doc, layout);
        let after = doc.clipped_viewport(layout, None, &before, id).unwrap();
        assert_eq!(after.clip, Some(id));
        assert!(same(after.center, p(90.0, 110.0)));
        assert!((after.width - 80.0).abs() < 1e-6 && (after.height - 80.0).abs() < 1e-6);
        assert_eq!(after.scale, before.scale);
        let model = p(12.0, -7.0);
        assert!(same(
            before.model_to_paper(model),
            after.model_to_paper(model)
        ));
    }

    #[test]
    fn a_polyline_with_an_arc_and_a_rectangle_clip_too() {
        let (mut doc, layout, _) = sheets();
        let arched = polyline(
            vec![
                p(60.0, 80.0),
                p(140.0, 80.0),
                p(140.0, 120.0),
                p(60.0, 120.0),
            ],
            true,
            vec![0.0, 0.0, 1.0, 0.0],
        );
        let id = add(&mut doc, arched, Some(layout));
        let vp = viewport(&doc, layout);
        let clipped = doc.clipped_viewport(layout, None, &vp, id).unwrap();
        // The half circle on top of the 80 wide side rises 40 above it.
        assert!((clipped.height - 80.0).abs() < 0.1, "{}", clipped.height);
        let rectangle = Entity::Rectangle {
            min: p(10.0, 10.0),
            max: p(50.0, 30.0),
        };
        let id = add(&mut doc, rectangle, Some(layout));
        let clipped = doc.clipped_viewport(layout, None, &vp, id).unwrap();
        assert!(same(clipped.center, p(30.0, 20.0)));
    }

    #[test]
    fn open_crossing_foreign_and_used_objects_are_refused() {
        let (mut doc, layout, other) = sheets();
        let square = vec![p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)];
        let open = add(
            &mut doc,
            polyline(square.clone(), false, vec![]),
            Some(layout),
        );
        let line = Entity::Line {
            start: p(0.0, 0.0),
            end: p(5.0, 5.0),
        };
        let line = add(&mut doc, line, Some(layout));
        let bow = vec![p(0.0, 0.0), p(10.0, 10.0), p(10.0, 0.0), p(0.0, 10.0)];
        let bow = add(&mut doc, polyline(bow, true, vec![]), Some(layout));
        let model = add(&mut doc, polyline(square.clone(), true, vec![]), None);
        let elsewhere = add(
            &mut doc,
            polyline(square.clone(), true, vec![]),
            Some(other),
        );
        let good = add(&mut doc, polyline(square, true, vec![]), Some(layout));
        let (vid, vp) = (viewport_id(&doc, layout), viewport(&doc, layout));
        let problem = |doc: &Document, id| doc.viewport_clip_frame(layout, id, Some(vid)).err();
        assert_eq!(problem(&doc, open), Some(OutlineProblem::NotClosed));
        assert_eq!(problem(&doc, line), Some(OutlineProblem::NotClosed));
        assert_eq!(problem(&doc, bow), Some(OutlineProblem::Crossing));
        assert_eq!(problem(&doc, model), Some(OutlineProblem::NotOnSheet));
        assert_eq!(problem(&doc, elsewhere), Some(OutlineProblem::NotOnSheet));
        assert_eq!(problem(&doc, good), None);
        // Once it clips the viewport, it may clip it again but no other one.
        let clipped = doc.clipped_viewport(layout, Some(vid), &vp, good).unwrap();
        doc.replace(vid, Entity::Viewport(Box::new(clipped)));
        assert_eq!(problem(&doc, good), None);
        assert_eq!(
            doc.viewport_clip_frame(layout, good, None).err(),
            Some(OutlineProblem::InUse)
        );
    }

    #[test]
    fn unclipping_keeps_the_outline_box_and_the_view() {
        let (mut doc, layout, _) = sheets();
        let circle = Entity::Circle {
            center: p(90.0, 110.0),
            radius: 40.0,
        };
        let id = add(&mut doc, circle, Some(layout));
        let vp = viewport(&doc, layout);
        let clipped = doc.clipped_viewport(layout, None, &vp, id).unwrap();
        let vid = viewport_id(&doc, layout);
        let back = doc.unclipped_viewport(layout, vid, &clipped);
        assert_eq!(back.clip, None);
        assert!(same(back.center, clipped.center));
        assert!((back.width - 80.0).abs() < 1e-6);
        let model = p(3.0, 4.0);
        assert!(same(vp.model_to_paper(model), back.model_to_paper(model)));
        // With the outline gone, the rectangle it left.
        doc.remove(id);
        let gone = doc.unclipped_viewport(layout, vid, &clipped);
        assert!(same(gone.center, clipped.center) && gone.clip.is_none());
    }

    #[test]
    fn a_viewport_is_designated_inside_or_near_its_edge() {
        let (doc, layout, _) = sheets();
        let (sheet, id) = (layout, viewport_id(&doc, layout));
        assert_eq!(
            doc.viewport_designated(sheet, p(100.0, 100.0), 1.0),
            Some(id)
        );
        // The rectangle runs from x 50 to 150 and y 70 to 130.
        assert_eq!(
            doc.viewport_designated(sheet, p(150.5, 100.0), 1.0),
            Some(id)
        );
        assert_eq!(
            doc.viewport_designated(sheet, p(100.0, 69.2), 1.0),
            Some(id)
        );
        assert_eq!(doc.viewport_designated(sheet, p(153.0, 100.0), 1.0), None);
    }
}
