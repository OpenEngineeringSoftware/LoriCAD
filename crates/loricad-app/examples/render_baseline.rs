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
//!
//! Files given as arguments are measured too, and their entity kinds and
//! polyline vertex counts are listed. Anything unreadable is skipped.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, Event, Pos2, RawInput, Rect, Vec2};
use loricad_canvas::{CacheConfig, CacheMode, CanvasStyle, GridSettings, Render, SnapModes, View};
use loricad_core::{Document, Entity, EntityId, Point};
use loricad_files::{DwgFormat, DxfFormat, FileFormat};

const SCREEN: Vec2 = Vec2::new(1600.0, 900.0);
/// Longest wait for the picture to settle.
const SETTLE_CAP: Duration = Duration::from_secs(8);
/// How long nothing must change before the picture counts as settled.
const QUIET: Duration = Duration::from_millis(250);

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as f64 / (1u64 << 31) as f64
    }
}

fn mixed(n: usize) -> Vec<Entity> {
    let mut rng = Lcg(42);
    (0..n)
        .map(|i| {
            let (x, y) = (rng.next() * 10_000.0, rng.next() * 6_000.0);
            let size = 20.0 + rng.next() * 180.0;
            match i % 3 {
                0 => Entity::Line {
                    start: Point::new(x, y),
                    end: Point::new(x + size, y + rng.next() * size - size / 2.0),
                },
                1 => Entity::Circle {
                    center: Point::new(x, y),
                    radius: size / 2.0,
                },
                _ => Entity::Rectangle {
                    min: Point::new(x, y),
                    max: Point::new(x + size, y + size * 0.6),
                },
            }
        })
        .collect()
}

fn polyline(points: Vec<Point>) -> Entity {
    Entity::Polyline {
        points,
        closed: false,
        bulges: Vec::new(),
        widths: Vec::new(),
    }
}

/// Issue 550: `n` tiny polylines (0.04 units) in a 13-unit patch, like the
/// leaves of the "magic tree".
fn foliage(n: usize) -> Vec<Entity> {
    let mut rng = Lcg(5);
    (0..n)
        .map(|_| {
            let (x, y) = (92.0 + rng.next() * 13.0, 151.0 + rng.next() * 13.0);
            polyline(
                (0..4)
                    .map(|_| Point::new(x + rng.next() * 0.04, y + rng.next() * 0.04))
                    .collect(),
            )
        })
        .collect()
}

/// `n` polylines of `vertices` points each, random walks about a spot.
fn long_polylines(n: usize, vertices: usize) -> Vec<Entity> {
    let mut rng = Lcg(9);
    (0..n)
        .map(|_| {
            let mut at = Point::new(rng.next() * 10_000.0, rng.next() * 6_000.0);
            polyline(
                (0..vertices)
                    .map(|_| {
                        at = Point::new(at.x + rng.next() * 0.4, at.y + (rng.next() - 0.5) * 0.8);
                        at
                    })
                    .collect(),
            )
        })
        .collect()
}

fn style() -> CanvasStyle {
    CanvasStyle {
        background: Color32::from_rgb(0x25, 0x25, 0x25),
        surround: Color32::from_rgb(0x16, 0x16, 0x16),
        crosshair: Color32::from_gray(215),
        grid_minor: Color32::from_white_alpha(18),
        grid_major: Color32::from_white_alpha(36),
        axis_x: Color32::GRAY,
        axis_y: Color32::GRAY,
        entity: Color32::WHITE,
        hover: Color32::from_rgba_unmultiplied(20, 115, 230, 60),
        selected: Color32::LIGHT_BLUE,
        selected_glow: Color32::from_rgba_unmultiplied(20, 115, 230, 120),
        snap: Color32::YELLOW,
        window: Color32::LIGHT_BLUE,
        crossing: Color32::LIGHT_GREEN,
    }
}

/// One view, one egui context and a clock, so the settle delay really passes.
struct Rig {
    ctx: egui::Context,
    view: View,
    style: CanvasStyle,
    grid: GridSettings,
    snap: SnapModes,
    clock: Instant,
    revision: u64,
    frames: u32,
}

impl Rig {
    fn new(tiles: bool) -> Self {
        let mut view = View::default();
        view.set_cache_config(CacheConfig {
            mode: CacheMode::On,
            render: if tiles { Render::Tiles } else { Render::Image },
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
            if now.builds != last.builds || now.moved != last.moved || now.rebuilding.is_some() {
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
fn measure(name: &str, doc: Document, tiles: bool) {
    let mut doc = Arc::new(doc);
    let mut rig = Rig::new(tiles);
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

    // Wheel zoom: six notches out, a frame each.
    let zoom: Vec<f64> = (0..6)
        .map(|_| {
            rig.view.camera.zoom *= 0.8;
            rig.frame(&doc)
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
    for arg in std::env::args().skip(1).filter(|a| a != "--tiles") {
        match read(Path::new(&arg)) {
            Some(doc) => scenes.push((arg, doc)),
            None => eprintln!("skipped {arg}"),
        }
    }
    for (name, doc) in &scenes {
        let short = Path::new(name)
            .file_name()
            .map_or_else(|| name.clone(), |f| f.to_string_lossy().into_owned());
        measure(&short, doc.clone(), tiles);
    }
    println!();
    for (name, doc) in &scenes {
        describe(name, doc);
    }
}
