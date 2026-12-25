use std::fs;

use super::*;
use crate::picker::{Script, ScriptedPicker};

const OFFICE: &[u8] = include_bytes!("../../../loricad-files/tests/fixtures/office.ctb");

/// The app with its own table folder, the files it is told to pick, and the
/// folder it all happens in.
fn state(test: &str) -> (AppState, Script, PathBuf) {
    let root = std::env::temp_dir().join(format!("loricad-tables-{test}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("desk")).unwrap();
    let mut state = AppState::new();
    let script = Script::default();
    state.picker = Box::new(ScriptedPicker(script.clone()));
    state.settings.plot_styles_dir = Some(root.join("styles"));
    state.new_layout();
    (state, script, root)
}

fn problem(state: &AppState) -> Option<String> {
    let problem = state.command_dialogs.plot_tables.problem.as_ref();
    problem.map(Wording::english)
}

#[test]
fn a_table_added_from_the_plot_dialog_is_copied_chosen_and_drawn() {
    let (mut state, script, root) = state("plot");
    let file = root.join("desk").join("Office.ctb");
    fs::write(&file, OFFICE).unwrap();
    state.open_plot_dialog(true);
    script.will_open_file(Some(file));
    state.add_plot_table();
    assert_eq!(problem(&state), None);
    assert_eq!(
        fs::read(root.join("styles").join("Office.ctb")).unwrap(),
        OFFICE
    );
    let dialog = state.command_dialogs.plot.as_ref().unwrap();
    assert_eq!(dialog.draft.plot.style_sheet, "Office.ctb");
    assert_eq!(dialog.previewed, None, "the preview is drawn again");
    let tables = &state.command_dialogs.plot_tables;
    assert_eq!(tables.others().collect::<Vec<_>>(), ["Office.ctb"]);
    assert!(matches!(tables.find("office.ctb"), NamedTable::File { .. }));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn page_setup_uses_an_added_table_and_a_cancel_changes_nothing() {
    let (mut state, script, root) = state("setup");
    let file = root.join("desk").join("office.ctb");
    fs::write(&file, OFFICE).unwrap();
    state.open_page_setup();
    script.will_open_file(None);
    state.add_plot_table();
    let chosen = |state: &AppState| {
        let draft = state.command_dialogs.page_setup.as_ref().unwrap();
        draft.plot.style_sheet.clone()
    };
    assert_eq!(chosen(&state), "");
    script.will_open_file(Some(file));
    state.add_plot_table();
    assert_eq!(chosen(&state), "office.ctb");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_file_that_cannot_be_added_says_why_and_replaces_nothing() {
    let (mut state, script, root) = state("refused");
    let styles = root.join("styles");
    fs::create_dir_all(&styles).unwrap();
    fs::write(styles.join("office.ctb"), b"another").unwrap();
    let desk = root.join("desk");
    for (name, bytes, said) in [
        ("office.ctb", OFFICE, "already has another table"),
        ("text.ctb", b"text", "is not a plot style table"),
        ("cut.ctb", &OFFICE[..200], "is damaged"),
        ("office.dat", OFFICE, "is not a plot style table"),
    ] {
        fs::write(desk.join(name), bytes).unwrap();
        state.open_plot_dialog(false);
        script.will_open_file(Some(desk.join(name)));
        state.add_plot_table();
        let why = problem(&state).unwrap();
        assert!(why.contains(said) && why.contains(name), "{why}");
        let dialog = state.command_dialogs.plot.as_ref().unwrap();
        assert_eq!(dialog.draft.plot.style_sheet, "");
    }
    assert_eq!(fs::read(styles.join("office.ctb")).unwrap(), b"another");
    assert_eq!(fs::read_dir(&styles).unwrap().count(), 1);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn remarks_tell_a_changed_built_in_table_and_what_is_not_applied() {
    let file = |partly| NamedTable::File {
        path: "C:/tables/monochrome.ctb".into(),
        pens: loricad_core::plot::PenTable::new(Vec::new(), partly),
    };
    assert_eq!(remarks("office.ctb", &file(false)).len(), 0);
    assert_eq!(remarks("office.ctb", &file(true)).len(), 1);
    let own = remarks("Monochrome.ctb", &file(true));
    assert_eq!(own.len(), 2);
    assert!(own[0].english().contains("C:/tables"));
}
