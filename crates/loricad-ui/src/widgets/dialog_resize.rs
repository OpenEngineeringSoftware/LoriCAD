//! Making a dialog wider than it was declared: its right edge is dragged,
//! and what was added is remembered by title while the program runs, so the
//! dialog opens at that width again. Never narrower than declared, so the
//! content always has the room it was laid out for. (A dialog in its own OS
//! window is resized by the window's frame instead: see `dialog_window`.)

use egui::{CursorIcon, Rect, Sense, Ui};

/// How wide the grabbable strip along the right edge is, in points.
const GRIP: f32 = 6.0;

fn extra_id(title: &str) -> egui::Id {
    egui::Id::unique(("dialog_extra_width", title))
}

/// The width the user has added to dialog `title`.
pub(super) fn extra(ctx: &egui::Context, title: &str) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(extra_id(title)))
        .unwrap_or(0.0)
}

/// The strip along the right edge of `window` (the dialog's whole rect):
/// dragging it changes the width the user has added, never below nothing and
/// never past the screen's right edge.
pub(super) fn right_edge(ui: &Ui, title: &str, window: Rect) {
    let strip = Rect::from_min_max(
        egui::pos2(window.right() - GRIP, window.top()),
        window.right_bottom(),
    );
    let response = ui.interact(
        strip,
        egui::Id::unique(("dialog_right_edge", title)),
        Sense::drag(),
    );
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    if response.dragged() {
        let ctx = ui.ctx();
        let room = (ctx.content_rect().right() - window.right()).max(0.0);
        let delta = response.drag_delta().x.min(room);
        let now = (extra(ctx, title) + delta).max(0.0);
        ctx.data_mut(|d| d.insert_temp(extra_id(title), now));
    }
}

fn spill_id(title: &str) -> egui::Id {
    egui::Id::unique(("dialog_spill", title))
}

/// Keep how much wider than its width the content of dialog `title` was laid
/// out, for `spill`.
pub(super) fn note_spill(ctx: &egui::Context, title: &str, spill: f32) {
    ctx.data_mut(|d| d.insert_temp(spill_id(title), spill.max(0.0)));
}

/// How far the content of dialog `title` (as drawn inside the main window)
/// reached past the width it was given, the last time it was drawn: none
/// for a dialog whose rows keep to their room. Content that spills makes the
/// dialog wider than declared, and a dialog in its own window wider still.
/// For tests.
pub fn spill(ctx: &egui::Context, title: &str) -> Option<f32> {
    ctx.data(|d| d.get_temp::<f32>(spill_id(title)))
}

#[cfg(test)]
mod tests {
    use egui::{Event, PointerButton, Pos2, Rect};

    use crate::Theme;

    const TITLE: &str = "Resized dialog";

    fn frame(ctx: &egui::Context, theme: &Theme, events: Vec<Event>) -> Rect {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1600.0, 1000.0))),
            events,
            ..Default::default()
        };
        let mut open = true;
        ctx.run_pass(raw, |ctx| {
            crate::widgets::dialog(ctx, theme, TITLE, &mut open, 400.0, |ui| {
                ui.label("body");
            });
        })
        .drop_without_applying_deltas();
        ctx.memory(|m| m.area_rect(egui::Id::unique(TITLE)))
            .expect("the dialog was shown")
    }

    fn button(at: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }
    }

    /// Drag from the middle of the right edge by `dx`; the window after.
    fn drag_right_edge(ctx: &egui::Context, theme: &Theme, dx: f32) -> Rect {
        let before = frame(ctx, theme, Vec::new());
        let grip = Pos2::new(before.right() - 2.0, before.center().y);
        let to = grip + egui::vec2(dx, 0.0);
        frame(ctx, theme, vec![Event::PointerMoved(grip)]);
        frame(ctx, theme, vec![button(grip, true)]);
        frame(
            ctx,
            theme,
            vec![Event::PointerMoved(grip + egui::vec2(dx / 2.0, 0.0))],
        );
        frame(ctx, theme, vec![Event::PointerMoved(to)]);
        frame(ctx, theme, vec![button(to, false)]);
        frame(ctx, theme, Vec::new())
    }

    fn settled(ctx: &egui::Context, theme: &Theme) -> Rect {
        for _ in 0..4 {
            frame(ctx, theme, Vec::new());
        }
        frame(ctx, theme, Vec::new())
    }

    #[test]
    fn dragging_the_right_edge_widens_the_dialog_and_keeps_its_left_side() {
        let ctx = egui::Context::default();
        let theme = Theme::default();
        theme.apply(&ctx);
        let before = settled(&ctx, &theme);
        let after = drag_right_edge(&ctx, &theme, 120.0);
        assert!(
            (after.width() - before.width() - 120.0).abs() < 2.0,
            "{before:?} {after:?}"
        );
        assert!(
            (after.left() - before.left()).abs() < 1.0,
            "the left side stays"
        );
        assert!(super::extra(&ctx, TITLE) > 100.0, "the width added is kept");
    }

    #[test]
    fn it_never_gets_narrower_than_declared() {
        let ctx = egui::Context::default();
        let theme = Theme::default();
        theme.apply(&ctx);
        let before = settled(&ctx, &theme);
        let after = drag_right_edge(&ctx, &theme, -150.0);
        assert!(
            (after.width() - before.width()).abs() < 1.0,
            "{before:?} {after:?}"
        );
        assert_eq!(super::extra(&ctx, TITLE), 0.0);
    }
}
