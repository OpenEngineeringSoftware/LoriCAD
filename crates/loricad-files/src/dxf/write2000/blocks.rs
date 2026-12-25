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

/// The id of a piece written inside a block: a drawn picture or a child of
/// a definition. No object of the drawing has it, so no handle kept for one
/// is found under it (0 is the first object's).
pub(super) const NO_OBJECT: EntityId = EntityId(u64::MAX);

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
                for entity in pieces(&child.entity) {
                    let object = Object::new(NO_OBJECT, entity, child.attrs.clone(), None);
                    write_object(out, h, ids, document, &object, record, false)?;
                }
            }
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    use loricad_core::{
        DimStyle, Dimension, Document, Entity, Layout, Object, Point, Table, TextStyleId,
    };

    use crate::dxf::write2000;

    /// Every handle of the file, in the file's order. A DIMSTYLE has its own
    /// in group 105.
    fn handles(document: &Document) -> Vec<String> {
        let bytes = write2000::write(document).unwrap().bytes;
        let text = String::from_utf8(bytes).unwrap();
        let lines: Vec<&str> = text.split("\r\n").collect();
        let mut name = "";
        let mut found = Vec::new();
        for [code, value] in lines.as_chunks::<2>().0 {
            match code.trim() {
                "0" => name = value,
                "5" if !name.is_empty() && name != "DIMSTYLE" => {
                    found.push((*value).to_owned());
                    name = "";
                }
                "105" => found.push((*value).to_owned()),
                _ => {}
            }
        }
        found
    }

    /// AutoCAD refuses the whole file for a handle used twice.
    #[test]
    fn a_picture_does_not_take_the_handle_of_the_first_object() {
        let p = Point::new;
        let mut doc = Document::default();
        let (layout, viewport): (Layout, _) = doc.new_layout("Layout1", 420.0, 297.0);
        let sheet = layout.id;
        doc.set_layouts(vec![layout]);
        doc.push_viewport(sheet, viewport);
        let first: &Object = &doc.objects()[0];
        assert!(matches!(first.entity, Entity::Viewport(_)));
        assert_eq!(first.id, loricad_core::EntityId(0));
        let style = DimStyle::default();
        let dimension = Dimension::linear(p(0.0, 0.0), p(30.0, 0.0), p(15.0, 10.0), 0.0, &style);
        doc.add(Entity::Dimension(Box::new(dimension)));
        let table = Table::new(p(0.0, 90.0), 2, 2, 8.0, 30.0, 2.5, TextStyleId::STANDARD);
        doc.add(Entity::Table(Box::new(table)));

        let handles = handles(&doc);
        let unique: std::collections::HashSet<&String> = handles.iter().collect();
        assert!(handles.len() > 20, "{handles:?}");
        assert_eq!(unique.len(), handles.len(), "{handles:?}");
    }
}
