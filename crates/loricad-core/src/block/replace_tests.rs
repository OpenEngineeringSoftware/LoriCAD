use std::sync::Arc;

use crate::block::attribute::{AttributeDefinitionId, AttributeFlags, AttributeText};
use crate::block::{AttributeDefinition, BlockDef, BlockEntity, DynamicInstanceState, FieldText};
use crate::{Attributes, BlockId, Entity, Insert, LayerId, Point, TextStyleId};

fn def(id: u64, tag: &str, flags: u16, default: &str) -> BlockEntity {
    BlockEntity {
        id: crate::BlockObjectId(id),
        entity: Entity::AttributeDefinition(Box::new(AttributeDefinition {
            id: AttributeDefinitionId(id),
            tag: tag.into(),
            prompt: String::new(),
            default_value: FieldText::from(default),
            flags: AttributeFlags(flags),
            lock_position: false,
            field_length: 0,
            numbered: false,
            text: AttributeText::new(Point::default(), 1.0, TextStyleId::STANDARD),
        })),
        attrs: Attributes::on_layer(LayerId::DEFAULT),
    }
}

fn block(id: u64, name: &str, entities: Vec<BlockEntity>) -> Arc<BlockDef> {
    Arc::new(BlockDef {
        unit: Default::default(),
        id: BlockId(id),
        name: name.into(),
        base: Point::new(5.0, 5.0),
        description: String::new(),
        entities,
        dynamic: None,
    })
}

fn values(i: &Insert) -> Vec<(String, String)> {
    i.attributes
        .iter()
        .map(|r| (r.tag.clone(), r.value.display()))
        .collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(a, b)| ((*a).into(), (*b).into()))
        .collect()
}

#[test]
fn placement_is_kept_mirror_included() {
    let old = block(1, "Door-70", Vec::new());
    let mut i = Insert::new(old, Point::new(10.0, 20.0));
    i.scale_x = -2.0;
    i.scale_y = 3.0;
    i.rotation = 0.5;
    let new = block(2, "Door-80", Vec::new());
    let r = i.replaced_by(new.clone());
    assert!(Arc::ptr_eq(&r.block, &new));
    assert_eq!(r.insertion, Point::new(10.0, 20.0));
    assert_eq!((r.scale_x, r.scale_y, r.rotation), (-2.0, 3.0, 0.5));
}

#[test]
fn shared_tags_keep_their_values_new_ones_get_defaults_old_ones_go() {
    let old = block(1, "A", vec![def(1, "REF", 0, "r0"), def(2, "OLD", 0, "o0")]);
    let mut i = Insert::new(old.clone(), Point::default());
    i.attributes = old.new_references(|d| d.default_value.clone());
    i.attributes[0].value = "D12".into();
    i.attributes[1].value = "gone".into();
    let new = block(
        2,
        "B",
        vec![
            def(5, "NEW", 0, "n0"),
            def(6, "ref", 0, "r1"),
            def(7, "CONST", AttributeFlags::CONSTANT, "c"),
        ],
    );
    let r = i.replaced_by(new);
    // Tags compare case aside; the reference takes the new definition's tag.
    assert_eq!(values(&r), pairs(&[("NEW", "n0"), ("ref", "D12")]));
    assert_eq!(r.attributes[1].source, Some(AttributeDefinitionId(6)));
}

#[test]
fn a_repeated_tag_hands_its_values_out_in_order() {
    let old = block(1, "A", vec![def(1, "X", 0, "a"), def(2, "X", 0, "b")]);
    let mut i = Insert::new(old.clone(), Point::default());
    i.attributes = old.new_references(|d| d.default_value.clone());
    let new = block(2, "B", vec![def(1, "X", 0, "-"), def(2, "X", 0, "-")]);
    assert_eq!(
        values(&i.replaced_by(new)),
        pairs(&[("X", "a"), ("X", "b")])
    );
}

#[test]
fn dynamic_values_start_from_the_new_blocks_defaults() {
    let old = block(1, "A", Vec::new());
    let mut i = Insert::new(old, Point::default());
    i.dynamic = Some(Box::<DynamicInstanceState>::default());
    let r = i.replaced_by(block(2, "B", Vec::new()));
    assert!(r.dynamic.is_none());
    assert!(r.is_valid());
}
