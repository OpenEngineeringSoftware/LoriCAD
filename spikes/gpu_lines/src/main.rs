//! Spike: is drawing a drawing's lines on the GPU every frame fast enough that
//! LoriCAD needs no kept picture (and so no wait, no stretch, no swap) when the
//! view moves? See README.md.
//!
//!   cargo run --release -- drawing.dwg [--bench] [--detail=8]
//!
//! `--detail=N` flattens curves within a quarter pixel at N times the extents
//! zoom (default 8). `WGPU_POWER_PREF=low` picks the integrated GPU on a
//! machine with two.

mod app;
mod bench;
mod gpu;
mod segments;

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use eframe::egui_wgpu::{self, wgpu};
use loricad_core::Document;
use loricad_files::{DwgFormat, DxfFormat, FileFormat, NativeFormat};

/// The width of the canvas the extents zoom is guessed for, before the window opens.
const GUESS_CANVAS_PX: f64 = 1600.0;

fn read(path: &Path) -> Result<Document, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let loaded = match ext.as_str() {
        "dwg" => DwgFormat.read(&bytes),
        "dxf" => DxfFormat.read(&bytes),
        _ => NativeFormat.read(&bytes),
    };
    loaded.map(|l| l.document).map_err(|e| e.to_string())
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .ok_or("usage: gpu-lines-spike drawing.dwg [--bench] [--detail=8]")?;
    let bench = args.iter().any(|a| a == "--bench");
    let detail: f64 = args
        .iter()
        .find_map(|a| a.strip_prefix("--detail=").and_then(|v| v.parse().ok()))
        .unwrap_or(8.0);

    let started = Instant::now();
    let doc = read(Path::new(path))?;
    println!(
        "read {} objects in {:.1} s",
        doc.objects().len(),
        started.elapsed().as_secs_f64()
    );
    let bounds = doc.bounds().ok_or("the drawing is empty")?;
    let width = (bounds.max.x - bounds.min.x).max(bounds.max.y - bounds.min.y);
    let tolerance = 0.25 * width / (GUESS_CANVAS_PX * detail);
    let started = Instant::now();
    let built = segments::build(&doc, tolerance).ok_or("nothing to draw")?;
    let flatten_ms = started.elapsed().as_secs_f64() * 1e3;
    println!(
        "{} segments ({} MB) in {} chunks, flattened in {flatten_ms:.0} ms, tolerance {tolerance:.4}",
        built.segs.len(),
        (built.segs.len() * std::mem::size_of::<segments::Seg>()) >> 20,
        built.chunks.len()
    );
    for (kind, t) in &built.drawn {
        println!(
            "  {kind:<24} {:>8} objects {:>10} segments",
            t.objects, t.segments
        );
    }
    for (kind, n) in &built.skipped {
        println!("  {kind:<24} {n:>8} objects not drawn by the spike");
    }

    let mut wgpu_options = egui_wgpu::WgpuConfiguration::default();
    // No vsync, so a frame's time is what drawing it costs.
    wgpu_options.surface.present_mode = wgpu::PresentMode::AutoNoVsync;
    // eframe's default asks for Vulkan, DX12 and OpenGL together; on a laptop
    // with an NVIDIA and an AMD GPU (Windows 11) Vulkan with OpenGL crashes in
    // the drivers before any window opens. The native backends alone work.
    if let egui_wgpu::WgpuSetup::CreateNew(setup) = &mut wgpu_options.wgpu_setup {
        setup.instance_descriptor.backends =
            wgpu::Backends::from_env().unwrap_or(wgpu::Backends::PRIMARY);
    }
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        wgpu_options,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("GPU lines spike")
            .with_inner_size([1600.0, 900.0]),
        ..Default::default()
    };
    let doc = Arc::new(doc);
    eframe::run_native(
        "gpu-lines-spike",
        options,
        Box::new(move |cc| {
            let app = app::Spike::new(cc, doc, built, flatten_ms, bench)
                .ok_or("the wgpu renderer did not start")?;
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| e.to_string())
}
