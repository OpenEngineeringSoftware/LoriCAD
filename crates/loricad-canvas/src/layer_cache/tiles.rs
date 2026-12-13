//! The kept picture as tiles (the only kept picture):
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
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::emath::TSTransform;
use egui::{Pos2, Rect, Vec2};
use loricad_core::{Bounds, EntityId, Point};

use super::{covered, Bitmap, LayerKey};
use crate::camera::Camera;

/// How long the picture before a zoom fades into the new one: a cut from
/// lines thinned or thickened by the zoom to lines as drawn is seen as flicker.
const FADE: Duration = Duration::from_millis(120);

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
    /// The objects it was painted from, sorted.
    pub ids: Arc<[EntityId]>,
    pub token: (u64, u64),
}

/// What the tiles of one camera show.
pub(crate) struct Generation {
    pub id: u64,
    pub camera: Camera,
    /// The canvas the camera is laid on, as it was when the generation began.
    pub rect: Rect,
    /// Where tile (0, 0) begins: the canvas's middle put on a whole pixel, so
    /// that every tile is on whole pixels even when the canvas is not.
    pub(super) origin: Pos2,
    pub scale: f32,
    pub key: LayerKey,
    pub(super) tiles: HashMap<Coord, Entry>,
    created: Instant,
}

impl Generation {
    /// Where tile `c` is, on `rect`, in points.
    pub fn rect_of(&self, c: Coord) -> Rect {
        let side = TILE_PX as f32 / self.scale;
        let min = self.origin + Vec2::new(c.x as f32, c.y as f32) * side;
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
    pub(super) fn fits(&self, key: &LayerKey, camera: &Camera, canvas: Rect) -> bool {
        let shift = self.shift(camera, canvas) * self.scale;
        self.key.same_but_drawing(key)
            && self.camera.zoom.to_bits() == camera.zoom.to_bits()
            && self.camera.twist.to_bits() == camera.twist.to_bits()
            && [shift.x, shift.y]
                .iter()
                .all(|v| (v - v.round()).abs() < WHOLE)
    }

    /// The box round the tiles, as drawn on `rect` when they were made.
    fn extent(&self) -> Option<Rect> {
        self.tiles
            .keys()
            .map(|c| self.rect_of(*c))
            .reduce(|a, b| a.union(b))
    }

    /// The world box of tile `c` widened by `reach` points: what objects must
    /// touch to be painted in it.
    fn world_area(&self, c: Coord, reach: f32) -> Bounds {
        let area = self.rect_of(c).expand(reach);
        let corners = [
            area.left_top(),
            area.right_top(),
            area.right_bottom(),
            area.left_bottom(),
        ]
        .map(|p| self.camera.screen_to_world(p, self.rect));
        let first = Bounds::from_points(corners[0], corners[0]);
        corners[1..].iter().fold(first, |b: Bounds, p: &Point| {
            let (lo, hi) = (b.min, b.max);
            Bounds::from_points(
                Point::new(lo.x.min(p.x), lo.y.min(p.y)),
                Point::new(hi.x.max(p.x), hi.y.max(p.y)),
            )
        })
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
    pub(super) current: Option<Generation>,
    /// The generation before, shown moved where the current one has no tile yet.
    pub(super) previous: Option<Generation>,
    /// Generations made ahead of a zoom (see `ahead.rs`).
    pub(super) ahead: Vec<Generation>,
    pub(super) next_id: u64,
    pub builds: u64,
    /// Tiles the threads could not make (they need the screen's fonts), made
    /// on the screen's thread instead; as old as the generation.
    pub screen_only: HashSet<Coord>,
    /// Whether the current generation has a tile for everything on screen
    /// (an old one, after an edit, counts): then it is worth showing moved.
    pub(super) covers_screen: bool,
    /// Frames drawn from the generation before, moved.
    pub moved: u64,
    /// When the new generation was all made and the old one began to fade out.
    pub(super) fade_from: Option<Instant>,
    /// How much of what is on screen is made, in percent, while it is not all.
    pub rebuilding: Option<u8>,
    /// The drawing the tiles were last judged against (see `keep_clean`).
    pub seen: Option<(u64, u64)>,
}

impl TileStore {
    pub fn current(&self) -> Option<&Generation> {
        self.current.as_ref()
    }

    pub fn previous(&self) -> Option<&Generation> {
        self.previous.as_ref()
    }

    /// Bytes of tiles kept.
    pub fn bytes(&self) -> usize {
        let of = |g: &Option<Generation>| g.as_ref().map_or(0, Generation::bytes);
        of(&self.current)
            + of(&self.previous)
            + self.ahead.iter().map(Generation::bytes).sum::<usize>()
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
        let Some(made) = self.take_ahead(key, camera, canvas, scale) else {
            let new = self.generation(key, camera, canvas, scale);
            self.begin(new);
            return;
        };
        // Made beforehand and whole: it is the picture, with no old one to
        // show moved and fade out.
        let whole = made
            .wanted(camera, canvas, canvas)
            .visible
            .iter()
            .all(|c| made.entry(*c).is_some_and(|e| e.token == key.token()));
        self.begin(made);
        if whole {
            self.previous = None;
        }
    }

    /// A generation with no tiles, for `camera` on `canvas`.
    pub(super) fn generation(
        &mut self,
        key: &LayerKey,
        camera: &Camera,
        canvas: Rect,
        scale: f32,
    ) -> Generation {
        self.next_id += 1;
        let origin = (canvas.center().to_vec2() * scale).round() / scale;
        Generation {
            id: self.next_id,
            camera: *camera,
            rect: canvas,
            origin: origin.to_pos2(),
            scale,
            key: key.clone(),
            tiles: HashMap::new(),
            created: Instant::now(),
        }
    }

    /// Make `new` the current generation, the one before becoming the previous
    /// if it had the whole screen.
    fn begin(&mut self, new: Generation) {
        self.fade_from = None;
        self.screen_only.clear();
        self.ahead.clear();
        if let Some(old) = self.current.replace(new) {
            // What is shown moved is the last generation that had the whole
            // screen: one zoomed on before its tiles were made would show
            // holes, and a burst of wheel notches makes several.
            if self.covers_screen && !old.tiles.is_empty() {
                self.previous = Some(old);
            }
        }
        self.covers_screen = false;
    }

    /// The tiles to have for `canvas` under `camera`: those it shows and a ring
    /// of one tile round them, so that a pan finds them made.
    pub fn wanted(&self, camera: &Camera, canvas: Rect, shown: Rect) -> Wanted {
        match self.current.as_ref() {
            Some(g) => g.wanted(camera, canvas, shown),
            None => Wanted {
                visible: Vec::new(),
                around: Vec::new(),
            },
        }
    }

    /// How long the current generation has been going.
    pub fn age(&self) -> Duration {
        self.current
            .as_ref()
            .map_or(Duration::MAX, |g| g.created.elapsed())
    }

    /// How much of the screen the previous generation covers once moved, 0 to
    /// 1; 0 if there is none.
    pub fn previous_coverage(&self, camera: &Camera, canvas: Rect) -> f32 {
        let Some(old) = &self.previous else {
            return 0.0;
        };
        let (Some(by), Some(extent)) = (moved(old, camera, canvas), old.extent()) else {
            return 0.0;
        };
        covered(by, extent, canvas)
    }

    /// After an edit that touched the objects `touched` (sorted) and left
    /// those that still exist in `boxes`: the tiles made for the drawing as
    /// `from` that were painted from none of the touched objects, and that no
    /// box reaches (within `reach` points), are as right for `to`.
    pub fn keep_clean(
        &mut self,
        (from, to): ((u64, u64), (u64, u64)),
        touched: &[EntityId],
        boxes: &[Bounds],
        reach: f32,
    ) {
        let Some(g) = self.current.as_mut() else {
            return;
        };
        let clean: Vec<Coord> = g
            .tiles
            .iter()
            .filter(|(c, e)| {
                e.token == from
                    && !touched.iter().any(|id| e.ids.binary_search(id).is_ok())
                    && !boxes
                        .iter()
                        .any(|b| b.intersects(&g.world_area(**c, reach)))
            })
            .map(|(c, _)| *c)
            .collect();
        for c in clean {
            if let Some(e) = g.tiles.get_mut(&c) {
                e.token = to;
            }
        }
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
        let found = self
            .current
            .iter_mut()
            .chain(self.ahead.iter_mut())
            .find(|g| g.id == generation);
        match found {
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
        self.covers_screen = visible.iter().all(|c| g.tiles.contains_key(c));
        let ready = visible
            .iter()
            .all(|c| g.tiles.get(c).is_some_and(|e| e.token == token));
        let faded = self.fade_from.is_none_or(|at| at.elapsed() >= FADE);
        if (ready && faded) || self.bytes() > limit {
            self.previous = None;
            self.fade_from = None;
        }
    }

    /// Begin fading the generation before out, if there is one and it has not
    /// begun; how far along it is (0 to 1) while it fades, else `None`.
    pub fn fade(&mut self) -> Option<f32> {
        self.previous.as_ref()?;
        let at = *self.fade_from.get_or_insert_with(Instant::now);
        let t = at.elapsed().as_secs_f32() / FADE.as_secs_f32();
        (t < 1.0).then_some(t)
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
