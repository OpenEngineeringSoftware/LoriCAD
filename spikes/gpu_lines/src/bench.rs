//! The benchmark: the view held at set zooms (on the busiest part of the
//! drawing) for a while each, then a smooth zoom in and out, timing every
//! frame. With vsync off the frame time is what the GPU (or the CPU, whichever
//! is slower) needs to draw it.

use std::time::Instant;

use eframe::egui;

use crate::app::Spike;

/// Frames let pass before timing, and frames timed, at each held zoom.
const WARM: u32 = 30;
const TIMED: u32 = 180;
/// How far one frame of the smooth zoom goes, and where it turns back.
const SWEEP_STEP: f64 = 1.03;
const SWEEP_MOST: f64 = 64.0;

enum Kind {
    /// The view held at this multiple of the extents zoom.
    Hold { times: f64, lines: bool },
    /// Zoom in a little every frame to `SWEEP_MOST`, then out again.
    Sweep,
}

struct Step {
    name: &'static str,
    kind: Kind,
}

pub struct Bench {
    steps: Vec<Step>,
    at: usize,
    frame: u32,
    samples: Vec<f64>,
    visible: u64,
    zooming_in: bool,
    started: Instant,
}

impl Bench {
    pub fn new() -> Self {
        let hold = |name, times, lines| Step {
            name,
            kind: Kind::Hold { times, lines },
        };
        Self {
            steps: vec![
                hold("extents, lines off", 1.0, false),
                hold("extents", 1.0, true),
                hold("x4", 4.0, true),
                hold("x16", 16.0, true),
                hold("x64", 64.0, true),
                hold("x256", 256.0, true),
                Step {
                    name: "smooth zoom x1..x64..x1",
                    kind: Kind::Sweep,
                },
            ],
            at: 0,
            frame: 0,
            samples: Vec::new(),
            visible: 0,
            zooming_in: true,
            started: Instant::now(),
        }
    }
}

/// The middle of the chunk with the most segments, in world units.
fn busiest(app: &Spike) -> [f64; 2] {
    let o = app.built.origin;
    app.built
        .chunks
        .iter()
        .max_by_key(|c| c.range.end - c.range.start)
        .map_or([o.x, o.y], |c| {
            [
                o.x + f64::from(c.min[0] + c.max[0]) * 0.5,
                o.y + f64::from(c.min[1] + c.max[1]) * 0.5,
            ]
        })
}

fn percentile(sorted: &[f64], p: usize) -> f64 {
    sorted
        .get((sorted.len().saturating_sub(1)) * p / 100)
        .copied()
        .unwrap_or(0.0)
}

/// Move the benchmark on by one frame.
pub fn step(app: &mut Spike, ctx: &egui::Context) {
    let Some(mut bench) = app.bench.take() else {
        return;
    };
    let Some(step) = bench.steps.get(bench.at) else {
        finish(app, ctx, &bench);
        return;
    };
    let name = step.name;
    let done = match step.kind {
        Kind::Hold { times, lines } => {
            if bench.frame == 0 {
                app.fit();
                app.center = busiest(app);
                app.zoom *= times;
                app.lines_on = lines;
            } else if bench.frame > WARM {
                bench.samples.extend(app.frame_ms.back().copied());
                bench.visible = bench.visible.max(app.visible_segments);
            }
            bench.frame > WARM + TIMED
        }
        Kind::Sweep => {
            if bench.frame == 0 {
                app.fit();
                app.center = busiest(app);
                app.lines_on = true;
                bench.zooming_in = true;
            } else {
                bench.samples.extend(app.frame_ms.back().copied());
                bench.visible = bench.visible.max(app.visible_segments);
            }
            let relative = app.zoom / app.extents_zoom();
            if bench.zooming_in && relative >= SWEEP_MOST {
                bench.zooming_in = false;
            }
            app.zoom *= match bench.zooming_in {
                true => SWEEP_STEP,
                false => 1.0 / SWEEP_STEP,
            };
            !bench.zooming_in && relative <= 1.0
        }
    };
    bench.frame += 1;
    if done {
        let mut sorted = std::mem::take(&mut bench.samples);
        sorted.sort_by(f64::total_cmp);
        let line = format!(
            "{name:<26} visible {:>9}  median {:>6.2} ms  p95 {:>6.2} ms  max {:>6.2} ms  ({} frames)",
            bench.visible,
            percentile(&sorted, 50),
            percentile(&sorted, 95),
            sorted.last().copied().unwrap_or(0.0),
            sorted.len()
        );
        println!("{line}");
        app.report.push(line);
        bench.at += 1;
        bench.frame = 0;
        bench.visible = 0;
    }
    app.bench = Some(bench);
}

fn finish(app: &mut Spike, ctx: &egui::Context, bench: &Bench) {
    let line = format!(
        "benchmark done in {:.1} s",
        bench.started.elapsed().as_secs_f64()
    );
    println!("{line}");
    app.report.push(line);
    app.lines_on = true;
    if app.quit_after_bench {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}
