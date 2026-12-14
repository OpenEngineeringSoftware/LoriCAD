//! No dialog lays its content out wider than its declared width. Content
//! that spills made a dialog in its own window wider on every frame: BLOCK
//! and XATTACH crept to the right as soon as they opened.
//!
//! Each dialog is opened as the user opens it and drawn inside the main
//! window, where the content's own width shows. The files of the dialogs
//! covered are listed in `tests/dialog_spill_cover.rs`.

use std::path::PathBuf;

use super::*;
use crate::picker::{Script, ScriptedPicker};

mod commands;
mod misc;
mod styles;

/// Draw the app with its windows a few times, inside the main window, and
/// say how far dialog `title` spilled past its width.
pub(super) fn spill_of(app: &mut LoriCADApp, title: &str) -> f32 {
    app.state.settings.popout_windows = false;
    let ctx = egui::Context::default();
    app.theme.apply(&ctx);
    for frame in 0..6 {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0))),
            time: Some(f64::from(frame) * 0.02),
            ..Default::default()
        };
        ctx.run_ui(raw, |root| {
            let ctx = &root.ctx().clone();
            app.state.pump_command();
            app.panels(root);
            app.tool_windows(ctx);
            let _ = app.alias_editor_window(ctx);
            app.ribbon_editor_window(ctx);
            app.confirm_dialog(ctx);
            app.large_open_dialog(ctx);
            app.block_close_dialog(ctx);
            app.block_save_as_dialog(ctx);
            app.consent_dialog(ctx);
        })
        .drop_without_applying_deltas();
    }
    loricad_ui::widgets::dialog_spill(&ctx, title)
        .unwrap_or_else(|| panic!("the dialog {title:?} was drawn"))
}

/// Check that dialog `title`, once drawn, kept to its width.
pub(super) fn keeps_to_its_width(app: &mut LoriCADApp, title: &str) {
    let spill = spill_of(app, title);
    assert!(spill < 0.5, "{title:?} spilled {spill}");
}

/// Run command `name` as typed on the command line, to its first prompt.
pub(super) fn run_command(app: &mut LoriCADApp, name: &str) {
    let id = app.state.cmd_submit(name).expect(name);
    let _ = app.registry.execute(id, &mut app.state);
    app.state.settle_command();
}

#[test]
fn block_keeps_to_its_width() {
    let mut app = app();
    app.state
        .start_command("BLOCK", crate::block_dialog_cmd::define_block_dialog);
    app.state.settle_command();
    keeps_to_its_width(&mut app, "Block Definition");
}

#[test]
fn xattach_keeps_to_its_width() {
    let script = Script::default();
    script.will_open_file(Some(PathBuf::from("C:/plans/Ground floor.dwg")));
    let mut app = app();
    app.state.picker = Box::new(ScriptedPicker(script));
    app.state
        .start_command("XATTACH", crate::xref_cmd::attach_dialog);
    app.state.settle_command();
    keeps_to_its_width(&mut app, "Attach External Reference");
}
