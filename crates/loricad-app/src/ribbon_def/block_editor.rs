//! The Block Editor's contextual tab: the block being edited (its name, and
//! its unit, which can be changed there), saving it, as itself or under
//! another name (`BSAVEAS`), its attributes, its dynamic parameters and
//! actions, and closing the editor.

use loricad_ui::icons;
use loricad_ui::ribbon::{Cell, Column, Item, Panel, Tab};

use super::BLOCK_EDITOR_TAB;

/// The name of the block being edited, drawn by the app in its slot.
pub const BLOCK_NAME: &str = "block.name";
/// The list of the block's unit, drawn by the app in its slot.
pub const BLOCK_UNIT: &str = "block.unit";
/// Width of both: the room their row leaves the block options to come
/// (description, scale uniformly, allow exploding).
pub const BLOCK_SLOT_W: f32 = 220.0;

pub(super) fn block_editor() -> Tab {
    let slot = |id| {
        vec![Cell::Slot {
            id,
            width: BLOCK_SLOT_W,
        }]
    };
    Tab {
        title: BLOCK_EDITOR_TAB,
        panels: vec![
            Panel {
                title: "Block",
                columns: vec![Column::Rows(vec![slot(BLOCK_NAME), slot(BLOCK_UNIT)])],
                ..Default::default()
            },
            Panel {
                title: "Open/Save",
                columns: vec![
                    Column::Large(Item::new("block.save", "Save Block", icons::BLOCK_SAVE)),
                    Column::Large(Item::new(
                        "block.save_as",
                        "Save Block As",
                        icons::BLOCK_SAVE_AS,
                    )),
                ],
                ..Default::default()
            },
            Panel {
                title: "Attributes",
                columns: vec![Column::Large(Item::new(
                    "block.attdef",
                    "Define Attributes",
                    icons::BLOCK_ATTDEF,
                ))],
                ..Default::default()
            },
            Panel {
                title: "Dynamic",
                columns: vec![
                    Column::Large(Item::new(
                        "block.parameter",
                        "Parameter",
                        icons::BLOCK_PARAMETER,
                    )),
                    Column::Large(Item::new("block.action", "Action", icons::BLOCK_ACTION)),
                    Column::Large(Item::new(
                        "block.actionset",
                        "Action Objects",
                        icons::BLOCK_ACTIONSET,
                    )),
                ],
                ..Default::default()
            },
            Panel {
                title: "Close",
                columns: vec![Column::Large(Item::new(
                    "block.close",
                    "Close Block Editor",
                    icons::BLOCK_CLOSE,
                ))],
                ..Default::default()
            },
        ],
        contextual: true,
        collapse_first: vec![],
    }
}
