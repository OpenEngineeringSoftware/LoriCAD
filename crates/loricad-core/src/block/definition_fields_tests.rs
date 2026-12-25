use super::*;
use crate::block::attribute::{AttributeDefinitionId, AttributeFlags, AttributeText};
use crate::block::{
    update_all_fields, update_fields, BlockEntity, DataField, FieldRun, Insert, ObjectProperty,
};
use crate::{Attributes, BlockObjectId, LayerId, Point, TextStyleId};

fn field_text(field: DataField) -> FieldText {
    FieldText::Runs(vec![
        FieldRun::Literal("F: ".into()),
        FieldRun::Field(field),
    ])
}

fn definition(id: u64, tag: &str, flags: u16, value: FieldText) -> BlockEntity {
    BlockEntity::new(
        BlockObjectId(id),
        Entity::AttributeDefinition(Box::new(AttributeDefinition {
            id: AttributeDefinitionId(id),
            tag: tag.into(),
            prompt: String::new(),
            default_value: value,
            flags: AttributeFlags(flags),
            lock_position: true,
            field_length: 0,
            numbered: false,
            text: AttributeText::new(Point::default(), 2.5, TextStyleId::STANDARD),
        })),
        Attributes::on_layer(LayerId::DEFAULT),
    )
}

fn block(id: u64, name: &str, entities: Vec<BlockEntity>) -> BlockDef {
    BlockDef {
        unit: Default::default(),
        id: BlockId(id),
        name: name.into(),
        base: Point::default(),
        description: String::new(),
        entities,
        dynamic: None,
    }
}

fn file(name: &str) -> FieldContext {
    FieldContext {
        file_name: Some(name.into()),
        ..FieldContext::default()
    }
}

/// The value of the first attribute definition of `block`.
fn value(block: &BlockDef) -> String {
    let first = block.attribute_definitions().next();
    first.map_or_else(String::new, |(_, d)| d.default_value.display())
}

/// A drawing with block "Stamp", whose constant attribute shows the file
/// name, one insert of it, and one of "Sheet", a block that holds it.
fn stamped() -> (Document, EntityId, EntityId) {
    let constant = definition(
        1,
        "FILE",
        AttributeFlags::CONSTANT,
        field_text(DataField::file_name()),
    );
    let stamp = Arc::new(block(1, "Stamp", vec![constant]));
    let inner = Insert::new(stamp.clone(), Point::default());
    let held = BlockEntity::new(
        BlockObjectId(1),
        Entity::Insert(Box::new(inner.clone())),
        Attributes::on_layer(LayerId::DEFAULT),
    );
    let sheet = Arc::new(block(2, "Sheet", vec![held]));
    let mut doc = Document::default();
    doc.set_blocks(vec![stamp, sheet.clone()]);
    let direct = doc.add(Entity::Insert(Box::new(inner)));
    let nested = doc.add(Entity::Insert(Box::new(Insert::new(
        sheet,
        Point::default(),
    ))));
    (doc, direct, nested)
}

fn apply(doc: &mut Document, update: FieldUpdate) {
    if let Some(blocks) = update.blocks {
        doc.set_blocks(blocks);
    }
    for (id, entity) in update.edits {
        doc.replace(id, entity);
    }
}

#[test]
fn a_default_is_evaluated_for_the_insert_and_the_block_is_left_alone() {
    let def = definition(1, "A", 0, field_text(DataField::file_name()));
    let original = Arc::new(block(1, "B", vec![def]));
    let before = (*original).clone();
    let fresh = original.with_fresh_defaults(&Document::default(), &file("plan.lcad"));
    assert_eq!(value(&fresh), "F: plan.lcad");
    assert_eq!(*original, before);
    let plain = Arc::new(block(2, "P", vec![definition(1, "A", 0, "text".into())]));
    let same = plain.with_fresh_defaults(&Document::default(), &file("plan.lcad"));
    assert!(Arc::ptr_eq(&plain, &same), "nothing to evaluate");
}

#[test]
fn a_field_from_another_drawing_never_reads_an_object_of_this_one() {
    let circle = |radius| Entity::Circle {
        center: Point::default(),
        radius,
    };
    let mut theirs = Document::default();
    let id = theirs.add(circle(2.0));
    let radius = DataField::object_property(id, ObjectProperty::Radius)
        .evaluated(&theirs, &FieldContext::default());
    let source = Arc::new(block(
        1,
        "B",
        vec![definition(1, "A", 0, field_text(radius))],
    ));
    let shown = value(&source);
    // An object of the same id, but another circle.
    let mut ours = Document::default();
    assert_eq!(ours.add(circle(9.0)), id);
    let brought = source.with_unresolved_fields();
    let fresh = brought.with_fresh_defaults(&ours, &FieldContext::default());
    assert_eq!(value(&fresh), shown, "the last value is kept");
}

#[test]
fn a_constant_field_is_updated_in_its_block_and_every_insert_draws_it() {
    let (mut doc, direct, nested) = stamped();
    let update = update_all_fields(&doc, &file("plan.lcad"));
    assert_eq!((update.found, update.changed, update.failed), (1, 1, 0));
    assert!(!update.is_empty());
    apply(&mut doc, update);
    assert_eq!(doc.validate(), Ok(()));
    let Some(Entity::Insert(i)) = doc.get(direct) else {
        panic!("an insert")
    };
    assert_eq!(value(&i.block), "F: plan.lcad");
    let Some(Entity::Insert(i)) = doc.get(nested) else {
        panic!("an insert")
    };
    let Entity::Insert(inner) = &i.block.entities[0].entity else {
        panic!("a nested insert")
    };
    assert_eq!(value(&inner.block), "F: plan.lcad");
    assert!(update_all_fields(&doc, &file("plan.lcad")).is_empty());
}

#[test]
fn updating_some_objects_looks_only_at_the_blocks_they_hold() {
    let (mut doc, direct, nested) = stamped();
    let line = doc.add(Entity::Line {
        start: Point::default(),
        end: Point::new(1.0, 0.0),
    });
    assert_eq!(update_fields(&doc, &[line], &file("a")).found, 0);
    let update = update_fields(&doc, &[nested], &file("a"));
    assert_eq!((update.found, update.changed), (1, 1));
    let ids: Vec<EntityId> = update.edits.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, [direct, nested], "all inserts share the definition");
}

#[test]
fn an_insert_with_a_field_of_its_own_and_a_changed_block_gets_both() {
    let entities = vec![
        definition(
            1,
            "C",
            AttributeFlags::CONSTANT,
            field_text(DataField::file_name()),
        ),
        definition(2, "A", 0, field_text(DataField::file_name())),
    ];
    let both = Arc::new(block(1, "Both", entities));
    let mut insert = Insert::new(both.clone(), Point::default());
    insert.attributes = both.new_references(|d| d.default_value.clone());
    let mut doc = Document::default();
    doc.set_blocks(vec![both]);
    let id = doc.add(Entity::Insert(Box::new(insert)));
    let update = update_all_fields(&doc, &file("plan.lcad"));
    assert_eq!((update.found, update.changed), (2, 2));
    assert_eq!(update.edits.len(), 1);
    apply(&mut doc, update);
    let Some(Entity::Insert(i)) = doc.get(id) else {
        panic!("an insert")
    };
    assert_eq!(value(&i.block), "F: plan.lcad");
    assert_eq!(i.attributes[0].value.display(), "F: plan.lcad");
    assert_eq!(doc.validate(), Ok(()));
}
