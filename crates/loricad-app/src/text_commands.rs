//! The single-line text commands: TEXT (typed in place), -TEXT (typed on the
//! command line) and TEXTEDIT.

use loricad_commands::Command;

use crate::single_line_text_cmd::{draw_text, draw_text_line};
use crate::state::AppState;
use crate::text_edit_cmd::edit_text;

/// As `editor_command!` in `commands.rs`.
macro_rules! editor {
    ($id:literal, $label:literal, $name:literal, $run:path) => {
        Command::new($id, $label, |s: &mut AppState| s.start_command($name, $run))
            .checked(|s: &AppState| s.is_running($name))
            .transparent()
    };
}

/// The commands, for the command table.
pub fn commands() -> Vec<Command<AppState>> {
    vec![
        editor!("annotate.text", "Single Line Text", "TEXT", draw_text),
        editor!("annotate.text_line", "-TEXT", "-TEXT", draw_text_line),
        editor!("annotate.textedit", "Edit Text", "TEXTEDIT", edit_text),
        spell_command(),
        Command::new("annotate.find", "Find and Replace", |s: &mut AppState| {
            s.open_find()
        })
        .key("Ctrl+F")
        .when(AppState::has_drawings),
    ]
}

/// `SPELL`. It is given the view's slot, so it can bring the word's text on screen.
fn spell_command() -> Command<AppState> {
    Command::new("annotate.spell", "SPELL", |s: &mut AppState| {
        let view = s.docs.get(s.active).map(|d| d.zoom_to.clone());
        s.start_command("SPELL", move |ed| crate::spell_cmd::spell(ed, view))
    })
    .checked(|s| s.is_running("SPELL"))
}
