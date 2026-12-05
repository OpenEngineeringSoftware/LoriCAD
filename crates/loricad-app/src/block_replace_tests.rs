use std::sync::Arc;

use loricad_commands::SetBlocks;
use loricad_core::{BlockDef, BlockId, Entity, EntityKind, Insert, Point};

use crate::attribute_test_util::{attributed_insert, definition, values};
use crate::state::AppState;

/// Adds block "Tag" (id 2, attributes B and C) beside "Label".
fn add_tag(state: &mut AppState) {
    let label = state.session().document().blocks()[0].clone();
    let tag = Arc::new(BlockDef {
        unit: Default::default(),
        id: BlockId(2),
        name: "Tag".into(),
        base: Point::default(),
        description: String::new(),
        entities: vec![definition(3, "b", 0), definition(4, "C", 0)],
        dynamic: None,
    });
    state.perform(SetBlocks::new("Block", vec![label, tag]));
}

fn insert(state: &AppState, id: loricad_core::EntityId) -> Insert {
    match state.session().document().get(id) {
        Some(Entity::Insert(i)) => (**i).clone(),
        _ => panic!("an insert"),
    }
}

#[test]
fn the_selected_references_become_the_chosen_block_in_one_undo_step() {
    let (mut state, id) = attributed_insert();
    add_tag(&mut state);
    state.select_ids([id], false);
    state.set_attribute_value("B", "kept", None);
    state.replace_block(BlockId(2), None);
    let i = insert(&state, id);
    assert_eq!(i.block.name, "Tag");
    assert_eq!(i.insertion, Point::new(10.0, 10.0));
    assert_eq!(values(&state, id), ["kept", "dflt"]);
    assert_eq!(state.session().document().validate(), Ok(()));
    state.undo();
    assert_eq!(insert(&state, id).block.name, "Label");
    assert_eq!(values(&state, id), ["dflt", "kept"]);
}

#[test]
fn the_same_block_or_a_kind_that_is_not_shown_changes_nothing() {
    let (mut state, id) = attributed_insert();
    add_tag(&mut state);
    state.select_ids([id], false);
    let before = state.session().revision();
    state.replace_block(BlockId(1), None);
    state.replace_block(BlockId(2), Some(EntityKind::Line));
    state.replace_block(BlockId(99), None);
    assert_eq!(state.session().revision(), before);
}
