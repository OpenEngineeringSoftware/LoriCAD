//! The user's block definitions as `BLOCK` ... `ENDBLK` in the BLOCKS
//! section, each with its block record in the table. What a block holds is
//! written as it is, with its own insert records; a dimension or leader in a
//! block is written as the pieces it draws, since the pictures and
//! annotation handles those need are kept for the drawing's own objects.

use loricad_core::{BlockDef, Document, Entity, EntityId, Object};

use super::entities::write_object;
use super::{block_at, Handles, Ids};
use crate::dxf::write::Out;
use crate::FileError;

/// What stands for `entity` inside a block.
fn pieces(entity: &Entity) -> Vec<Entity> {
    match entity {
        Entity::Dimension(d) => d.picture(),
        Entity::Leader(l) => l.picture(),
        Entity::MLeader(m) => m.picture(),
        Entity::Table(t) => t.picture(),
        other => vec![other.clone()],
    }
}

/// One definition.
pub(super) fn write_definition(
    out: &mut Out,
    h: &mut Handles,
    ids: &Ids,
    document: &Document,
    def: &BlockDef,
) -> Result<(), FileError> {
    let Some(&record) = ids.blocks.get(&def.id) else {
        return Ok(());
    };
    if let Some(xref) = document.xref(def.id) {
        // The reference, not its contents: an empty xref block with its
        // saved path, attach/overlay flag, and whether it is loaded
        // (resolved, 32) or unloaded by the user.
        let flags =
            4 | if xref.kind.is_overlay() { 8 } else { 0 } | if xref.is_loaded() { 32 } else { 0 };
        return block_at(
            out,
            h,
            (&def.name, &def.description),
            (record, def.base),
            (flags, xref.unloaded),
            &xref.path,
            |_, _| Ok(()),
        );
    }
    block_at(
        out,
        h,
        (&def.name, &def.description),
        (record, def.base),
        (i32::from(def.name.starts_with("*D")), false),
        "",
        |out, h| {
            for child in &def.entities {
                // Nothing but an image is looked up under its id.
                let id = ids.images.in_block(def.id, child);
                let id = id.unwrap_or(EntityId(u64::MAX));
                for entity in pieces(&child.entity) {
                    let object = Object::new(id, entity, child.attrs.clone(), None);
                    write_object(out, h, ids, document, &object, record, false)?;
                }
            }
            Ok(())
        },
    )
}
