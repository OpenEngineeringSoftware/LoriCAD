//! Empty-space selection while idle or at a Select objects prompt.
//! The pick mode chooses which gestures start a selection area. Lasso
//! changes the shape of a held drag. Two clicks always draw a rectangle.

use egui::{Key, Modifiers, PointerButton, Rect, Response, Ui};
use loricad_core::block::DynamicItem;
use loricad_core::{Document, EntityId, Point};

use super::types::{Click, RegionSelect};
use super::{View, BOX_MIN_PX};
use crate::hit::pick_here;
use crate::select::Region;

/// Pointer moves shorter than this (screen points) add no point to a lasso.
const LASSO_STEP_PX: f32 = 3.0;

/// How the corners of a selection area are entered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum PickMode {
    TwoClicks = 0,
    #[default]
    Drag = 1,
    Both = 2,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SelectionOptions {
    pub mode: PickMode,
    /// Use a freehand outline for a held drag.
    pub lasso: bool,
}

/// What a lasso selects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LassoKind {
    Window,
    Crossing,
    Fence,
}

impl LassoKind {
    fn next(self) -> Self {
        match self {
            LassoKind::Window => LassoKind::Crossing,
            LassoKind::Crossing => LassoKind::Fence,
            LassoKind::Fence => LassoKind::Window,
        }
    }
}

/// A window waiting for its other corner, or a freehand drag.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Pending {
    /// An implied window from this corner to the pointer.
    Window(Point),
    /// A lasso: its path, in drawing units, and its kind; none until the
    /// drag has gone far enough sideways to say (or Space chose one).
    Lasso {
        path: Vec<Point>,
        kind: Option<LassoKind>,
    },
}

/// What a frame of selecting came to.
#[derive(Default)]
pub(super) struct Selected {
    pub click: Option<Click>,
    pub region: Option<RegionSelect>,
    /// This frame's click started an implied window.
    pub started_window: bool,
}

/// The frame's facts that selecting goes by.
pub(super) struct Press {
    /// The pointer over the drawing, in drawing units.
    pub cursor: Option<Point>,
    /// Pick radius in drawing units.
    pub tolerance: f64,
    pub shift: bool,
    /// The press belongs to something else: a grip, or a prompt that ended.
    pub taken: bool,
}

impl View {
    /// A change of selection options drops any gesture in progress.
    pub fn set_selection_options(&mut self, options: SelectionOptions) {
        if options != self.selection_options {
            self.selection_options = options;
            if self.selection_pending() {
                self.cancel_selection_gesture();
            }
        }
    }

    /// The parameter or action picked in the Block Editor, drawn brighter
    /// (the app checks it is still in the schema).
    pub fn schema_pick(&self) -> Option<DynamicItem> {
        self.schema_pick
    }

    pub fn set_schema_pick(&mut self, pick: Option<DynamicItem>) {
        self.schema_pick = pick;
    }

    /// Whether a selection area is under way.
    pub fn selection_pending(&self) -> bool {
        self.pending.is_some() || self.drag.is_some()
    }

    fn cancel_selection_gesture(&mut self) {
        self.pending = None;
        self.drag = None;
        // The rest of a held drag starts nothing new.
        self.press_taken = true;
    }

    /// The keys of a selection under way, taken before the app's own: Esc
    /// drops it, and Space cycles a lasso between Window, Crossing and Fence.
    pub fn take_selection_keys(&mut self, ctx: &egui::Context) {
        self.take_twist_keys(ctx);
        if !self.selection_pending() {
            return;
        }
        let dropped = ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                return true;
            }
            if let Some(Pending::Lasso { kind, .. }) = &mut self.pending {
                if i.consume_key(Modifiers::NONE, Key::Space) {
                    *kind = Some(kind.unwrap_or(LassoKind::Window).next());
                }
            }
            false
        });
        if dropped {
            self.cancel_selection_gesture();
        }
    }

    /// Selecting's part of a frame, by the selection style.
    pub(super) fn select_frame(
        &mut self,
        ui: &Ui,
        response: &Response,
        rect: Rect,
        document: &Document,
        press: Press,
    ) -> Selected {
        let mode = self.selection_options.mode;
        let clicked = response.clicked_by(PointerButton::Primary) && !press.taken;
        let released = response.drag_stopped_by(PointerButton::Primary) && !press.taken;
        let cursor = ui.input(|i| i.pointer.latest_pos());
        let mut out = Selected::default();
        if let Some(Pending::Window(corner)) = self.pending {
            if let Some(to) = cursor.filter(|_| clicked || (mode == PickMode::Both && released)) {
                self.pending = None;
                out.region = Some(RegionSelect {
                    region: box_region(corner, self.camera.screen_to_world(to, rect), &self.camera),
                    remove: press.shift,
                });
            }
            return out;
        }

        if mode != PickMode::TwoClicks {
            let dragging = response.dragged_by(PointerButton::Primary)
                && !press.taken
                && self.drag_owned(ui, rect);
            if self.selection_options.lasso {
                out.region = self.lasso_drag(ui, rect, cursor, dragging, released, press.shift);
            } else {
                out.region = self.box_drag(ui, rect, cursor, dragging, released, press.shift);
            }
        }
        if let Some(at) = press.cursor.filter(|_| clicked) {
            let (entity, item) = self.pick_all(document, rect, at, press.tolerance);
            if entity.is_none() && item.is_none() && mode != PickMode::Drag {
                self.pending = Some(Pending::Window(at));
                out.started_window = true;
            } else {
                out.click = Some(Click {
                    entity,
                    item,
                    remove: press.shift,
                });
            }
        }
        out
    }

    /// What a click at `at` hits: an object, and in the Block Editor a
    /// parameter or action of the schema. The schema's names and grip
    /// squares come before the objects under them, its lines and frames
    /// after, and an object that is hit leaves no schema item.
    fn pick_all(
        &self,
        document: &Document,
        rect: Rect,
        at: Point,
        tolerance: f64,
    ) -> (Option<EntityId>, Option<DynamicItem>) {
        use super::dynamic_overlay::Targets;
        if let Some(item) = self.schema_hit(document, rect, at, Targets::Marks) {
            return (None, Some(item));
        }
        if let Some(id) = pick_here(document, at, tolerance) {
            return (Some(id), None);
        }
        (None, self.schema_hit(document, rect, at, Targets::Lines))
    }

    /// Only the layer that owned the original press may start a drag; once
    /// started, it may continue beyond that layer or the canvas.
    fn drag_owned(&self, ui: &Ui, rect: Rect) -> bool {
        self.drag.is_some()
            || self.pending.is_some()
            || ui
                .input(|i| i.pointer.press_origin())
                .is_some_and(|p| rect.contains(p) && !self.blocked(p))
    }

    fn box_drag(
        &mut self,
        ui: &Ui,
        rect: Rect,
        cursor: Option<egui::Pos2>,
        dragging: bool,
        released: bool,
        remove: bool,
    ) -> Option<RegionSelect> {
        if let Some(now) = cursor.filter(|_| dragging) {
            let start = self
                .drag
                .map(|(start, _)| start)
                .or_else(|| ui.input(|i| i.pointer.press_origin()))
                .unwrap_or(now);
            self.drag = Some((start, now));
        }
        if !released {
            return None;
        }
        let (start, last) = self.drag.take()?;
        let end = cursor.unwrap_or(last);
        if (end - start).abs().max_elem() <= BOX_MIN_PX {
            return None;
        }
        let a = self.camera.screen_to_world(start, rect);
        let b = self.camera.screen_to_world(end, rect);
        Some(RegionSelect {
            region: box_region(a, b, &self.camera),
            remove,
        })
    }

    fn lasso_drag(
        &mut self,
        ui: &Ui,
        rect: Rect,
        cursor: Option<egui::Pos2>,
        dragging: bool,
        released: bool,
        remove: bool,
    ) -> Option<RegionSelect> {
        if let Some(now) = cursor.filter(|_| dragging) {
            self.follow_lasso(ui, rect, self.camera.screen_to_world(now, rect));
        }
        if !released {
            return None;
        }
        let Pending::Lasso { path, kind } = self.pending.take()? else {
            return None;
        };
        let region = match kind.unwrap_or(LassoKind::Window) {
            LassoKind::Window => Region::Window(path),
            LassoKind::Crossing => Region::Crossing(path),
            LassoKind::Fence => Region::Fence(path),
        };
        (region_points(&region) >= region.min_points()).then_some(RegionSelect { region, remove })
    }

    /// Start a lasso at the press, or add the pointer to the one being drawn
    /// and, once it has gone far enough sideways, say which kind it is.
    fn follow_lasso(&mut self, ui: &Ui, rect: Rect, now: Point) {
        let camera = self.camera;
        match &mut self.pending {
            Some(Pending::Lasso { path, kind }) => {
                let screen_now = camera.world_to_screen(now, rect);
                let far = path.last().is_none_or(|last| {
                    camera.world_to_screen(*last, rect).distance(screen_now) >= LASSO_STEP_PX
                });
                if far {
                    path.push(now);
                }
                if let (None, Some(first)) = (*kind, path.first()) {
                    let dx = screen_now.x - camera.world_to_screen(*first, rect).x;
                    if dx.abs() > BOX_MIN_PX {
                        *kind = Some(if dx > 0.0 {
                            LassoKind::Window
                        } else {
                            LassoKind::Crossing
                        });
                    }
                }
            }
            _ => {
                let start = ui
                    .input(|i| i.pointer.press_origin())
                    .map_or(now, |p| camera.screen_to_world(p, rect));
                self.pending = Some(Pending::Lasso {
                    path: vec![start, now],
                    kind: None,
                });
            }
        }
    }

    /// Drop an implied window this frame's click started: the click took a
    /// viewport's border instead.
    pub(super) fn drop_new_window(&mut self) {
        if matches!(self.pending, Some(Pending::Window(_))) {
            self.pending = None;
        }
    }
}

/// A box between two corners, square to the screen (so in a turned view a
/// turned box in the drawing): Window when drawn to the right, Crossing to
/// the left.
fn box_region(a: Point, b: Point, camera: &crate::camera::Camera) -> Region {
    let corners = Region::view_corners(a, b, camera.twist);
    if camera.to_view(b).x >= camera.to_view(a).x {
        Region::Window(corners)
    } else {
        Region::Crossing(corners)
    }
}

fn region_points(region: &Region) -> usize {
    match region {
        Region::Window(p) | Region::Crossing(p) | Region::Fence(p) => p.len(),
    }
}
