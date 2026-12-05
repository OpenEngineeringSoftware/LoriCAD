//! The sample of the canvas on the Appearance page: the draft's colours painted
//! the way the canvas paints them, so a choice is seen before Apply.

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use loricad_canvas::CanvasStyle;

/// A small sample of a space: grid, axes, a line, a selected line, a hovered
/// line, the snap marker, a selection box and the crosshair.
pub fn preview(ui: &mut egui::Ui, style: &CanvasStyle, crosshair: Option<Color32>) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 150.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 2.0, style.background);
    let at = |x: f32, y: f32| {
        Pos2::new(
            rect.left() + rect.width() * x,
            rect.top() + rect.height() * y,
        )
    };
    let line = |a: Pos2, b: Pos2, stroke: Stroke| painter.line_segment([a, b], stroke);
    for i in 1..10 {
        let t = i as f32 / 10.0;
        let stroke = if i == 5 {
            style.grid_major
        } else {
            style.grid_minor
        };
        line(at(t, 0.0), at(t, 1.0), Stroke::new(1.0, stroke));
        line(at(0.0, t), at(1.0, t), Stroke::new(1.0, stroke));
    }
    line(at(0.04, 0.9), at(0.96, 0.9), Stroke::new(1.5, style.axis_x));
    line(
        at(0.04, 0.9),
        at(0.04, 0.06),
        Stroke::new(1.5, style.axis_y),
    );
    line(at(0.1, 0.2), at(0.56, 0.2), Stroke::new(1.5, style.entity));
    line(at(0.1, 0.4), at(0.56, 0.4), Stroke::new(6.0, style.hover));
    line(at(0.1, 0.4), at(0.56, 0.4), Stroke::new(1.5, style.entity));
    line(
        at(0.1, 0.62),
        at(0.56, 0.62),
        Stroke::new(6.0, style.selected_glow),
    );
    line(
        at(0.1, 0.62),
        at(0.56, 0.62),
        Stroke::new(1.5, style.selected),
    );
    painter.rect(
        Rect::from_two_pos(at(0.64, 0.12), at(0.94, 0.5)),
        0.0,
        style.window.gamma_multiply(0.2),
        Stroke::new(1.0, style.window),
        egui::StrokeKind::Inside,
    );
    painter.rect(
        Rect::from_two_pos(at(0.62, 0.4), at(0.84, 0.66)),
        0.0,
        style.crossing.gamma_multiply(0.2),
        Stroke::new(1.0, style.crossing),
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        Rect::from_center_size(at(0.56, 0.2), Vec2::splat(9.0)),
        0.0,
        Stroke::new(1.5, style.snap),
        egui::StrokeKind::Middle,
    );
    let cross = crosshair.unwrap_or(style.crosshair);
    let centre = at(0.8, 0.8);
    line(
        Pos2::new(rect.left() + 2.0, centre.y),
        Pos2::new(rect.right() - 2.0, centre.y),
        Stroke::new(1.0, cross),
    );
    line(
        Pos2::new(centre.x, rect.top() + 2.0),
        Pos2::new(centre.x, rect.bottom() - 2.0),
        Stroke::new(1.0, cross),
    );
}
