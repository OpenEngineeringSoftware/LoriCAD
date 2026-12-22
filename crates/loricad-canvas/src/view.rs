use std::collections::BTreeSet;
use std::sync::Arc;

use egui::{Color32, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};
use loricad_core::{
    arc, bulge, width, Color, Document, Entity, EntityId, LayerId, LayoutId, Point,
};

use crate::camera::Camera;
use crate::grid::{grid_step, line_indices};
use crate::grips::{grip_at, keep_selected, press_grip, with_shared, GripHit};
use crate::hatch_cache::HatchCache;
use crate::hit::{pick_here, pick_visible_here};
use crate::layer_cache::CacheConfig;
use crate::snap::SnapModes;
use crate::snap_axis::Ortho;
use crosshair::CursorShape;

mod accessors;
mod acquire;
mod array_grip_paint;
mod backdrop;
mod constants;
mod crosshair;
mod dash_paint;
mod dynamic_overlay;
use constants::{BOX_MIN_PX, GRID_MAJOR_EVERY, GRID_MIN_PX, HIGHLIGHT_WIDTH, WHEEL_ZOOM_RATE};
pub(crate) mod entity_paint;
mod gpu_paint;
mod group_paint;
mod hatch_paint;
mod infinite_paint;
#[cfg(test)]
mod input_tests;
pub(crate) mod insert_paint;
mod insert_pieces;
mod layer_paint;
mod layout;
mod navigate_model;
mod paint;
mod paper;
mod path_stroke;
mod point_paint;
mod previous;
mod raster_paint;
mod select_gesture;
#[cfg(test)]
mod select_gesture_tests;
mod select_paint;
mod snap_choice;
mod snap_marker;
mod sweep;
mod table_paint;
mod text_mask;
pub(crate) mod text_paint;
#[cfg(test)]
mod text_paint_tests;
pub(crate) mod text_raster;
mod tile_draw;
mod tile_edits;
mod tile_paint;
#[cfg(test)]
mod tile_paint_tests;
mod tile_pool;
mod tile_store_paint;
#[cfg(test)]
mod track_drawn_tests;
mod twist;
mod wheel;
mod xref_paint;
mod zone_paint;
mod zoom_ahead;
mod zoom_hold;
pub use text_mask::paint_mask;
pub use text_paint::paint_text;
mod reference_context;
mod types;
pub(crate) use reference_context::ReferenceContext;

use layout::LayoutInput;
pub use layout::Space;
pub use raster_paint::{ImageKey, ImageSlot, ImageSlots};
pub use select_gesture::{PickMode, SelectionOptions};
use types::Request;
pub use types::{CanvasOutput, CanvasStyle, Click, Crosshair, Ghost, GhostStyle, GridSettings};
pub use types::{PointPrompt, PointerSizes, RegionSelect, SchemaHandle};

/// Per-drawing view state.
#[derive(Default)]
pub struct View {
    /// Pick, snap and grip sizes, set by the app from its settings.
    sizes: PointerSizes,
    crosshair: Crosshair,
    ortho: Ortho,
    /// How point objects look: the drawing's, copied in when it is shown.
    point_style: loricad_core::PointStyle,
    /// Lines are drawn at their lineweight (`LWDISPLAY`), not all alike.
    lineweights: bool,
    /// See `zone_paint.rs`.
    scale_zones: bool,
    /// The coordinate system in force this frame.
    ccs: loricad_core::Ccs,
    /// A Ctrl+middle-drag or a drag of the gizmo's arrow turning the view.
    twist_drags: twist::Drags,
    /// Wheel zoom speed as a multiple of the base rate; none means 1.
    zoom_speed: Option<f32>,
    constraint: Option<Arc<dyn Fn(Point) -> Point + Send + Sync>>,
    input_exclusions: Vec<Rect>,
    wheel_through: bool,
    /// An entity the drawing leaves out (a text whose editor is open), and for
    /// a table the one cell the editor draws instead.
    hidden: Option<EntityId>,
    hidden_cell: Option<(usize, usize)>,
    pub camera: Camera,
    reference_context: Option<Arc<ReferenceContext>>,
    reference_painter: Option<Box<View>>,
    /// Where the pointer was last seen mid-operation (the rubber band follows).
    trailing: Option<Point>,
    /// Screen start and current position of a selection box drag.
    drag: Option<(Pos2, Pos2)>,
    /// What a click on nothing and a drag do (see `select_gesture.rs`).
    selection_options: SelectionOptions,
    /// The parameter or action picked in the Block Editor, drawn brighter.
    schema_pick: Option<loricad_core::block::DynamicItem>,
    /// An implied window or lasso under way.
    pending: Option<select_gesture::Pending>,
    /// Screen path of a press in empty space at a sweep prompt, while the
    /// button is down (see `sweep.rs`).
    sweep: Option<Vec<Pos2>>,
    request: Option<Request>,
    /// The views ZOOM Previous goes back to.
    previous: previous::Previous,
    /// Set while a running command waits for a point.
    point_prompt: Option<PointPrompt>,
    /// Set while a running command waits for objects to be selected.
    selecting_objects: bool,
    group_frames: group_paint::Frames,
    /// Tab cycling between the snap points under the pointer.
    snap_cycle: snap_choice::Cycle,
    /// What the pointer paused over (Extension and Parallel).
    snap_acquire: acquire::Acquire,
    /// Grips picked with Shift, waiting for one of them to be pressed.
    warm: Vec<GripHit>,
    /// A grip was pressed, or a prompt's point placed, and the button is still
    /// down: its release is not a click and moving is not a box selection (a
    /// command ended by that press would otherwise select what is there).
    press_taken: bool,
    /// Last point given by a click or typed entry (origin of relative ones).
    last_point: Option<Point>,
    /// Model, paper space of a layout, or a layout's viewport (see `layout.rs`).
    space: Space,
    /// The camera of the model tab while a layout is shown.
    model_camera: Camera,
    /// The camera of the sheet; `camera` is it in paper space.
    sheet: Camera,
    /// Frame the whole sheet on the next frame.
    sheet_fit: bool,
    /// Where the paper lies on the sheet (see `paper.rs`).
    paper: std::cell::RefCell<Option<paper::KeptPaper>>,
    /// The active viewport's window on screen: input outside it is ignored.
    clip: Option<layout::Window>,
    /// Whether the running middle-drag pans the viewport (decided where it
    /// started, so leaving the viewport keeps it).
    pan_viewport: Option<bool>,
    /// What each hatch draws, kept between frames (see `hatch_cache.rs`).
    hatch_cache: std::cell::RefCell<HatchCache>,
    /// What each block reference draws, kept while the drawing is as it was.
    insert_pieces: std::cell::RefCell<insert_pieces::InsertPieces>,
    pictures: raster_paint::Pictures,
    cache_config: CacheConfig,
    /// The drawing's `Session::draw_token`, as the app gives it; with none, nothing is kept.
    document_token: Option<(u64, u64)>,
    /// The drawing, weak (an edit copies nothing), for tiles and scenes made on threads.
    shared_document: std::sync::Weak<Document>,
    /// The lines of each place the drawing is painted as tiles (see
    /// `tile_store_paint.rs`), the threads that make them, and a `View` to
    /// make them on this one.
    tile_stores: std::cell::RefCell<crate::layer_cache::TileStores>,
    tile_pool: std::cell::RefCell<Option<tile_pool::TilePool>>,
    tile_worker: std::cell::RefCell<Option<Box<View>>>,
    /// What edits touched, up to the drawing `set_edits` last named (for the tiles).
    edits: std::cell::RefCell<Option<tile_edits::Edits>>,
    /// While a tile is painted: the world box of the tile (and its overscan),
    /// which painting culls by in place of the canvas's.
    cull: std::cell::Cell<Option<loricad_core::Bounds>>,
    /// The selection as the tile jobs hold it, with its hash.
    selected_set:
        std::cell::RefCell<Option<(u64, std::sync::Arc<std::collections::BTreeSet<EntityId>>)>>,
    /// The wheel as known, to make the next zoom's tiles beforehand.
    zoom_guess: zoom_ahead::Guess,
    /// A zoom waiting for its picture (see `zoom_hold.rs`).
    zoom_hold: zoom_hold::Hold,
    /// The renderer chosen and the GPU's scene of the model tab (`gpu_paint.rs`).
    gpu: gpu_paint::GpuView,
}

impl View {
    /// Fill the rest of `ui` with the canvas: handle pan/zoom input, then
    /// paint grid, axes and entities.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        style: &CanvasStyle,
        grid: &GridSettings,
        document: &Document,
        selection: &BTreeSet<EntityId>,
        snap_modes: &SnapModes,
    ) -> CanvasOutput {
        let rect = ui.available_rect_before_wrap();
        self.point_style = document.point_style();
        self.ccs = document.ccs();
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, style.background);
        let in_layout = self.space != Space::Model;
        if in_layout {
            painter.rect_filled(rect, 0.0, style.surround);
        }
        self.begin_layout_frame(document, rect);
        // A double click of the wheel zooms to the extents, as in AutoCAD.
        // It only moves the view, so a running command carries on.
        if response.double_clicked_by(PointerButton::Middle) {
            self.request_zoom_extents();
        }

        let mut layout_input = LayoutInput::default();
        if in_layout {
            layout_input = self.navigate_layout(ui, &response, rect, document, self.wheel_rate());
        } else {
            self.navigate_model(ui, &response, rect, document);
        }
        let pointer = ui
            .input(|i| i.pointer.latest_pos())
            .filter(|p| rect.contains(*p) && !self.blocked(*p) && !Self::covered(ui.ctx(), *p));
        self.zoom_guess.point_at(pointer);
        if !in_layout {
            self.wheel_zoom(ui, rect, response.hovered(), pointer);
        }
        self.land_zoom(ui.ctx(), rect, document);
        self.note_view(ui.input(|i| i.time));

        let tolerance = self.sizes.pick / self.camera.zoom;
        let cursor = pointer.map(|p| self.camera.screen_to_world(p, rect));
        let prompting = self.point_prompt.is_some();
        let selecting = !prompting;
        let shift = ui.input(|i| i.modifiers.shift);
        let picking = self.point_prompt.as_ref().is_some_and(|p| p.pick);
        // Grips belong to no command: a command asking for objects shows the
        // selected ones highlighted, without grips to press, as in AutoCAD.
        let grips_on = selecting && !self.selecting_objects && self.grips_allowed(selection.len());
        // What a click on an object prompt can pick (LAYULK reaches locked layers).
        let pick_object = match &self.point_prompt {
            Some(p) if p.pick && p.pick_locked => pick_visible_here,
            _ => pick_here,
        };
        // While drawing, the cursor is pulled onto snap points (and, with
        // ortho on, held to the axis from the prompt's base; Shift flips
        // that); everything below (preview, clicks, readout) then uses the
        // resolved position.
        self.snap_cycle.rect = Some(rect);
        let (aim, resolved) = self.aim_at(ui, document, snap_modes, grid, cursor, shift);
        let snapped = resolved.and_then(|(_, found)| found);
        let cursor = resolved.map(|(at, _)| at).or(cursor);
        // While drawing, the rubber band follows the pointer beyond the canvas
        // edge (clipped to it) instead of vanishing; if the pointer has left
        // the window it stays where it was last seen.
        self.trailing = if prompting {
            cursor
                .or_else(|| {
                    ui.input(|i| i.pointer.latest_pos())
                        .filter(|p| !self.input_exclusions.iter().any(|r| r.contains(*p)))
                        .filter(|p| !Self::covered(ui.ctx(), *p))
                        .map(|p| self.camera.screen_to_world(p, rect))
                })
                .or(self.trailing)
        } else {
            None
        };
        let preview_cursor = cursor.or(self.trailing);
        let constrain = |at| self.constraint.as_ref().map_or(at, |f| f(at));
        let preview_to = preview_cursor.map(constrain);
        let hover = cursor
            .filter(|_| selecting || picking)
            .and_then(|c| pick_object(document, c, tolerance));
        // A point is placed the moment the button goes down, where the pointer
        // was then (snapped like the cursor), not where it is by the time the
        // button comes up: a quick move-and-click would otherwise land late.
        let pressed_at = ui
            .input(|i| {
                i.pointer
                    .button_pressed(PointerButton::Primary)
                    .then(|| i.pointer.press_origin())
                    .flatten()
            })
            .filter(|p| rect.contains(*p) && response.hovered() && !self.blocked(*p))
            .map(|p| self.camera.screen_to_world(p, rect));
        let placed_at = pressed_at.and_then(|at| {
            if prompting && !picking {
                aim.place(at).map(|(p, snap)| (constrain(p), snap))
            } else {
                Some((at, None))
            }
        });
        let placed = placed_at.map(|(p, _)| p);
        self.snap_acquire.clear_if(placed.is_some());
        // A press on a grip of a selected object takes it instead of selecting.
        let (zoom, pixel) = (self.camera.zoom, 1.0 / self.camera.zoom);
        let grip_pick = pressed_at
            .filter(|_| grips_on && self.pending.is_none())
            .and_then(|at| grip_at(document, selection, at, self.sizes.grip / zoom, pixel));
        let grip_hover = cursor
            .filter(|_| grips_on && self.drag.is_none())
            .and_then(|c| grip_at(document, selection, c, self.sizes.grip / zoom, pixel));
        let handle_pick = pressed_at
            .filter(|_| selecting && self.pending.is_none())
            .and_then(|at| self.schema_handle_at(document, rect, at));
        let on_grip = grip_pick.is_some() || handle_pick.is_some();
        keep_selected(&mut self.warm, selection);
        let swallow = self.press_taken;
        if on_grip || (prompting && pressed_at.is_some()) {
            self.press_taken = true;
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.press_taken = false;
        }
        let grips = grip_pick
            .and_then(|pick| press_grip(&mut self.warm, pick, shift))
            .map(|hot| with_shared(document, selection, hot, pixel))
            .unwrap_or_default();
        let mut prompted = None;
        let mut picked = None;
        let mut path = None;
        let mut prompt_enter = false;
        let mut snap_menu = None;
        let mut context_menu = None;
        let sweeps = picking && self.point_prompt.as_ref().is_some_and(|p| p.sweep);
        if !sweeps {
            self.sweep = None;
        }
        if prompting {
            prompted = placed;
            if picking {
                picked = placed.and_then(|c| pick_object(document, c, tolerance));
            }
            path = self.sweep_answer(ui, rect, sweeps && picked.is_none(), &mut prompted);
            (prompt_enter, snap_menu) = self.right_release(ui, rect);
        } else {
            context_menu = self.right_released(ui, rect).0;
        }
        let mut selected = select_gesture::Selected::default();
        if selecting {
            let press = select_gesture::Press {
                cursor,
                tolerance,
                shift,
                taken: swallow || on_grip,
            };
            selected = self.select_frame(ui, &response, rect, document, press);
        } else {
            self.pending = None;
            self.drag = None;
        }

        if in_layout && !prompting {
            self.layout_clicks(ui, &response, rect, document, &mut layout_input);
        }
        if in_layout {
            self.paint_layout(&painter, rect, style, grid, document, selection, hover);
        } else {
            self.paint_backdrop(&painter, rect, style, grid, document);
            self.paint_reference_context(&painter, rect, style);
            self.paint_model(&painter, rect, style, document, selection, hover);
            self.paint_xref_markers(&painter, rect, style, document);
            self.paint_clip_frames(&painter, rect, style, document);
        }
        // Inside a viewport the model is only drawn within its window.
        let painter = match &self.clip {
            Some(clip) => painter.with_clip_rect(clip.rect.intersect(rect)),
            None => painter,
        };
        self.paint_group_frames(&painter, rect, style, document, selection);
        if grips_on && self.drag.is_none() && self.pending.is_none() {
            let marks = paint::GripMarks {
                hovered: grip_hover,
                warm: &self.warm,
            };
            self.paint_grips(&painter, rect, style, document, selection, marks);
        }
        self.paint_block_schema(&painter, rect, document);
        if let (Some(prompt), Some(to)) = (&self.point_prompt, preview_to) {
            self.paint_prompt_preview(&painter, rect, (style, document), prompt, to);
        }
        self.paint_acquired(&painter, rect, style, snapped);
        if let Some(snapped) = snapped {
            self.paint_snap_marker(&painter, rect, style, snap_modes, snapped, cursor);
        }
        let latest = ui.input(|i| i.pointer.latest_pos());
        self.paint_selection(&painter, rect, style, latest);
        self.paint_sweep(&painter, style);
        if let (true, Some(at)) = (response.hovered(), pointer) {
            let shape = CursorShape::for_state(prompting, picking, self.selecting_objects);
            let boxed = prompting && !picking && snap_modes.aperture_box;
            self.paint_aperture_box(&painter, at, style, boxed);
            let at = self.pulled_to(rect, at, snapped, snap_modes);
            // Off a layout's sheet the surround is dark, whatever the paper.
            let off_sheet = self
                .sheet_on_screen(document, rect)
                .is_some_and(|s| !s.contains(at));
            let over = if off_sheet {
                Crosshair::OFF_WHITE
            } else {
                style.crosshair
            };
            self.paint_cursor(ui, rect, at, shape, over, document.ccs());
        }
        // In a layout too; a double-click on no object (or a viewport) enters one.
        let double_click = (selecting
            && !on_grip
            && !layout_input.leave_viewport
            && response.double_clicked_by(PointerButton::Primary))
        .then(|| cursor.and_then(|c| pick_here(document, c, tolerance)))
        .flatten()
        .filter(|id| !matches!(document.get(*id), Some(Entity::Viewport(_))));
        CanvasOutput {
            rect: Some(rect),
            preview_cursor,
            cursor,
            click: selected.click,
            double_click,
            select: selected.region,
            grips,
            schema_handle: handle_pick,
            prompted,
            picked,
            path,
            pick_shift: shift,
            prompt_enter,
            snap_menu,
            context_menu,
            refused: pressed_at.is_some() && prompting && placed.is_none(),
            placed_snap: placed_at.and_then(|(_, snap)| snap),
            snapped,
            viewport_edit: layout_input.viewport_edit,
            enter_viewport: layout_input
                .enter_viewport
                .filter(|_| double_click.is_none()),
            leave_viewport: layout_input.leave_viewport,
        }
    }
}
