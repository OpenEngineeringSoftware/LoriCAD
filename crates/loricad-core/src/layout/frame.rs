//! Moving, copying and stretching a viewport's window on the sheet (its
//! grips, MOVE, COPY and STRETCH in paper space). Moving takes the view
//! along, so the drawing goes with the window; reshaping keeps the drawing
//! where it is on the sheet and shows more or less of it.

use super::Viewport;
use crate::{Bounds, Point};

/// A window narrower or lower than this, in sheet units, is refused.
const MIN_VIEWPORT_SIDE: f64 = 1e-6;

impl Viewport {
    /// The window's corners on the sheet, counter-clockwise from the lower
    /// left: the order of its grips.
    pub fn corners(&self) -> [Point; 4] {
        let b = self.paper_bounds();
        [
            b.min,
            Point::new(b.max.x, b.min.y),
            b.max,
            Point::new(b.min.x, b.max.y),
        ]
    }

    /// The window and its view moved together by (`dx`, `dy`) on the sheet:
    /// the drawing goes with it.
    pub fn moved_by(&self, dx: f64, dy: f64) -> Self {
        Viewport {
            center: self.center.translated(dx, dy),
            ..self.clone()
        }
    }

    /// What is drawn, picked and snapped to for the viewport as an object of
    /// its sheet: its rectangle, or nothing for a clipped one, whose outline
    /// object stands for its border.
    pub fn border(&self) -> Option<crate::Entity> {
        let b = self.paper_bounds();
        self.clip.is_none().then_some(crate::Entity::Rectangle {
            min: b.min,
            max: b.max,
        })
    }

    /// The window with corner `corner` (see [`Self::corners`]) taken to `to`,
    /// the opposite corner staying; the drawing stays where it is on the
    /// sheet. `None` when that leaves it no width or no height.
    pub fn with_corner_at(&self, corner: usize, to: Point) -> Option<Self> {
        let opposite = *self.corners().get((corner + 2) % 4)?;
        self.framed_by(Bounds::from_points(opposite, to))
    }

    /// STRETCH: the corners `inside` says are caught move by (`dx`, `dy`).
    /// All four caught moves the window with its view; some caught moves
    /// each side one of its corners is on, the drawing staying on the sheet,
    /// so the window stays a rectangle. `None` when no corner is caught or
    /// the window would be left flat.
    pub fn stretched(&self, inside: impl Fn(Point) -> bool, dx: f64, dy: f64) -> Option<Self> {
        let caught = self.corners().map(inside);
        if caught.iter().all(|c| !c) {
            return None;
        }
        if caught.iter().all(|c| *c) {
            return Some(self.moved_by(dx, dy));
        }
        let shift = |moves: bool, by: f64| if moves { by } else { 0.0 };
        let b = self.paper_bounds();
        let min = Point::new(
            b.min.x + shift(caught[0] || caught[3], dx),
            b.min.y + shift(caught[0] || caught[1], dy),
        );
        let max = Point::new(
            b.max.x + shift(caught[1] || caught[2], dx),
            b.max.y + shift(caught[2] || caught[3], dy),
        );
        self.framed_by(Bounds::from_points(min, max))
    }

    /// ROTATE, SCALE and MIRROR: the window becomes the box round its corners
    /// taken through `map`, the drawing staying where it is on the sheet
    /// (turning or scaling the view with the window is not built). The
    /// window as it was when that leaves it flat.
    pub fn reshaped(&self, map: impl Fn(Point) -> Point) -> Self {
        let corners = self.corners().map(map);
        let frame = corners[1..]
            .iter()
            .fold(Bounds::from_points(corners[0], corners[0]), |b, p| {
                b.union(Bounds::from_points(*p, *p))
            });
        self.framed_by(frame).unwrap_or_else(|| self.clone())
    }

    /// [`Self::reframed`], refusing a flat or unusable window.
    pub fn framed_by(&self, frame: Bounds) -> Option<Self> {
        let wide = frame.max.x - frame.min.x > MIN_VIEWPORT_SIDE;
        let high = frame.max.y - frame.min.y > MIN_VIEWPORT_SIDE;
        let framed = self.reframed(frame);
        (wide && high && framed.is_valid()).then_some(framed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    /// A 100 by 50 window centred at (100, 100) showing model (0, 0) at 1:10.
    fn window() -> Viewport {
        Viewport {
            view_center: p(0.0, 0.0),
            scale: 0.1,
            ..Viewport::framing(p(100.0, 100.0), 100.0, 50.0, None)
        }
    }

    fn close(a: Point, b: Point) -> bool {
        (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
    }

    #[test]
    fn a_moved_window_takes_its_drawing_along() {
        let vp = window();
        let moved = vp.moved_by(30.0, -10.0);
        let model = p(120.0, 40.0);
        let before = vp.model_to_paper(model);
        assert!(close(
            moved.model_to_paper(model),
            before.translated(30.0, -10.0)
        ));
        assert_eq!((moved.width, moved.height, moved.scale), (100.0, 50.0, 0.1));
    }

    #[test]
    fn a_dragged_corner_reshapes_and_the_drawing_stays_on_the_sheet() {
        for twist in [0.0, 0.7] {
            let vp = Viewport { twist, ..window() };
            // The upper right corner (150, 125) goes to (170, 140).
            let grown = vp.with_corner_at(2, p(170.0, 140.0)).unwrap();
            assert!(close(grown.corners()[0], p(50.0, 75.0)));
            assert!(close(grown.corners()[2], p(170.0, 140.0)));
            let model = p(80.0, -30.0);
            assert!(close(grown.model_to_paper(model), vp.model_to_paper(model)));
        }
    }

    #[test]
    fn a_corner_dragged_past_the_opposite_one_turns_the_window_over() {
        let flipped = window().with_corner_at(2, p(20.0, 40.0)).unwrap();
        assert!(close(flipped.corners()[0], p(20.0, 40.0)));
        assert!(close(flipped.corners()[2], p(50.0, 75.0)));
    }

    #[test]
    fn a_flat_window_is_refused() {
        assert!(window().with_corner_at(2, p(170.0, 75.0)).is_none());
        assert!(window().with_corner_at(0, p(150.0, 0.0)).is_none());
    }

    #[test]
    fn stretch_moves_the_sides_of_the_caught_corners() {
        let vp = window();
        // Nothing caught.
        assert!(vp.stretched(|q| q.x > 500.0, 5.0, 5.0).is_none());
        // Everything caught: a move, the drawing following.
        assert_eq!(
            vp.stretched(|_| true, 5.0, 5.0),
            Some(vp.moved_by(5.0, 5.0))
        );
        // The right side: wider, and both right corners take the rise too.
        let right = vp.stretched(|q| q.x > 100.0, 20.0, 3.0).unwrap();
        assert!(close(right.corners()[0], p(50.0, 78.0)));
        assert!(close(right.corners()[2], p(170.0, 128.0)));
        let model = p(-200.0, 100.0);
        assert!(close(right.model_to_paper(model), vp.model_to_paper(model)));
        // One corner: its two sides move, the opposite corner stays.
        let one = vp
            .stretched(|q| q.x < 100.0 && q.y < 100.0, -10.0, -5.0)
            .unwrap();
        assert!(close(one.corners()[0], p(40.0, 70.0)));
        assert!(close(one.corners()[2], p(150.0, 125.0)));
        // A stretch that would flatten it is refused.
        assert!(vp.stretched(|q| q.y > 100.0, 0.0, -50.0).is_none());
    }
}
