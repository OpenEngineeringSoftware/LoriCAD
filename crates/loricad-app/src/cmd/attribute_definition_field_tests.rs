//! A data field as an attribute's default: chosen from the Attribute
//! Definition dialog, evaluated for each insert whichever way its values are
//! asked, and kept up to date in a constant attribute.

use loricad_commands::{Reply, ValuesButton, Wants};
use loricad_core::block::attribute_draft::DefinitionDraft;
use loricad_core::block::DataField;
use loricad_core::drawing_properties::DrawingProperties;
use loricad_core::{Entity, Insert};

use crate::attribute_dialog_cmd::attdef_dialog;
use crate::attribute_flow_tests::{last_insert_values, run};
use crate::block_cmd::define_block;
use crate::field_refresh::ON_SAVE;
use crate::insert_cmd::insert_block;
use crate::state::AppState;

fn set_title(state: &mut AppState, title: &str) {
    state.set_drawing_properties(DrawingProperties {
        title: title.into(),
        ..DrawingProperties::default()
    });
}

fn opened(state: &AppState) -> DefinitionDraft {
    let ask = state.waiting().expect("the dialog is asked for");
    assert_eq!(ask.wants, Wants::AttributeDefinitionDialog);
    ask.attribute_definition
        .clone()
        .map(|d| *d)
        .expect("it opens on a draft")
}

/// The dialog, back from the Field dialog with the drawing's title after
/// "Job " in the default.
fn with_title_field(state: &mut AppState) -> DefinitionDraft {
    state.start_command("ATTDEF", attdef_dialog);
    state.settle_command();
    let mut draft = opened(state);
    draft.tag = "job".into();
    draft.default_value = "Job ".into();
    state.reply(Reply::AttributeDefinitionField(Box::new(draft)));
    state.settle_command();
    assert_eq!(state.waiting().map(|a| a.wants), Some(Wants::FieldDialog));
    state.reply(Reply::Field(Box::new(DataField::variable("Title", ""))));
    state.settle_command();
    opened(state)
}

/// A drawing titled "One" with block "Tag", made from an attribute whose
/// default shows the title, and the insert BLOCK leaves; then titled "Two".
fn titled_block(constant: bool) -> AppState {
    let mut state = AppState::new();
    set_title(&mut state, "One");
    let mut draft = with_title_field(&mut state);
    draft.constant = constant;
    draft.on_screen = false;
    state.reply(Reply::AttributeDefinition(Box::new(draft)));
    state.settle_command();
    assert!(!state.command_running());
    state.select_all();
    run(&mut state, "BLOCK", define_block, &["Tag", "0,0"]);
    assert!(!state.command_running());
    set_title(&mut state, "Two");
    state
}

fn last_insert(state: &AppState) -> Insert {
    match state
        .session()
        .document()
        .objects()
        .last()
        .map(|o| &o.entity)
    {
        Some(Entity::Insert(i)) => (**i).clone(),
        other => panic!("not an insert: {other:?}"),
    }
}

/// What the constant attribute of the last insert's block shows.
fn constant(state: &AppState) -> String {
    let insert = last_insert(state);
    let value = insert
        .block
        .attribute_definitions()
        .next()
        .map(|(_, d)| d.default_value.display());
    value.expect("a definition")
}

#[test]
fn the_field_button_puts_a_field_in_the_default_and_comes_back() {
    let mut state = AppState::new();
    set_title(&mut state, "One");
    let mut draft = with_title_field(&mut state);
    assert_eq!(draft.tag, "job", "what was typed is kept");
    assert_eq!(draft.default_value.display(), "Job One", "it shows at once");
    draft.on_screen = false;
    state.reply(Reply::AttributeDefinition(Box::new(draft)));
    state.settle_command();
    let last = state.session().document().objects().last();
    let Some(Entity::AttributeDefinition(d)) = last.map(|o| &o.entity) else {
        panic!("a definition")
    };
    assert!(d.default_value.has_fields(), "a field, not text");
}

#[test]
fn cancelling_the_field_dialog_comes_back_to_the_definition_unchanged() {
    let mut state = AppState::new();
    state.start_command("ATTDEF", attdef_dialog);
    state.settle_command();
    let mut draft = opened(&state);
    draft.default_value = "typed".into();
    state.reply(Reply::AttributeDefinitionField(Box::new(draft.clone())));
    state.settle_command();
    state.reply(Reply::Back);
    state.settle_command();
    assert_eq!(opened(&state), draft);
}

#[test]
fn block_leaves_an_insert_that_shows_the_field() {
    let state = titled_block(false);
    assert_eq!(last_insert_values(&state), ["Job One"]);
}

#[test]
fn the_values_dialog_starts_from_the_field_as_it_is_now() {
    for button in [ValuesButton::Ok, ValuesButton::Cancel] {
        let mut state = titled_block(false);
        run(&mut state, "INSERT", insert_block, &["tag", "10,10"]);
        let ask = state.waiting().expect("the values are asked");
        let draft = ask.attribute_values.clone().expect("a draft");
        assert_eq!(draft.rows[0].text(), "Job Two");
        state.reply(Reply::AttributeValues(draft, button));
        state.settle_command();
        assert_eq!(last_insert_values(&state), ["Job Two"], "{button:?}");
        assert!(last_insert(&state).attributes[0].value.has_fields());
    }
}

#[test]
fn the_command_line_offers_the_field_as_it_is_now_and_enter_keeps_it() {
    let mut state = titled_block(false);
    let memory = &state.defaults().attribute;
    memory.change(|m| m.dialog_on_insert = false);
    run(&mut state, "INSERT", insert_block, &["tag", "10,10", ""]);
    assert!(!state.command_running());
    assert_eq!(last_insert_values(&state), ["Job Two"]);
    assert!(last_insert(&state).attributes[0].value.has_fields());
}

#[test]
fn attreq_off_inserts_the_field_as_it_is_now() {
    let mut state = titled_block(false);
    let memory = &state.defaults().attribute;
    memory.change(|m| m.prompt_on_insert = false);
    run(&mut state, "INSERT", insert_block, &["tag", "10,10"]);
    assert!(!state.command_running());
    assert_eq!(last_insert_values(&state), ["Job Two"]);
}

#[test]
fn a_constant_field_is_updated_on_save_as_one_undo_step() {
    let mut state = titled_block(true);
    assert_eq!(constant(&state), "Job One");
    assert_eq!(state.refresh_fields(0, ON_SAVE), 1);
    assert_eq!(constant(&state), "Job Two");
    assert_eq!(state.session().document().validate(), Ok(()));
    assert_eq!(state.refresh_fields(0, ON_SAVE), 0, "nothing more to do");
    state.undo();
    assert_eq!(constant(&state), "Job One", "one undo step");
}

#[test]
fn updatefield_updates_the_constant_field_of_the_selected_block() {
    let mut state = titled_block(true);
    state.select_all();
    run(
        &mut state,
        "UPDATEFIELD",
        crate::field_cmd::update_field,
        &[],
    );
    assert!(!state.command_running());
    assert_eq!(constant(&state), "Job Two");
}
