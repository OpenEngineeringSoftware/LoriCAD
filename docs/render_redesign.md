# Render pipeline redesign (temporary plan)

Planned 12-12-2026. **Temporary: delete this file in phase 8**, after moving what lasts into `docs/ARCHITECTURE.md` ("Entity layer cache"). Phase ticks and dates go in `docs/ROADMAP.md`, not here; the reasoning for each change goes in its pull request.

## Why

The viewport pipeline (`loricad-canvas`: `layer_cache/`, `view/`) works but has grown by accretion: an immediate-mode egui painter with chunks, moved layers, slots, a software rasteriser, background threads, margins and settle delays on top. Faults found:

- **Issue #550** (geometry vanishes when zooming out): the "magic tree" is one block reference of 1,747 polylines, 1,745 of them under 0.1 units. Each is dropped on its own when under `MIN_DRAW_PX` (0.75 px, 2 px as triangles; `view/insert_paint.rs`, `view/entity_paint.rs:179`, `view/paint.rs:136`), though together they are a large visible mass. A per-object size cull is wrong whenever many small things add up.
- **One picture per slot.** Each slot (model tab, each viewport, the sheet) is one image of the canvas plus a 10% margin, remade whole on a view or content change. Pan shows a moved stale picture and can show a blank strip; an edit remakes everything; the user sees Smooth/Exact motion and a settle delay.
- **Two render paths** (`Render::Image`, `Render::Triangles`) with different costs and a cull threshold for each.
- **Chunks are positions in the object list**, not areas of the drawing, so nothing is reusable spatially.
- **No general level of detail.** What exists: curve flattening to 0.25 px, dense hatch tinting (below 2.5 px spacing), small text as textures, dropping points within 0.05 px. Long polylines keep every vertex at any zoom.

## Goals

- Responsive at high element counts. Proposed targets (confirm in phase 0): after a pan, no blank area and sharp within 100 ms on the large drawing; a single-object edit correct in one frame and sharp within 100 ms; wheel zoom scaled at once and sharp within about 150 ms; hover and grips never wait on tile work.
- Accurate enough: far zoomed-out elements may be simplified, but nothing disappears, and picking, snapping and plotting never see simplified geometry.

## Principles

1. **Pixel cost, not object count.** Nothing is culled for being small. A piece under a pixel is drawn at 1 px with its alpha lowered in proportion to what it covers (`alpha = clamp(size_px / 0.75, floor, 1)`, floor about 0.15). This fixes #550.
2. **One render path**: the CPU rasteriser. `Render::Triangles`, chunk variants, moved layers and the settle delay go in phase 8.
3. **Space is the unit of caching**: tiles by area of the drawing, not by object-list position.
4. **Always show something**: stale pixels are scaled and replaced progressively; the UI never waits.
5. **Checkable**: a tile painted incrementally equals a fresh paint of the same area, in tests, not only in debug builds.
6. **LOD is paint-only.** It never reaches `loricad-core` geometry, hit testing, snapping, plotting or export.

## Architecture

- **Scene**: the spatial index (`objects_intersecting`) gives the objects of a rectangle; block references are expanded and kept per insert and revision (`view/insert_pieces.rs`).
- **Painter**: a pure `paint_tile(scene, camera, tile_rect + overscan) -> Tile`, no egui state. Hatch, text and block caches must be thread-safe (today several are `thread_local!`); this is the biggest refactor.
- **Backing store** per slot: a toroidal raster of about 3x3 viewports in 256 px tiles with a dirty bitmap. Pan marks only newly exposed rows or columns dirty; the rest is never touched.
- **Scheduler**: dirty tiles are painted on a worker pool, nearest the view centre first, with a per-frame upload budget. On zoom the old raster is drawn scaled until tiles replace it.
- **Invalidation**: one commit hook from `Changes` to {dirty tiles under old and new bounds, spatial index, LOD records}. Anything else in the key (colours, layers, twist) dirties the whole store.
- **Overlay**: selection, hover, grips, snap and previews stay live over the image. A large selection gets its own tile layer.
- **Display**: dirty tiles become texture patches; a frame draws a few quads.
- **Seams**: each tile paints with a few pixels of overscan and clips; blending is deterministic (as the rasteriser is now), so adjacent tiles agree. Objects spanning many tiles are clipped to the tile first (hatches and long polylines).

### Level of detail (phase 7, only for measured kinds)

- Per-object records for long polylines, splines, ellipses and hatch boundaries (over about 64 vertices): a few simplified levels, tolerance at most 0.5 px, built at commit from `Changes` (one edit of 1,000 polylines regenerates one), restored with the object on undo.
- Derived data kept in `Session`, not in `Document`, `.lcad` or DXF. Each record carries the object's revision and is used only if it matches, so a bug shows as a missed hit, not a wrong picture.
- On opening a file, built in the background largest first; full detail is drawn until ready.
- A transform command (move, rotate, scale, mirror) transforms the stored levels; vertex edits rebuild them.
- The level is chosen from pixels per unit with hysteresis (no pop-in), from the object and zoom only, never from the tile, so neighbours agree. It uses the transformed box (twist, viewport scale).
- Live previews, selected and hovered objects use full detail.
- **No definition-level block LOD.** Dynamic blocks, attributes and fields, layer-0 inheritance, xref overrides and non-uniform scale make inserts of one definition differ. Records belong to the effective geometry: (insert id, piece index, revision), as `insert_pieces` already is. Sharing between inserts is a later optimisation, only for provably identical ones (same definition revision, no dynamic state, attributes or fields, equal overrides, same transform up to translation, rotation and uniform scale); anything else takes the per-insert path.
- Not covered by LOD: many tiny objects (the tree), which the coverage rule and, if needed, a per-tile density summary handle.
- Thin features and lineweights: tolerance accounts for line width; endpoints and ring closure are kept. Plot, export and print never use screen LOD. Dash patterns under a pixel become a solid line faded to the duty cycle.

## Phases

Each is shippable behind a benchmark gate; the old path stays until phase 8. Tick and date in `docs/ROADMAP.md`.

0. **Measure.** Pan, zoom, edit and memory timings on the 417,000-object drawing, the tree and a typical drawing (`crates/loricad-canvas/examples/bench.rs`); a vertex-count histogram per entity kind; whether field and dynamic-parameter changes appear in `Changes`. Record the numbers in the PR. Nothing below is accepted without matching or beating them.
1. **Coverage rule.** One `coverage_alpha` helper replaces the three cull sites. Tests: a block of 1,000 tiny polylines paints non-empty zoomed out; alpha falls monotonically with size and never reaches zero; the kept layer equals a direct paint. Closes #550.
2. **Pure tile painter** with thread-safe caches. Test: tile seams equal a whole-image paint.
3. **Tiled backing store, model tab only,** behind a setting: pan, dirty edits, nearest-first scheduling.
4. **Zoom path** (scaled stale, then sharp). **Go/no-go gate:** pan and edit clearly beat today and wheel zoom does not feel worse. If not, stop and report; a GPU spike (wgpu paint callback) is considered only here, and only after settling the Linux and Wayland floor.
5. **Commit hook** from `Changes` to dirty tiles and the spatial index.
6. **Viewports, sheets and large selections** on the tile store.
7. **LOD** for the kinds phase 0 shows to cost most, per the section above.
8. **Delete the old path** (`layer_cache/` pieces, `Render::Triangles`, motion and render-mode settings), update `docs/ARCHITECTURE.md` and `docs/parking_lot.md`, and delete this file.

## Phase 0 results (12-12-2026)

Measured with `cargo run --release -p loricad-app --example render_baseline` (1600x900, CPU only, picture kept, `Motion::Automatic`, no shared document so no background thread). Times in ms. "pan" is a 40 px step per frame; "zoom" and "edit" are the slowest frame; "settle" is the slowest frame after the motion stops.

| Drawing | first frame | still | pan frame (median / max) | pan settle | zoom notch (max) | edit |
|---|---|---|---|---|---|---|
| foliage, 1,750 tiny polylines | 11 | 0.0 | 9.0 / 10.4 | 0 | 8.9 | 5.8 |
| mixed, 10,000 | 23 | 0.1 | 18.4 / 23.6 | 0 | 18.2 | 16.9 |
| mixed, 100,000 | 166 | 0.0 | 0.0 / 83.8 | 109 (slowest frame 58) | 124 | 99.9 |
| 1,000 polylines of 1,000 vertices | 211 | 0.0 | 0.0 / 101.8 | 128 (77) | 117 | 74.6 |
| real drawing, 417,000 objects | 136 | 0.5 | 0.7 / 39.3 | 83 (31) | 49.6 | 90.3 |

What it shows:
- A pointer-only frame is free everywhere (under 1 ms): the kept picture works.
- **Up to about 10,000 objects a pan or zoom frame costs 18 ms**, over the 16.6 ms budget, because Automatic motion remakes the picture every frame while a picture takes under 24 ms.
- **At 100,000 and above, every zoom notch or edit stalls 75 to 125 ms**, and the first frame after a pan stalls 80 to 100 ms, then a further 60 to 80 ms frame when the new picture is made. This is the "responsive" gap the tiles must close.
- **The real 417,000-object drawing is 95% plain lines** (396,960 of 417,000; also 10,458 arcs, 3,540 texts, 1,388 hatches, 816 splines, 372 inserts). It has 1,332 polylines, none over 64 vertices. **Per-object polyline LOD would gain nothing on it**: phase 7 only goes ahead if a real drawing shows long polylines or splines to be the cost.
- The tree is one insert (1,747 polylines of 4 vertices): vertex count is not its cost, object count is, so the coverage rule (phase 1) and tiles are what help.
- Not measured: wheel zoom in, the background-thread path the app uses (the bench has no shared document), GPU time, large selections, and a typical architectural drawing (none to hand).

Answer to the open question on `Changes`: field updates go through `ModifyEntities` ("Update fields", `field_refresh.rs`), so they appear in `Changes.changed`; opening a file updates fields before the drawing is shown. A dynamic parameter value is an edit to the insert, so it is in `changed` too. A block redefinition sets only `Changes.blocks`, so the commit hook must treat it as "dirty every insert of that block".

## Phase 1 result (12-12-2026)

Built as faint-plus-thinning, not faint alone: drawing every sub-pixel object (strength floor 0.15) made the 417,000-object drawing's first frame 337 ms (baseline 136), its zoom 280 ms (50) and its edit 330 ms (90). Now an object under 0.75 px is a faint 1 px line in proportion to its size, and under 0.5 px a hash of its id picks a part of them in proportion to their size, so the ink is kept and the cost follows the ink. The same drawing then measures about 220 ms first frame, 120 zoom and 150 edit (1.6x baseline, the cost of showing what was dropped); the tree and the synthetic drawings are within noise of baseline. Tiles are meant to take the rest back. Triangle mode no longer has its own 2 px cull.

## Phase 2 result (12-12-2026)

`View::make_tile` (`view/tile_paint.rs`) paints the objects touching a rectangle and rasterises them into that rectangle's pixels; its tests show every tile equals the same pixels of the whole picture to the bit. Findings that changed the plan:
- **Thread-safe caches were not needed.** The background picture thread already owns a `View` with warm caches on a context of its own; a worker pool is one `View` per worker. The `thread_local!` caches stay as they are. Cost: each worker warms its own hatch and block caches.
- **The rasteriser was not translation-invariant**, so a tile and the whole picture differed by a level at edge pixels. Corners now go on a 1/64 pixel grid before the image corner is taken off. First frames on the benchmark drawings measure about 5 to 10% slower than phase 1 (within run-to-run noise).
- **A rasteriser bug found and fixed:** a triangle starting in the last pixel row or column, before that pixel's centre, was dropped (`bin`), so anti-aliased edge pixels at the picture's edge lost ink.
- **Still painted whole per tile:** an object spanning many tiles is painted in full for each (a block reference with thousands of pieces, a long polyline). Clipping to the tile is a phase 3 job, once tiles are used.
- Not used by the app yet; the code is marked allowed-dead until phase 3.

## Phase 3 result (12-12-2026)

`Render::Tiles` (Settings, Performance, off by default) draws the model tab from 256 px tiles made on worker threads; see ARCHITECTURE "Tiles" under the entity layer cache. Measured with `render_baseline --tiles` against the image path (same machine, run-to-run noise about 20%): the slowest frame in the 30-frame pan, the six zoom notches and the edit stays at 0.1 to 5 ms on every drawing (the image path stalls 75 to 280 ms on 100,000 objects and above), and the picture is sharp about 130 to 220 ms after the motion stops on the 100,000 and 417,000-object drawings (5 to 25 ms on 10,000 and fewer). So pan, edit and zoom no longer block; the time to a sharp picture is about what the image path stalled for.
- **Edits mark every tile stale** (kept and drawn until remade, nearest the middle first). Marking only the tiles an edit touches is phase 5.
- **A zoom starts a new generation**: the old tiles are drawn moved (scaled, so lines are the old width) until the new ones are made. Keeping a coarser level for zoom-outs is the phase 4 question.
- A bug found while building it: a tile finished but not yet taken by the screen was asked for again; the pool now remembers it.
- Not done: viewports, sheets, large selections, and a by-hand look in the running app (the tiles are placed by the same maths as the tests, but nobody has looked).

## Phase 4 result and the go/no-go gate (12-12-2026)

Built: the generation shown moved is the last one that covered the whole screen (a burst of wheel notches no longer loses it); a new generation's tiles wait out the settle delay unless the old tiles cover under half the screen; `CacheStats.moved` and `rebuilding` report tiles shown moved and the percent of the screen made. `render_baseline` now paces wheel notches 20 ms apart and takes `--tiles` and `--settle=N`.

Measured (`render_baseline`, image path against `--tiles`, run-to-run noise about 20%; times in ms):

| | image: slowest frame (pan / zoom / edit) | tiles: slowest frame | image: sharp after zoom | tiles: sharp after zoom |
|---|---|---|---|---|
| mixed, 100,000 | 115 to 199 / 186 / 122 | 0.1 to 0.4 / 1.2 / 0.3 | 102 | 200 to 280 |
| 1,000 x 1,000 polylines | 155 to 252 / 177 / 87 | 0.3 to 0.5 / 0.5 to 2.2 / 0.2 | 67 | 40 to 70 |
| real, 417,000 objects | 97 to 238 / 145 / 155 | 1 to 2 / 4.6 to 7 / 0.1 to 0.3 | 74 | 110 to 170 |
| mixed, 10,000 | 25 / 1 / 25 | 0.1 / 1.2 / 0.2 | 3 | 23 |

- **Pan and edit:** clearly better. The image path blocks a frame for 100 to 250 ms; tiles never hold a frame over 7 ms, and a pan frame is 0.1 to 2 ms because it draws the tiles that are there.
- **Wheel zoom:** no frame is held at all (the image path hitches 145 to 186 ms on the large drawings), and the old picture is scaled at once. Time to a sharp picture is longer on the largest drawings (110 to 280 ms against 74 to 102) and on small ones (23 against 3 ms, the settle wait and thread hand-off).
- **Why sharp takes longer, from profiling one tile on the 100,000-object drawing:** query 1.5 ms, paint and tessellate 6 ms, rasterise 35 ms on one thread. The rasteriser's work is the same as the image path's (the same triangles), spread over at most six workers instead of eight rasteriser threads, plus the 16 px overscan (about 1.27x the objects) and triangles of an object counted again in each tile it crosses. More workers did not help (11 workers on 16 logical cores: same times); the settle delay hardly matters (0, 20 and 50 ms: same). The lever left is fewer triangles at far zoom (a circle 30 px across does not need 60 triangles): that is level of detail, phase 7, and cheaper tessellation.

**Recommendation: go.** The goal was a responsive app at high element counts: nothing blocks, a pan is instant, and the picture is sharp after the motion stops in about the time the old path blocked for. The cost is a blurry picture for 100 to 280 ms after a zoom or edit on drawings of 100,000 objects and more. If that blur is unacceptable, the next lever is triangle count, not the tile structure. Not tried by hand in the running app yet.

## Decisions made (12-12-2026)

- CPU rasteriser is the end state unless the phase 4 gate fails.
- Faint-1px coverage instead of any size cull.
- LOD built when an edit commits, not lazily on zoom; per object and per insert, never per block definition.
- LOD only for entity kinds that measurement shows are costly.
- No discrete LOD pop-in (hysteresis or fades).

## Open questions

- Tile size (256 px) and raster extent (3x3 viewports): tune in phase 3 against memory (about 75 MB for 4K RGBA at 3x3).
- Zoom behaviour between steps: scale the old raster only, or keep one coarser level as well (phase 4).
- Alpha floor (about 0.15): it makes stray specks in a sparse drawing slightly more visible than today; check by eye.

## Phase 5 result (12-12-2026)

The commit hook is by ids, not by old bounds: `Changes` has no pre-edit geometry, so each tile records the ids it was painted from and an edit dirties the tiles that hold a touched id, plus those under the new box of a touched object that still exists. `Session` keeps the log (every revision bump adds to it, so none is missed), the app hands it to the view each frame. Anything not about objects (layers, blocks, units, hidden objects, a viewport's view) is "everything", coarser than the plan's "every insert of that block" but never stale. Tests: an edit to one line remakes 1 to 4 of 36 tiles; a kept tile gives the same frame as a fresh one; an untold or mismatched edit remakes all. Spatial index: already updated by `Document` on every edit, so nothing to add there. Not done: LOD records (phase 7).

## Phase 6 result (12-12-2026)

One `TileStore` per `Place` (slot, and for a large selection the selection's hash) instead of one for the model tab. Viewports and sheets share the machinery unchanged but for wanting only the tiles under the painter's clip. A large selection's highlight is its own set of tiles (only the selected objects, painted as selected), so a select-all on 40,000 objects costs a frame like any other (16 ms measured in the app, a pan of the selection made 22 tiles). While a new selection's tiles are made the lines show without the highlight (a few frames). Tried by hand (release build, a sheet with one viewport on a 40,000-line drawing): sheet and viewport draw correctly and zoom sharply; select-all and a pan keep the highlight aligned.
