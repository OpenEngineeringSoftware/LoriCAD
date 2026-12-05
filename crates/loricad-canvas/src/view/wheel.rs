//! The mouse wheel as the notch the hardware sent.

use egui::{Event, MouseWheelUnit, Ui};

/// The vertical wheel movement of this frame, in points, as the backend sent
/// it: egui's own `smooth_scroll_delta` spreads a notch over several frames,
/// and egui 0.38 no longer has the unsmoothed `raw_scroll_delta`.
pub(super) fn raw_scroll_y(ui: &Ui) -> f32 {
    let line = ui.ctx().options(|o| o.input_options.line_scroll_speed);
    ui.input(|i| {
        let page = i.viewport_rect().height();
        i.events
            .iter()
            .map(|e| match e {
                Event::MouseWheel { unit, delta, .. } => match unit {
                    MouseWheelUnit::Point => delta.y,
                    MouseWheelUnit::Line => line * delta.y,
                    MouseWheelUnit::Page => page * delta.y,
                },
                _ => 0.0,
            })
            .sum()
    })
}
