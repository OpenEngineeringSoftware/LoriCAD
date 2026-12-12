//! The strip under the panels that holds their names, and the lines between
//! panels.

use egui::layers::ShapeIdx;
use egui::{pos2, vec2, Color32, Rect, Sense, Ui};

use super::{LARGE_H, PANEL_TITLE_H};

/// Space between the tab strip and the panels.
pub(super) const TOP_MARGIN: i8 = 4;

/// Fill the strip for the panels' names, across the whole width (`edges`), in
/// the shape slot `fill` that was reserved before the panels were drawn.
pub(super) fn paint(ui: &Ui, fill: ShapeIdx, row: Rect, (left, right): (f32, f32), color: Color32) {
    let top = row.top() + LARGE_H;
    let band = Rect::from_min_max(
        pos2(left, top),
        pos2(right, row.bottom().max(top + PANEL_TITLE_H)),
    );
    ui.painter()
        .set(fill, egui::Shape::rect_filled(band, 0.0, color));
}

/// The line after a panel, beginning at the lower edge of the tab strip.
pub(super) fn divider(ui: &mut Ui, color: Color32, height: f32) {
    ui.add_space(4.0);
    let (mut rect, _) = ui.allocate_exact_size(vec2(1.0, height), Sense::hover());
    rect.min.y -= f32::from(TOP_MARGIN);
    ui.painter().rect_filled(rect, 0.0, color);
    ui.add_space(4.0);
}
