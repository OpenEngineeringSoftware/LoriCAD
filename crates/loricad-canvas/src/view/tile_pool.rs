//! Making tiles on threads of their own (`Render::Tiles`), so a pan or an edit
//! never waits for them. A worker has a `View` of its own, as the background
//! picture thread does (`builder.rs`): its hatch, text and block caches are
//! its own and need no locking, and it paints on an egui context of its own
//! (a context's shapes are taken by the frame that ends next) and loads the
//! picture it makes into the screen's context.
//!
//! What is asked for is the list of tiles the screen wants made now, nearest
//! the middle first; asking again replaces the tiles not yet started, so a
//! pan never leaves workers busy with tiles that are no longer on screen. A
//! tile that needs egui's fonts (a hatch's "not drawn" note) cannot be made
//! here and comes back to be made on the screen's thread.

use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{mpsc, Arc, Condvar, Mutex, PoisonError};

use egui::{Context, Painter, RawInput, Rect};
use loricad_core::{Document, EntityId, LayerId, LayoutId, PointStyle};

use super::layer_paint::Frame;
use super::tile_paint::Made;
use super::{hatch_paint, text_raster, CanvasStyle, View};
use crate::camera::Camera;
use crate::layer_cache::{Coord, Place, Tess};

/// A tile to make, with everything painting it reads.
pub(super) struct TileJob {
    pub place: Place,
    pub generation: u64,
    pub token: (u64, u64),
    pub coord: Coord,
    pub document: Arc<Document>,
    pub camera: Camera,
    /// The canvas the camera is laid on (the generation's).
    pub rect: Rect,
    pub tile: Rect,
    pub scale: f32,
    pub hidden: Option<EntityId>,
    pub hidden_cell: Option<(usize, usize)>,
    pub point_style: PointStyle,
    pub lineweights: bool,
    pub style: CanvasStyle,
    pub space: Option<LayoutId>,
    pub frozen: Vec<LayerId>,
    pub tess: Tess,
    /// Paint the highlight of these objects alone, not the lines.
    pub only: Option<Arc<BTreeSet<EntityId>>>,
}

/// A tile made: its picture (none when nothing is in it), or `Err` when it
/// needs the screen's fonts.
pub(super) struct TileDone {
    pub place: Place,
    pub generation: u64,
    pub token: (u64, u64),
    pub coord: Coord,
    pub image: Result<Made, ()>,
}

type Key = (Place, u64, (u64, u64), Coord);

fn key_of(job: &TileJob) -> Key {
    (job.place, job.generation, job.token, job.coord)
}

#[derive(Default)]
struct Queue {
    jobs: Vec<TileJob>,
    running: Vec<Key>,
    /// Made, but not taken by the screen yet: not to be asked for again.
    unclaimed: Vec<Key>,
    closed: bool,
}

type Shared = Arc<(Mutex<Queue>, Condvar)>;

/// The threads, and what has come back from them.
pub(super) struct TilePool {
    queue: Shared,
    done: mpsc::Receiver<TileDone>,
    alive: bool,
}

impl TilePool {
    /// Start the workers: one fewer than the cores, at most six.
    pub fn new(screen: &Context) -> Self {
        let queue: Shared = Arc::default();
        let (send, done) = mpsc::channel();
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        let mut alive = false;
        for n in 0..cores.saturating_sub(1).clamp(1, 6) {
            let (theirs, send, screen) = (Arc::clone(&queue), send.clone(), screen.clone());
            let started = std::thread::Builder::new()
                .name(format!("loricad-tile-{n}"))
                .spawn(move || work(&theirs, &send, &screen));
            alive |= started.is_ok();
        }
        Self { queue, done, alive }
    }

    pub fn alive(&self) -> bool {
        self.alive
    }

    /// Ask for exactly these tiles, in this order: those already started are
    /// left to finish and those waiting are replaced.
    pub fn ask(&self, jobs: Vec<TileJob>) {
        let (lock, wake) = &*self.queue;
        let mut queue = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let Queue {
            running, unclaimed, ..
        } = &*queue;
        let jobs: Vec<TileJob> = jobs
            .into_iter()
            .filter(|j| !running.contains(&key_of(j)) && !unclaimed.contains(&key_of(j)))
            .collect();
        queue.jobs = jobs;
        wake.notify_all();
    }

    /// Whether anything is waiting or being made.
    #[cfg(test)]
    pub fn busy(&self) -> bool {
        let queue = self.queue.0.lock().unwrap_or_else(PoisonError::into_inner);
        !queue.jobs.is_empty() || !queue.running.is_empty()
    }

    /// The tiles made since last asked.
    pub fn take(&self) -> Vec<TileDone> {
        let done: Vec<TileDone> = self.done.try_iter().collect();
        let mut queue = self.queue.0.lock().unwrap_or_else(PoisonError::into_inner);
        queue.unclaimed.retain(|k| {
            !done
                .iter()
                .any(|d| (d.place, d.generation, d.token, d.coord) == *k)
        });
        done
    }
}

impl Drop for TilePool {
    fn drop(&mut self) {
        let (lock, wake) = &*self.queue;
        let mut queue = lock.lock().unwrap_or_else(PoisonError::into_inner);
        queue.closed = true;
        queue.jobs.clear();
        wake.notify_all();
    }
}

fn work(queue: &Shared, send: &mpsc::Sender<TileDone>, screen: &Context) {
    text_raster::load_into(screen.clone());
    let scratch = Context::default();
    // A context has no fonts until it has run once.
    scratch
        .run_pass(RawInput::default(), |_| {})
        .drop_without_applying_deltas();
    let mut view = View::default();
    while let Some(job) = next(queue) {
        let key = key_of(&job);
        let made = catch_unwind(AssertUnwindSafe(|| {
            view.run_tile(&scratch, screen, &job.work(), false)
        }));
        let done = TileDone {
            place: job.place,
            generation: job.generation,
            token: job.token,
            coord: job.coord,
            image: made.unwrap_or(Err(())),
        };
        {
            let mut queue = queue.0.lock().unwrap_or_else(PoisonError::into_inner);
            queue.running.retain(|k| *k != key);
            queue.unclaimed.push(key);
        }
        if send.send(done).is_err() {
            return;
        }
        screen.request_repaint();
    }
}

/// The next job, waiting for one; `None` once the pool is gone.
fn next(queue: &Shared) -> Option<TileJob> {
    let (lock, wake) = &**queue;
    let mut queue = lock.lock().unwrap_or_else(PoisonError::into_inner);
    loop {
        if queue.closed {
            return None;
        }
        if !queue.jobs.is_empty() {
            let job = queue.jobs.remove(0);
            queue.running.push(key_of(&job));
            return Some(job);
        }
        queue = wake.wait(queue).unwrap_or_else(PoisonError::into_inner);
    }
}

/// What painting one tile reads, borrowed: from a job on a worker, from the
/// frame on the screen's thread.
pub(super) struct TileWork<'a> {
    pub place: Place,
    pub token: (u64, u64),
    pub document: &'a Document,
    pub camera: Camera,
    pub rect: Rect,
    pub tile: Rect,
    pub scale: f32,
    pub hidden: Option<EntityId>,
    pub hidden_cell: Option<(usize, usize)>,
    pub point_style: PointStyle,
    pub lineweights: bool,
    pub style: &'a CanvasStyle,
    pub space: Option<LayoutId>,
    pub frozen: &'a [LayerId],
    pub tess: &'a Tess,
    pub only: Option<&'a BTreeSet<EntityId>>,
}

impl TileJob {
    fn work(&self) -> TileWork<'_> {
        TileWork {
            place: self.place,
            token: self.token,
            document: &self.document,
            camera: self.camera,
            rect: self.rect,
            tile: self.tile,
            scale: self.scale,
            hidden: self.hidden,
            hidden_cell: self.hidden_cell,
            point_style: self.point_style,
            lineweights: self.lineweights,
            style: &self.style,
            space: self.space,
            frozen: &self.frozen,
            tess: &self.tess,
            only: self.only.as_deref(),
        }
    }
}

impl View {
    /// The tile `work` asks for, painted on `scratch` and loaded into `screen`;
    /// `Err` if it needed egui's fonts, which are the other context's (not
    /// when `on_screen`, painted on the screen's own context).
    pub(super) fn run_tile(
        &mut self,
        scratch: &Context,
        screen: &Context,
        work: &TileWork<'_>,
        on_screen: bool,
    ) -> Result<Made, ()> {
        self.camera = work.camera;
        self.hidden = work.hidden;
        self.hidden_cell = work.hidden_cell;
        self.point_style = work.point_style;
        self.lineweights = work.lineweights;
        self.document_token = Some(work.token);
        let painter = Painter::new(scratch.clone(), egui::LayerId::background(), work.rect);
        let frame = Frame {
            painter: &painter,
            rect: work.rect,
            canvas: work.rect,
            clip: work.rect,
            style: work.style,
            document: work.document,
            slot: work.place.slot,
            space: work.space,
            frozen: work.frozen,
            visible: work.camera.visible_world(work.rect),
            pass: 0,
            tess: work.tess,
        };
        hatch_paint::took_font();
        let name = "loricad_tile";
        let made = self.make_tile_bitmap(&frame, work.tile, work.scale, (screen, name), work.only);
        if hatch_paint::took_font() && !on_screen {
            return Err(());
        }
        Ok(made)
    }
}
