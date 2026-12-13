//! A tile of the picture: the pixels of one rectangle of the screen, made
//! from the objects that touch it and from nothing else, so that tiles can be
//! made alone, in any order and on any thread (each worker has a `View` of its
//! own, as the background picture thread does, so its caches are its own).
//!
//! A tile is painted with the camera of the whole picture, so its objects are
//! drawn exactly as they are in the whole picture, and the pixels it gives are
//! the pixels of that rectangle of the whole picture: the tests compare them
//! bit for bit. An object reaches past its box by its line's width and the
//! soft edge of a triangle, so the objects of a tile are those touching it
//! widened by [`OVERSCAN_PX`].

// Nothing but the tests make tiles yet: the tiled store (phase 3 of
// `docs/render_redesign.md`) will.
#![cfg_attr(not(test), allow(dead_code))]

use std::collections::BTreeSet;
use std::sync::Arc;

use egui::Rect;
use loricad_core::{Bounds, EntityId, Point};

use super::layer_paint::Frame;
use super::View;
use crate::layer_cache::{
    capture, make_image_on, rasterise_pieces, tessellate, Bitmap, Geometry, Piece, Rastered,
};

/// How far, in pixels, what is drawn may reach past the box of its object:
/// the widest line drawn plainly (a heavy lineweight is half this) and the
/// soft edge that gives anti-aliasing.
pub(crate) const OVERSCAN_PX: f32 = 16.0;

/// A tile made: its pixels, and the triangles that could not be drawn into
/// them (small text pictures), to be drawn over.
pub(crate) struct Tile {
    pub rastered: Rastered,
    /// Keeps the textures the leftover triangles point at.
    pub _piece: Piece,
}

/// A tile made: its picture (none when nothing is drawn in it) and the
/// objects it was painted from, sorted, so that an edit can tell whether it
/// touched the tile.
pub(crate) struct Made {
    pub image: Option<Bitmap>,
    pub ids: Arc<[EntityId]>,
}

impl View {
    /// The world box of a rectangle of the screen, as the camera of `f` sees it.
    fn world_of(&self, f: &Frame<'_>, area: Rect) -> Bounds {
        let corners = [
            area.left_top(),
            area.right_top(),
            area.right_bottom(),
            area.left_bottom(),
        ]
        .map(|c| self.camera.screen_to_world(c, f.rect));
        corners[1..].iter().fold(
            Bounds::from_points(corners[0], corners[0]),
            |b: Bounds, p: &Point| {
                Bounds::from_points(
                    Point::new(b.min.x.min(p.x), b.min.y.min(p.y)),
                    Point::new(b.max.x.max(p.x), b.max.y.max(p.y)),
                )
            },
        )
    }

    /// The triangles of the objects touching `area` (screen points), in draw
    /// order. The spatial index finds them, so this costs what is in the area,
    /// not what is in the drawing.
    pub(super) fn make_tile_piece(
        &self,
        f: &Frame<'_>,
        area: Rect,
        only: Option<&BTreeSet<EntityId>>,
    ) -> (Piece, Vec<EntityId>) {
        let world = self.world_of(f, area);
        let mut objects = f.document.visible_in_rect(f.space, f.frozen, world);
        if let Some(only) = only {
            objects.retain(|o| only.contains(&o.id));
        }
        if objects.is_empty() {
            return (Piece::default(), Vec::new());
        }
        let mut ids: Vec<EntityId> = objects.iter().map(|o| o.id).collect();
        ids.sort_unstable();
        let none = BTreeSet::new();
        // The highlight of a selection is the selected objects drawn as selected.
        let look = only.unwrap_or(&none);
        // The tile may be anywhere on the grid, far from the canvas the
        // generation began on: cull by the tile, not by that canvas.
        self.cull.set(Some(world));
        let (shapes, textures) = capture(f.painter.ctx(), area, |p| {
            for object in objects {
                let (rect, style, document) = (f.rect, f.style, f.document);
                self.paint_object(p, rect, style, document, object, f.frozen, look, None);
            }
        });
        self.cull.set(None);
        (Piece::new(tessellate(f.tess, shapes), textures), ids)
    }

    /// `tile` as a picture ready to draw, made on one thread and loaded into
    /// `screen`; `None` when nothing is drawn in it.
    pub(super) fn make_tile_bitmap(
        &self,
        f: &Frame<'_>,
        tile: Rect,
        scale: f32,
        (screen, name): (&egui::Context, &str),
        only: Option<&BTreeSet<EntityId>>,
    ) -> Made {
        let (piece, ids) = self.make_tile_piece(f, tile.expand(OVERSCAN_PX / scale), only);
        let ids: Arc<[EntityId]> = ids.into();
        if piece.meshes().is_empty() {
            return Made { image: None, ids };
        }
        let geometry = Geometry {
            canvas: tile,
            scale,
        };
        let image = Some(make_image_on(screen, name, &[piece], geometry, 1));
        Made { image, ids }
    }

    /// The pixels of `tile` (screen points, on whole pixels of `scale`).
    pub(super) fn make_tile(&self, f: &Frame<'_>, tile: Rect, scale: f32) -> Tile {
        let reach = OVERSCAN_PX / scale;
        let (piece, _) = self.make_tile_piece(f, tile.expand(reach), None);
        let geometry = Geometry {
            canvas: tile,
            scale,
        };
        let rastered = rasterise_pieces(std::slice::from_ref(&piece), geometry);
        Tile {
            rastered,
            _piece: piece,
        }
    }
}

/// The corner of `tile` that is the pixel `(0, 0)` of its image.
#[cfg(test)]
pub(crate) fn corner_of(tile: Rect, scale: f32) -> egui::Pos2 {
    Geometry {
        canvas: tile,
        scale,
    }
    .placed()
    .0
}
