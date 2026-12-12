//! What the canvas is given to paint with and what it reports back.

use std::sync::Arc;

use egui::{Color32, Rect};
use loricad_core::{Entity, EntityId, Point, Viewport, ViewportId};

use crate::grips::GripHit;
use crate::select::Region;

/// Colors the canvas paints with; supplied by the app from its theme.
#[derive(Clone)]
pub struct CanvasStyle {
    /// What the drawing is drawn on: in a layout, the sheet's paper.
    pub background: Color32,
    /// Around a layout's sheet: dark, whatever the paper.
    pub surround: Color32,
    pub grid_minor: Color32,
    pub grid_major: Color32,
    pub axis_x: Color32,
    pub axis_y: Color32,
    pub entity: Color32,
    pub hover: Color32,
    /// Bright line drawn on selected entities.
    pub selected: Color32,
    /// Translucent overlay under selected entities.
    pub selected_glow: Color32,
    /// Snap marker and its label.
    pub snap: Color32,
    /// Window selection box (solid border, translucent fill).
    pub window: Color32,
    /// Crossing selection box and polygons (dashed border, translucent fill).
    pub crossing: Color32,
    /// The crosshair over the drawing, unless the user chose its colour. Off
    /// a layout's sheet it is [`Crosshair::OFF_WHITE`], the surround being dark.
    pub crosshair: Color32,
}

/// How big the pointer's targets are, in screen points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerSizes {
    /// Radius within which a click or hover picks an object.
    pub pick: f64,
    /// Radius within which the cursor is pulled onto a snap point.
    pub snap: f64,
    /// Side of a grip square; a press within this distance takes the grip.
    pub grip: f64,
    /// Grips show only while at most this many objects are selected; 0 for
    /// no limit (`GRIPOBJLIMIT`).
    pub grip_limit: usize,
}

impl Default for PointerSizes {
    fn default() -> Self {
        Self {
            pick: 4.0,
            snap: 12.0,
            grip: 10.0,
            grip_limit: 100,
        }
    }
}

/// The drawing cursor's look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Crosshair {
    /// Length of the crosshair lines as a percent of the canvas (1 to 100;
    /// 100 reaches the edges).
    pub size: u32,
    /// The lines' colour, or the style's (`CanvasStyle::crosshair`) if none.
    pub color: Option<Color32>,
}

impl Crosshair {
    /// Off-white, not so bright as to glare on a dark background.
    pub const OFF_WHITE: Color32 = Color32::from_gray(215);
}

impl Default for Crosshair {
    fn default() -> Self {
        Self {
            size: 5,
            color: None,
        }
    }
}

pub struct GridSettings {
    pub visible: bool,
    /// Base spacing in drawing units.
    pub spacing: f64,
}

/// A primary-button click on the canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Click {
    /// The entity that was hit, or `None` for empty space.
    pub entity: Option<EntityId>,
    /// Shift was held: remove from the selection instead of adding.
    pub remove: bool,
    /// The parameter or action of a dynamic block's schema that was hit, in
    /// the Block Editor, when no object was.
    pub item: Option<loricad_core::block::DynamicItem>,
}

/// A finished region selection (box drag, polygon or fence).
#[derive(Clone, Debug, PartialEq)]
pub struct RegionSelect {
    pub region: Region,
    /// Shift was held: remove from the selection instead of adding.
    pub remove: bool,
}

/// Draws what a command is about to make for a pointer position.
pub type Ghost = Arc<dyn Fn(Point) -> Vec<Entity> + Send + Sync>;

/// How a ghost is drawn: as the new object it previews (in the colour new
/// objects get), in the accent for objects that already exist, or in the
/// colours of a selection region (blue for Window, green and dashed for
/// Crossing and Fence).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GhostStyle {
    #[default]
    Normal,
    Existing,
    Window,
    Crossing,
}

/// A running command is waiting for a point: the canvas snaps the pointer,
/// shows a rubber band and ghost, and reports the point placed.
#[derive(Clone, Default)]
pub struct PointPrompt {
    /// Rubber band start.
    pub base: Option<Point>,
    pub ghost: Option<Ghost>,
    pub ghost_style: GhostStyle,
    /// Objects not in the drawing that the pointer snaps to as well.
    pub snap_geometry: Arc<[Entity]>,
    /// Draw a line from the base to the pointer.
    pub rubber_band: bool,
    /// Marks that keep one size on the screen; given the drawing units a
    /// screen point spans.
    pub marker: Option<Arc<dyn Fn(f64) -> Vec<Entity> + Send + Sync>>,
    /// The command wants an object clicked, not a point: no snapping, the
    /// object under the pointer is highlighted and reported with the click.
    pub pick: bool,
    /// Objects on locked layers can be picked too (see
    /// `loricad_commands::Options::pick_locked`).
    pub pick_locked: bool,
    /// A press on no object is held until the release: a drag reports a
    /// path, a click is reported where it was pressed, with no object (see
    /// `loricad_commands::Options::sweep`).
    pub sweep: bool,
    /// No object snaps, tracking or ortho: the point is where the pointer is.
    pub no_snap: bool,
    /// Suppress ortho for a free corner while still resolving snaps.
    pub no_ortho: bool,
    /// The direction of the line the point places, for Tangent and
    /// Perpendicular when there is no base (XLINE's Ang).
    pub along: Option<Point>,
}

/// A handle of a parameter or action of a dynamic block's schema.
pub type SchemaHandle = (
    loricad_core::block::DynamicItem,
    loricad_core::block::Handle,
);

#[derive(Default)]
pub struct CanvasOutput {
    pub rect: Option<Rect>,
    /// Snapped or trailing position used by the prompt preview.
    pub preview_cursor: Option<Point>,
    /// World position under the pointer, when it is over the canvas.
    pub cursor: Option<Point>,
    pub click: Option<Click>,
    /// The entity double-clicked while no command was waiting for input.
    pub double_click: Option<EntityId>,
    pub select: Option<RegionSelect>,
    /// A point placed while a command was waiting for one.
    pub prompted: Option<Point>,
    /// The object under `prompted`, when the prompt asked for one.
    pub picked: Option<EntityId>,
    /// A path dragged from empty space at a sweep prompt, in drawing units.
    pub path: Option<Vec<Point>>,
    /// Shift was held for the click in `picked`.
    pub pick_shift: bool,
    /// Grips pressed to edit, the one pressed first (nothing is selected or
    /// deselected by it): usually one, several when picked with Shift first.
    pub grips: Vec<GripHit>,
    /// A handle of the picked parameter or action that was pressed, in the
    /// Block Editor.
    pub schema_handle: Option<SchemaHandle>,
    /// The right button was clicked while a command was waiting for a point.
    pub prompt_enter: bool,
    /// Shift or Ctrl and the right button while a point is asked for: where
    /// the snap override menu is wanted (screen position).
    pub snap_menu: Option<egui::Pos2>,
    /// The right button was released over the canvas with no command asking
    /// for a point: where the context menu is wanted (screen position).
    pub context_menu: Option<egui::Pos2>,
    /// A click was turned down because a one-shot override found no snap.
    pub refused: bool,
    /// The snap point behind `prompted`, if it was placed on one.
    pub placed_snap: Option<crate::SnapPoint>,
    /// The snap point in force at the pointer, if any.
    pub snapped: Option<crate::SnapPoint>,
    /// Pan or zoom changed the active viewport's view; the app stores it.
    pub viewport_edit: Option<Viewport>,
    /// Double-click on a viewport in paper space.
    pub enter_viewport: Option<ViewportId>,
    /// Double-click outside the active viewport.
    pub leave_viewport: bool,
}

/// A view change asked for, done on the next frame.
pub(super) enum Request {
    Extents,
    /// ZOOM Window: two corners in the space being worked in.
    Window(Point, Point),
    /// Turn the drawing on the screen to this twist, then (when `true`)
    /// show the extents (PLAN).
    Twist(f64, bool),
}
