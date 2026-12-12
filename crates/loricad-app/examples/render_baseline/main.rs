#![allow(clippy::print_stdout, clippy::print_stderr)] // a command-line tool
//! Baseline for the render pipeline redesign (`docs/render_redesign.md`, phase 0).
//!
//! Unlike `bench`, the view is given a document token, so the picture is kept
//! and what is measured is what a user feels: a pan, a wheel zoom and an edit,
//! each as the slowest frame during the motion and the wall-clock time until
//! the picture stops changing ("settle"). GPU time is not included.
//!
//!   cargo run --release -p loricad-app --example render_baseline
//!   cargo run --release -p loricad-app --example render_baseline -- drawing.dxf other.dwg
//!   cargo run --release -p loricad-app --example render_baseline -- --tiles   (as tiles)
//!   ... -- --tiles --settle=20   (tiles, 20 ms wait before a new zoom's tiles)
//!
//! Files given as arguments are measured too, and their entity kinds and
//! polyline vertex counts are listed. Anything unreadable is skipped.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Event, Pos2, RawInput, Rect, Vec2};
use loricad_canvas::{CacheConfig, CacheMode, CanvasStyle, GridSettings, Render, SnapModes, View};
use loricad_core::{Document, Entity, EntityId, Point};
use loricad_files::{DwgFormat, DxfFormat, FileFormat};

mod scenes;

use scenes::{foliage, long_polylines, mixed, style};

const SCREEN: Vec2 = Vec2::new(1600.0, 900.0);
/// Longest wait for the picture to settle.
const SETTLE_CAP: Duration = Duration::from_secs(8);
/// How long nothing must change before the picture counts as settled.
const QUIET: Duration = Duration::from_millis(250);

/// One view, one egui context and a clock, so the settle delay really passes.
struct Rig {
    ctx: egui::Context,
    view: View,
    style: CanvasStyle,
    grid: GridSettings,
    snap: SnapModes,
    clock: Instant,
    tiles: bool,
    revision: u64,
    frames: u32,
}

impl Rig {
    fn new(tiles: bool, settle_ms: u32) -> Self {
        let mut view = View::default();
        view.set_cache_config(CacheConfig {
            mode: CacheMode::On,
            render: if tiles { Render::Tiles } else { Render::Image },
            settle_ms,
            ..CacheConfig::default()
        });
        view.set_document_token(Some((1, 0)));
        view.request_zoom_extents();
        Self {
            ctx: egui::Context::default(),
            view,
            style: style(),
            grid: GridSettings {
                visible: true,
                spacing: 10.0,
            },
            snap: SnapModes::default(),
            clock: Instant::now(),
            tiles,
            revision: 0,
            frames: 0,
        }
    }

    /// One frame; the time it took (painting and tessellation) in milliseconds.
    fn frame(&mut self, doc: &Document) -> f64 {
        self.frames += 1;
        let pointer = Pos2::new(800.0 + (self.frames % 40) as f32, 450.0);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            time: Some(self.clock.elapsed().as_secs_f64()),
            events: vec![Event::PointerMoved(pointer)],
            ..Default::default()
        };
        let start = Instant::now();
        let mut output = self.ctx.run_ui(input, |root| {
            egui::CentralPanel::default()
                .frame(egui::Frame::new())
                .show(root, |ui| {
                    self.view.show(
                        ui,
                        &self.style,
                        &self.grid,
                        doc,
                        &BTreeSet::new(),
                        &self.snap,
                    );
                });
        });
        output.textures_delta.clear();
        let _ = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        start.elapsed().as_secs_f64() * 1e3
    }

    /// Frames until the picture stops changing: the wall-clock milliseconds
    /// to the last change, once nothing has changed for `QUIET`; `None` if it
    /// was still changing at the cap.
    fn settle(&mut self, doc: &Document) -> (Option<f64>, f64) {
        let start = Instant::now();
        let mut last_change = start;
        let mut last = self.view.cache_stats();
        let mut worst = 0.0_f64;
        while start.elapsed() < SETTLE_CAP {
            std::thread::sleep(Duration::from_millis(2));
            worst = worst.max(self.frame(doc));
            let now = self.view.cache_stats();
            // A tile is made for the ring round the screen too, which the eye
            // does not wait for: tiles are sharp when nothing is shown moved.
            let built = now.builds != last.builds && !self.tiles;
            if built || now.moved != last.moved || now.rebuilding.is_some() {
                last_change = Instant::now();
            }
            last = now;
            if last_change.elapsed() >= QUIET {
                return (Some((last_change - start).as_secs_f64() * 1e3), worst);
            }
        }
        (None, worst)
    }

    fn edit(&mut self) {
        self.revision += 1;
        self.view.set_document_token(Some((1, self.revision)));
    }
}

fn percentile(samples: &[f64], p: f64) -> f64 {
    let mut s = samples.to_vec();
    s.sort_by(f64::total_cmp);
    s.get(((s.len().max(1) - 1) as f64 * p).round() as usize)
        .copied()
        .unwrap_or(0.0)
}

fn cell((settle, worst): (Option<f64>, f64)) -> String {
    let at = settle.map_or_else(|| ">cap".to_owned(), |ms| format!("{ms:.0}"));
    format!("{at}/{worst:.0}")
}

/// One row of the table for `doc`.
fn measure(name: &str, doc: Document, tiles: bool, settle_ms: u32) {
    let mut doc = Arc::new(doc);
    let mut rig = Rig::new(tiles, settle_ms);
    rig.view.set_shared_document(Arc::downgrade(&doc));
    let first = rig.frame(&doc);
    let first_settle = rig.settle(&doc);

    // Steady: only the pointer moves.
    let steady: Vec<f64> = (0..20).map(|_| rig.frame(&doc)).collect();

    // Pan: 40 pixels a frame for 30 frames.
    let step = 40.0 / rig.view.camera.zoom;
    let pan: Vec<f64> = (0..30)
        .map(|_| {
            rig.view.camera.center.x += step;
            rig.frame(&doc)
        })
        .collect();
    let pan_settle = rig.settle(&doc);

    // Wheel zoom: six notches out, one every 20 ms as a wheel turns.
    let zoom: Vec<f64> = (0..6)
        .map(|_| {
            rig.view.camera.zoom *= 0.8;
            let took = rig.frame(&doc);
            std::thread::sleep(Duration::from_millis(20));
            took
        })
        .collect();
    let zoom_settle = rig.settle(&doc);

    // Edit: one object replaced, the picture told it is a new revision.
    let edit_id: Option<EntityId> = doc.objects().first().map(|o| o.id);
    if let Some(id) = edit_id {
        Arc::make_mut(&mut doc).replace(
            id,
            Entity::Line {
                start: Point::new(0.0, 0.0),
                end: Point::new(1.0, 1.0),
            },
        );
    }
    rig.view.set_shared_document(Arc::downgrade(&doc));
    rig.edit();
    let edit = rig.frame(&doc);
    let edit_settle = rig.settle(&doc);

    let stats = rig.view.cache_stats();
    println!(
        "{:<30} {:>7.0} {:>8} | {:>5.1} | {:>5.1} {:>6.1} {:>8} | {:>5.1} {:>8} | {:>6.1} {:>8} | {:>5}",
        name,
        first,
        cell(first_settle),
        percentile(&steady, 0.95),
        percentile(&pan, 0.5),
        pan.iter().copied().fold(0.0, f64::max),
        cell(pan_settle),
        zoom.iter().copied().fold(0.0, f64::max),
        cell(zoom_settle),
        edit,
        cell(edit_settle),
        stats.bytes / (1 << 20),
    );
}

/// What kinds a drawing holds and how long its polylines are.
fn describe(name: &str, doc: &Document) {
    let mut kinds = BTreeMap::<String, usize>::new();
    let mut vertices = [0usize; 4];
    for object in doc.objects() {
        let text = format!("{:?}", object.entity);
        let kind: String = text.chars().take_while(|c| c.is_alphanumeric()).collect();
        *kinds.entry(kind).or_default() += 1;
        if let Entity::Polyline { points, .. } = &object.entity {
            let bucket = match points.len() {
                0..=8 => 0,
                9..=64 => 1,
                65..=512 => 2,
                _ => 3,
            };
            vertices[bucket] += 1;
        }
    }
    println!("{name}: {kinds:?}");
    println!(
        "  polylines by vertices: <=8: {}, <=64: {}, <=512: {}, more: {}",
        vertices[0], vertices[1], vertices[2], vertices[3]
    );
}

fn read(path: &Path) -> Option<Document> {
    let bytes = std::fs::read(path).ok()?;
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    match ext.as_str() {
        "dxf" => DxfFormat.read(&bytes).ok().map(|l| l.document),
        "dwg" => DwgFormat.read(&bytes).ok().map(|l| l.document),
        _ => None,
    }
}

fn main() {
    if cfg!(debug_assertions) {
        eprintln!("warning: debug build; numbers are not meaningful. Use --release.");
    }
    println!("times in ms; settle = wall clock to the last change after the motion stops / slowest frame while settling");
    println!(
        "{:<30} {:>7} {:>8} | {:>5} | {:>5} {:>6} {:>8} | {:>5} {:>8} | {:>6} {:>8} | {:>5}",
        "scenario",
        "first",
        "settle",
        "still",
        "pan50",
        "panmax",
        "settle",
        "zoom",
        "settle",
        "edit",
        "settle",
        "MB"
    );
    let mut scenes: Vec<(String, Document)> = vec![
        (
            "foliage 1,750 (issue 550)".into(),
            Document::from_entities(foliage(1_750)),
        ),
        (
            "mixed 10,000".into(),
            Document::from_entities(mixed(10_000)),
        ),
        (
            "mixed 100,000".into(),
            Document::from_entities(mixed(100_000)),
        ),
        (
            "long polylines 1,000 x 1,000".into(),
            Document::from_entities(long_polylines(1_000, 1_000)),
        ),
    ];
    let tiles = std::env::args().any(|a| a == "--tiles");
    let settle_ms = std::env::args()
        .find_map(|a| a.strip_prefix("--settle=").and_then(|v| v.parse().ok()))
        .unwrap_or(CacheConfig::default().settle_ms);
    for arg in std::env::args()
        .skip(1)
        .filter(|a| a != "--tiles" && !a.starts_with("--settle="))
    {
        match read(Path::new(&arg)) {
            Some(doc) => scenes.push((arg, doc)),
            None => eprintln!("skipped {arg}"),
        }
    }
    for (name, doc) in &scenes {
        let short = Path::new(name)
            .file_name()
            .map_or_else(|| name.clone(), |f| f.to_string_lossy().into_owned());
        measure(&short, doc.clone(), tiles, settle_ms);
    }
    println!();
    for (name, doc) in &scenes {
        describe(name, doc);
    }
}
