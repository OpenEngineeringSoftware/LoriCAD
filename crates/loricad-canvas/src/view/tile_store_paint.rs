//! Painting the model tab's lines from tiles (`Render::Tiles`): see
//! `layer_cache/tiles.rs` for what is kept and `tile_pool.rs` for the threads
//! that make it. A frame takes in the tiles that came back, asks for those the
//! screen wants and has not got (or has from before an edit), draws what there
//! is, and puts the highlights of the selection over it.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::emath::TSTransform;
use egui::{Context, Painter, Rect};
use loricad_core::{Document, EntityId, LayerId, LayoutId};

use super::entity_paint::Highlights;
use super::tile_paint::{Made, OVERSCAN_PX};
use super::tile_pool::{TileJob, TilePool, TileWork};
use super::{CanvasStyle, View};
use crate::layer_cache::tiles::{moved, Generation};
use crate::layer_cache::{Coord, Entry, LayerKey, Tess, TileStore};

/// How long a frame may spend making tiles itself, when no thread does.
const SLICE: Duration = Duration::from_millis(8);
/// The old tiles, moved, must cover this part of the screen for the new ones to
/// wait out the settle delay; with less, the holes would show for that long.
const MIN_COVERED: f32 = 0.5;

impl View {
    /// The lines of the model tab from tiles, with the highlights over them.
    pub(super) fn paint_space_tiles(
        &self,
        (painter, rect, style, document): (&Painter, Rect, &CanvasStyle, &Document),
        (space, frozen): (Option<LayoutId>, &[LayerId]),
        (selection, hover): (&BTreeSet<EntityId>, Option<EntityId>),
        key: &LayerKey,
    ) {
        let ctx = painter.ctx();
        let scale = ctx.pixels_per_point();
        let token = key.token();
        let mut store = self.tile_store.borrow_mut();
        store.sync(key, &self.camera, rect, scale);
        self.judge_edits(&mut store, token, document, scale);
        self.take_tiles(&mut store);
        let wanted = store.wanted(&self.camera, rect);
        let missing: Vec<Coord> = wanted
            .visible
            .iter()
            .chain(&wanted.around)
            .copied()
            .filter(|c| store.needs(*c, token))
            .collect();
        // A zoom, a turn or a new colour waits for the view to stand still, as
        // the picture of the image path does, so that a burst of wheel notches
        // makes tiles once; the old tiles, moved, show meanwhile.
        let settle = Duration::from_millis(self.cache_config.settle_ms.into());
        let age = store.age();
        let waiting = age < settle && store.previous_coverage(&self.camera, rect) >= MIN_COVERED;
        if waiting {
            ctx.request_repaint_after(settle - age);
        }
        let on_screen = wanted.visible.len();
        let pending = wanted.visible.iter().filter(|c| store.needs(**c, token));
        let pending = pending.count();
        store.rebuilding = (pending > 0).then(|| (100 - pending * 100 / on_screen.max(1)) as u8);
        if let (Some(generation), false, false) = (store.current(), missing.is_empty(), waiting) {
            let tess = Tess::of(ctx);
            let work = |c: Coord| TileWork {
                token,
                document,
                camera: generation.camera,
                rect: generation.rect,
                tile: generation.rect_of(c),
                scale,
                hidden: self.hidden,
                hidden_cell: self.hidden_cell,
                point_style: self.point_style,
                lineweights: self.lineweights,
                style,
                space,
                frozen,
                tess: &tess,
            };
            let shared = self.shared_for_tiles(ctx, document);
            let (mut jobs, mut here) = (Vec::new(), Vec::new());
            for &c in &missing {
                match &shared {
                    Some(shared) if !store.screen_only.contains(&c) => {
                        let w = work(c);
                        jobs.push(TileJob {
                            generation: generation.id,
                            token,
                            coord: c,
                            document: shared.clone(),
                            camera: w.camera,
                            rect: w.rect,
                            tile: w.tile,
                            scale,
                            hidden: w.hidden,
                            hidden_cell: w.hidden_cell,
                            point_style: w.point_style,
                            lineweights: w.lineweights,
                            style: style.clone(),
                            space,
                            frozen: frozen.to_vec(),
                            tess: tess.clone(),
                        });
                    }
                    _ => here.push(c),
                }
            }
            if shared.is_some() {
                if let Some(pool) = self.tile_pool.borrow().as_ref() {
                    pool.ask(jobs);
                }
            }
            let id = generation.id;
            let made = self.make_here(ctx, &here, &work);
            let more = made.len() < here.len();
            for (coord, image) in made {
                let Made { image, ids } = image;
                store.install(id, coord, Entry { image, ids, token });
            }
            if more {
                ctx.request_repaint();
            }
        }
        if self.draw_tiles(painter, rect, &store, &wanted.visible) {
            store.moved += 1;
        }
        let keep: Vec<Coord> = wanted
            .visible
            .iter()
            .chain(&wanted.around)
            .copied()
            .collect();
        store.trim(
            &keep,
            &wanted.visible,
            token,
            self.cache_config.memory_limit,
        );
        drop(store);
        let args = (painter, rect, style, document);
        self.paint_highlights(args, space, frozen, selection, hover, Highlights::All);
    }

    /// The drawing is `token` now: tiles that were right for the drawing as it
    /// was stay right if what the edits since touched is not in them (see
    /// `set_edits`); with no word of the edits, or an edit of more than
    /// objects, every tile is made again.
    fn judge_edits(
        &self,
        store: &mut TileStore,
        token: (u64, u64),
        document: &Document,
        scale: f32,
    ) {
        let told = self.edits.borrow_mut().take();
        let Some(seen) = store.seen.replace(token) else {
            return;
        };
        if seen == token {
            return;
        }
        let Some((at, dirty)) = told else {
            return;
        };
        if at != token || seen.0 != token.0 || dirty.all {
            return;
        }
        let boxes: Vec<_> = dirty
            .ids()
            .iter()
            .filter_map(|id| document.object(*id))
            .map(|o| o.bounds())
            .collect();
        store.keep_clean((seen, token), dirty.ids(), &boxes, OVERSCAN_PX / scale);
    }

    /// The drawing, shared, when tiles can be made on threads: the app has
    /// shared it, it is the one being painted, and the threads started.
    fn shared_for_tiles(&self, ctx: &Context, document: &Document) -> Option<Arc<Document>> {
        let shared = self
            .shared_document
            .upgrade()
            .filter(|d| std::ptr::eq(&**d, document))?;
        let mut pool = self.tile_pool.borrow_mut();
        let pool = pool.get_or_insert_with(|| TilePool::new(ctx));
        pool.alive().then_some(shared)
    }

    /// Keep the tiles the threads made; one that needs the screen's fonts is
    /// made here from now on.
    fn take_tiles(&self, store: &mut TileStore) {
        let done = self
            .tile_pool
            .borrow()
            .as_ref()
            .map(TilePool::take)
            .unwrap_or_default();
        for d in done {
            match d.image {
                Ok(Made { image, ids }) => {
                    let entry = Entry {
                        image,
                        ids,
                        token: d.token,
                    };
                    store.install(d.generation, d.coord, entry);
                }
                Err(()) => {
                    store.screen_only.insert(d.coord);
                }
            }
        }
    }

    /// Make some of `coords` on this thread, the nearest first, until the
    /// frame's slice is spent (at least one).
    fn make_here<'a>(
        &self,
        ctx: &Context,
        coords: &[Coord],
        work: &dyn Fn(Coord) -> TileWork<'a>,
    ) -> Vec<(Coord, Made)> {
        let started = Instant::now();
        let mut out = Vec::new();
        let mut worker = self.tile_worker.borrow_mut();
        let worker = worker.get_or_insert_with(Box::default);
        for &c in coords {
            if !out.is_empty() && started.elapsed() >= SLICE {
                break;
            }
            let made = worker.run_tile(ctx, ctx, &work(c), true);
            let empty = || Made {
                image: None,
                ids: Arc::from([]),
            };
            out.push((c, made.unwrap_or_else(|()| empty())));
        }
        out
    }

    /// Draw the tiles of the screen; where one is not made yet, the generation
    /// before, moved.
    /// True if any came from the generation before.
    fn draw_tiles(
        &self,
        painter: &Painter,
        rect: Rect,
        store: &TileStore,
        visible: &[Coord],
    ) -> bool {
        let Some(now) = store.current() else {
            return false;
        };
        let mut from_before = false;
        let by = now.shift(&self.camera, rect);
        for &c in visible {
            let place = now.rect_of(c).translate(by);
            let clipped = painter.with_clip_rect(place.intersect(painter.clip_rect()));
            match now.entry(c) {
                Some(entry) => {
                    if let Some(image) = &entry.image {
                        image.draw(&clipped, Some(TSTransform::from_translation(by)));
                    }
                }
                None => from_before |= self.draw_previous(&clipped, rect, store.previous()),
            }
        }
        from_before
    }

    fn draw_previous(&self, painter: &Painter, rect: Rect, previous: Option<&Generation>) -> bool {
        let Some(old) = previous else {
            return false;
        };
        let Some(by) = moved(old, &self.camera, rect) else {
            return false;
        };
        let mut drew = false;
        // Only the old tiles that reach the region being filled.
        let region = painter.clip_rect();
        for (c, entry) in old.entries() {
            let place = old.rect_of(c);
            let there = Rect::from_min_max(by * place.min, by * place.max);
            if let (true, Some(image)) = (there.intersects(region), &entry.image) {
                image.draw(painter, Some(by));
                drew = true;
            }
        }
        drew
    }

    /// Whether threads are making tiles (tests wait for them).
    #[cfg(test)]
    pub(crate) fn tiles_busy(&self) -> bool {
        self.tile_pool.borrow().as_ref().is_some_and(TilePool::busy)
    }

    /// Forget the tiles (REGEN, a change of setting).
    pub(super) fn clear_tiles(&self) {
        self.tile_store.borrow_mut().clear();
    }
}
