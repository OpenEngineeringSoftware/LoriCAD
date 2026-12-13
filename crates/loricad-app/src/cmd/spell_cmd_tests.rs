use loricad_commands::Reply;
use loricad_core::spell::{Language, SpellChoice, SpellStep};
use loricad_core::{Entity, MText, Point, SingleLineText, Table, TextStyleId};

use super::*;
use crate::state::AppState;

/// A drawing with a misspelt TEXT, MTEXT (two lines) and table cell.
fn drawing() -> AppState {
    let mut state = AppState::new();
    let style = TextStyleId(0);
    let mut table = Table::new(Point::new(0.0, 20.0), 1, 2, 5.0, 20.0, 2.5, style);
    table.cells[1] = "Windw sizes".to_owned();
    let _ = state.docs[0].session.transaction("test", |tx| {
        tx.add(Entity::Text(Box::new(SingleLineText::new(
            Point::new(0.0, 0.0),
            2.5,
            "Dor handle",
            style,
        ))));
        tx.add(Entity::MText(Box::new(MText::new(
            Point::new(0.0, 5.0),
            2.5,
            "\\fArial|b1;the dor and\\Pa {\\C1;wal} is tall",
            style,
        ))));
        tx.add(Entity::Table(Box::new(table)));
        Ok::<_, ()>(())
    });
    state
}

fn start(state: &mut AppState) {
    state.select_all();
    state.start_command("SPELL", |ed| spell(ed, None));
    state.settle_command();
}

fn asked(state: &AppState) -> Option<SpellStep> {
    state
        .waiting()
        .and_then(|ask| ask.spell.clone())
        .map(|step| *step)
}

fn choose(state: &mut AppState, choice: SpellChoice) {
    state.reply(Reply::Spell(choice));
    state.settle_command();
}

fn texts(state: &AppState) -> Vec<String> {
    state
        .session()
        .document()
        .objects()
        .iter()
        .flat_map(|o| loricad_core::spell::slots_of(&o.entity))
        .map(|(_, _, t)| t.to_owned())
        .collect()
}

fn lang(code: &str) -> Language {
    Language::parse(code).unwrap()
}

#[test]
fn it_asks_about_each_unknown_word_in_drawing_order() {
    let mut state = drawing();
    start(&mut state);
    let first = asked(&state).expect("the first word");
    assert_eq!(first.word, "Dor");
    assert_eq!(first.before, "");
    assert_eq!(first.after, " handle");
    assert_eq!(first.language, lang("en-US"));
    assert!(!first.suggestions.is_empty());
    assert_eq!(first.languages.len(), 2);
    choose(&mut state, SpellChoice::Ignore);
    assert_eq!(asked(&state).unwrap().word, "dor");
    // Words are read from the text, not the format codes round them.
    let wal = {
        choose(&mut state, SpellChoice::Ignore);
        asked(&state).unwrap()
    };
    assert_eq!(wal.word, "wal");
    assert_eq!(wal.before, "the dor and a ");
    assert_eq!(wal.after, " is tall");
    assert!(
        wal.suggestions.iter().any(|s| s == "wall"),
        "{:?}",
        wal.suggestions
    );
}

#[test]
fn changes_keep_format_codes_and_are_one_undo_step() {
    let mut state = drawing();
    start(&mut state);
    let before = texts(&state);
    for new in ["Door", "door", "wall", "Window"] {
        assert!(asked(&state).is_some(), "asked for {new}");
        choose(&mut state, SpellChoice::Change(new.to_owned()));
    }
    assert!(state.waiting().is_none(), "the check has ended");
    assert_eq!(
        texts(&state),
        [
            "Door handle",
            "\\fArial|b1;the door and\\Pa {\\C1;wall} is tall",
            "",
            "Window sizes",
        ]
    );
    assert_eq!(state.session().document().validate(), Ok(()));
    state.undo();
    assert_eq!(texts(&state), before);
}

#[test]
fn change_all_changes_the_word_wherever_it_comes_up() {
    let mut state = drawing();
    start(&mut state);
    choose(&mut state, SpellChoice::ChangeAll("Door".to_owned()));
    // `dor` in the MTEXT is another spelling of the case, so it is asked.
    assert_eq!(asked(&state).unwrap().word, "dor");
    choose(&mut state, SpellChoice::Stop);
    assert_eq!(texts(&state)[0], "Door handle");
}

#[test]
fn ignore_all_and_add_stop_the_word_being_asked_again() {
    let mut state = drawing();
    start(&mut state);
    choose(&mut state, SpellChoice::IgnoreAll);
    // `dor` is the same word in lower case.
    assert_eq!(asked(&state).unwrap().word, "wal");
    choose(&mut state, SpellChoice::Add);
    assert!(state.defaults().spell.get().knows(&lang("en-US"), "wal"));
    assert_eq!(asked(&state).unwrap().word, "Windw");
    choose(&mut state, SpellChoice::Stop);
    assert_eq!(texts(&state)[0], "Dor handle");
}

#[test]
fn stop_keeps_the_changes_and_cancel_keeps_none() {
    let mut state = drawing();
    start(&mut state);
    choose(&mut state, SpellChoice::Change("Door".to_owned()));
    choose(&mut state, SpellChoice::Stop);
    assert_eq!(texts(&state)[0], "Door handle");

    let mut state = drawing();
    start(&mut state);
    choose(&mut state, SpellChoice::Change("Door".to_owned()));
    state.cancel_command();
    state.settle_command();
    assert_eq!(texts(&state)[0], "Dor handle");
}

#[test]
fn the_dictionary_can_be_changed_during_the_check() {
    let mut state = drawing();
    start(&mut state);
    choose(&mut state, SpellChoice::Language(lang("en-GB")));
    let step = asked(&state).unwrap();
    assert_eq!(step.language, lang("en-GB"));
    assert_eq!(
        state.defaults().spell.get().language.as_deref(),
        Some("en-GB")
    );
    choose(&mut state, SpellChoice::Stop);
}

#[test]
fn a_language_without_a_dictionary_ends_the_check_without_a_change() {
    let mut state = drawing();
    state
        .defaults()
        .spell
        .change(|m| m.language = Some("fr-FR".into()));
    start(&mut state);
    assert!(state.waiting().is_none());
    assert_eq!(texts(&state)[0], "Dor handle");
}

#[test]
fn a_drawing_with_no_text_says_so() {
    let mut state = AppState::new();
    state.start_command("SPELL", |ed| spell(ed, None));
    state.settle_command();
    // It asks which text first; Enter takes the entire drawing.
    state.answer_enter();
    state.settle_command();
    assert!(state.waiting().is_none());
}

#[test]
fn match_case_follows_the_word() {
    assert_eq!(match_case("Dor", "door"), "Door");
    assert_eq!(match_case("DOR", "door"), "DOOR");
    assert_eq!(match_case("dor", "door"), "door");
    assert_eq!(match_case("Dor", "iPad"), "iPad");
}

#[test]
fn the_drawings_language_starts_the_check_and_a_pick_is_kept_in_the_drawing() {
    let mut state = drawing();
    assert!(state.drawing_properties().spell_language.is_empty());
    let mut props = state.drawing_properties();
    props.spell_language = "en-GB".to_owned();
    state.set_drawing_properties(props);
    start(&mut state);
    assert_eq!(asked(&state).unwrap().language, lang("en-GB"));
    choose(&mut state, SpellChoice::Language(lang("en-US")));
    choose(&mut state, SpellChoice::Stop);
    assert_eq!(state.drawing_properties().spell_language, "en-US");
    state.undo();
    assert_eq!(state.drawing_properties().spell_language, "en-GB");
}

#[test]
fn a_drawing_language_with_no_dictionary_falls_back_to_the_users() {
    let mut state = drawing();
    let mut props = state.drawing_properties();
    props.spell_language = "fr-FR".to_owned();
    state.set_drawing_properties(props);
    start(&mut state);
    assert_eq!(asked(&state).unwrap().language, lang("en-US"));
    choose(&mut state, SpellChoice::Stop);
}
