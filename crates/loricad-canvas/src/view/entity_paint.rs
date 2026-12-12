//! Painting the drawing's entities: every visible one directly, or the plain
//! ones from the kept layer (see `layer_cache`) with the selected and hovered
//! ones drawn live over it.

use super::*;
use loricad_core::Object;

/// Which highlights to draw.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Highlights {
    All,
    /// The selected entities only.
    Selected,
    /// The hovered entity only.
    Hovered,
}

/// The width of a plain line when lineweights are not shown, and of the
/// default lineweight (0.25 mm) when they are.
const PLAIN_LINE_PX: f32 = 1.5;
/// Screen points per millimetre of lineweight, and the thinnest line shown.
const LINEWEIGHT_PX_PER_MM: f32 = 6.0;
const THINNEST_LINE_PX: f32 = 1.0;

/// How wide a line of this lineweight is drawn.
pub(super) fn lineweight_px(weight: loricad_core::Lineweight) -> f32 {
    (weight.mm() * LINEWEIGHT_PX_PER_MM).max(THINNEST_LINE_PX)
}

impl View {
    /// The width an object's line is drawn at: all alike, or by its
    /// lineweight (`LWDISPLAY`).
    pub(super) fn line_px(&self, document: &Document, object: &Object) -> f32 {
        match self.lineweights {
            true => lineweight_px(document.lineweight_of(object)),
            false => PLAIN_LINE_PX,
        }
    }

    /// The selected and hovered entities, over the kept layer.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_highlighted(
        &self,
        args: (&egui::Painter, Rect, &CanvasStyle, &Document),
        space: Option<LayoutId>,
        frozen: &[LayerId],
        selection: &BTreeSet<EntityId>,
        hover: Option<EntityId>,
    ) {
        self.paint_highlights(args, space, frozen, selection, hover, Highlights::All);
    }

    /// The part of the highlights `which` names.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_highlights(
        &self,
        (painter, rect, style, document): (&egui::Painter, Rect, &CanvasStyle, &Document),
        space: Option<LayoutId>,
        frozen: &[LayerId],
        selection: &BTreeSet<EntityId>,
        hover: Option<EntityId>,
        which: Highlights,
    ) {
        let visible = self.camera.visible_world(rect);
        let hovered = hover.filter(|h| !selection.contains(h));
        let chosen = (which != Highlights::Hovered).then(|| selection.iter().copied());
        let hovered = hovered.filter(|_| which != Highlights::Selected);
        for id in chosen.into_iter().flatten().chain(hovered) {
            let Some(object) = document.object(id) else {
                continue;
            };
            if object.layout != space
                || !document.is_visible(object)
                || frozen.contains(&object.attrs.layer)
                || !object.bounds().intersects(&visible)
            {
                continue;
            }
            self.paint_object(
                painter, rect, style, document, object, frozen, selection, hover,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_entities(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        style: &CanvasStyle,
        document: &Document,
        space: Option<LayoutId>,
        frozen: &[LayerId],
        selection: &BTreeSet<EntityId>,
        hover: Option<EntityId>,
    ) {
        let visible = self.camera.visible_world(rect);
        for object in document.visible_in_rect(space, frozen, visible) {
            self.paint_object(
                painter, rect, style, document, object, frozen, selection, hover,
            );
        }
    }

    /// What shows of an entity whose words an editor is open on: a
    /// dimension keeps its lines and arrows, and a table its grid and the
    /// text of the other cells; only what the editor draws gives way.
    fn stroke_under_editor(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        entity: &Entity,
        stroke: Stroke,
    ) {
        let (pieces, words_out) = match entity {
            Entity::Table(t) => (t.picture_hiding(self.hidden_cell), false),
            Entity::Dimension(d) => (d.picture(), true),
            _ => return,
        };
        for piece in pieces {
            if !(words_out && matches!(piece, Entity::MText(_))) {
                self.stroke_entity(painter, rect, &piece, stroke);
            }
        }
    }

    /// One entity as the drawing shows it: plain, selected or hovered. A
    /// viewport is drawn as its border, like the rectangle it is.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_object(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        style: &CanvasStyle,
        document: &Document,
        object: &Object,
        frozen: &[LayerId],
        selection: &BTreeSet<EntityId>,
        hover: Option<EntityId>,
    ) {
        let border = match &object.entity {
            Entity::Viewport(v) => match v.border() {
                Some(b) => Some(Object::new(
                    object.id,
                    b,
                    object.attrs.clone(),
                    object.layout,
                )),
                None => return,
            },
            _ => None,
        };
        let object = border.as_ref().unwrap_or(object);
        self.paint_shown(
            painter, rect, style, document, object, frozen, selection, hover,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_shown(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        style: &CanvasStyle,
        document: &Document,
        object: &Object,
        frozen: &[LayerId],
        selection: &BTreeSet<EntityId>,
        hover: Option<EntityId>,
    ) {
        let (id, entity) = (&object.id, &object.entity);
        let bounds = object.bounds();
        // Entities smaller than a pixel add nothing but triangles when
        // zoomed far out. Selected ones are always drawn.
        let on_screen =
            (bounds.max.x - bounds.min.x).max(bounds.max.y - bounds.min.y) * self.camera.zoom;
        // A point has no size of its own: its mode gives it one.
        let sized = !matches!(entity, Entity::Point { .. });
        if sized && on_screen < self.min_draw_px() && !selection.contains(id) {
            return;
        }
        let editing = self.hidden == Some(*id);
        if editing && !matches!(entity, Entity::Dimension(_) | Entity::Table(_)) {
            return;
        }
        // A picture's frame is its only line: hidden (`IMAGEFRAME` 0) it
        // shows again only while the picture is selected.
        if matches!(entity, Entity::Image(_))
            && document.raster_settings().frame == loricad_core::ImageFrameMode::Hidden
            && !selection.contains(id)
        {
            return;
        }
        let line = match document.color_of(object) {
            Color::Foreground => style.entity,
            Color::Rgb(r, g, b) => egui::Color32::from_rgb(r, g, b),
        };
        if let Entity::Table(t) = entity {
            let plain = !selection.contains(id) && hover != Some(*id) && !editing;
            if self.paint_table(painter, rect, style, (document, object, line, plain), t) {
                return;
            }
        }
        if editing {
            let stroke = Stroke::new(self.line_px(document, object), line);
            self.stroke_under_editor(painter, rect, entity, stroke);
            return;
        }
        if let Entity::MText(text) = entity {
            let (selected, hovered) = (selection.contains(id), hover == Some(*id));
            self.paint_mtext(
                painter, rect, style, document, text, line, selected, hovered,
            );
            return;
        }
        if let Entity::Text(text) = entity {
            let (selected, hovered) = (selection.contains(id), hover == Some(*id));
            let projected = text.projection();
            self.paint_mtext(
                painter, rect, style, document, &projected, line, selected, hovered,
            );
            return;
        }
        if let Entity::AttributeDefinition(d) = entity {
            let (selected, hovered) = (selection.contains(id), hover == Some(*id));
            let tag = d.tag_view();
            self.paint_mtext(
                painter, rect, style, document, &tag, line, selected, hovered,
            );
            return;
        }
        if let Entity::Hatch(h) = entity {
            let highlight = if selection.contains(id) {
                Some(hatch_paint::Highlight {
                    glow: style.selected_glow,
                    edge: style.selected,
                    width: 2.0,
                })
            } else if hover == Some(*id) {
                Some(hatch_paint::Highlight {
                    glow: style.hover,
                    edge: line,
                    width: 1.5,
                })
            } else {
                None
            };
            self.paint_hatch(
                painter,
                rect,
                Some(crate::hatch_cache::HatchKey::Object(*id)),
                h,
                line,
                highlight,
            );
            return;
        }
        let plain = !selection.contains(id) && hover != Some(*id);
        let pieces = plain.then(|| {
            let mut kept = self.insert_pieces.borrow_mut();
            kept.of(self.document_token, document, object)
        });
        if let Some(pieces) = pieces.flatten() {
            self.paint_insert_pieces(painter, rect, style, document, (*id, &pieces), frozen);
            return;
        }
        // A selected or hovered reference is stroked from the same kept
        // pieces as a plain one, so it is not expanded (and a dynamic block
        // not evaluated) again every frame.
        let kept = matches!(entity, Entity::Insert(_)).then(|| {
            let mut kept = self.insert_pieces.borrow_mut();
            kept.of(self.document_token, document, object)
        });
        let visible = self.camera.visible_world(rect);
        // A linetype cuts the line into dashes; the glow follows them.
        // The pieces of a block reference each keep their own lineweight.
        let draw = |stroke: Stroke, weighted: bool| match kept.as_ref().and_then(|k| k.as_ref()) {
            Some(pieces) => {
                for piece in pieces.iter().filter(|p| !frozen.contains(&p.attrs.layer)) {
                    if !self.negligible(&piece.entity, &visible) {
                        let width = match weighted {
                            true => stroke.width.max(self.line_px(document, piece)),
                            false => stroke.width,
                        };
                        let stroke = Stroke::new(width, stroke.color);
                        self.stroke_entity(painter, rect, &piece.entity, stroke);
                    }
                }
            }
            None => self.stroke_object(painter, rect, document, object, stroke),
        };
        // Selected and hovered entities get a wide translucent overlay
        // under a thicker, brighter line; a heavy line widens the overlay.
        let own = self.line_px(document, object);
        let glow = HIGHLIGHT_WIDTH + (own - PLAIN_LINE_PX).max(0.0);
        if selection.contains(id) {
            draw(Stroke::new(glow, style.selected_glow), false);
            draw(Stroke::new(2.0_f32.max(own), style.selected), true);
        } else if hover == Some(*id) {
            draw(Stroke::new(glow, style.hover), false);
            draw(Stroke::new(PLAIN_LINE_PX.max(own), line), true);
            if let Entity::Circle { center, .. } | Entity::Arc { center, .. } = entity {
                self.centre_hint(painter, rect, *center, line);
            }
        } else {
            draw(Stroke::new(own, line), true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::Lineweight;

    #[test]
    fn the_default_lineweight_is_as_wide_as_a_plain_line() {
        assert_eq!(lineweight_px(Lineweight::DEFAULT), PLAIN_LINE_PX);
    }

    #[test]
    fn heavier_weights_are_wider_and_none_is_thinner_than_a_pixel() {
        assert!(lineweight_px(Lineweight(50)) > lineweight_px(Lineweight(25)));
        assert_eq!(lineweight_px(Lineweight(0)), THINNEST_LINE_PX);
        assert_eq!(lineweight_px(Lineweight(5)), THINNEST_LINE_PX);
        assert!(lineweight_px(Lineweight(211)) > 10.0);
    }
}
