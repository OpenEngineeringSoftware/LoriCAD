//! Opening a window of the system (a file dialog, say). Dialogs and panels
//! shown in their own OS windows are kept above the main one, so they would
//! cover that window: they are let down first.

use egui::Ui;

use crate::Theme;

/// Where one opening has got to: asked for, waited one pass, then the system
/// window opened (which ends it).
#[derive(Clone, Copy)]
enum Step {
    Asked,
    Down,
}

/// The number of the main window's pass, which counts the frames whichever
/// window is being drawn.
fn pass_nr(ctx: &egui::Context) -> u64 {
    ctx.cumulative_pass_nr_for(egui::ViewportId::ROOT)
}

/// Whether what was noted in pass `noted` still holds: in that pass and the
/// next. An opening given up half way is so forgotten by itself.
fn holds(ctx: &egui::Context, noted: u64) -> bool {
    noted + 1 >= pass_nr(ctx)
}

fn down_id() -> egui::Id {
    egui::Id::unique("dialogs_let_down")
}

/// Whether the windows are let down for a system window just now.
pub(super) fn let_down(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<u64>(down_id()))
        .is_some_and(|noted| holds(ctx, noted))
}

/// Let the windows down for a system window, then say when to open it. Call
/// it once a pass with the same `key`; `asked` starts it. `true` comes two
/// passes later, once the windows are no longer above the others (a window
/// level changes only between passes, and the system window blocks the pass
/// that opens it); they are raised again by themselves once it is closed.
/// With dialogs inside the main window there is nothing to wait for.
pub fn windows_let_down(ctx: &egui::Context, key: egui::Id, asked: bool) -> bool {
    if !super::dialog_window::viewport_mode(ctx) {
        return asked;
    }
    let step = ctx
        .data(|d| d.get_temp::<(Step, u64)>(key))
        .filter(|(_, noted)| holds(ctx, *noted))
        .map(|(step, _)| step);
    let next = match step {
        None if !asked => return false,
        None => Some(Step::Asked),
        Some(Step::Asked) => Some(Step::Down),
        Some(Step::Down) => None,
    };
    let now = pass_nr(ctx);
    ctx.data_mut(|d| {
        d.insert_temp(down_id(), now);
        match next {
            Some(step) => {
                d.insert_temp(key, (step, now));
            }
            None => d.remove::<(Step, u64)>(key),
        }
    });
    ctx.request_repaint();
    next.is_none()
}

/// A secondary button whose click opens a system window: `true` when it is
/// time to open it (see [`windows_let_down`]).
pub fn file_button(ui: &mut Ui, theme: &Theme, text: &str) -> bool {
    let response = super::secondary_button(ui, theme, text);
    let key = response.id.with("file_button_step");
    windows_let_down(ui.ctx(), key, response.clicked())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pass(ctx: &egui::Context, theme: &Theme, events: Vec<egui::Event>) -> (bool, egui::Rect) {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 300.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = (false, egui::Rect::NOTHING);
        ctx.run_ui(raw, |ui| {
            let open = file_button(ui, theme, "Browse...");
            out = (open, ui.min_rect());
        })
        .drop_without_applying_deltas();
        out
    }

    fn press(at: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn with_dialogs_in_windows_the_file_dialog_waits_until_they_are_let_down() {
        let ctx = egui::Context::default();
        let theme = Theme::default();
        theme.apply(&ctx);
        super::super::set_dialogs_in_windows(&ctx, true);
        let (_, rect) = pass(&ctx, &theme, vec![]);
        let at = rect.center();
        pass(
            &ctx,
            &theme,
            vec![egui::Event::PointerMoved(at), press(at, true)],
        );
        // The click: the dialogs are let down, the file dialog not opened yet.
        let (open, _) = pass(&ctx, &theme, vec![press(at, false)]);
        assert!(!open);
        assert!(let_down(&ctx));
        // One pass for the window level to change.
        let (open, _) = pass(&ctx, &theme, vec![]);
        assert!(!open);
        assert!(let_down(&ctx));
        let (open, _) = pass(&ctx, &theme, vec![]);
        assert!(open, "the file dialog opens on the third pass");
        // Once it is closed, the dialogs are raised again.
        let (open, _) = pass(&ctx, &theme, vec![]);
        assert!(!open);
        let (open, _) = pass(&ctx, &theme, vec![]);
        assert!(!open);
        assert!(!let_down(&ctx));
    }

    #[test]
    fn with_dialogs_inside_the_main_window_the_click_opens_it_at_once() {
        let ctx = egui::Context::default();
        let theme = Theme::default();
        theme.apply(&ctx);
        let (_, rect) = pass(&ctx, &theme, vec![]);
        let at = rect.center();
        pass(
            &ctx,
            &theme,
            vec![egui::Event::PointerMoved(at), press(at, true)],
        );
        let (open, _) = pass(&ctx, &theme, vec![press(at, false)]);
        assert!(open);
        assert!(!let_down(&ctx));
    }
}
