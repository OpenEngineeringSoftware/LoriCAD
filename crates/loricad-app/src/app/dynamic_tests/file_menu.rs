//! The File menu behind the badge button, driven through real frames.

use std::path::PathBuf;

use super::*;

/// A frame with the title bar, where the menu is drawn.
fn menu_frame(app: &mut LoriCADApp, ctx: &egui::Context, events: Vec<Event>, time: &mut f64) {
    *time += 0.1;
    let mut raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        events,
        time: Some(*time),
        ..Default::default()
    };
    app.capture_dynamic_keys(ctx, &mut raw);
    ctx.run_ui(raw, |root| {
        let ctx = &root.ctx().clone();
        app.state.pump_command();
        app.file_menu_shortcut(ctx);
        app.route_typing_to_command_line(ctx);
        app.handle_shortcuts(ctx);
        app.ribbon(root);
        app.panels(root);
    })
    .drop_without_applying_deltas();
}

fn press(key: Key, modifiers: Modifiers) -> Vec<Event> {
    [true, false]
        .map(|pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        })
        .to_vec()
}

fn started() -> (LoriCADApp, egui::Context, f64) {
    let mut app = app();
    let ctx = egui::Context::default();
    let mut time = 0.0;
    frame(&mut app, &ctx, Vec::new(), time);
    menu_frame(&mut app, &ctx, Vec::new(), &mut time);
    (app, ctx, time)
}

#[test]
fn alt_f_opens_it_and_escape_closes_it() {
    let (mut app, ctx, mut time) = started();
    assert!(!app.file_menu_open);
    menu_frame(&mut app, &ctx, press(Key::F, Modifiers::ALT), &mut time);
    assert!(app.file_menu_open);
    menu_frame(
        &mut app,
        &ctx,
        press(Key::Escape, Modifiers::NONE),
        &mut time,
    );
    assert!(!app.file_menu_open);
}

#[test]
fn alt_f_does_not_type_an_f_into_the_command_line() {
    let (mut app, ctx, mut time) = started();
    let mut events = press(Key::F, Modifiers::ALT);
    events.push(Event::Text("f".to_owned()));
    menu_frame(&mut app, &ctx, events, &mut time);
    assert!(app.file_menu_open);
    assert!(app.state.cmdline.input.is_empty());
}

#[test]
fn down_then_enter_runs_the_first_row_and_closes_it() {
    let (mut app, ctx, mut time) = started();
    app.state.message.clear();
    menu_frame(&mut app, &ctx, press(Key::F, Modifiers::ALT), &mut time);
    menu_frame(
        &mut app,
        &ctx,
        press(Key::ArrowDown, Modifiers::NONE),
        &mut time,
    );
    menu_frame(
        &mut app,
        &ctx,
        press(Key::Enter, Modifiers::NONE),
        &mut time,
    );
    assert!(
        app.state.message.starts_with("Created"),
        "New ran: {}",
        app.state.message
    );
    assert!(!app.file_menu_open);
}

#[test]
fn right_enters_the_new_pane_and_a_template_starts_a_drawing() {
    let (mut app, ctx, mut time) = started();
    app.state.message.clear();
    menu_frame(&mut app, &ctx, press(Key::F, Modifiers::ALT), &mut time);
    menu_frame(
        &mut app,
        &ctx,
        press(Key::ArrowDown, Modifiers::NONE),
        &mut time,
    ); // New
    menu_frame(
        &mut app,
        &ctx,
        press(Key::ArrowRight, Modifiers::NONE),
        &mut time,
    ); // New drawing
    menu_frame(
        &mut app,
        &ctx,
        press(Key::ArrowDown, Modifiers::NONE),
        &mut time,
    ); // first starter
    menu_frame(
        &mut app,
        &ctx,
        press(Key::Enter, Modifiers::NONE),
        &mut time,
    );
    let doc = app.state.docs[app.state.active].session.document();
    assert_eq!(doc.units().length_precision, 2, "the millimetre starter");
    assert!(!app.file_menu_open);
}

#[test]
fn a_number_opens_that_recent_drawing_and_closes_it() {
    let (mut app, ctx, mut time) = started();
    app.state.recent.add(&PathBuf::from("no-such-file.lcad"));
    menu_frame(&mut app, &ctx, press(Key::F, Modifiers::ALT), &mut time);
    menu_frame(&mut app, &ctx, Vec::new(), &mut time);
    menu_frame(&mut app, &ctx, press(Key::Num1, Modifiers::NONE), &mut time);
    assert!(!app.file_menu_open);
}

#[test]
fn typing_while_it_is_open_does_not_reach_the_command_line() {
    let (mut app, ctx, mut time) = started();
    menu_frame(&mut app, &ctx, press(Key::F, Modifiers::ALT), &mut time);
    menu_frame(&mut app, &ctx, vec![Event::Text("l".to_owned())], &mut time);
    assert!(app.state.cmdline.input.is_empty());
}

#[test]
fn it_survives_going_round_the_left_column_on_home() {
    let (mut app, ctx, mut time) = started();
    app.state.start_on_home();
    menu_frame(&mut app, &ctx, press(Key::F, Modifiers::ALT), &mut time);
    for _ in 0..14 {
        menu_frame(
            &mut app,
            &ctx,
            press(Key::ArrowDown, Modifiers::NONE),
            &mut time,
        );
    }
    menu_frame(
        &mut app,
        &ctx,
        press(Key::ArrowRight, Modifiers::NONE),
        &mut time,
    );
    menu_frame(
        &mut app,
        &ctx,
        press(Key::ArrowLeft, Modifiers::NONE),
        &mut time,
    );
    assert!(app.file_menu_open);
}
