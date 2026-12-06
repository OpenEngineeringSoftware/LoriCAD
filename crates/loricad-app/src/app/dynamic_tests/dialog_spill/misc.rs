//! The settings and the questions the program asks.

use super::*;

#[test]
fn settings_keep_to_their_width_on_every_tab() {
    let mut app = app();
    app.state.show_settings = true;
    for tab in 0..crate::settings_ui::tabs().len() {
        app.settings_tab = tab;
        let spill = spill_of(&mut app, "Settings");
        assert!(spill < 0.5, "tab {tab} spilled {spill}");
    }
}

#[test]
fn the_alias_editor_keeps_to_its_width() {
    let mut app = app();
    app.state.open_alias_editor();
    keeps_to_its_width(&mut app, "Command Alias Editor");
}

#[test]
fn purge_keeps_to_its_width_on_both_tabs() {
    let mut app = app();
    run_command(&mut app, "PURGE");
    for tab in [
        crate::purge_cmd::Tab::Purgeable,
        crate::purge_cmd::Tab::NonPurgeable,
    ] {
        app.state.purge.tab = tab;
        let spill = spill_of(&mut app, "Purge");
        assert!(spill < 0.5, "a tab spilled {spill}");
    }
}

#[test]
fn the_unsaved_changes_question_keeps_to_its_width() {
    let mut app = app();
    app.state.add_entity(loricad_core::Entity::Line {
        start: loricad_core::Point::new(0.0, 0.0),
        end: loricad_core::Point::new(10.0, 0.0),
    });
    app.state.request_close(0);
    assert!(app.state.confirm.is_some(), "the question is up");
    keeps_to_its_width(&mut app, "Unsaved changes");
}

#[test]
fn the_large_drawing_question_keeps_to_its_width() {
    let mut app = app();
    app.state.large_opens.push(crate::large_file::LargeOpen {
        path: PathBuf::from("C:/plans/A very large drawing of a whole town.dxf"),
        bytes: 400_000_000,
    });
    keeps_to_its_width(&mut app, "Large drawing");
}

#[test]
fn the_replace_file_question_keeps_to_its_width() {
    let mut app = app();
    crate::automation::consent_support::ask_consent(&mut app.state);
    keeps_to_its_width(&mut app, "Replace file?");
}

#[test]
fn the_save_block_changes_question_keeps_to_its_width() {
    let mut app = app();
    app.state = crate::attribute_flow_tests::tag_block(&[]);
    app.state.select_all();
    app.state.bedit();
    assert!(app.state.in_block_editor(), "the Block Editor is open");
    app.state.add_entity(loricad_core::Entity::Circle {
        center: loricad_core::Point::new(0.0, 0.0),
        radius: 9.0,
    });
    app.state.bclose();
    keeps_to_its_width(&mut app, "Save block changes");
}

#[test]
fn save_block_as_keeps_to_its_width() {
    let mut app = app();
    app.state = crate::attribute_flow_tests::tag_block(&[]);
    app.state.select_all();
    app.state.bedit();
    app.state.bsave_as();
    if let Some(edit) = app.state.docs[app.state.active].block_edit.as_mut() {
        edit.save_as = Some("A rather long block name that someone typed in".to_owned());
    }
    keeps_to_its_width(&mut app, "Save Block As");
}

#[test]
fn edit_attributes_keeps_to_its_width() {
    let mut app = app();
    app.state = crate::attribute_flow_tests::tag_block(&[]);
    app.state
        .start_command("INSERT", crate::insert_cmd::insert_block);
    app.state.settle_command();
    for answer in ["tag", "10,10"] {
        app.state.cmd_submit(answer);
        app.state.settle_command();
    }
    keeps_to_its_width(&mut app, "Edit Attributes");
}

#[test]
fn attribute_editor_keeps_to_its_width() {
    let mut app = app();
    app.state = crate::attribute_flow_tests::tag_block(&[]);
    app.state.select_all();
    app.state
        .start_command("EATTEDIT", crate::attribute_dialog_cmd::eattedit_dialog);
    app.state.settle_command();
    keeps_to_its_width(&mut app, "Attribute Editor");
    for tab in 1..3 {
        let draft = app.state.command_dialogs.editor.as_mut();
        draft.expect("the dialog is open").tab = tab;
        let spill = spill_of(&mut app, "Attribute Editor");
        assert!(spill < 0.5, "tab {tab} spilled {spill}");
    }
}

#[test]
fn image_adjust_keeps_to_its_width() {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("plan.png");
    image::RgbaImage::from_pixel(10, 8, image::Rgba([10, 20, 30, 255]))
        .save(&path)
        .expect("a picture");
    let mut app = app();
    app.state
        .start_command("-IMAGE", crate::image_cmd::image_attach_line);
    app.state.settle_command();
    let typed = path.to_string_lossy().replace('\\', "/");
    for answer in [typed.as_str(), "0,0", "1", "0"] {
        app.state.cmd_submit(answer);
        app.state.settle_command();
    }
    app.state.select_all();
    app.state
        .start_command("IMAGEADJUST", crate::image_adjust_cmd::image_adjust);
    app.state.settle_command();
    keeps_to_its_width(&mut app, "Image Adjust");
}
