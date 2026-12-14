//! The text inside block definitions and external references.

use std::collections::BTreeMap;

use super::scan::Reach;
use crate::spell::{slots_of, with_slot_text, Slot, TextForm};
use crate::{BlockDef, BlockId, BlockObjectId, Document, Entity};

/// A piece of text inside a block definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockItem {
    pub block: BlockId,
    pub name: String,
    /// The reference this definition belongs to (the id of its root block),
    /// or `None` for a block of the drawing itself. Text in a reference
    /// is read from another file, so it can be found but never changed.
    pub xref: Option<BlockId>,
    pub object: BlockObjectId,
    pub slot: Slot,
    pub form: TextForm,
    pub contents: String,
}

/// The text of the block definitions `reach` asks for: the drawing's own
/// (`reach.blocks`) and those of external references (`reach.xrefs`).
/// Anonymous blocks (`*D1`, `*U2`: dimensions and dynamic block copies) are
/// not read.
pub fn block_items(doc: &Document, reach: Reach) -> Vec<BlockItem> {
    let mut out = Vec::new();
    let mut read = |def: &BlockDef, xref: Option<BlockId>| {
        if def.name.starts_with('*') {
            return;
        }
        for child in &def.entities {
            for (slot, form, contents) in slots_of(&child.entity) {
                if contents.trim().is_empty() || !reach.kinds.allows(slot) {
                    continue;
                }
                out.push(BlockItem {
                    block: def.id,
                    name: def.name.clone(),
                    xref,
                    object: child.id,
                    slot,
                    form,
                    contents: contents.to_owned(),
                });
            }
        }
    };
    for def in doc.blocks() {
        if doc.is_xref_block(def.id) {
            if reach.xrefs {
                read(def, Some(def.id));
            }
        } else if reach.blocks {
            read(def, None);
        }
    }
    if reach.xrefs {
        for xref in doc.xrefs() {
            for def in &xref.blocks {
                read(def, Some(xref.block));
            }
        }
    }
    out
}

/// Where in a block definition text is to be put.
pub type BlockEdits = BTreeMap<BlockId, Vec<(BlockObjectId, Slot, String)>>;

/// `def` with the text of each `(object, slot)` replaced, or `None` when
/// something it names is not there.
pub fn with_block_text(
    def: &BlockDef,
    edits: &[(BlockObjectId, Slot, String)],
) -> Option<BlockDef> {
    let mut out = def.clone();
    for (object, slot, contents) in edits {
        let child = out.entities.iter_mut().find(|c| c.id == *object)?;
        child.entity = with_slot_text(&child.entity, *slot, contents.clone())?;
    }
    Some(out)
}

/// The entity of a block definition that holds `object`.
pub fn block_entity(def: &BlockDef, object: BlockObjectId) -> Option<&Entity> {
    def.entities
        .iter()
        .find(|c| c.id == object)
        .map(|c| &c.entity)
}
