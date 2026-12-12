//! The kept picture as tiles (`Render::Tiles`, see `docs/render_redesign.md`):
//! the model tab's lines in square tiles of [`TILE_PX`] pixels, each made
//! alone (`view/tile_paint.rs`), so a pan makes only the tiles it uncovers, an
//! edit marks tiles to be made again while the old ones still show, and the
//! tiles nearest the middle of the screen come first.
//!
//! The tiles belong to a generation: the camera, canvas and colours they were
//! made for. Their grid is laid on the screen as it was when the generation
//! began, so a pan of whole pixels only moves where the tiles are drawn, and a
//! tile made is a tile that stays right. A zoom, a turn, a new colour or a
//! canvas that moved starts a new generation; the old one is kept, drawn
//! moved, until the new tiles are made.

use std::collections::{HashMap, HashSet};

use egui::emath::TSTransform;
use egui::{Pos2, Rect, Vec2};

use super::{Bitmap, LayerKey};
use crate::camera::Camera;

/// Side of a tile, in pixels.
pub(crate) const TILE_PX: i32 = 256;

/// A pixel of a pan is whole when it is within this of a whole number.
const WHOLE: f32 = 1e-3;

/// Where a tile is on the grid of its generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Coord {
    pub x: i32,
    pub y: i32,
}

/// A tile made: its picture, or none when nothing is drawn in it, and the
/// state of the drawing it was made from.
pub(crate) struct Entry {
    pub image: Option<Bitmap>,
    pub token: (u64, u64),
}

/// What the tiles of one camera show.
pub(crate) struct Generation {
    pub id: u64,
    pub camera: Camera,
    /// The canvas the grid is laid on: its middle is on a whole pixel.
    pub rect: Rect,
    pub scale: f32,
    pub key: LayerKey,
    tiles: HashMap<Coord, Entry>,
}

impl Generation {
    /// Where tile `c` is, on `rect`, in points.
    pub fn rect_of(&self, c: Coord) -> Rect {
        let side = TILE_PX as f32 / self.scale;
        let min = self.rect.center() + Vec2::new(c.x as f32, c.y as f32) * side;
        Rect::from_min_size(min, Vec2::splat(side))
    }

    pub fn entry(&self, c: Coord) -> Option<&Entry> {
        self.tiles.get(&c)
    }

    /// The tiles made, with where each is (see [`rect_of`](Self::rect_of)).
    pub fn entries(&self) -> impl Iterator<Item = (Coord, &Entry)> {
        self.tiles.iter().map(|(c, e)| (*c, e))
    }

    /// How far a pan has moved the tiles of this generation on the screen of
    /// `canvas` under `camera`, in points.
    pub fn shift(&self, camera: &Camera, canvas: Rect) -> Vec2 {
        camera.world_to_screen(self.camera.center, canvas) - self.rect.center()
    }

    /// Whether `camera` on `canvas` shows what this generation's tiles show,
    /// at a pan of whole pixels from them.
    fn fits(&self, key: &LayerKey, camera: &Camera, canvas: Rect) -> bool {
        let shift = self.shift(camera, canvas) * self.scale;
        self.key.same_but_drawing(key)
            && self.camera.zoom.to_bits() == camera.zoom.to_bits()
            && self.camera.twist.to_bits() == camera.twist.to_bits()
            && [shift.x, shift.y]
                .iter()
                .all(|v| (v - v.round()).abs() < WHOLE)
    }

    fn bytes(&self) -> usize {
        self.tiles
            .values()
            .filter_map(|e| e.image.as_ref())
            .map(Bitmap::bytes)
            .sum()
    }
}

/// The tiles wanted for a frame, the ones on screen first, each group nearest
/// the middle first.
pub(crate) struct Wanted {
    pub visible: Vec<Coord>,
    pub around: Vec<Coord>,
}

/// The kept tiles of one place the drawing is painted.
#[derive(Default)]
pub(crate) struct TileStore {
    current: Option<Generation>,
    /// The generation before, shown moved where the current one has no tile yet.
    previous: Option<Generation>,
    next_id: u64,
    pub builds: u64,
    /// Tiles the threads could not make (they need the screen's fonts), made
    /// on the screen's thread instead; as old as the generation.
    pub screen_only: HashSet<Coord>,
}

impl TileStore {
    pub fn clear(&mut self) {
        self.current = None;
        self.previous = None;
    }

    pub fn current(&self) -> Option<&Generation> {
        self.current.as_ref()
    }

    pub fn previous(&self) -> Option<&Generation> {
        self.previous.as_ref()
    }

    /// Bytes of tiles kept.
    pub fn bytes(&self) -> usize {
        let of = |g: &Option<Generation>| g.as_ref().map_or(0, Generation::bytes);
        of(&self.current) + of(&self.previous)
    }

    /// Make sure there is a generation for this frame: the current one if it
    /// fits, else a new one (the current one becoming the previous).
    pub fn sync(&mut self, key: &LayerKey, camera: &Camera, canvas: Rect, scale: f32) {
        if self
            .current
            .as_ref()
            .is_some_and(|g| g.scale == scale && g.fits(key, camera, canvas))
        {
            return;
        }
        self.next_id += 1;
        self.screen_only.clear();
        let middle = (canvas.center().to_vec2() * scale).round() / scale;
        let new = Generation {
            id: self.next_id,
            camera: *camera,
            rect: Rect::from_center_size(middle.to_pos2(), canvas.size()),
            scale,
            key: key.clone(),
            tiles: HashMap::new(),
        };
        if let Some(old) = self.current.replace(new) {
            // A generation with nothing in it is not worth showing.
            self.previous = (!old.tiles.is_empty()).then_some(old);
        }
    }

    /// The tiles to have for `canvas` under `camera`: those it shows and a ring
    /// of one tile round them, so that a pan finds them made.
    pub fn wanted(&self, camera: &Camera, canvas: Rect) -> Wanted {
        let Some(g) = &self.current else {
            return Wanted {
                visible: Vec::new(),
                around: Vec::new(),
            };
        };
        let shift = g.shift(camera, canvas);
        // The canvas on the grid, in pixels from the grid's middle.
        let on_grid = canvas.translate(-shift);
        let px = |p: Pos2| (p - g.rect.center()) * g.scale;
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

    /// Whether tile `c` is to be made (again) for the drawing as `token`.
    pub fn needs(&self, c: Coord, token: (u64, u64)) -> bool {
        self.current
            .as_ref()
            .is_some_and(|g| g.tiles.get(&c).is_none_or(|e| e.token != token))
    }

    /// Keep a tile made for generation `generation`, if it is still the one;
    /// false when it is not (the tile is let go).
    pub fn install(&mut self, generation: u64, c: Coord, entry: Entry) -> bool {
        match self.current.as_mut().filter(|g| g.id == generation) {
            Some(g) => {
                self.builds += 1;
                g.tiles.insert(c, entry);
                true
            }
            None => false,
        }
    }

    /// Let go of tiles outside `keep`, and of the previous generation once
    /// every tile of `visible` is made for `token`.
    pub fn trim(&mut self, keep: &[Coord], visible: &[Coord], token: (u64, u64), limit: usize) {
        let Some(g) = self.current.as_mut() else {
            return;
        };
        g.tiles.retain(|c, _| keep.contains(c));
        let ready = visible
            .iter()
            .all(|c| g.tiles.get(c).is_some_and(|e| e.token == token));
        if ready || self.bytes() > limit {
            self.previous = None;
        }
    }

    #[cfg(test)]
    pub fn tile_count(&self) -> usize {
        self.current.as_ref().map_or(0, |g| g.tiles.len())
    }
}

/// Where the tiles of `from` land on `canvas` under `camera`, when it is not
/// the generation now: none if the two are turned differently.
pub(crate) fn moved(from: &Generation, camera: &Camera, canvas: Rect) -> Option<TSTransform> {
    if from.camera.twist.to_bits() != camera.twist.to_bits() {
        return None;
    }
    let scale = (camera.zoom / from.camera.zoom) as f32;
    let was = from.camera.world_to_screen(from.camera.center, from.rect);
    let now = camera.world_to_screen(from.camera.center, canvas);
    Some(TSTransform::new(
        now.to_vec2() - was.to_vec2() * scale,
        scale,
    ))
}

#[cfg(test)]
mod tests {
    use loricad_core::Point;

    use super::super::key::{Inputs, LayerKey};
    use super::*;

    fn key(token: (u64, u64), canvas: Rect, camera: &Camera) -> LayerKey {
        LayerKey::new(Inputs {
            token,
            space: None,
            frozen: &[],
            camera,
            canvas,
            clip: canvas,
            line: egui::Color32::WHITE,
            point_style: loricad_core::PointStyle::default(),
            lineweights: false,
            hidden: None,
            hidden_cell: None,
            pixels_per_point: 1.0,
            tessellation: egui::epaint::TessellationOptions::default(),
        })
    }

    fn canvas() -> Rect {
        Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(800.0, 600.0))
    }

    fn camera() -> Camera {
        Camera {
            center: Point::new(100.0, 50.0),
            zoom: 2.0,
            twist: 0.0,
        }
    }

    fn entry(token: (u64, u64)) -> Entry {
        Entry { image: None, token }
    }

    #[test]
    fn a_pan_of_whole_pixels_keeps_the_generation_and_moves_the_wanted_tiles() {
        let (canvas, mut cam) = (canvas(), camera());
        let mut store = TileStore::default();
        store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
        let id = store.current().expect("a generation").id;
        let before = store.wanted(&cam, canvas);
        // Dragging 300 pixels right moves the drawing 300 px right, so the
        // camera's centre goes 150 units left.
        cam.center.x -= 150.0;
        store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
        assert_eq!(store.current().expect("a generation").id, id);
        let after = store.wanted(&cam, canvas);
        assert_ne!(before.visible, after.visible);
        // Tiles the two have in common are the same tiles.
        let common = before
            .visible
            .iter()
            .filter(|c| after.visible.contains(c))
            .count();
        assert!(common > 0 && common < before.visible.len());
    }

    #[test]
    fn a_pan_between_pixels_zoom_and_a_new_canvas_start_a_generation() {
        let (canvas, cam) = (canvas(), camera());
        let mut store = TileStore::default();
        store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
        let first = store.current().expect("a generation").id;
        store.install(first, Coord { x: 0, y: 0 }, entry((1, 0)));
        let mut by_a_half = cam;
        by_a_half.center.x += 0.25; // a quarter pixel at zoom 2
        store.sync(&key((1, 0), canvas, &by_a_half), &by_a_half, canvas, 1.0);
        let second = store.current().expect("a generation").id;
        assert_ne!(second, first);
        assert!(store.previous().is_some(), "the old tiles stay to be shown");
        let mut zoomed = cam;
        zoomed.zoom = 3.0;
        store.sync(&key((1, 0), canvas, &zoomed), &zoomed, canvas, 1.0);
        assert_ne!(store.current().expect("a generation").id, second);
        let moved_canvas = canvas.translate(Vec2::new(10.0, 0.0));
        let id = store.current().expect("a generation").id;
        store.sync(
            &key((1, 0), moved_canvas, &zoomed),
            &zoomed,
            moved_canvas,
            1.0,
        );
        assert_ne!(store.current().expect("a generation").id, id);
    }

    #[test]
    fn an_edit_keeps_the_tiles_and_asks_for_them_again() {
        let (canvas, cam) = (canvas(), camera());
        let mut store = TileStore::default();
        store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
        let id = store.current().expect("a generation").id;
        let c = Coord { x: 0, y: 0 };
        store.install(id, c, entry((1, 0)));
        assert!(!store.needs(c, (1, 0)));
        // The next revision of the drawing: the same generation.
        store.sync(&key((1, 1), canvas, &cam), &cam, canvas, 1.0);
        assert_eq!(store.current().expect("a generation").id, id);
        assert!(store.needs(c, (1, 1)), "made again");
        assert!(store.current().expect("a generation").entry(c).is_some());
    }

    #[test]
    fn the_tiles_wanted_cover_the_canvas_nearest_the_middle_first() {
        let (canvas, cam) = (canvas(), camera());
        let mut store = TileStore::default();
        store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
        let wanted = store.wanted(&cam, canvas);
        // 800 x 600 at 256 px: the grid is laid with the canvas's middle at a
        // tile corner, so it takes 4 x 4 tiles to cover it.
        assert_eq!(wanted.visible.len(), 16);
        assert_eq!(wanted.around.len(), 36 - 16);
        let g = store.current().expect("a generation");
        let shown: f32 = wanted.visible.iter().map(|c| g.rect_of(*c).area()).sum();
        assert!(shown >= canvas.area());
        // The first is one of the four round the middle.
        let first = wanted.visible[0];
        assert!(first.x.abs() <= 1 && first.y.abs() <= 1, "{first:?}");
    }

    #[test]
    fn tiles_far_from_the_screen_are_let_go_and_the_old_generation_with_them() {
        let (canvas, cam) = (canvas(), camera());
        let mut store = TileStore::default();
        store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
        let old = store.current().expect("a generation").id;
        store.install(old, Coord { x: 0, y: 0 }, entry((1, 0)));
        let mut zoomed = cam;
        zoomed.zoom = 4.0;
        store.sync(&key((1, 0), canvas, &zoomed), &zoomed, canvas, 1.0);
        let id = store.current().expect("a generation").id;
        let wanted = store.wanted(&zoomed, canvas);
        for c in &wanted.visible {
            store.install(id, *c, entry((1, 0)));
        }
        store.install(id, Coord { x: 90, y: 90 }, entry((1, 0)));
        let keep: Vec<Coord> = wanted
            .visible
            .iter()
            .chain(&wanted.around)
            .copied()
            .collect();
        store.trim(&keep, &wanted.visible, (1, 0), usize::MAX);
        assert_eq!(store.tile_count(), wanted.visible.len());
        assert!(store.previous().is_none(), "every visible tile is made");
    }

    #[test]
    fn a_tile_made_for_another_generation_is_let_go() {
        let (canvas, cam) = (canvas(), camera());
        let mut store = TileStore::default();
        store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
        let old = store.current().expect("a generation").id;
        let mut zoomed = cam;
        zoomed.zoom = 4.0;
        store.sync(&key((1, 0), canvas, &zoomed), &zoomed, canvas, 1.0);
        assert!(!store.install(old, Coord { x: 0, y: 0 }, entry((1, 0))));
    }
}
