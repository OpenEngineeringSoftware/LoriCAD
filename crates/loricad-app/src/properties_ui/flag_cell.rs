//! The yes-or-no value cell of a Properties row: a check box and its word.

use eframe::egui::{self, Align2, FontId, Rect, Sense, Shape, Stroke, Ui};
use loricad_ui::i18n::tr;
use loricad_ui::Theme;
use rust_i18n::t;

/// Side of the box, in points.
const BOX: f32 = 12.0;

/// A check box followed by "Yes", "No" or, when the selected objects
/// disagree (`value` is `None`), a dash and "Varies". A click anywhere in
/// `cell`, or Space while it has the focus, returns the new value: a box that
/// varies turns to yes. A cell that is not `editable` is drawn greyed and
/// never changes.
pub(crate) fn flag_cell(
    ui: &mut Ui,
    theme: &Theme,
    cell: Rect,
    id: egui::Id,
    value: Option<bool>,
    editable: bool,
) -> Option<bool> {
    let c = &theme.colors;
    let response = editable.then(|| {
        ui.interact(cell, id, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
    });
    if let Some(response) = &response {
        if response.hovered() {
            ui.painter().rect_filled(cell.shrink(1.0), 0.0, c.hover);
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                cell.shrink(1.0),
                0.0,
                Stroke::new(1.0_f32, c.accent),
                egui::StrokeKind::Inside,
            );
        }
    }

    let ink = if editable { c.accent } else { c.text_weak };
    let rim = if editable && value != Some(false) {
        c.accent
    } else {
        c.text_weak
    };
    let square = Rect::from_center_size(
        egui::pos2(cell.left() + 8.0 + BOX / 2.0, cell.center().y),
        egui::vec2(BOX, BOX),
    );
    let painter = ui.painter();
    painter.rect_filled(square, 2.0, c.input_bg);
    painter.rect_stroke(
        square,
        2.0,
        Stroke::new(1.0_f32, rim),
        egui::StrokeKind::Inside,
    );
    let mark = Stroke::new(1.6_f32, ink);
    match value {
        Some(true) => {
            let at = |x: f32, y: f32| square.min + egui::vec2(x * BOX, y * BOX);
            painter.add(Shape::line(
                vec![at(0.22, 0.52), at(0.42, 0.72), at(0.78, 0.30)],
                mark,
            ));
        }
        None => {
            let y = square.center().y;
            painter.hline(square.left() + 3.0..=square.right() - 3.0, y, mark);
        }
        Some(false) => {}
    }

    let word = match value {
        Some(true) => t!("Yes").into_owned(),
        Some(false) => t!("No").into_owned(),
        None => tr(crate::attr_rows::VARIES).into_owned(),
    };
    painter.text(
        egui::pos2(square.right() + 6.0, cell.center().y),
        Align2::LEFT_CENTER,
        word,
        FontId::proportional(theme.font_size_body),
        if editable { c.text } else { c.text_weak },
    );

    response
        .filter(egui::Response::clicked)
        .map(|_| value != Some(true))
}
