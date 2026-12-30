use eframe::egui;
use loricad_core::{Entity, Point};

use crate::files::Choice;
use crate::picker::{Script, ScriptedPicker};
use crate::state::AppState;

fn scripted(in_windows: bool) -> (AppState, Script, egui::Context) {
    let script = Script::default();
    let mut state = AppState::new();
    state.picker = Box::new(ScriptedPicker(script.clone()));
    state.command_dialogs.file_ask.set_waits(in_windows);
    let ctx = egui::Context::default();
    loricad_ui::widgets::set_dialogs_in_windows(&ctx, in_windows);
    (state, script, ctx)
}

/// One frame of the app, as far as file dialogs go.
fn frame(state: &mut AppState, ctx: &egui::Context) {
    ctx.run_ui(egui::RawInput::default(), |ui| {
        state.hold_confirm();
        state.run_file_ask(ui.ctx());
    })
    .drop_without_applying_deltas();
}

#[test]
fn with_dialogs_inside_the_main_window_a_file_dialog_opens_at_once() {
    let (mut state, script, _) = scripted(false);
    state.open_dialog();
    assert_eq!(script.0.borrow().open_dialogs, 1);
    assert!(!state.command_dialogs.file_ask.is_pending());
}

#[test]
fn with_dialogs_in_windows_a_file_dialog_waits_two_frames_and_opens_once() {
    let (mut state, script, ctx) = scripted(true);
    state.open_dialog();
    // A second click while it is on its way changes nothing.
    state.open_dialog();
    for _ in 0..2 {
        frame(&mut state, &ctx);
        assert_eq!(script.0.borrow().open_dialogs, 0, "not yet");
    }
    for _ in 0..4 {
        frame(&mut state, &ctx);
        assert_eq!(script.0.borrow().open_dialogs, 1);
    }
    assert!(!state.command_dialogs.file_ask.is_pending());
}

#[test]
fn closing_an_unsaved_drawing_saves_it_after_the_wait_and_a_cancel_asks_again() {
    let (mut state, script, ctx) = scripted(true);
    state.add_entity(Entity::Line {
        start: Point::new(0.0, 0.0),
        end: Point::new(3.0, 4.0),
    });
    state.request_close(state.active);
    script.will_save_to(None);
    state.answer_confirm_later(Choice::Save);
    for _ in 0..8 {
        frame(&mut state, &ctx);
    }
    assert_eq!(script.0.borrow().suggested.len(), 1, "asked once");
    let confirm = state.quit.confirm.as_ref().expect("the question is back");
    assert!(confirm.saving().is_none(), "and can be answered again");
}
