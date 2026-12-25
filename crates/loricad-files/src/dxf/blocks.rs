//! What DXF export says about blocks beside what it writes.

use loricad_core::{Document, Entity};

/// How many attributes hold data fields, in the drawing and in its blocks:
/// definitions by their default, and those of block references by their value.
pub(super) fn attributes_with_fields(document: &Document) -> usize {
    let loose = document.objects().iter().map(|o| &o.entity);
    let in_blocks = document
        .blocks()
        .iter()
        .flat_map(|b| b.entities.iter().map(|e| &e.entity));
    loose
        .chain(in_blocks)
        .map(|entity| match entity {
            Entity::AttributeDefinition(d) => usize::from(d.default_value.has_fields()),
            Entity::Insert(i) => i.attributes.iter().filter(|r| r.value.has_fields()).count(),
            _ => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use loricad_core::block::{
        AttributeDefinition, AttributeFlags, AttributeLines, AttributeText, DataField, FieldRun,
        FieldText, FieldValue,
    };
    use loricad_core::{Attributes, BlockDef, BlockEntity, Insert, LayerId, Point};

    use super::*;
    use crate::FileFormat;

    /// A drawing with one insert of a block holding the attribute NAME, whose
    /// value is `value`.
    fn attributed(value: FieldText) -> Document {
        attributed_in(value, loricad_core::InsertUnits::UNITLESS)
    }

    fn attributed_in(value: FieldText, unit: loricad_core::InsertUnits) -> Document {
        built(value, unit, |_| {})
    }

    /// As [`attributed`], with the definition changed by `change`.
    fn attributed_with(
        value: FieldText,
        change: impl FnOnce(&mut AttributeDefinition),
    ) -> Document {
        built(value, loricad_core::InsertUnits::UNITLESS, change)
    }

    fn built(
        value: FieldText,
        unit: loricad_core::InsertUnits,
        change: impl FnOnce(&mut AttributeDefinition),
    ) -> Document {
        let mut doc = Document::default();
        let mut def = AttributeDefinition {
            id: doc.allocate_attribute_definition_id(),
            tag: "NAME".into(),
            prompt: String::new(),
            default_value: "n/a".into(),
            flags: AttributeFlags(0),
            lock_position: false,
            field_length: 0,
            numbered: false,
            text: AttributeText::new(
                Point::new(0.0, 1.0),
                1.0,
                loricad_core::TextStyleId::STANDARD,
            ),
        };
        change(&mut def);
        let block = Arc::new(BlockDef {
            unit,
            id: doc.allocate_block_id(),
            name: "Tag".into(),
            base: Point::new(0.0, 0.0),
            description: String::new(),
            entities: vec![BlockEntity {
                id: loricad_core::BlockObjectId(0),
                entity: Entity::AttributeDefinition(Box::new(def)),
                attrs: Attributes::on_layer(LayerId::DEFAULT),
            }],
            dynamic: None,
        });
        doc.push_block(block.clone());
        let mut insert = Insert::new(block.clone(), Point::new(5.0, 5.0));
        insert.attributes = block.new_references(|_| value.clone());
        doc.add(Entity::Insert(Box::new(insert)));
        doc
    }

    /// "File: " and a field that shows `value`.
    fn file_field(value: Option<&str>) -> FieldText {
        let mut field = DataField::file_name();
        field.cached = value.map(|v| FieldValue::Text(v.into()));
        FieldText::Runs(vec![
            FieldRun::Literal("File: ".into()),
            FieldRun::Field(field),
        ])
    }

    /// `doc` written and read back: the value of its insert's attribute, that
    /// of the block's definition, and the notes about fields.
    fn round_trip(doc: &Document) -> (FieldText, FieldText, Vec<String>) {
        let encoded = crate::DxfFormat.write(doc).unwrap();
        let back = crate::DxfFormat.read(&encoded.bytes).unwrap().document;
        let value = back
            .objects()
            .iter()
            .find_map(|o| match &o.entity {
                Entity::Insert(i) => Some(i.attributes[0].value.clone()),
                _ => None,
            })
            .unwrap();
        let block = back.blocks().first().unwrap();
        let (_, definition) = block.attribute_definitions().next().unwrap();
        let mut notes = encoded.notes;
        notes.retain(|n| n.contains("data field"));
        (value, definition.default_value.clone(), notes)
    }

    #[test]
    fn a_field_in_an_attribute_is_written_as_its_value() {
        let doc = attributed(file_field(Some("plan.dxf")));
        let (value, _, notes) = round_trip(&doc);
        assert_eq!(value, FieldText::from("File: plan.dxf"));
        assert_eq!(
            notes,
            ["1 attribute held data fields, which the DXF file does not keep: written as the text shown."]
        );
        let (value, _, _) = round_trip(&attributed(file_field(None)));
        assert_eq!(value, FieldText::from("File: ####"), "no value yet");
    }

    #[test]
    fn a_field_in_a_definition_and_in_a_multiline_attribute_is_written_too() {
        let doc = attributed_with(file_field(Some("{a}.dxf")), |d| {
            d.default_value = file_field(Some("b.dxf"));
            d.text.lines = Some(AttributeLines { width: 0.0 });
        });
        let (value, default, notes) = round_trip(&doc);
        assert_eq!(value, FieldText::from("File: \\{a\\}.dxf"));
        assert_eq!(default, FieldText::from("File: b.dxf"));
        assert!(notes[0].starts_with("2 attributes held"), "{notes:?}");
    }

    #[test]
    fn a_blocks_units_survive_a_dxf_round_trip() {
        let doc = attributed_in(
            "Bob".into(),
            loricad_core::InsertUnits::from_code(5).unwrap(),
        );
        let bytes = crate::DxfFormat.write(&doc).unwrap().bytes;
        let back = crate::DxfFormat.read(&bytes).unwrap().document;
        let unit = back.blocks().first().unwrap().unit;
        assert_eq!(unit.label(), "Centimeters");
    }

    #[test]
    fn plain_values_are_not_fields() {
        let (value, _, notes) = round_trip(&attributed("Bob".into()));
        assert_eq!(value, FieldText::from("Bob"));
        assert!(notes.is_empty(), "{notes:?}");
    }
}
