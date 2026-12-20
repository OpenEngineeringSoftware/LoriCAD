# GPU lines spike

The question: can LoriCAD draw a large drawing's lines on the GPU every frame,
fast enough that it needs no kept picture (tiles) at all? If so, a zoom or a pan
shows the true drawing on the very next frame. There is nothing to wait for and
no stretched picture to swap out, so the lag that "Zoom when ready" (#690)
traded for the flicker goes away too.

This is an experiment, not part of the program. It has its own Cargo workspace
so that wgpu stays out of LoriCAD's build, CI and licence checks.

## Running it

```
cd spikes/gpu_lines
cargo run --release -- "../../private_material/Example Large File.dwg"
cargo run --release -- drawing.dwg --bench           # time it, print a table, close
WGPU_POWER_PREF=low cargo run --release -- drawing.dwg --bench   # the integrated GPU
WGPU_BACKEND=dx12 ...                                 # or vulkan, gl
```

Keys in the window:

| Key | Does |
|---|---|
| drag | pan |
| wheel | zoom about the pointer |
| Space | lines on or off |
| E | zoom to the extents |
| R | flatten again for the zoom now |
| B | run the benchmark |

## How it works

- **Flattening.** `segments.rs` turns model space into straight segments once, at
  a world tolerance: a quarter pixel at 8 times the extents zoom (`--detail`).
  It uses `loricad_core::linetype::paths::curve_outlines` for the curves,
  `Document::insert_pieces` for blocks, and `picture()` for dimensions, leaders,
  multileaders and tables. Hatches give only their boundaries and pattern lines.
- **Storage.** Each segment is stored as 20 bytes: two `f32` points relative to
  the drawing's middle, and an RGBA colour. They are sorted into a 64 by 64 grid
  of chunks, and a frame draws only the chunks on screen.
- **Drawing.** `gpu.rs` puts the segments in one wgpu vertex buffer and draws each
  one as an instanced quad. `lines.wgsl` widens it to 1.5 pixels at any zoom,
  softens the edges over one pixel and blends as egui does. It is drawn inside
  egui's own render pass, through `egui_wgpu::CallbackTrait`.
- **No `unsafe`.** Drawing our own geometry through egui's OpenGL backend (glow)
  needs `unsafe` for every call, which LoriCAD forbids. wgpu does the same in
  safe Rust.
- **Timing.** Vsync is off, so a frame's time is what drawing it costs.

## Results (20-12-2026, Windows 11)

The sample is the 417,000-object drawing (`Example Large File.dwg`). It gives
**744,696 segments (14 MB)**: far fewer than the few million first guessed,
because 397,000 of its objects are single lines. Building the segments took
139 ms on one thread, once, and uploading them 6 ms.

Frame time in ms (median / 95th percentile). At the extents, every segment is on
screen. The smooth zoom moves a little every frame, from the extents to 64 times
and back.

| View | Visible segments | RTX 5050 laptop, Vulkan | RTX 5050, DX12 | Radeon 860M (integrated), DX12 | Radeon 860M, OpenGL |
|---|---|---|---|---|---|
| Extents, lines off | 0 | 0.60 / 4.54 | 0.82 / 4.07 | 0.32 / 0.51 | 0.79 / 0.98 |
| Extents | 473,711 | 1.30 / 2.57 | 1.23 / 3.75 | **3.74 / 5.18** | 3.06 / 3.85 |
| x4 | 71,080 | 0.74 / 2.19 | 0.85 / 1.48 | 0.59 / 0.96 | 0.76 / 0.89 |
| x16 | 25,858 | 0.56 / 2.11 | 0.83 / 1.52 | 0.42 / 0.56 | 0.77 / 0.87 |
| x64 | 16,278 | 0.91 / 1.75 | 0.83 / 1.43 | 0.35 / 0.49 | 0.77 / 0.84 |
| x256 | 13,383 | 0.95 / 1.77 | 0.83 / 1.27 | 0.28 / 0.45 | 0.77 / 0.86 |
| Smooth zoom x1..x64..x1 | up to 533,765 | 0.89 / 2.00 | 0.86 / 1.50 | 0.54 / 1.91 | 0.80 / 2.65 |

The worst case, the whole drawing on the integrated GPU, is 3.7 ms (p95
5.2 ms), inside the 8 ms budget set for the spike. Every frame of a zoom or a
pan is the drawing at that camera.

For comparison, the tiles today: a pointer-only frame is about 1 ms, and a
wheel zoom waits about 200 to 250 ms for its picture in the app (`render_baseline`
settle: 77 ms after the last notch, plus the settle delay and the threads).

The picture was looked at by eye: at the extents and at x13, lines are sharp,
curves are smooth, and block contents and hatch patterns are drawn. It was not
compared pixel by pixel with the present renderer.

## Found on the way

- **eframe's default wgpu setup crashed this laptop before any window opened**
  (a segfault in the drivers, NVIDIA RTX 5050 plus AMD Radeon 860M). The default
  asks for Vulkan, DX12 and OpenGL together. Any one backend alone, DX12 with
  Vulkan, and DX12 with OpenGL all work; Vulkan with OpenGL crashes. The spike
  asks for the native backends only (`Backends::PRIMARY`, unless `WGPU_BACKEND`
  says otherwise).
- **wgpu picks the discrete GPU by default** (`HighPerformance`). The app would
  have to choose between battery life and headroom; the integrated GPU is fast
  enough.

## What the spike leaves out

Each of these is work before the approach could replace tiles:

- **Text** (3,600 TEXT and MTEXT objects in the sample). It needs its own path:
  stroke-font glyphs as segments, or a glyph atlas.
- **Solid hatch fills, images, dashes, lineweights**, the small-object fade
  (`strength`), and highlights.
- **Curves past the flattening zoom.** Curves are flattened for up to 8 times the
  extents zoom; beyond that their chords show. The fixes are flattening the
  visible chunks again per zoom octave on a thread, or drawing arcs and circles
  exactly in the shader.
- **Precision.** Points are `f32` relative to the drawing's middle: about 1 mm
  on a drawing a kilometre across, and less zoomed far in. Per-chunk origins
  would fix it.
- **Edits.** Only the chunks an edit touched would be rebuilt, using the edit log
  the tiles already use. Not built here.
- **Level of detail** for a drawing much larger than this one. Here the whole
  drawing costs 3.7 ms on an integrated GPU, so it was not needed.

## What adopting it would mean

- **eframe's renderer moves from glow to wgpu**, because custom drawing through
  glow needs `unsafe`. That touches the whole app: the Linux matrix (software
  rendering in CI, which wgpu does through OpenGL or Vulkan's lavapipe), Wayland,
  multisampling, and the mipmapped raster textures, which are glow-only today.
  It needs the backend list above, or the same crash for users with two GPUs.
- **The tiles would go** for the model tab, and with them the zoom wait, the
  settle delay, the zoom-ahead and the memory limit. They might stay as a
  fallback for machines with no usable GPU.
- **Checked on one machine only.** Not yet seen: Linux, older integrated GPUs,
  and a drawing with millions of segments.
