//! A text field with buttons after it on one row, the field taking what the
//! buttons leave.

use egui::{Align, Layout, Response, TextEdit, Ui};

/// A single-line text field followed by the widgets `after` adds, on a row
/// as wide as the room there is. The widgets are laid out first, from the
/// right edge leftwards, and the field takes what they leave: a field sized
/// by a guess at their width made the row wider than its room whenever the
/// guess fell short (a longer translation, another font), and a dialog in its
/// own window grew to fit it. `after` adds its widgets right to left, so the
/// last one added sits next to the field.
pub fn field_row(ui: &mut Ui, text: &mut String, after: impl FnOnce(&mut Ui)) -> Response {
    field_row_with(ui, Align::Center, after, |ui, room| {
        ui.add(TextEdit::singleline(text).desired_width(room))
    })
}

/// As [`field_row`], for a field of another kind: `field` draws it in the
/// width it is given. `align` places the widgets beside a field taller than
/// they are (`Align::Min`: at its top).
pub fn field_row_with<R>(
    ui: &mut Ui,
    align: Align,
    after: impl FnOnce(&mut Ui),
    field: impl FnOnce(&mut Ui, f32) -> R,
) -> R {
    let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(align), |ui| {
        after(ui);
        let room = ui.available_width();
        field(ui, room)
    })
    .inner
}

#[cfg(test)]
mod tests {
    use egui::{Pos2, RawInput, Rect};

    /// The row's width and the field's, in a panel `room` wide, with a button
    /// labelled `label` after the field.
    fn lay_out(room: f32, label: &str) -> (f32, f32) {
        let ctx = egui::Context::default();
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 400.0))),
            ..Default::default()
        };
        let (mut row, mut field) = (0.0, 0.0);
        let mut text = String::from("C:/plans/Ground floor.dwg");
        ctx.run_pass(raw, |ctx| {
            egui::Area::new(egui::Id::unique("row")).show(ctx, |ui| {
                ui.set_width(room);
                let response = ui.scope(|ui| {
                    field = super::field_row(ui, &mut text, |ui| {
                        let _ = ui.button(label);
                    })
                    .rect
                    .width();
                });
                row = response.response.rect.width();
            });
        })
        .drop_without_applying_deltas();
        (row, field)
    }

    #[test]
    fn the_row_keeps_to_its_room_whatever_the_button_says() {
        for label in ["Browse...", "Parcourir les dossiers..."] {
            let (row, field) = lay_out(400.0, label);
            assert!(row <= 400.0 + 0.01, "{label}: row {row}");
            assert!(field > 150.0, "{label}: field {field}");
        }
        let (_, short) = lay_out(400.0, "Browse...");
        let (_, long) = lay_out(400.0, "Parcourir les dossiers...");
        assert!(long < short, "a longer button leaves the field less room");
    }
}
