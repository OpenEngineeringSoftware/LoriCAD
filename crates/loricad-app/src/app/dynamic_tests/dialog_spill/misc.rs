//! The settings and the questions the program asks.

use super::*;

#[test]
fn settings_keep_to_their_width_on_every_tab() {
    let mut app = app();
    app.state.command_dialogs.settings_open = true;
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
fn the_ribbon_editor_keeps_to_its_width() {
    let mut app = app();
    app.state.open_ribbon_editor();
    keeps_to_its_width(&mut app, "Customize Ribbon");
}

#[test]
fn purge_keeps_to_its_width_on_both_tabs() {
    let mut app = app();
    run_command(&mut app, "PURGE");
    for tab in [
        crate::app::purge_dialog::Tab::Purgeable,
        crate::app::purge_dialog::Tab::NonPurgeable,
    ] {
        app.state.command_dialogs.purge.tab = tab;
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
    assert!(app.state.quit.confirm.is_some(), "the question is up");
    keeps_to_its_width(&mut app, "Unsaved changes");
}

#[test]
fn the_large_drawing_question_keeps_to_its_width() {
    let mut app = app();
    app.state.opens.large.push(crate::large_file::LargeOpen {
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

#[test]
fn spell_keeps_to_its_width() {
    use loricad_core::{Entity, MText, Point, TextStyleId};
    let mut app = app();
    let long = "A long line of words with one mistaek in it that has to wrap rather than widen the window, however many words it holds.";
    let _ = app.state.docs[0].session.transaction("test", |tx| {
        tx.add(Entity::MText(Box::new(MText::new(
            Point::new(0.0, 0.0),
            2.5,
            long,
            TextStyleId(0),
        ))));
        Ok::<_, ()>(())
    });
    app.state.select_all();
    app.state
        .start_command("SPELL", |ed| crate::cmd::spell_cmd::spell(ed, None));
    app.state.settle_command();
    keeps_to_its_width(&mut app, "Check Spelling");
}

#[test]
fn a_plugin_window_keeps_to_its_width() {
    use loricad_api::plugin_ops::{PanelItem, PanelSetArgs};
    let mut app = app();
    let port = std::sync::Arc::new(crate::plugins::Port::new("p", "A plugin", false));
    let hub = std::sync::Arc::clone(&app.state.automation.plugin_hub);
    let long = "A long line of text that has to wrap rather than widen the window, however many words it holds.";
    let args = PanelSetArgs {
        panel: "w".into(),
        title: "A window with a long title".into(),
        items: vec![
            PanelItem::Text { text: long.into() },
            PanelItem::TextInput {
                id: "t".into(),
                label: "A long label for a text field".into(),
                value: "x".repeat(200),
            },
        ],
        tab: false,
        window: true,
    };
    hub.panel_set(&port, args).unwrap();
    keeps_to_its_width(&mut app, "A plugin: A window with a long title");
}

#[test]
fn a_plugin_form_keeps_to_its_width() {
    use loricad_api::plugin_ops::{FormArgs, PanelItem};
    let mut app = app();
    let port = std::sync::Arc::new(crate::plugins::Port::new("p", "A plugin", false));
    let hub = std::sync::Arc::clone(&app.state.automation.plugin_hub);
    hub.register(&port, "ASKME", "Ask me").unwrap();
    let text = |s: &str| PanelItem::Text { text: s.into() };
    let args = FormArgs {
        call_id: 1,
        title: "A form with a long title".into(),
        items: vec![
            text("A long line of text that has to wrap rather than widen the dialog, however many words it holds."),
            PanelItem::TextInput {
                id: "t".into(),
                label: "A long label for a text field".into(),
                value: "x".repeat(200),
            },
            PanelItem::Slider {
                id: "s".into(),
                label: "A slider".into(),
                value: 1.0,
                min: 0.0,
                max: 10.0,
            },
            PanelItem::Row {
                items: vec![
                    PanelItem::Checkbox {
                        id: "a".into(),
                        label: "First choice".into(),
                        value: true,
                    },
                    PanelItem::Checkbox {
                        id: "b".into(),
                        label: "Second choice".into(),
                        value: false,
                    },
                ],
            },
        ],
        buttons: Vec::new(),
    };
    let args = crate::plugins::form::check(args).unwrap();
    let _answer = port.form.open(args);
    keeps_to_its_width(&mut app, "A form with a long title");
}
