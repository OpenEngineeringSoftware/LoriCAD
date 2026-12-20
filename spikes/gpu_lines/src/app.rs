//! The window: the drawing's lines drawn by the GPU every frame, a pan with
//! any drag, a zoom with the wheel about the pointer, and a readout of what a
//! frame costs. Keys: Space lines on/off, E extents, R flatten again for the
//! zoom now, B run the benchmark (also `--bench` on the command line).

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{self, Color32, Event, FontId, Key, MouseWheelUnit, Pos2, Rect, Sense};
use eframe::egui_wgpu;
use loricad_core::Document;

use crate::bench::Bench;
use crate::gpu::{Draw, Lines, ViewUniform};
use crate::segments::{self, Built};

/// Line width in physical pixels, and the soft edge each side.
const LINE_PX: f32 = 1.5;
const SOFT_PX: f32 = 1.0;
/// How many frame times the readout keeps.
const KEEP: usize = 240;
/// Wheel factor per notch.
const NOTCH: f64 = 1.2;

pub struct Spike {
    doc: Arc<Document>,
    pub built: Built,
    /// The camera: the world point at the middle of the canvas, and points
    /// per world unit.
    pub center: [f64; 2],
    pub zoom: f64,
    pub lines_on: bool,
    pub frame_ms: VecDeque<f64>,
    last_frame: Option<Instant>,
    pub flatten_ms: f64,
    pub upload_ms: f64,
    pub adapter: String,
    render: egui_wgpu::RenderState,
    pub canvas: Rect,
    pub visible_segments: u64,
    pub bench: Option<Bench>,
    pub report: Vec<String>,
    pub quit_after_bench: bool,
    fitted: bool,
}

impl Spike {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        doc: Arc<Document>,
        built: Built,
        flatten_ms: f64,
        bench: bool,
    ) -> Option<Self> {
        let render = cc.wgpu_render_state.clone()?;
        let info = render.adapter.get_info();
        let adapter = format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type);
        println!("adapter: {adapter}, target {:?}", render.target_format);
        for other in &render.available_adapters {
            let i = other.get_info();
            println!(
                "  available: {} ({:?}, {:?})",
                i.name, i.backend, i.device_type
            );
        }
        let mut lines = Lines::new(&render);
        let started = Instant::now();
        lines.upload(&render.device, &built.segs);
        let upload_ms = started.elapsed().as_secs_f64() * 1e3;
        render.renderer.write().callback_resources.insert(lines);
        let center = [built.origin.x, built.origin.y];
        Some(Self {
            doc,
            built,
            center,
            zoom: 1.0,
            lines_on: true,
            frame_ms: VecDeque::new(),
            last_frame: None,
            flatten_ms,
            upload_ms,
            adapter,
            render,
            canvas: Rect::NOTHING,
            visible_segments: 0,
            bench: bench.then(Bench::new),
            report: Vec::new(),
            quit_after_bench: bench,
            fitted: false,
        })
    }

    /// Points per world unit that frame the whole drawing.
    pub fn extents_zoom(&self) -> f64 {
        let b = &self.built.bounds;
        let w = (b.max.x - b.min.x).max(1e-9);
        let h = (b.max.y - b.min.y).max(1e-9);
        let size = self.canvas.size();
        (f64::from(size.x) / w).min(f64::from(size.y) / h) * 0.95
    }

    pub fn fit(&mut self) {
        self.center = [self.built.origin.x, self.built.origin.y];
        self.zoom = self.extents_zoom();
    }

    /// Flatten again so curves are within a quarter pixel at the zoom now.
    fn reflatten(&mut self, ppp: f32) {
        let tolerance = 0.25 / (self.zoom * f64::from(ppp));
        let started = Instant::now();
        let Some(built) = segments::build(&self.doc, tolerance) else {
            return;
        };
        self.flatten_ms = started.elapsed().as_secs_f64() * 1e3;
        let started = Instant::now();
        let mut renderer = self.render.renderer.write();
        if let Some(lines) = renderer.callback_resources.get_mut::<Lines>() {
            lines.upload(&self.render.device, &built.segs);
        }
        self.upload_ms = started.elapsed().as_secs_f64() * 1e3;
        self.built = built;
    }

    fn zoom_about(&mut self, at: Pos2, factor: f64) {
        let c = self.canvas.center();
        let (dx, dy) = (f64::from(at.x - c.x), f64::from(at.y - c.y));
        let world = [
            self.center[0] + dx / self.zoom,
            self.center[1] - dy / self.zoom,
        ];
        self.zoom = (self.zoom * factor).clamp(1e-9, 1e12);
        self.center = [world[0] - dx / self.zoom, world[1] + dy / self.zoom];
    }

    fn input(&mut self, ui: &egui::Ui, response: &egui::Response) {
        let delta = response.drag_delta();
        self.center[0] -= f64::from(delta.x) / self.zoom;
        self.center[1] += f64::from(delta.y) / self.zoom;
        let (notches, pointer) = ui.input(|i| {
            let n: f64 = i
                .events
                .iter()
                .map(|e| match e {
                    Event::MouseWheel { unit, delta, .. } => match unit {
                        MouseWheelUnit::Line | MouseWheelUnit::Page => f64::from(delta.y),
                        MouseWheelUnit::Point => f64::from(delta.y) / 50.0,
                    },
                    _ => 0.0,
                })
                .sum();
            (n, i.pointer.hover_pos())
        });
        if let (true, Some(at)) = (notches != 0.0, pointer) {
            self.zoom_about(at, NOTCH.powf(notches));
        }
        let ppp = ui.ctx().pixels_per_point();
        let key = |k: Key| ui.input(|i| i.key_pressed(k));
        if key(Key::Space) {
            self.lines_on = !self.lines_on;
        }
        if key(Key::E) {
            self.fit();
        }
        if key(Key::R) {
            self.reflatten(ppp);
        }
        if key(Key::B) && self.bench.is_none() {
            self.bench = Some(Bench::new());
        }
    }

    fn draw(&mut self, ui: &egui::Ui, rect: Rect) {
        let ppp = ui.ctx().pixels_per_point();
        let half = [
            f64::from(rect.width()) * 0.5 / self.zoom,
            f64::from(rect.height()) * 0.5 / self.zoom,
        ];
        let rel = [
            self.center[0] - self.built.origin.x,
            self.center[1] - self.built.origin.y,
        ];
        let min = [(rel[0] - half[0]) as f32, (rel[1] - half[1]) as f32];
        let max = [(rel[0] + half[0]) as f32, (rel[1] + half[1]) as f32];
        let runs = match self.lines_on {
            true => segments::visible(&self.built.chunks, min, max),
            false => Vec::new(),
        };
        self.visible_segments = runs.iter().map(|r| u64::from(r.end - r.start)).sum();
        let view = ViewUniform {
            center: [rel[0] as f32, rel[1] as f32],
            viewport: [rect.width() * ppp, rect.height() * ppp],
            zoom: (self.zoom * f64::from(ppp)) as f32,
            reach: LINE_PX * 0.5 + SOFT_PX,
            half_line: LINE_PX * 0.5,
            linear_target: 0,
        };
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(
            rect,
            Draw { view, runs },
        ));
    }

    fn readout(&self, ui: &egui::Ui, rect: Rect) {
        let mut sorted: Vec<f64> = self.frame_ms.iter().copied().collect();
        sorted.sort_by(f64::total_cmp);
        let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
        let p95 = sorted.get(sorted.len() * 95 / 100).copied().unwrap_or(0.0);
        let mut lines = vec![
            self.adapter.clone(),
            format!(
                "segments {} (visible {}), chunks {}, flatten {:.0} ms, upload {:.0} ms, tolerance {:.4}",
                self.built.segs.len(),
                self.visible_segments,
                self.built.chunks.len(),
                self.flatten_ms,
                self.upload_ms,
                self.built.tolerance
            ),
            format!(
                "frame median {median:.2} ms, p95 {p95:.2} ms, zoom x{:.1} of extents, lines {}",
                self.zoom / self.extents_zoom(),
                if self.lines_on { "on" } else { "off" }
            ),
            "drag: pan, wheel: zoom, Space: lines, E: extents, R: flatten for this zoom, B: benchmark".into(),
        ];
        lines.extend(self.report.iter().cloned());
        let text = lines.join("\n");
        let at = rect.left_top() + egui::vec2(8.0, 8.0);
        let painter = ui.painter();
        let galley = painter.layout_no_wrap(text, FontId::monospace(12.0), Color32::from_gray(230));
        painter.rect_filled(
            Rect::from_min_size(at, galley.size()).expand(4.0),
            3.0,
            Color32::from_black_alpha(170),
        );
        painter.galley(at, galley, Color32::WHITE);
    }
}

impl eframe::App for Spike {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        if let Some(last) = self.last_frame.replace(now) {
            self.frame_ms.push_back((now - last).as_secs_f64() * 1e3);
            if self.frame_ms.len() > KEEP {
                self.frame_ms.pop_front();
            }
        }
        let rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(rect, Sense::drag());
        ui.painter()
            .rect_filled(rect, 0.0, Color32::from_rgb(33, 40, 48));
        self.canvas = rect;
        if !self.fitted && rect.width() > 10.0 {
            self.fit();
            self.fitted = true;
        }
        self.input(ui, &response);
        crate::bench::step(self, ui.ctx());
        self.draw(ui, rect);
        self.readout(ui, rect);
        ui.ctx().request_repaint();
    }
}
