//! XATTACH opens the file chooser before its dialog, as AutoCAD's does.

use std::path::PathBuf;

use super::*;
use crate::picker::{Script, ScriptedPicker};

/// A frame of the app with its windows, as `update` draws them.
fn frame_with_windows(app: &mut LoriCADApp, ctx: &egui::Context, t: f64) {
    if t == 0.0 {
        app.theme.apply(ctx);
    }
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        time: Some(t),
        ..Default::default()
    };
    ctx.run_ui(raw, |root| {
        let ctx = &root.ctx().clone();
        app.state.pump_command();
        app.panels(root);
        app.tool_windows(ctx);
    })
    .drop_without_applying_deltas();
}

/// The app running XATTACH, with a file chooser that answers `answer`.
fn attaching(answer: Option<PathBuf>) -> (LoriCADApp, egui::Context, Script) {
    let script = Script::default();
    script.will_open_file(answer);
    let mut app = app();
    app.state.picker = Box::new(ScriptedPicker(script.clone()));
    app.state
        .start_command("XATTACH", crate::xref_cmd::attach_dialog);
    app.state.settle_command();
    let ctx = egui::Context::default();
    // The chooser waits two frames for the app's own windows to be let down.
    for i in 0..4 {
        frame_with_windows(&mut app, &ctx, f64::from(i) * 0.02);
    }
    (app, ctx, script)
}

#[test]
fn xattach_asks_for_the_file_first_and_the_dialog_opens_on_it() {
    let file = PathBuf::from("C:/plans/Ground floor.dwg");
    let (app, _ctx, script) = attaching(Some(file.clone()));
    assert_eq!(
        script.file_dialogs(),
        [(
            "Attach External Reference".to_owned(),
            "Drawings".to_owned()
        )],
        "one chooser, before the dialog"
    );
    let draft = app
        .state
        .command_dialogs
        .xref_attach
        .as_ref()
        .expect("the dialog is open");
    assert_eq!(draft.source_path, file.to_string_lossy());
    assert_eq!(draft.name, "Ground floor");
    assert!(app.state.command_running());
}

#[test]
fn cancelling_the_file_chooser_ends_xattach() {
    let (mut app, _ctx, script) = attaching(None);
    app.state.settle_command();
    assert_eq!(script.file_dialogs().len(), 1, "asked once");
    assert!(app.state.command_dialogs.xref_attach.is_none());
    assert!(!app.state.command_running());
}
