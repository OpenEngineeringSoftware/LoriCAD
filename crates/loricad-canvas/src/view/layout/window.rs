//! A viewport's window on screen: its rectangle, or the outline of a
//! non-rectangular viewport.
//!
//! egui clips only to rectangles, so a clipped viewport is drawn through the
//! box of its outline and the part of the box outside the outline is then
//! painted over in the paper's colour. Text, hatches and pictures are so cut
//! exactly at the outline. A viewport lower in the stack that shows under
//! that part of the box without reaching the outline is drawn after it
//! (`order.rs`), so it is not covered; one that truly overlaps is.

use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};
use loricad_core::{LayoutId, Viewport};
use lyon_tessellation::math::point;
use lyon_tessellation::path::Path;
use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, VertexBuffers,
};

use super::super::*;

/// The active viewport's border width, in screen points: thick enough to tell
/// at a glance that work goes on inside it.
pub(super) const ACTIVE_WIDTH: f32 = 3.5;
/// The width of the edge in the paper's colour on each side of that border.
const HALO_WIDTH: f32 = 1.0;

/// The active viewport's window on screen: input outside it is ignored.
#[derive(Clone, Debug)]
pub(in crate::view) struct Window {
    pub rect: Rect,
    /// The outline of a non-rectangular viewport, in screen points.
    pub outline: Option<Vec<Pos2>>,
}

impl Window {
    pub fn contains(&self, p: Pos2) -> bool {
        self.rect.contains(p) && self.outline.as_ref().is_none_or(|o| inside(o, p))
    }
}

/// Whether `p` is inside the closed polygon (ray casting).
fn inside(polygon: &[Pos2], p: Pos2) -> bool {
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

impl View {
    /// The viewport as it is drawn (through its outline's box when it has
    /// one) and its outline on screen.
    pub(super) fn on_screen(
        &self,
        document: &Document,
        layout: LayoutId,
        vp: &Viewport,
        rect: Rect,
    ) -> (Viewport, Option<Vec<Pos2>>) {
        let (window, outline) = document.viewport_window(layout, vp);
        let outline = outline.map(|o| {
            o.into_iter()
                .map(|p| self.sheet.world_to_screen(p, rect))
                .collect()
        });
        (window, outline)
    }
}

/// Paint the part of `frame` outside `outline` in the paper's colour,
/// hiding what the viewport drew there.
pub(super) fn cover_outside(painter: &Painter, frame: Rect, outline: &[Pos2], paper: Color32) {
    let Some((first, rest)) = outline.split_first() else {
        return;
    };
    let mut builder = Path::builder();
    // A little past the frame, so no sliver shows at its edge.
    let outer = frame.expand(2.0);
    builder.begin(point(outer.min.x, outer.min.y));
    for c in [outer.right_top(), outer.max, outer.left_bottom()] {
        builder.line_to(point(c.x, c.y));
    }
    builder.end(true);
    builder.begin(point(first.x, first.y));
    for p in rest {
        builder.line_to(point(p.x, p.y));
    }
    builder.end(true);
    let mut buffers: VertexBuffers<Pos2, u32> = VertexBuffers::new();
    let filled = FillTessellator::new().tessellate_path(
        &builder.build(),
        &FillOptions::default().with_fill_rule(FillRule::EvenOdd),
        &mut BuffersBuilder::new(&mut buffers, |v: FillVertex| {
            Pos2::new(v.position().x, v.position().y)
        }),
    );
    if filled.is_err() {
        return;
    }
    painter.add(Shape::mesh(Mesh {
        indices: buffers.indices,
        vertices: buffers
            .vertices
            .into_iter()
            .map(|pos| Vertex {
                pos,
                uv: WHITE_UV,
                color: paper,
            })
            .collect(),
        ..Mesh::default()
    }));
}

/// A viewport's border: its rectangle (dashed when it is off), or for a
/// clipped viewport its outline, drawn only when `marked` (selected or
/// active) since the outline's object draws itself on the sheet. A `halo`
/// colour edges the line on both sides, so the active viewport's border stands
/// out from whatever is drawn under it.
pub(super) fn paint_border(
    painter: &Painter,
    (frame, outline): (Rect, Option<&[Pos2]>),
    stroke: Stroke,
    (on, marked): (bool, bool),
    halo: Option<Color32>,
) {
    if let Some(halo) = halo {
        let edged = Stroke::new(stroke.width + 2.0 * HALO_WIDTH, halo);
        paint_border(painter, (frame, outline), edged, (on, marked), None);
    }
    match outline {
        Some(outline) => {
            if marked {
                painter.add(Shape::closed_line(outline.to_vec(), stroke));
            }
        }
        None if on => {
            painter.rect_stroke(frame, 0.0, stroke, StrokeKind::Middle);
        }
        None => painter.extend(Shape::dashed_line(
            &[
                frame.left_top(),
                frame.right_top(),
                frame.right_bottom(),
                frame.left_bottom(),
                frame.left_top(),
            ],
            stroke,
            6.0,
            4.0,
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_with_an_outline_holds_only_what_is_inside_it() {
        let ell = vec![
            Pos2::new(0.0, 0.0),
            Pos2::new(100.0, 0.0),
            Pos2::new(100.0, 50.0),
            Pos2::new(50.0, 50.0),
            Pos2::new(50.0, 100.0),
            Pos2::new(0.0, 100.0),
        ];
        let rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(100.0, 100.0));
        let plain = Window {
            rect,
            outline: None,
        };
        let cut = Window {
            rect,
            outline: Some(ell),
        };
        assert!(plain.contains(Pos2::new(75.0, 75.0)));
        assert!(!cut.contains(Pos2::new(75.0, 75.0)));
        assert!(cut.contains(Pos2::new(25.0, 75.0)));
        assert!(!cut.contains(Pos2::new(150.0, 25.0)));
    }
}
