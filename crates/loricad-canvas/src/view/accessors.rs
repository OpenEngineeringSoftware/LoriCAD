//! The small setters and readers of a view's state: prompts, constraints,
//! the last point, picked grips, and the zoom requests.

use std::sync::Arc;

use egui::{Pos2, Rect};
use loricad_core::{EntityId, Point};

use super::{PointPrompt, Request, View};
use crate::layer_cache::CacheConfig;

impl View {
    /// UI overlays can constrain previews and keep their clicks out of drawing input.
    pub fn set_cursor_constraint(
        &mut self,
        constraint: Option<Arc<dyn Fn(Point) -> Point + Send + Sync>>,
    ) {
        self.constraint = constraint;
    }

    pub fn set_input_exclusions(&mut self, rects: Vec<Rect>) {
        self.input_exclusions = rects;
    }

    /// Let the wheel zoom where clicks are excluded (an in-place editor
    /// covers the drawing but the view should stay navigable).
    /// Leave `id` out of the drawing (its in-place editor draws it instead).
    pub fn set_hidden_entity(&mut self, id: Option<EntityId>) {
        self.hidden = id;
    }

    /// With the hidden entity a table, leave out only this cell's text.
    pub fn set_hidden_cell(&mut self, cell: Option<(usize, usize)>) {
        self.hidden_cell = cell;
    }

    pub fn set_wheel_through_exclusions(&mut self, through: bool) {
        self.wheel_through = through;
    }

    /// Whether a dialog, menu or other window drawn above the drawing is at
    /// `p`: the pointer there belongs to it, so there is no cursor, hover or
    /// wheel on the canvas.
    pub(super) fn covered(ctx: &egui::Context, p: Pos2) -> bool {
        ctx.layer_id_at(p)
            .is_some_and(|l| l.order != egui::Order::Background)
    }

    /// With an editor over the drawing, its own area takes the drag from
    /// the canvas, so a middle drag that began on the drawing or the editor
    /// (not a toolbar or dialog above it) pans from the raw pointer.
    pub(super) fn pan_through_editor(&mut self, ui: &egui::Ui, rect: Rect) {
        if !self.wheel_through {
            return;
        }
        let ctx = ui.ctx();
        let (origin, delta) = ui.input(|i| {
            let origin = i.pointer.middle_down().then(|| i.pointer.press_origin());
            (origin.flatten(), i.pointer.delta())
        });
        let over_drawing = |p: Pos2| {
            rect.contains(p)
                && ctx
                    .layer_id_at(p)
                    .is_none_or(|l| l.order == egui::Order::Background)
        };
        if origin.is_some_and(over_drawing) {
            self.camera.pan_by_pixels(delta);
        }
    }
    /// Make the canvas collect a point for a running command (`Some`), or
    /// stop doing so (`None`).
    pub fn set_point_prompt(&mut self, prompt: Option<PointPrompt>) {
        self.point_prompt = prompt;
    }

    /// Whether a running command is waiting for a point.
    pub fn is_prompting(&self) -> bool {
        self.point_prompt.is_some()
    }

    /// Tell the canvas whether a running command waits for objects to be
    /// selected ("Select objects"), so the cursor is the pickbox alone.
    pub fn set_selecting_objects(&mut self, selecting: bool) {
        self.selecting_objects = selecting;
    }

    /// Whether a running command waits for objects to be selected.
    pub fn is_selecting_objects(&self) -> bool {
        self.selecting_objects
    }

    /// How far the view turns the drawing on the screen, in radians
    /// counter-clockwise.
    pub fn twist(&self) -> f64 {
        self.camera.twist
    }

    /// The drawing point at the lower-left corner of the canvas (of the
    /// viewport being worked through, in a layout) at the last frame.
    pub fn view_corner(&self) -> Option<loricad_core::Point> {
        let rect = self.snap_cycle.rect?;
        let area = self.clip.as_ref().map_or(rect, |c| c.rect.intersect(rect));
        Some(self.camera.screen_to_world(area.left_bottom(), rect))
    }

    pub fn last_point(&self) -> Option<Point> {
        self.last_point
    }

    /// Remember a point given by typed entry, as the origin for relative
    /// coordinates typed next.
    pub fn set_last_point(&mut self, at: Point) {
        self.last_point = Some(at);
    }

    /// Frame the whole drawing on the next frame.
    /// Whether any grips are picked and waiting.
    pub fn has_warm_grips(&self) -> bool {
        !self.warm.is_empty()
    }

    /// Forget the picked grips (Esc).
    pub fn clear_warm_grips(&mut self) {
        self.warm.clear();
    }

    /// Forget what these hatches drew, so they are worked out again. The
    /// cache also checks its entries against the hatch, so this only frees
    /// memory early.
    pub fn invalidate_hatches(&self, ids: impl IntoIterator<Item = EntityId>) {
        self.hatch_cache.borrow_mut().invalidate(ids);
    }

    /// Say what the drawing is now (`Session::draw_token`): the kept picture
    /// is reused while it is the same. Without one nothing is kept.
    pub fn set_document_token(&mut self, token: Option<(u64, u64)>) {
        self.document_token = token;
    }

    /// What edits touched since the last call, for the drawing as `token` (call
    /// it with `Session::take_dirty`, every frame, beside `set_document_token`).
    /// The tiles then make again only what that touched; a drawing whose edits
    /// are not told this way has every tile made again.
    pub fn set_edits(&mut self, token: (u64, u64), dirty: loricad_core::dirty::Dirty) {
        if self.cache_config.render != crate::layer_cache::Render::Tiles {
            return;
        }
        let mut edits = self.edits.borrow_mut();
        match edits.as_mut() {
            Some((at, so_far)) if at.0 == token.0 => {
                so_far.merge(dirty);
                *at = token;
            }
            _ => *edits = Some((token, dirty)),
        }
    }

    /// The drawing `show` is given, shared, so that its picture can be made
    /// on another thread (see `builder.rs`). Without it, it is made here.
    pub fn set_shared_document(&mut self, document: std::sync::Weak<loricad_core::Document>) {
        self.shared_document = document;
    }

    /// Draw lines at their lineweight (`LWDISPLAY`).
    pub fn set_show_lineweights(&mut self, on: bool) {
        self.lineweights = on;
    }

    /// How the kept picture behaves (the Performance settings).
    pub fn set_cache_config(&mut self, config: CacheConfig) {
        if config != self.cache_config {
            self.layer_cache.get_mut().clear();
            self.tile_store.get_mut().clear();
        }
        self.cache_config = config;
    }

    /// What the kept picture has done so far.
    pub fn cache_stats(&self) -> crate::layer_cache::CacheStats {
        let mut stats = self.layer_cache.borrow().stats();
        let tiles = self.tile_store.borrow();
        stats.builds += tiles.builds;
        stats.bytes += tiles.bytes();
        stats.moved += tiles.moved;
        stats.rebuilding = stats.rebuilding.or(tiles.rebuilding);
        stats
    }

    /// Forget the kept picture, so the next frame builds it again (REGEN).
    pub fn clear_layer_cache(&self) {
        self.layer_cache.borrow_mut().clear();
        self.clear_tiles();
    }

    pub fn request_zoom_extents(&mut self) {
        self.request(Request::Extents);
    }

    /// Show the window with corners `a` and `b` on the next frame (ZOOM
    /// Window). The corners are in the space being worked in: the model, the
    /// sheet, or the model through the active viewport.
    pub fn request_zoom_window(&mut self, a: Point, b: Point) {
        self.request(Request::Window(a, b));
    }

    /// A zoom for the next frame; it is a step of its own for ZOOM Previous.
    pub(super) fn request(&mut self, request: Request) {
        self.previous.new_step();
        self.request = Some(request);
    }
}
