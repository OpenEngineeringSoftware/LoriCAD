//! Placing a block chosen in the Blocks palette: the palette's scale and
//! angle, the angle asked on screen when the palette says so, and the same
//! block offered again after each one when Repeat placement is ticked.
//! Each block placed is its own undo step.

use std::sync::{Arc, Mutex};

use loricad_commands::{Answer, Cancelled, Editor, NumberOptions, PointOptions};
use loricad_content::library::FolderLayer;
use loricad_core::{Attributes, BlockDef, Point};
use loricad_ui::key;
use serde::{Deserialize, Serialize};

use super::library_layer::{layer_in, say_if_hidden};
use super::recent::{note, RecentBlock};
use crate::attribute_prompt::ask_values;
use crate::insert_cmd::{get_factor, placed};

/// The palette's insertion options, kept with the user's settings.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InsertOptions {
    pub scale_x: f64,
    pub scale_y: f64,
    /// Y follows X (the Y field is greyed).
    pub uniform: bool,
    /// The angle is asked after the point, with a rubber band from it.
    pub rotate_on_screen: bool,
    /// The angle used otherwise, in degrees from the coordinate system's X axis.
    pub angle: f64,
    /// After each block, the same block is offered again until Enter.
    pub repeat: bool,
    /// A library block, or the drawing's block of the same name, goes on the
    /// layer of its folder, if it has one, not on the current layer.
    pub library_layer: bool,
}

impl Default for InsertOptions {
    fn default() -> Self {
        Self {
            scale_x: 1.0,
            scale_y: 1.0,
            uniform: true,
            rotate_on_screen: false,
            angle: 0.0,
            repeat: false,
            library_layer: false,
        }
    }
}

/// A scale factor the palette may use: finite and not zero.
pub fn usable_factor(factor: f64) -> bool {
    factor.is_finite() && factor != 0.0
}

impl InsertOptions {
    /// The X and Y factors chosen, before the block's unit is accounted for.
    pub fn scale(&self) -> (f64, f64) {
        let x = if usable_factor(self.scale_x) {
            self.scale_x
        } else {
            1.0
        };
        let y = if self.uniform || !usable_factor(self.scale_y) {
            x
        } else {
            self.scale_y
        };
        (x, y)
    }

    /// The fixed angle in radians, or zero when it is not a number.
    fn angle_radians(&self) -> f64 {
        if self.angle.is_finite() {
            self.angle.to_radians()
        } else {
            0.0
        }
    }
}

/// The palette's options as they are now: the palette writes them each
/// frame and a placement reads them at each step, so a change made in the
/// palette while a block follows the pointer counts for that block.
pub type LiveOptions = Arc<Mutex<InsertOptions>>;

/// The options the palette shows at this moment.
fn now(live: &LiveOptions) -> InsertOptions {
    live.lock().map(|o| *o).unwrap_or_default()
}

/// Where one block goes and how, before its attributes are asked.
pub struct Placement {
    pub at: Point,
    pub scale: (f64, f64),
    pub rotation: f64,
    /// Rotate was chosen at the point prompt: the angle is not asked again.
    turned: bool,
}

/// What was typed at the point prompt for the block being placed; it wins
/// over the palette for that block only.
#[derive(Clone, Copy, Default)]
struct Typed {
    scale: Option<f64>,
    rotation: Option<f64>,
}

impl Typed {
    fn scale(&self, options: &InsertOptions) -> (f64, f64) {
        self.scale.map_or_else(|| options.scale(), |f| (f, f))
    }

    fn rotation(&self, options: &InsertOptions, level: f64) -> f64 {
        self.rotation
            .unwrap_or_else(|| level + options.angle_radians())
    }
}

/// Places `block` (the drawing's) as the palette's options say, once or
/// until Enter; each block placed is noted as `recent`. `folder_layer` is
/// the layer of its folder in the library, for when Library layer is ticked.
pub fn place(
    ed: &mut Editor,
    mut block: Arc<BlockDef>,
    live: LiveOptions,
    recent: RecentBlock,
    folder_layer: Option<FolderLayer>,
) -> Result<(), Cancelled> {
    let ratio = units_of(ed, &block)?;
    loop {
        let Some(placement) = ask_placement(ed, &block, &live, ratio)? else {
            return Ok(());
        };
        let values = ask_values(ed, &block, placement.scale, placement.rotation)?;
        let entity = placed(
            &block,
            placement.at,
            placement.scale,
            placement.rotation,
            values.references,
        );
        let name = block.name.clone();
        let on = wanted_layer(&live, folder_layer.as_ref());
        let layer = on.clone();
        ed.transaction("Insert", move |tx| {
            match &layer {
                Some(layer) => {
                    let layer = layer_in(tx, layer);
                    let attrs = Attributes {
                        layer,
                        ..tx.document().new_object_attributes()
                    };
                    tx.add_with(vec![(entity, attrs)]);
                }
                None => tx.add(entity),
            }
            crate::attribute_prompt::save_numbering(tx, &name, &values.numbering);
            Ok(())
        })?;
        say_if_hidden(ed, on.as_ref())?;
        note(ed, recent.clone());
        if !again(&live) {
            return Ok(());
        }
        // A "+1" tick redefines the block: the next one is placed from the
        // record the drawing holds now, never the one this began with.
        let id = block.id;
        if let Some(current) = ed.read(move |doc| doc.block(id).cloned())? {
            block = current;
        }
    }
}

/// The layer the block being placed goes on: its folder's while Library
/// layer is ticked, `None` for the current one.
pub fn wanted_layer(live: &LiveOptions, folder: Option<&FolderLayer>) -> Option<FolderLayer> {
    folder.filter(|_| now(live).library_layer).cloned()
}

/// Whether Repeat placement is ticked now.
pub fn again(live: &LiveOptions) -> bool {
    now(live).repeat
}

/// The ratio of the block's unit to that of the space drawn in, and the angle of the
/// coordinate system's X axis.
#[derive(Clone, Copy)]
pub struct Ratio {
    units: f64,
    level: f64,
}

pub fn units_of(ed: &Editor, block: &BlockDef) -> Result<Ratio, Cancelled> {
    let units = crate::space_unit::block_ratio(ed, block)?;
    // Level with the coordinate system's X axis, then turned by the palette's angle.
    let level = ed.read(|doc| doc.ccs().angle)?;
    Ok(Ratio { units, level })
}

/// Where the block goes, at what scale (the unit's ratio included) and
/// turn: the point, then the angle on screen if the palette says so.
/// `None` when the user presses Enter at the point.
pub fn ask_placement(
    ed: &Editor,
    block: &Arc<BlockDef>,
    live: &LiveOptions,
    ratio: Ratio,
) -> Result<Option<Placement>, Cancelled> {
    let Ratio { units, level } = ratio;
    let block = &crate::attribute_prompt::with_fresh_defaults(ed, block)?;
    let Some(mut placement) = ask_point(ed, block, live, level, units)? else {
        return Ok(None);
    };
    if now(live).rotate_on_screen && !placement.turned {
        placement.rotation = ask_angle(ed, block, &placement, level, units)?;
    }
    placement.scale = (placement.scale.0 * units, placement.scale.1 * units);
    Ok(Some(placement))
}

/// The insertion point, with Scale and Rotate before it for this block only.
/// `None` when the user presses Enter.
fn ask_point(
    ed: &Editor,
    block: &Arc<BlockDef>,
    live: &LiveOptions,
    level: f64,
    units: f64,
) -> Result<Option<Placement>, Cancelled> {
    let mut typed = Typed::default();
    loop {
        let (shown, options) = (block.clone(), Arc::clone(live));
        let prompt = PointOptions::new(key!("Specify insertion point"))
            .keyword("Scale", "S")
            .keyword("Rotate", "R")
            .ghost_existing(move |at| {
                let options = now(&options);
                let s = typed.scale(&options);
                let r = typed.rotation(&options, level);
                let defaults = shown.new_references(|d| d.default_value.clone());
                vec![placed(&shown, at, (s.0 * units, s.1 * units), r, defaults)]
            });
        match ed.ask_point(prompt)? {
            Answer::Value(at) => {
                let options = now(live);
                return Ok(Some(Placement {
                    at,
                    scale: typed.scale(&options),
                    rotation: typed.rotation(&options, level),
                    turned: typed.rotation.is_some(),
                }));
            }
            Answer::Keyword(k) if k == "Scale" => {
                let current = typed.scale(&now(live)).0;
                let f = get_factor(ed, key!("Specify scale factor for XY axes"), current)?;
                typed.scale = Some(f);
            }
            Answer::Keyword(_) => {
                let current = typed.rotation(&now(live), level);
                let asked = NumberOptions::new(key!("Specify rotation angle")).default(current);
                typed.rotation = Some(ed.get_angle(asked)?);
            }
            Answer::Enter => return Ok(None),
        }
    }
}

/// The angle, shown by a rubber band from the insertion point and the block
/// turning with it; a typed angle works too.
fn ask_angle(
    ed: &Editor,
    block: &Arc<BlockDef>,
    placement: &Placement,
    level: f64,
    units: f64,
) -> Result<f64, Cancelled> {
    let (shown, at) = (block.clone(), placement.at);
    let s = (placement.scale.0 * units, placement.scale.1 * units);
    let asked = NumberOptions::new(key!("Specify rotation angle"))
        .default(level)
        .base(at)
        .ghost_existing(move |pointer| {
            let r = (pointer.y - at.y).atan2(pointer.x - at.x);
            let defaults = shown.new_references(|d| d.default_value.clone());
            vec![placed(&shown, at, s, r, defaults)]
        });
    ed.get_angle(asked)
}
