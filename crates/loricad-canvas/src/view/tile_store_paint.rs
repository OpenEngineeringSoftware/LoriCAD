//! Painting the model tab's lines from tiles: see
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
use super::tile_paint::Made;
use super::tile_pool::{TileJob, TilePool, TileWork};
use super::{CanvasStyle, View};
use crate::layer_cache::tiles::{moved, Generation};
use crate::layer_cache::{
    selection_hash, Coord, Entry, LayerKey, Place, Slot, Tess, TileStore, TileStores, KEEP_FROM,
};

/// How long a frame may spend making tiles itself, when no thread does.
const SLICE: Duration = Duration::from_millis(8);
/// The old tiles, moved, must cover this part of the screen for the new ones to
/// wait out the settle delay; with less, the holes would show for that long.
const MIN_COVERED: f32 = 0.5;

/// Whether the old picture alone is shown: some tile of the new one is not
/// made yet and the old one still covers the whole screen.
fn holds_back(waiting: usize, coverage: f32) -> bool {
    waiting > 0 && coverage >= 0.999
}

impl View {
    /// The lines of a space from tiles, with the highlights over them: a large
    /// selection's from tiles of their own (made as the lines' are, and made
    /// again only where an edit touched the selected objects), a small one's,
    /// and the hovered object's, drawn live.
    pub(super) fn paint_space_tiles(
        &self,
        slot: Slot,
        args: (&Painter, Rect, &CanvasStyle, &Document),
        (space, frozen): (Option<LayoutId>, &[LayerId]),
        (selection, hover): (&BTreeSet<EntityId>, Option<EntityId>),
        key: &LayerKey,
    ) {
        let flags = (space, frozen);
        self.paint_tiles(Place::lines(slot), None, args, flags, key);
        let which = if selection.len() >= KEEP_FROM {
            let hash = selection_hash(selection);
            let only = self.selection_for_tiles(hash, selection);
            let place = Place {
                slot,
                selected: Some(hash),
            };
            let key = key.with_line(args.2.selected);
            self.paint_tiles(place, Some(only), args, flags, &key);
            Highlights::Hovered
        } else {
            self.tile_stores.borrow_mut().forget_selected(slot);
            Highlights::All
        };
        self.paint_highlights(args, space, frozen, selection, hover, which);
    }

    /// `selection` shared, kept while it is the same (by its hash), so that
    /// tile jobs hold it without copying it each frame.
    fn selection_for_tiles(
        &self,
        hash: u64,
        selection: &BTreeSet<EntityId>,
    ) -> Arc<BTreeSet<EntityId>> {
        let mut kept = self.selected_set.borrow_mut();
        match kept.as_ref() {
            Some((h, set)) if *h == hash => Arc::clone(set),
            _ => {
                let set = Arc::new(selection.clone());
                *kept = Some((hash, Arc::clone(&set)));
                set
            }
        }
    }

    /// The tiles of one place, made as wanted and drawn.
    fn paint_tiles(
        &self,
        place: Place,
        only: Option<Arc<BTreeSet<EntityId>>>,
        (painter, rect, style, document): (&Painter, Rect, &CanvasStyle, &Document),
        (space, frozen): (Option<LayoutId>, &[LayerId]),
        key: &LayerKey,
    ) {
        let ctx = painter.ctx();
        let scale = ctx.pixels_per_point();
        let token = key.token();
        let mut stores = self.tile_stores.borrow_mut();
        self.take_tiles(&mut stores);
        let store = stores.get(place, ctx.cumulative_pass_nr());
        store.sync(key, &self.camera, rect, scale);
        self.judge_edits(store, token, document, scale);
        // Only what the painter shows: a viewport shows part of the canvas.
        let shown = rect.intersect(painter.clip_rect());
        let wanted = store.wanted(&self.camera, rect, shown);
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
                only: only.as_deref(),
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
                            place,
                            only: only.clone(),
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
        if self.draw_tiles(painter, rect, store, &wanted.visible) {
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
    fn take_tiles(&self, stores: &mut TileStores) {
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
                    if let Some(store) = stores.store_mut(d.place) {
                        store.install(d.generation, d.coord, entry);
                    }
                }
                Err(()) => {
                    if let Some(store) = stores.store_mut(d.place) {
                        store.screen_only.insert(d.coord);
                    }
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
        store: &mut TileStore,
        visible: &[Coord],
    ) -> bool {
        let fade = if store
            .current()
            .is_some_and(|n| visible.iter().all(|c| n.entry(*c).is_some()))
        {
            store.fade()
        } else {
            None
        };
        if fade.is_some() {
            painter.ctx().request_repaint();
        }
        let Some(now) = store.current() else {
            return false;
        };
        let mut from_before = false;
        let by = now.shift(&self.camera, rect);
        // A picture that is part new and part old flickers as each new tile
        // lands: while the old one covers the whole screen, show it alone and
        // swap to the new one in a single frame, when every tile is there.
        let waiting = visible.iter().filter(|c| now.entry(**c).is_none()).count();
        let hold = holds_back(waiting, store.previous_coverage(&self.camera, rect));
        for &c in visible {
            let place = now.rect_of(c).translate(by);
            let clipped = painter.with_clip_rect(place.intersect(painter.clip_rect()));
            if hold {
                from_before |= self.draw_previous(&clipped, rect, store.previous(), 1.0);
                continue;
            }
            match now.entry(c) {
                Some(entry) => {
                    let opacity = fade.unwrap_or(1.0);
                    if fade.is_some() {
                        from_before |=
                            self.draw_previous(&clipped, rect, store.previous(), 1.0 - opacity);
                    }
                    if let Some(image) = &entry.image {
                        image.draw(&clipped, Some(TSTransform::from_translation(by)), opacity);
                    }
                }
                None => from_before |= self.draw_previous(&clipped, rect, store.previous(), 1.0),
            }
        }
        from_before
    }

    fn draw_previous(
        &self,
        painter: &Painter,
        rect: Rect,
        previous: Option<&Generation>,
        opacity: f32,
    ) -> bool {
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
                image.draw(painter, Some(by), opacity);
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

    /// How many places (the model tab, viewports, sheets) have tiles.
    #[cfg(test)]
    pub(crate) fn tile_slots(&self) -> usize {
        self.tile_stores.borrow().slots()
    }

    /// Forget the tiles (REGEN, a change of setting).
    pub(super) fn clear_tiles(&self) {
        self.tile_stores.borrow_mut().clear();
    }
}

#[cfg(test)]
mod hold_tests {
    use super::holds_back;

    #[test]
    fn the_old_picture_is_shown_alone_until_every_new_tile_is_made() {
        assert!(holds_back(3, 1.0), "some new tiles are missing");
        assert!(!holds_back(0, 1.0), "all there: swap");
        assert!(!holds_back(3, 0.6), "the old picture would leave holes");
    }
}
