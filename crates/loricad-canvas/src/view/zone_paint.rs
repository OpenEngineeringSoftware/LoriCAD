//! Scale zones behind the entities of the Model tab: a dashed outline and a
//! label for what each layout viewport shows. Like the grid they are part of
//! the view only: not picked, snapped to, counted in the extents or plotted.

use super::*;

const DASH: f32 = 8.0;
const GAP: f32 = 5.0;
const LABEL_SIZE: f32 = 12.0;
/// Between a label and the outline or the edge of the canvas.
const LABEL_GAP: f32 = 4.0;
/// A zone smaller than this on screen has no label.
const LABEL_FROM: f32 = 40.0;

impl View {
    /// Show the scale zones of the layouts' viewports in the Model tab.
    pub fn set_show_scale_zones(&mut self, on: bool) {
        self.scale_zones = on;
    }

    pub(super) fn paint_scale_zones(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        style: &CanvasStyle,
        document: &Document,
    ) {
        if !self.scale_zones {
            return;
        }
        let line = Stroke::new(1.0_f32, style.entity.gamma_multiply(0.45));
        let ink = style.entity.gamma_multiply(0.7);
        let mut labels: Vec<Rect> = Vec::new();
        for zone in document.scale_zones() {
            let corners: Vec<Pos2> = zone
                .outline
                .iter()
                .map(|p| self.camera.world_to_screen(*p, rect))
                .collect();
            for (i, from) in corners.iter().enumerate() {
                let to = corners[(i + 1) % corners.len()];
                paint_dashes(painter, rect, *from, to, line);
            }
            let words =
                painter.layout_no_wrap(zone.label(), egui::FontId::proportional(LABEL_SIZE), ink);
            if let Some(at) = label_place(rect, &corners, words.size(), &labels) {
                labels.push(at);
                painter.galley(at.min, words, ink);
            }
        }
    }
}

/// Dashes from `a` to `b`, only those in `rect`: a zone can be far larger
/// than the screen. They are counted from `a`, so they do not crawl along
/// the line as the view moves.
fn paint_dashes(painter: &egui::Painter, rect: Rect, a: Pos2, b: Pos2, stroke: Stroke) {
    let Some((start, end)) = part_inside(rect.expand(DASH), a, b) else {
        return;
    };
    let length = (b - a).length();
    let along = (b - a) / length;
    let (from, to) = (start * length, end * length);
    let mut at = (from / (DASH + GAP)).floor() * (DASH + GAP);
    // Bounded by the screen, whatever rounding does to a far away corner.
    let most = ((rect.width() + rect.height()) / (DASH + GAP)) as usize + 4;
    for _ in 0..most {
        if at >= to {
            break;
        }
        painter.line_segment(
            [a + along * at, a + along * (at + DASH).min(length)],
            stroke,
        );
        at += DASH + GAP;
    }
}

/// The part of the segment from `a` to `b` in `rect`, as fractions of it.
fn part_inside(rect: Rect, a: Pos2, b: Pos2) -> Option<(f32, f32)> {
    let d = b - a;
    if !d.length().is_finite() || d.length() < 1e-3 {
        return None;
    }
    let (mut start, mut end) = (0.0_f32, 1.0_f32);
    for (from, step, min, max) in [
        (a.x, d.x, rect.left(), rect.right()),
        (a.y, d.y, rect.top(), rect.bottom()),
    ] {
        if step == 0.0 {
            if from < min || from > max {
                return None;
            }
            continue;
        }
        let (t, u) = ((min - from) / step, (max - from) / step);
        start = start.max(t.min(u));
        end = end.min(t.max(u));
    }
    (start < end).then_some((start, end))
}

/// Where a label of `size` goes: above the zone's top left, or as near to it
/// as the canvas allows, and below the labels already in the way. `None` when
/// the zone is off the canvas or too small.
fn label_place(rect: Rect, corners: &[Pos2], size: egui::Vec2, taken: &[Rect]) -> Option<Rect> {
    let zone = Rect::from_points(corners);
    if !zone.intersects(rect) || zone.width().max(zone.height()) < LABEL_FROM {
        return None;
    }
    let room = rect.shrink(LABEL_GAP);
    let left = zone.left().max(room.left());
    let top = (zone.top() - LABEL_GAP - size.y).max(room.top());
    let mut at = Rect::from_min_size(egui::pos2(left, top), size);
    while let Some(other) = taken.iter().find(|other| other.intersects(at)) {
        at = Rect::from_min_size(egui::pos2(left, other.bottom() + 1.0), size);
    }
    (at.top() < room.bottom()).then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};

    const CANVAS: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(600.0, 400.0));

    #[test]
    fn only_the_part_on_the_canvas_is_dashed() {
        let part = part_inside(CANVAS, pos2(-600.0, 200.0), pos2(1200.0, 200.0));
        let (start, end) = part.expect("it crosses the canvas");
        assert!((start - 1.0 / 3.0).abs() < 1e-5 && (end - 2.0 / 3.0).abs() < 1e-5);
        assert_eq!(
            part_inside(CANVAS, pos2(-50.0, -5.0), pos2(900.0, -5.0)),
            None
        );
        assert_eq!(part_inside(CANVAS, pos2(9.0, 9.0), pos2(9.0, 9.0)), None);
    }

    #[test]
    fn a_label_stays_on_the_canvas_and_off_the_others() {
        let size = vec2(80.0, 14.0);
        let inside = [pos2(100.0, 100.0), pos2(300.0, 200.0)];
        let first = label_place(CANVAS, &inside, size, &[]).expect("a label");
        assert_eq!(first.min, pos2(100.0, 82.0));
        let second = label_place(CANVAS, &inside, size, &[first]).expect("a label");
        assert!(!second.intersects(first) && second.top() > first.top());
        // Zoomed into the zone, its label keeps to the canvas's corner.
        let around = [pos2(-900.0, -900.0), pos2(2000.0, 2000.0)];
        let corner = label_place(CANVAS, &around, size, &[]).expect("a label");
        assert_eq!(corner.min, pos2(4.0, 4.0));
    }

    #[test]
    fn a_zone_off_the_canvas_or_tiny_has_no_label() {
        let size = vec2(80.0, 14.0);
        let away = [pos2(700.0, 0.0), pos2(900.0, 100.0)];
        assert_eq!(label_place(CANVAS, &away, size, &[]), None);
        let tiny = [pos2(10.0, 10.0), pos2(20.0, 20.0)];
        assert_eq!(label_place(CANVAS, &tiny, size, &[]), None);
    }
}
