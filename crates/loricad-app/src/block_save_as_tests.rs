use loricad_core::{Entity, InsertUnits, Point};

use super::*;
use crate::block_cmd::define_block;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A drawing with block `name` (a 2 by 1 rectangle at (10, 10)), converted
/// to one reference.
fn add_block(state: &mut AppState, name: &str, x: f64) {
    state.add_entity(Entity::Rectangle {
        min: p(x, 10.0),
        max: p(x + 2.0, 11.0),
    });
    state.docs[state.active].selection.clear();
    let last = state.session().document().objects().last().map(|o| o.id);
    state.docs[state.active].selection.extend(last);
    state.start_command("BLOCK", define_block);
    state.settle_command();
    for answer in [name, &format!("{x},10")] {
        state.cmd_submit(answer);
        state.settle_command();
    }
}

/// Blocks "Box" and "Other", the Block Editor open on "Box" with a circle
/// added.
fn editing_box() -> AppState {
    let mut state = AppState::new();
    add_block(&mut state, "Box", 10.0);
    add_block(&mut state, "Other", 50.0);
    let id = state.session().document().block_named("Box").unwrap().id;
    state.open_block_editor(id);
    state.add_entity(Entity::Circle {
        center: p(1.0, 0.5),
        radius: 0.25,
    });
    state
}

fn block_len(state: &AppState, name: &str) -> usize {
    let doc = &state.docs[state.active];
    doc.drawing()
        .document()
        .block_named(name)
        .map_or(0, |b| b.entities.len())
}

#[test]
fn save_as_makes_a_new_block_and_goes_on_editing_it() {
    let mut state = editing_box();
    state.bsave_as();
    assert_eq!(state.save_as_name("Box 2"), SaveAsName::New);
    assert!(state.bsave_as_named("Box 2"));
    assert_eq!(
        (block_len(&state, "Box"), block_len(&state, "Box 2")),
        (1, 2)
    );
    let doc = &state.docs[state.active];
    let edit = doc.block_edit.as_ref().unwrap();
    assert_eq!(edit.name, "Box 2");
    assert!(edit.save_as.is_none(), "the dialog closed");
    assert!(!doc.session.is_modified(), "the editor's work is saved");
    // A later save writes the new block, not the original.
    state.add_entity(Entity::Line {
        start: p(0.0, 0.0),
        end: p(2.0, 1.0),
    });
    assert!(state.bsave());
    assert_eq!(
        (block_len(&state, "Box"), block_len(&state, "Box 2")),
        (1, 3)
    );
    // The editor's drawing does not hand out the new block's id again.
    let new = state.docs[state.active].block_edit.as_ref().unwrap().block;
    assert!(state.session().document().next_block_id() > new.0);
}

#[test]
fn save_as_a_taken_name_replaces_that_block() {
    let mut state = editing_box();
    assert_eq!(
        state.save_as_name(" other "),
        SaveAsName::Replaces("Other".to_owned())
    );
    assert_eq!(state.save_as_name("BOX"), SaveAsName::Edited);
    assert!(matches!(state.save_as_name("a|b"), SaveAsName::Refused(_)));
    assert!(state.bsave_as_named("other"));
    assert_eq!(
        (block_len(&state, "Box"), block_len(&state, "Other")),
        (1, 2)
    );
    assert_eq!(
        state.docs[state.active].block_edit.as_ref().unwrap().name,
        "Other"
    );
}

#[test]
fn save_as_is_not_offered_outside_the_editor() {
    let mut state = AppState::new();
    assert!(!state.can_bsave_as());
    add_block(&mut state, "Box", 10.0);
    assert!(!state.bsave_as_named("Copy"));
    assert!(state.session().document().block_named("Copy").is_none());
}

#[test]
fn the_unit_chosen_in_the_ribbon_is_saved_in_the_block_and_undone_with_undo() {
    let mut state = editing_box();
    let mm = InsertUnits::from_code(4).unwrap();
    state.set_edited_block_unit(mm);
    assert_eq!(state.units().insert, mm);
    state.undo();
    assert_ne!(state.units().insert, mm);
    state.set_edited_block_unit(mm);
    assert!(state.bsave());
    let doc = &state.docs[state.active];
    let drawing = doc.drawing().document();
    assert_eq!(drawing.block_named("Box").unwrap().unit, mm);
    assert_ne!(
        drawing.units().insert,
        mm,
        "the drawing's own unit is untouched"
    );
}

#[test]
fn a_name_changed_in_the_ribbon_waits_for_bsave_and_undo_takes_it_back() {
    let mut state = editing_box();
    assert_eq!(
        state.rename_edited_block("other"),
        Err("Another block of the drawing already has that name.")
    );
    assert!(state.rename_edited_block("a|b").is_err());
    state.rename_edited_block(" Crate ").unwrap();
    assert_eq!(state.edited_block_name().as_deref(), Some("Crate"));
    // Nothing in the drawing yet.
    assert_eq!(block_len(&state, "Crate"), 0);
    state.undo();
    assert_eq!(state.edited_block_name().as_deref(), Some("Box"));
    state.redo();
    assert!(state.bsave());
    assert_eq!(
        (block_len(&state, "Box"), block_len(&state, "Crate")),
        (0, 2)
    );
    let edit = state.docs[state.active].block_edit.as_ref().unwrap();
    assert_eq!(edit.name, "Crate");
}

#[test]
fn the_block_saved_as_can_be_renamed_too() {
    let mut state = editing_box();
    assert!(state.bsave_as_named("Box 2"));
    state.rename_edited_block("Box 3").unwrap();
    assert!(state.bsave());
    assert_eq!(
        (block_len(&state, "Box"), block_len(&state, "Box 3")),
        (1, 2)
    );
}
