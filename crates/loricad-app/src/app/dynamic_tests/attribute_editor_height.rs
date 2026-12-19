//! The Attribute Editor inside the main window is made taller by its
//! bottom edge.
use super::*;

const TITLE: &str = "Attribute Editor";

/// One frame of the dialogs with `events`; where the editor is after it.
fn editor_frame(app: &mut LoriCADApp, ctx: &egui::Context, events: Vec<Event>) -> Rect {
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0))),
        events,
        ..Default::default()
    };
    ctx.run_ui(raw, |root| {
        let ctx = &root.ctx().clone();
        app.state.pump_command();
        app.attribute_editor_window(ctx);
    })
    .drop_without_applying_deltas();
    ctx.memory(|m| m.area_rect(egui::Id::unique(TITLE)))
        .expect("the editor is shown")
}

fn settled(app: &mut LoriCADApp, ctx: &egui::Context) -> Rect {
    for _ in 0..5 {
        editor_frame(app, ctx, Vec::new());
    }
    editor_frame(app, ctx, Vec::new())
}

#[test]
fn dragging_the_bottom_edge_of_the_attribute_editor_makes_it_taller() {
    let mut app = app();
    app.state = crate::attribute_flow_tests::tag_block(&[]);
    app.state.settings.popout_windows = false;
    app.state.select_all();
    app.state
        .start_command("EATTEDIT", crate::attribute_dialog_cmd::eattedit_dialog);
    app.state.settle_command();
    let ctx = egui::Context::default();
    app.theme.apply(&ctx);
    let before = settled(&mut app, &ctx);

    let grip = Pos2::new(before.center().x, before.bottom() - 2.0);
    let to = grip + Vec2::new(0.0, 90.0);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    for event in [
        Event::PointerMoved(grip),
        button(grip, true),
        Event::PointerMoved(grip + Vec2::new(0.0, 45.0)),
        Event::PointerMoved(to),
        button(to, false),
    ] {
        editor_frame(&mut app, &ctx, vec![event]);
    }

    let after = settled(&mut app, &ctx);
    assert!(
        (after.height() - before.height() - 90.0).abs() < 2.0,
        "{before:?} {after:?}"
    );
    assert!((after.top() - before.top()).abs() < 1.0, "the top stays");
}
