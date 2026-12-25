//! The textures of placed raster pictures: which definition has which, read
//! by a worker thread (never on the UI thread), kept within a memory budget,
//! and read again when the file changes.
//!
//! A picture is read and shrunk to the side `IMAGEQUALITY` allows on the
//! worker, so the UI thread only uploads it (one a frame). A definition is
//! wanted while an image names it and the user has not unloaded it. When the
//! textures pass the budget, those not drawn in the last frames go, oldest
//! first, and come back only when drawn again.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;
use loricad_canvas::{ImageKey, ImageSlot, ImageSlots};
use loricad_core::{Document, RasterImageDef, RasterImageDefId};

use crate::state::Doc;

mod memory;
mod sizing;
mod worker;
use sizing::side_for;
use worker::{stamp_of, start, Job, Key, Link, Stamp};

/// Texture memory the pictures may use together. One picture never takes
/// more than half of it.
pub const TEXTURE_BUDGET: usize = 512 * 1024 * 1024;

/// How often a file's size and date are looked at, to read it again when it
/// changed.
const CHECK_EVERY: Duration = Duration::from_secs(2);

/// Pictures uploaded in one frame: an upload is a pause, so they are spread.
const UPLOADS_PER_FRAME: usize = 1;

/// Frames a texture may go undrawn before it can be let go.
const IDLE_FRAMES: u64 = 2;

enum State {
    Loading,
    Ready {
        texture: egui::TextureHandle,
        bytes: usize,
    },
    Failed(String),
}

struct Entry {
    path: PathBuf,
    side: u32,
    stamp: Option<Stamp>,
    checked: Instant,
    /// The job whose answer is wanted; an older one is dropped.
    generation: u64,
    state: State,
    last_used: u64,
}

/// The pictures of a drawing that images name, as of one drawing state.
struct Needs {
    token: (u64, u64),
    keys: Vec<ImageKey>,
    /// The clean-up steps of each picture that has any.
    ops: HashMap<ImageKey, Arc<Vec<loricad_core::PixelOp>>>,
}

#[derive(Default)]
pub struct RasterCache {
    link: Option<Link>,
    entries: HashMap<Key, Entry>,
    /// Let go for want of room: asked for again only once drawn.
    evicted: HashSet<Key>,
    needs: HashMap<u64, Needs>,
    frame: u64,
    generation: u64,
    bytes: usize,
}

impl RasterCache {
    /// What each definition a drawing's images name has this frame, asking
    /// the worker for what is missing or changed.
    pub fn slots(
        &mut self,
        ctx: &egui::Context,
        uid: u64,
        token: (u64, u64),
        document: &Document,
        host_dir: Option<&Path>,
    ) -> ImageSlots {
        self.frame += 1;
        if document.raster_defs().is_empty() {
            self.forget(uid);
            return ImageSlots::default();
        }
        self.receive(ctx);
        let side = side_for(ctx, document.raster_settings().quality);
        let now = Instant::now();
        let wanted = self.wanted(uid, token, document);
        let wanted_set: HashSet<ImageKey> = wanted.iter().copied().collect();
        let mut slots = HashMap::new();
        for key in wanted {
            let Some(def) = document.raster_def(key.def) else {
                continue;
            };
            self.ensure(ctx, (uid, key), def, host_dir, side, now);
            if let Some(slot) = self.entries.get(&(uid, key)).map(slot_of) {
                slots.insert(key, slot);
            }
        }
        self.retire(uid, &wanted_set);
        self.evict();
        Arc::new(slots)
    }

    /// Give the open drawing's view its pictures for this frame, and let go
    /// of what closed drawings held.
    pub fn feed(&mut self, ctx: &egui::Context, docs: &mut [Doc], active: usize) {
        let open: HashSet<u64> = docs.iter().map(|d| d.uid).collect();
        self.keep_only(&open);
        let Some(doc) = docs.get_mut(active) else {
            return;
        };
        let host = doc.path.as_deref().and_then(Path::parent);
        let token = doc.session.draw_token();
        let slots = self.slots(ctx, doc.uid, token, doc.session.document(), host);
        doc.view.set_images(slots);
    }

    /// Note which definitions were drawn, so what is in use is kept and a
    /// let-go picture that comes back on screen is read again.
    pub fn mark_used(&mut self, uid: u64, used: HashSet<ImageKey>) {
        for id in used {
            let key = (uid, id);
            if let Some(entry) = self.entries.get_mut(&key) {
                entry.last_used = self.frame;
            }
            self.evicted.remove(&key);
        }
    }

    /// Read a definition's picture again: every texture made of it goes,
    /// and the next frame asks for them anew.
    pub fn reload(&mut self, uid: u64, id: RasterImageDefId) {
        let gone: Vec<Key> = self
            .entries
            .keys()
            .filter(|(u, k)| *u == uid && k.def == id)
            .copied()
            .collect();
        for key in gone {
            self.remove(key);
        }
        self.evicted.retain(|(u, k)| !(*u == uid && k.def == id));
    }

    /// What a definition's plain picture is now, for the Image Manager.
    pub fn status(&self, uid: u64, id: RasterImageDefId) -> Option<ImageSlot> {
        self.entries.get(&(uid, ImageKey::plain(id))).map(slot_of)
    }

    /// Let go of everything a closed drawing held.
    pub fn forget(&mut self, uid: u64) {
        self.needs.remove(&uid);
        self.evicted.retain(|(u, _)| *u != uid);
        let gone: Vec<Key> = self
            .entries
            .keys()
            .filter(|(u, _)| *u == uid)
            .copied()
            .collect();
        for key in gone {
            self.remove(key);
        }
    }

    /// The drawings still open; any other is forgotten.
    pub fn keep_only(&mut self, open: &HashSet<u64>) {
        let closed: HashSet<u64> = self
            .needs
            .keys()
            .copied()
            .chain(self.entries.keys().map(|(uid, _)| *uid))
            .filter(|uid| !open.contains(uid))
            .collect();
        for uid in closed {
            self.forget(uid);
        }
    }

    /// Texture memory in use.
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// Every picture the drawing's images show: each definition plain (the
    /// stand-in while an adjusted one is made), and each brightness and
    /// contrast an image names.
    fn wanted(&mut self, uid: u64, token: (u64, u64), document: &Document) -> Vec<ImageKey> {
        if let Some(known) = self.needs.get(&uid).filter(|n| n.token == token) {
            return known.keys.clone();
        }
        let loaded: HashSet<_> = document
            .raster_defs()
            .iter()
            .filter(|d| d.loaded)
            .map(|d| d.id)
            .collect();
        let mut keys: HashSet<ImageKey> = HashSet::new();
        let mut ops = HashMap::new();
        for image in document.images().filter(|i| loaded.contains(&i.def)) {
            keys.insert(ImageKey::plain(image.def));
            let key = ImageKey::of(image);
            keys.insert(key);
            if !image.ops.is_empty() {
                ops.entry(key)
                    .or_insert_with(|| Arc::new(image.ops.clone()));
            }
        }
        let mut keys: Vec<ImageKey> = keys.into_iter().collect();
        keys.sort_by_key(|k| (k.def.0, k.brightness, k.contrast, k.transparent, k.ops));
        self.needs.insert(
            uid,
            Needs {
                token,
                keys: keys.clone(),
                ops,
            },
        );
        keys
    }

    fn ensure(
        &mut self,
        ctx: &egui::Context,
        key: Key,
        def: &RasterImageDef,
        host_dir: Option<&Path>,
        side: u32,
        now: Instant,
    ) {
        if self.evicted.contains(&key) {
            return;
        }
        let path = match loricad_files::resolve(&def.path, host_dir) {
            Ok(path) => path,
            Err(why) => {
                self.fail(key, PathBuf::from(&def.path), side, why.to_string());
                return;
            }
        };
        if let Some(entry) = self.entries.get_mut(&key) {
            if entry.path == path && entry.side == side {
                if now.duration_since(entry.checked) < CHECK_EVERY {
                    return;
                }
                entry.checked = now;
                let stamp = stamp_of(&path);
                // A file that is briefly gone (being saved) keeps its picture.
                let kept = stamp.is_none() && matches!(entry.state, State::Ready { .. });
                if stamp == entry.stamp || kept {
                    return;
                }
            }
        }
        self.request(ctx, key, path, side, now);
    }

    fn request(&mut self, ctx: &egui::Context, key: Key, path: PathBuf, side: u32, now: Instant) {
        let stamp = stamp_of(&path);
        if stamp.is_none() {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let why = rust_i18n::t!("Image not found: %{name}", name = name).into_owned();
            self.fail(key, path, side, why);
            return;
        }
        self.generation += 1;
        let generation = self.generation;
        let ops = self
            .needs
            .get(&key.0)
            .and_then(|n| n.ops.get(&key.1))
            .cloned()
            .unwrap_or_default();
        let job = Job {
            key,
            generation,
            path: path.clone(),
            side,
            ops,
        };
        if self.link.is_none() {
            self.link = start(ctx.clone());
        }
        let sent = self.link.as_ref().is_some_and(|l| l.jobs.send(job).is_ok());
        let entry = self.entries.entry(key).or_insert_with(|| Entry {
            path: path.clone(),
            side,
            stamp: None,
            checked: now,
            generation,
            state: State::Loading,
            last_used: self.frame,
        });
        entry.path = path;
        entry.side = side;
        entry.stamp = stamp;
        entry.checked = now;
        entry.generation = generation;
        if !sent {
            entry.state = State::Failed(rust_i18n::t!("Images cannot be read here").into_owned());
        }
        // A picture already shown stays until its new one is ready.
    }

    fn fail(&mut self, key: Key, path: PathBuf, side: u32, why: String) {
        if let Some(Entry {
            state: State::Failed(same),
            path: old,
            ..
        }) = self.entries.get(&key)
        {
            if *same == why && *old == path {
                return;
            }
        }
        self.remove(key);
        self.entries.insert(
            key,
            Entry {
                path,
                side,
                stamp: None,
                checked: Instant::now(),
                generation: 0,
                state: State::Failed(why),
                last_used: self.frame,
            },
        );
    }

    /// Upload what the worker has finished, a few at a time.
    fn receive(&mut self, ctx: &egui::Context) {
        let mut uploaded = 0;
        while uploaded < UPLOADS_PER_FRAME {
            let Some(done) = self.link.as_ref().and_then(|l| l.done.try_recv().ok()) else {
                return;
            };
            let current = self
                .entries
                .get(&done.key)
                .is_some_and(|e| e.generation == done.generation);
            if !current {
                continue;
            }
            match done.result {
                Ok(loaded) => {
                    let bytes = loaded.image.width() * loaded.image.height() * 4;
                    let filter = if loaded.bitonal {
                        egui::TextureFilter::Nearest
                    } else {
                        egui::TextureFilter::Linear
                    };
                    let options = egui::TextureOptions {
                        magnification: filter,
                        minification: egui::TextureFilter::Linear,
                        wrap_mode: egui::TextureWrapMode::ClampToEdge,
                        mipmap_mode: Some(egui::TextureFilter::Linear),
                    };
                    let ImageKey {
                        def,
                        brightness,
                        contrast,
                        transparent,
                        ..
                    } = done.key.1;
                    let name = format!(
                        "loricad_image_{}_{}_{brightness}_{contrast}_{}",
                        done.key.0,
                        def.0,
                        u8::from(transparent)
                    );
                    let texture = ctx.load_texture(name, loaded.image, options);
                    self.set_state(done.key, State::Ready { texture, bytes });
                    uploaded += 1;
                }
                Err(why) => {
                    let why =
                        rust_i18n::t!("Image cannot be shown: %{why}", why = why).into_owned();
                    self.set_state(done.key, State::Failed(why));
                }
            }
        }
        // Done for this frame; if more is waiting, the next frame takes it.
        ctx.request_repaint();
    }
}

fn slot_of(entry: &Entry) -> ImageSlot {
    match &entry.state {
        State::Loading => ImageSlot::Loading,
        State::Ready { texture, .. } => ImageSlot::Ready(texture.id()),
        State::Failed(why) => ImageSlot::Failed(why.clone()),
    }
}

#[cfg(test)]
#[path = "raster_cache_tests.rs"]
mod tests;
