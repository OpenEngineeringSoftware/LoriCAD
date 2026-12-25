//! The multiline part of an `ATTDEF` or `ATTRIB`, written as AutoCAD 2018
//! writes it: after the attribute's own groups, 71 (2 on an `ATTRIB`, 4 on
//! an `ATTDEF`), 72 0 and the alignment point again, then
//! `101 Embedded Object` and a multiline text body holding the value. The
//! single-line text before it carries an empty value, as AutoCAD's does.
//! The file must be AutoCAD 2007's or later (`version.rs`).

use loricad_core::block::AttributeText;
use loricad_core::{Document, Entity};

use crate::dxf::write::{dxf_name, finite, Out};
use crate::FileError;

/// MTEXT's chunk length.
const CHUNK: usize = 250;

/// The groups after the attribute's own: `contents` is the value as
/// multiline-text contents, `definition` says it is an `ATTDEF`.
pub(super) fn embedded(
    out: &mut Out,
    document: &Document,
    t: &AttributeText,
    contents: &str,
    definition: bool,
) -> Result<(), FileError> {
    let Some(lines) = t.lines else {
        return Ok(());
    };
    let (x, y) = (finite(t.position.x)?, finite(t.position.y)?);
    out.pair(71, if definition { 4 } else { 2 });
    out.pair(72, 0);
    out.point3(11, x, y, 0.0);
    out.pair(101, "Embedded Object");
    out.point3(10, x, y, 0.0);
    out.pair(40, finite(t.height)?);
    out.pair(41, finite(lines.width)?);
    out.pair(46, 0.0);
    let shape = t.projection("");
    out.pair(71, i32::from(shape.attachment.code()));
    // Flow by style, as AutoCAD writes it.
    out.pair(72, 5);
    let chars: Vec<char> = contents.chars().collect();
    let mut chunks = chars.chunks(CHUNK).map(|c| c.iter().collect::<String>());
    let last = chunks.next_back().unwrap_or_default();
    for chunk in chunks {
        out.pair(3, chunk);
    }
    out.pair(1, last);
    let style = document
        .text_style(t.style)
        .map_or_else(|| "Standard".to_owned(), |s| dxf_name(&s.name));
    out.pair(7, style);
    if t.rotation != 0.0 {
        let d = shape.unit_direction();
        out.point3(11, finite(d.0)?, finite(d.1)?, 0.0);
    }
    out.pair(73, 1);
    out.pair(44, 1.0);
    Ok(())
}

/// Whether the drawing has a multiline attribute: a definition, loose or in
/// a block, or an insert's attribute.
pub(super) fn any(document: &Document) -> bool {
    let multiline = |entity: &Entity| match entity {
        Entity::AttributeDefinition(d) => d.text.lines.is_some(),
        Entity::Insert(i) => i.attributes.iter().any(|r| r.text.lines.is_some()),
        _ => false,
    };
    let children = document.blocks().iter().flat_map(|b| &b.entities);
    document.objects().iter().any(|o| multiline(&o.entity))
        || children.into_iter().any(|c| multiline(&c.entity))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use loricad_core::block::attribute_draft::DefinitionDraft;
    use loricad_core::block::{AttributeFlags, AttributeLines, BlockDef, BlockEntity, FieldText};
    use loricad_core::{Attributes, Document, Entity, Insert, LayerId, Point, TextStyleId};

    use crate::dxf::{read, write2000};

    /// A block with a multiline TITLE (wrapping at 40) and a one-line REF,
    /// inserted at (100, 0) turned by `degrees` and scaled by `scale`, the
    /// title holding `value`.
    fn drawing(value: &str, degrees: f64, scale: f64) -> Document {
        let mut doc = Document::default();
        let draft = |tag: &str, multiline: bool| DefinitionDraft {
            tag: tag.into(),
            multiline,
            boundary_width: 40.0,
            default_value: "one\ntwo".into(),
            ..DefinitionDraft::new(AttributeFlags(0), false, 2.5, TextStyleId::STANDARD)
        };
        let defs = [
            draft("title", true)
                .definition(doc.allocate_attribute_definition_id(), Point::new(1.0, 2.0)),
            draft("ref", false).definition(
                doc.allocate_attribute_definition_id(),
                Point::new(1.0, -5.0),
            ),
        ];
        let block = Arc::new(BlockDef {
            unit: Default::default(),
            id: doc.allocate_block_id(),
            name: "Cartouche".into(),
            base: Point::default(),
            description: String::new(),
            entities: defs
                .iter()
                .enumerate()
                .map(|(i, d)| BlockEntity {
                    id: loricad_core::BlockObjectId(i as u64),
                    entity: Entity::AttributeDefinition(Box::new(d.clone())),
                    attrs: Attributes::on_layer(LayerId::DEFAULT),
                })
                .collect(),
            dynamic: None,
        });
        doc.push_block(block.clone());
        let mut insert = Insert::new(block.clone(), Point::new(100.0, 0.0));
        insert.rotation = degrees.to_radians();
        (insert.scale_x, insert.scale_y) = (scale, scale);
        insert.attributes = block.new_references(|d| d.default_value.clone());
        insert.attributes[0].value = FieldText::Literal(value.into());
        doc.add(Entity::Insert(Box::new(insert)));
        doc
    }

    fn written(doc: &Document) -> String {
        String::from_utf8(write2000::write(doc).unwrap().bytes).unwrap()
    }

    /// The groups of the first `name` record, as (code, value).
    fn record(text: &str, name: &str) -> Vec<(i32, String)> {
        let lines: Vec<&str> = text.split("\r\n").collect();
        let pairs: Vec<(i32, String)> = lines
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[code, value]| (code.trim().parse().unwrap(), value.trim().to_owned()))
            .collect();
        let at = pairs
            .iter()
            .position(|(c, v)| *c == 0 && v == name)
            .unwrap();
        pairs[at + 1..]
            .iter()
            .take_while(|(c, _)| *c != 0)
            .cloned()
            .collect()
    }

    fn insert_of(doc: &Document) -> Insert {
        doc.model_objects()
            .find_map(|o| match &o.entity {
                Entity::Insert(i) => Some((**i).clone()),
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn a_multiline_attribute_comes_back_as_it_went_out() {
        let value = "{\\L\u{e9}t\u{e9}}\\Ptwo";
        let doc = drawing(value, 0.0, 1.0);
        let back = read::read(written(&doc).as_bytes()).unwrap();
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        back.document.validate().unwrap();
        let (before, after) = (insert_of(&doc), insert_of(&back.document));
        assert_eq!(after.attributes[0].value, FieldText::Literal(value.into()));
        assert_eq!(
            after.attributes[0].text.lines,
            Some(AttributeLines { width: 40.0 })
        );
        assert_eq!(after.attributes[1].text.lines, None);
        assert_eq!(after.attributes[1].value, before.attributes[1].value);
        let (_, title) = after.block.attribute_definitions().next().unwrap();
        assert_eq!(title.default_value, FieldText::Literal("one\\Ptwo".into()));
        assert_eq!(title.text.lines, Some(AttributeLines { width: 40.0 }));
    }

    #[test]
    fn the_groups_are_those_autocad_writes_in_a_2007_file() {
        let doc = drawing("a\\Pb", 0.0, 1.0);
        let notes = write2000::write(&doc).unwrap().notes;
        assert!(
            notes.iter().any(|n| n.starts_with("Multiline attributes")),
            "{notes:?}"
        );
        let text = written(&doc);
        assert!(
            text.contains("$ACADVER\r\n  1\r\nAC1021"),
            "AutoCAD 2007's file"
        );
        let attrib = record(&text, "ATTRIB");
        let codes: Vec<i32> = attrib.iter().map(|(c, _)| *c).collect();
        let tail = [
            280, 2, 70, 280, 71, 72, 11, 21, 31, 101, 10, 20, 30, 40, 41, 46, 71, 72, 1, 7, 73, 44,
        ];
        assert!(codes.ends_with(&tail), "{codes:?}");
        let value = |code: i32| {
            attrib
                .iter()
                .filter(|(c, _)| *c == code)
                .map(|(_, v)| v.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(value(1), ["", "a\\Pb"], "the single-line value is empty");
        assert_eq!(value(71), ["2", "1"], "multiline, then attached top left");
        assert_eq!(value(41), ["40"]);
        let attdef = record(&text, "ATTDEF");
        assert!(attdef.contains(&(71, "4".into())), "{attdef:?}");
    }

    #[test]
    fn a_turned_and_scaled_insert_writes_its_direction_and_wider_box() {
        let text = written(&drawing("x", 30.0, 1.5));
        let attrib = record(&text, "ATTRIB");
        let after = attrib.iter().position(|(c, _)| *c == 101).unwrap();
        let body = &attrib[after..];
        assert!(body.contains(&(41, "60".into())), "{body:?}");
        let x = body
            .iter()
            .find(|(c, _)| *c == 11)
            .map(|(_, v)| v.parse::<f64>().unwrap());
        assert!((x.unwrap() - 30f64.to_radians().cos()).abs() < 1e-9);
        let back = read::read(text.as_bytes()).unwrap();
        let r = &insert_of(&back.document).attributes[0];
        assert_eq!(r.text.lines, Some(AttributeLines { width: 40.0 }));
        assert!(r.text.rotation.abs() < 1e-9, "in the block's coordinates");
    }

    #[test]
    fn a_left_justified_one_carries_its_alignment_point_where_it_is_drawn() {
        let text = written(&drawing("x", 30.0, 1.0));
        let attrib = record(&text, "ATTRIB");
        let subclass = attrib
            .iter()
            .position(|(_, v)| v == "AcDbAttribute")
            .unwrap();
        let own = &attrib[..subclass];
        let x = |code: i32| {
            own.iter()
                .find(|(c, _)| *c == code)
                .map(|(_, v)| v.parse::<f64>().unwrap())
        };
        // The title sits at (1, 2) in the block, inserted at (100, 0) turned by 30 degrees.
        let (sin, cos) = 30f64.to_radians().sin_cos();
        assert!(
            (x(11).unwrap() - (100.0 + cos - 2.0 * sin)).abs() < 1e-9,
            "{own:?}"
        );
        assert!((x(21).unwrap() - (sin + 2.0 * cos)).abs() < 1e-9, "{own:?}");
        let back = read::read(text.as_bytes()).unwrap();
        let r = &insert_of(&back.document).attributes[0];
        assert!((r.text.position.x - 1.0).abs() < 1e-9 && (r.text.position.y - 2.0).abs() < 1e-9);
    }

    #[test]
    fn a_long_value_is_cut_into_chunks() {
        let long = "x".repeat(600);
        let text = written(&drawing(&long, 0.0, 1.0));
        let attrib = record(&text, "ATTRIB");
        assert_eq!(attrib.iter().filter(|(c, _)| *c == 3).count(), 2);
        let back = read::read(text.as_bytes()).unwrap();
        assert_eq!(
            insert_of(&back.document).attributes[0].value,
            FieldText::Literal(long)
        );
    }
}
