use loricad_core::spell::slots_of;
use loricad_core::{Entity, MText, Point, SingleLineText, Table, TextStyleId};

use crate::state::AppState;

fn drawing() -> AppState {
    let mut state = AppState::new();
    let style = TextStyleId(0);
    let mut table = Table::new(Point::new(0.0, 20.0), 1, 2, 5.0, 20.0, 2.5, style);
    table.cells[1] = "Back door".to_owned();
    let _ = state.docs[0].session.transaction("test", |tx| {
        tx.add(Entity::Text(Box::new(SingleLineText::new(
            Point::new(0.0, 0.0),
            2.5,
            "Door handle",
            style,
        ))));
        tx.add(Entity::MText(Box::new(MText::new(
            Point::new(0.0, 5.0),
            2.5,
            "the {\\C1;door} and\\Pa door",
            style,
        ))));
        tx.add(Entity::Table(Box::new(table)));
        Ok::<_, ()>(())
    });
    state
}

fn search(state: &mut AppState, what: &str, with: &str) {
    state.open_find();
    let find = &mut state.command_dialogs.find;
    find.what = what.to_owned();
    find.with = with.to_owned();
    state.find_refresh();
}

fn texts(state: &AppState) -> Vec<String> {
    (state.session().document().objects().iter())
        .flat_map(|o| slots_of(&o.entity))
        .map(|(_, _, t)| t.to_owned())
        .collect()
}

#[test]
fn the_search_lists_every_match_as_it_is_typed() {
    let mut state = drawing();
    search(&mut state, "door", "");
    assert_eq!(state.command_dialogs.find.hits.len(), 4);
    state.command_dialogs.find.options.match_case = true;
    state.find_refresh();
    assert_eq!(state.command_dialogs.find.hits.len(), 3);
}

#[test]
fn find_next_goes_round_and_selects_the_object() {
    let mut state = drawing();
    search(&mut state, "door", "");
    let mut seen = Vec::new();
    for _ in 0..5 {
        state.find_step(true);
        seen.push(state.command_dialogs.find.current);
        assert_eq!(state.selection().len(), 1);
    }
    assert_eq!(seen, [Some(0), Some(1), Some(2), Some(3), Some(0)]);
    state.find_step(false);
    assert_eq!(state.command_dialogs.find.current, Some(3));
}

#[test]
fn replace_all_is_one_undo_step_and_keeps_format_codes() {
    let mut state = drawing();
    search(&mut state, "door", "gate");
    state.find_replace_all();
    assert_eq!(
        texts(&state),
        [
            "gate handle",
            "the {\\C1;gate} and\\Pa gate",
            "",
            "Back gate"
        ]
    );
    assert!(state.command_dialogs.find.hits.is_empty());
    state.undo();
    assert!(texts(&state).contains(&"Door handle".to_owned()));
    assert!(texts(&state).contains(&"Back door".to_owned()));
}

#[test]
fn replace_one_carries_on_after_what_it_put_in() {
    let mut state = drawing();
    search(&mut state, "door", "doorway");
    state.find_replace_one();
    assert_eq!(state.command_dialogs.find.current, Some(0));
    state.find_replace_one();
    assert_eq!(texts(&state)[0], "doorway handle");
    // The replacement holds the search string, but the next one shown is
    // in the next object, not the word just put in.
    assert_eq!(state.command_dialogs.find.current, Some(1));
    assert_eq!(state.command_dialogs.find.hits[1].order, 1);
}

#[test]
fn text_on_a_locked_layer_is_left_alone() {
    let mut state = drawing();
    let mut layer = state.session().document().layers()[0].clone();
    layer.locked = true;
    state.perform(loricad_commands::ModifyLayers::new("Lock", vec![layer]));
    search(&mut state, "door", "gate");
    state.find_replace_all();
    assert!(texts(&state).contains(&"Door handle".to_owned()));
    assert!(state.command_dialogs.find.note.contains("locked"));
}

#[test]
fn the_window_texts_are_translated_into_every_language() {
    let backend = crate::_rust_i18n_backend();
    for locale in ["de", "fr", "it", "tr"] {
        for text in [
            "Find what:",
            "Replace All",
            "Use wildcards",
            "Selected objects (%{count})",
            "Replacements: %{count}, objects changed: %{objects}.",
            "%{count} found",
            "That text is on a locked layer.",
        ] {
            assert!(
                backend.translate(locale, text).is_some(),
                "{locale}: {text}"
            );
        }
    }
}
