//! Everything the tiles depend on, besides the camera (a generation holds
//! that, see `tiles.rs`). Tiles are reused only while the key is the same, so
//! a new input to the painting of plain entities must be added here (see the
//! audit note in `layer_cache/mod.rs`): the drawing and everything that
//! changes how its entities are drawn.

use egui::epaint::TessellationOptions;
use egui::{Color32, Rect};
use loricad_core::{EntityId, LayerId, LayoutId, PointStyle};

/// What the tiles show. Floats are kept as their bits.
#[derive(Clone, Debug, PartialEq)]
struct Content {
    /// The drawing: its session and revision (`Session::draw_token`).
    token: (u64, u64),
    space: Option<LayoutId>,
    frozen: Vec<LayerId>,
    canvas: [u32; 4],
    line: Color32,
    point_style: PointStyle,
    lineweights: bool,
    hidden: Option<EntityId>,
    hidden_cell: Option<(usize, usize)>,
    pixels_per_point: u32,
    tessellation: TessellationOptions,
}

/// The inputs of one cached layer.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LayerKey {
    content: Content,
}

fn bits(rect: Rect) -> [u32; 4] {
    [
        rect.min.x.to_bits(),
        rect.min.y.to_bits(),
        rect.max.x.to_bits(),
        rect.max.y.to_bits(),
    ]
}

/// What a layer is made from, besides the drawing itself.
pub(crate) struct Inputs<'a> {
    pub token: (u64, u64),
    pub space: Option<LayoutId>,
    pub frozen: &'a [LayerId],
    pub canvas: Rect,
    pub line: Color32,
    pub point_style: PointStyle,
    pub lineweights: bool,
    pub hidden: Option<EntityId>,
    pub hidden_cell: Option<(usize, usize)>,
    pub pixels_per_point: f32,
    pub tessellation: TessellationOptions,
}

impl LayerKey {
    pub fn new(i: Inputs<'_>) -> Self {
        Self {
            content: Content {
                token: i.token,
                space: i.space,
                frozen: i.frozen.to_vec(),
                canvas: bits(i.canvas),
                line: i.line,
                point_style: i.point_style,
                lineweights: i.lineweights,
                hidden: i.hidden,
                hidden_cell: i.hidden_cell,
                pixels_per_point: i.pixels_per_point.to_bits(),
                tessellation: i.tessellation,
            },
        }
    }

    /// The same, for the highlight of a selection: its colour stands for the
    /// line colour, so a new theme makes the highlight again.
    pub fn with_line(&self, line: Color32) -> Self {
        let mut key = self.clone();
        key.content.line = line;
        key
    }

    /// The state of the drawing the key is for.
    pub fn token(&self) -> (u64, u64) {
        self.content.token
    }

    /// Whether `other` is the same but for the state of the drawing: an edit
    /// leaves every colour, layer and rectangle as it was.
    pub fn same_but_drawing(&self, other: &LayerKey) -> bool {
        let mut mine = self.content.clone();
        mine.token = other.content.token;
        mine == other.content
    }
}
