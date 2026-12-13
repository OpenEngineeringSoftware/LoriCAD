//! Tiles made ahead of a zoom. A wheel notch zooms by a fixed factor about the
//! pointer, so while the view stands still the next picture, in and out, can be
//! made on idle threads; when the zoom comes and its camera is the one
//! predicted, its tiles are there and the swap needs no waiting.

use egui::{Pos2, Rect, Vec2};

use super::tiles::{Coord, Generation, TileStore, Wanted, TILE_PX};
use super::LayerKey;
use crate::camera::Camera;

impl TileStore {
    /// Whether the picture is whole and still: tiles for the current view, and
    /// none shown moved.
    pub fn settled(&self) -> bool {
        self.current.is_some() && self.previous.is_none()
    }

    /// The generations being made ahead.
    pub fn ahead(&self) -> &[Generation] {
        &self.ahead
    }

    /// Be making tiles for these cameras (those that already are, are kept).
    pub fn plan_ahead(&mut self, cameras: &[Camera], key: &LayerKey, canvas: Rect, scale: f32) {
        let same = |g: &Generation, c: &Camera| {
            g.camera.zoom.to_bits() == c.zoom.to_bits()
                && g.camera.center.x.to_bits() == c.center.x.to_bits()
                && g.camera.center.y.to_bits() == c.center.y.to_bits()
                && g.camera.twist.to_bits() == c.twist.to_bits()
                && g.rect == canvas
                && g.scale == scale
                && g.key.same_but_drawing(key)
        };
        if self.ahead.len() == cameras.len()
            && self.ahead.iter().zip(cameras).all(|(g, c)| same(g, c))
        {
            return;
        }
        self.ahead.clear();
        for camera in cameras {
            let made = self.generation(key, camera, canvas, scale);
            self.ahead.push(made);
        }
    }

    /// The generation made ahead that is the one `camera` asks for, if any.
    pub(super) fn take_ahead(
        &mut self,
        key: &LayerKey,
        camera: &Camera,
        canvas: Rect,
        scale: f32,
    ) -> Option<Generation> {
        let at = self
            .ahead
            .iter()
            .position(|g| g.scale == scale && g.fits(key, camera, canvas))?;
        Some(self.ahead.swap_remove(at))
    }
}

impl Generation {
    /// The tiles to have for `canvas` under `camera`: see
    /// [`TileStore::wanted`].
    pub fn wanted(&self, camera: &Camera, canvas: Rect, shown: Rect) -> Wanted {
        let g = self;
        if !shown.is_positive() {
            return Wanted {
                visible: Vec::new(),
                around: Vec::new(),
            };
        }
        let shift = g.shift(camera, canvas);
        // The canvas on the grid, in pixels from the grid's middle.
        let on_grid = shown.translate(-shift);
        let px = |p: Pos2| (p - g.origin) * g.scale;
        let (lo, hi) = (px(on_grid.min), px(on_grid.max));
        let range = |a: f32, b: f32| {
            let side = TILE_PX as f32;
            ((a / side).floor() as i32, (b / side).ceil() as i32 - 1)
        };
        let ((x0, x1), (y0, y1)) = (range(lo.x, hi.x), range(lo.y, hi.y));
        let middle = Vec2::new(
            (x0 + x1 + 1) as f32 * 0.5 - 0.5,
            (y0 + y1 + 1) as f32 * 0.5 - 0.5,
        );
        let far = |c: &Coord| {
            let d = Vec2::new(c.x as f32, c.y as f32) - middle;
            (d.x * d.x + d.y * d.y * 1.0001).to_bits()
        };
        let (mut visible, mut around) = (Vec::new(), Vec::new());
        for y in (y0 - 1)..=(y1 + 1) {
            for x in (x0 - 1)..=(x1 + 1) {
                let inside = (x0..=x1).contains(&x) && (y0..=y1).contains(&y);
                let c = Coord { x, y };
                if inside {
                    visible.push(c);
                } else {
                    around.push(c);
                }
            }
        }
        visible.sort_by_key(far);
        around.sort_by_key(far);
        Wanted { visible, around }
    }
}
