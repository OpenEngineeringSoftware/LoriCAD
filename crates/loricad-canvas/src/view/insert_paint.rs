//! Painting a block reference: each piece in its own colour, after the
//! layer-0 inheritance the document applies (`Document::insert_pieces`).

use super::*;

/// An object this many pixels across or more is drawn at full strength.
const FULL_PX: f64 = 0.75;
/// Down to this size an object is drawn as a one pixel line, fainter in
/// proportion to its size, so what it covers shows as much as it would if it
/// were drawn exactly.
const THIN_PX: f64 = 0.5;

/// How strongly an object `size_px` pixels across is drawn, 0 to 1, or `None`
/// if it is left out. Under [`THIN_PX`] only a part of such objects is drawn,
/// in proportion to their size and chosen by `key` (the object's id, and its
/// place in a block), so the ink they add up to is the same, a great many
/// tiny objects cost no more than their ink does, and zooming in only adds
/// objects to the ones already drawn: nothing flickers.
pub(super) fn strength(size_px: f64, key: u64) -> Option<f32> {
    if size_px >= FULL_PX {
        return Some(1.0);
    }
    if size_px >= THIN_PX {
        return Some((size_px / FULL_PX) as f32);
    }
    (unit_hash(key) < size_px / THIN_PX).then_some((THIN_PX / FULL_PX) as f32)
}

/// A number from 0 up to 1 that depends only on `key` (splitmix64).
pub(crate) fn unit_hash(key: u64) -> f64 {
    let mut z = key.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

/// The key of piece `index` of the block reference `id`.
pub(crate) fn piece_key(id: EntityId, index: usize) -> u64 {
    id.0.wrapping_mul(0x1_0000_01B3)
        .wrapping_add(index as u64 + 1)
}

/// Whether the pictures' frames show (`IMAGEFRAME`).
pub(super) fn shows_frames(document: &Document) -> bool {
    document.raster_settings().frame != loricad_core::ImageFrameMode::Hidden
}

impl View {
    /// Paint the pieces of a block reference that is neither selected nor
    /// hovered (those are drawn whole in the highlight colour). Pieces on
    /// layers frozen in this viewport are left out, and with `only` (sorted
    /// places among the pieces) every piece it does not name.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_insert_pieces(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        style: &CanvasStyle,
        document: &Document,
        (id, pieces): (EntityId, &[loricad_core::Object]),
        frozen: &[LayerId],
        only: Option<&[usize]>,
    ) {
        let visible = self.visible_in(rect);
        let named = |i: &usize| only.is_none_or(|o| o.binary_search(i).is_ok());
        let frames = shows_frames(document);
        for (index, piece) in pieces
            .iter()
            .enumerate()
            .filter(|(i, p)| named(i) && !frozen.contains(&p.attrs.layer))
            .filter(|(_, p)| frames || !matches!(p.entity, Entity::Image(_)))
        {
            let point = matches!(piece.entity, Entity::Point { .. });
            let key = piece_key(id, index);
            let Some(strength) = self.coverage(&piece.bounds(), point, &visible, key) else {
                continue;
            };
            let line = match document.color_of(piece) {
                Color::Foreground => style.entity,
                Color::Rgb(r, g, b) => egui::Color32::from_rgb(r, g, b),
            }
            .gamma_multiply(strength);
            match &piece.entity {
                Entity::Hatch(hatch) => self.paint_hatch(
                    painter,
                    rect,
                    Some(crate::hatch_cache::HatchKey::BlockPiece(id, index)),
                    hatch,
                    line,
                    None,
                ),
                Entity::MText(text) => {
                    self.paint_mtext(painter, rect, style, document, text, line, false, false);
                }
                Entity::Dimension(_) => {
                    let stroke = Stroke::new(self.line_px(document, piece), line);
                    let grounds = Some((style.background, style.entity));
                    self.stroke_object(painter, rect, document, piece, stroke, grounds);
                }
                entity => {
                    let stroke = Stroke::new(self.line_px(document, piece), line);
                    self.stroke_entity(painter, rect, entity, stroke);
                }
            }
        }
    }

    /// Stroke one piece of a selected or hovered block reference in the
    /// highlight's colour, its words over their mask when `grounds` (the
    /// window's colour and the foreground) are given.
    pub(super) fn stroke_piece(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        document: &Document,
        piece: &loricad_core::Object,
        stroke: Stroke,
        grounds: Option<(egui::Color32, egui::Color32)>,
    ) {
        match &piece.entity {
            Entity::Dimension(_) => {
                self.stroke_object(painter, rect, document, piece, stroke, grounds);
            }
            Entity::MText(text) => {
                self.stroke_words(painter, rect, document, text, stroke, grounds);
            }
            entity => self.stroke_entity(painter, rect, entity, stroke),
        }
    }

    /// How strongly a piece of a block reference is drawn: `None` if it is
    /// off screen or one of the many tiny ones left out (see [`strength`]).
    /// A point has no size of its own: its mode gives it one.
    pub(super) fn coverage(
        &self,
        bounds: &loricad_core::Bounds,
        point: bool,
        visible: &loricad_core::Bounds,
        key: u64,
    ) -> Option<f32> {
        if !bounds.intersects(visible) {
            return None;
        }
        if point {
            return Some(1.0);
        }
        let size = (bounds.max.x - bounds.min.x).max(bounds.max.y - bounds.min.y);
        strength(size * self.camera.zoom, key)
    }

    /// How strongly an object is drawn, as [`coverage`](Self::coverage) but not
    /// asking whether it is on screen. A selected object is drawn in full.
    pub(super) fn object_strength(
        &self,
        object: &loricad_core::Object,
        selected: bool,
    ) -> Option<f32> {
        if selected || matches!(object.entity, Entity::Point { .. }) {
            return Some(1.0);
        }
        let bounds = object.bounds();
        let size = (bounds.max.x - bounds.min.x).max(bounds.max.y - bounds.min.y);
        strength(size * self.camera.zoom, object.id.0)
    }

    /// [`coverage`](Self::coverage) of an entity, `key` naming it.
    pub(super) fn coverage_of(
        &self,
        entity: &Entity,
        visible: &loricad_core::Bounds,
        key: u64,
    ) -> Option<f32> {
        let point = matches!(entity, Entity::Point { .. });
        self.coverage(&entity.bounds(), point, visible, key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::Bounds;

    fn line(a: (f64, f64), b: (f64, f64)) -> Entity {
        Entity::Line {
            start: Point::new(a.0, a.1),
            end: Point::new(b.0, b.1),
        }
    }

    #[test]
    fn small_pieces_fade_and_the_tiniest_are_thinned() {
        let mut view = View::default();
        view.camera.zoom = 1.0;
        let visible = Bounds::from_points(Point::new(0.0, 0.0), Point::new(100.0, 100.0));
        let of = |view: &View, e: &Entity, key| view.coverage_of(e, &visible, key);
        assert_eq!(of(&view, &line((10.0, 10.0), (50.0, 10.0)), 1), Some(1.0));
        // Under a pixel: faint, in proportion to its size.
        let faint = of(&view, &line((10.0, 10.0), (10.6, 10.0)), 1).expect("drawn");
        assert!((faint - 0.8).abs() < 1e-6, "{faint}");
        // Off screen is not drawn.
        assert_eq!(of(&view, &line((500.0, 500.0), (550.0, 500.0)), 1), None);
        // Zoomed in, the same short piece is drawn in full.
        view.camera.zoom = 20.0;
        assert_eq!(of(&view, &line((10.0, 10.0), (10.2, 10.0)), 1), Some(1.0));
        // A point has no size of its own.
        let point = Entity::Point {
            at: Point::new(5.0, 5.0),
        };
        assert_eq!(of(&view, &point, 1), Some(1.0));
    }

    #[test]
    fn strength_falls_with_size() {
        let mut last = 0.0;
        for step in 0..=200 {
            let s = strength(f64::from(step) * 0.01, 7).unwrap_or(0.0);
            assert!((0.0..=1.0).contains(&s));
            if step >= 50 {
                assert!(s >= last, "monotonic from {THIN_PX} px up");
            }
            last = s;
        }
    }

    #[test]
    fn the_tiniest_keep_their_ink_and_zooming_in_only_adds_objects() {
        let keys = 0..20_000u64;
        for size in [0.2, 0.1, 0.02] {
            let ink: f64 = keys
                .clone()
                .filter_map(|k| strength(size, k))
                .map(|s| f64::from(s) * FULL_PX)
                .sum();
            let expected = size * keys.clone().count() as f64;
            assert!(
                (ink / expected - 1.0).abs() < 0.05,
                "size {size}: ink {ink}, expected {expected}"
            );
        }
        for k in keys {
            if strength(0.05, k).is_some() {
                assert!(
                    strength(0.1, k).is_some(),
                    "key {k} drawn at 0.05 px but not 0.1"
                );
            }
        }
    }
}
