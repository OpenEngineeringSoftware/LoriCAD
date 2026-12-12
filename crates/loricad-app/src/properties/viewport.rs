//! The Properties rows of a layout viewport. Its centre and size can be
//! typed over: a new centre moves it with its view, a new size keeps the
//! drawing where it is on the sheet. Its scale is typed as a ratio (1:50)
//! and keeps the model point at its middle; a locked viewport's scale is
//! read only. A clipped viewport takes its centre and size from its
//! outline, so they are read only too.

use loricad_core::{Bounds, Point, Viewport};
use loricad_ui::key;

use super::{row, Field, Row, Unit};

/// The rows, whether each can be typed over: the frame (centre and size),
/// then the scale.
macro_rules! rows {
    ($frame:expr, $scale:expr) => {
        &[
            row(Field::X1, key!("Center X"), Unit::Length, $frame),
            row(Field::Y1, key!("Center Y"), Unit::Length, $frame),
            row(Field::Width, key!("Width"), Unit::Length, $frame),
            row(Field::Height, key!("Height"), Unit::Length, $frame),
            row(Field::ViewScale, key!("Scale"), Unit::Ratio, $scale),
            row(Field::Locked, key!("Locked"), Unit::Flag, true),
            row(Field::Shown, key!("Shown"), Unit::Flag, true),
            row(Field::Clipped, key!("Clipped"), Unit::Flag, false),
        ]
    };
}

const FREE: &[Row] = rows!(true, true);
const LOCKED: &[Row] = rows!(true, false);
const CLIPPED: &[Row] = rows!(false, true);
const CLIPPED_LOCKED: &[Row] = rows!(false, false);

pub(super) fn rows(v: &Viewport) -> &'static [Row] {
    match (v.clip.is_some(), v.locked) {
        (false, false) => FREE,
        (false, true) => LOCKED,
        (true, false) => CLIPPED,
        (true, true) => CLIPPED_LOCKED,
    }
}

fn flag(on: bool) -> f64 {
    if on {
        1.0
    } else {
        0.0
    }
}

pub(super) fn value(v: &Viewport, field: Field) -> f64 {
    match field {
        Field::X1 => v.center.x,
        Field::Y1 => v.center.y,
        Field::Width => v.width,
        Field::Height => v.height,
        Field::ViewScale => v.scale,
        Field::Locked => flag(v.locked),
        Field::Shown => flag(v.on),
        Field::Clipped => flag(v.clip.is_some()),
        _ => f64::NAN,
    }
}

/// `v` with `field` set to `new`, or `None` when that is not allowed.
pub(super) fn with_value(v: &Viewport, field: Field, new: f64) -> Option<Viewport> {
    let framed = |width: f64, height: f64| {
        let c = v.center;
        let half = (width / 2.0, height / 2.0);
        v.framed_by(Bounds::from_points(
            Point::new(c.x - half.0, c.y - half.1),
            Point::new(c.x + half.0, c.y + half.1),
        ))
    };
    match field {
        Field::X1 => Some(v.moved_by(new - v.center.x, 0.0)),
        Field::Y1 => Some(v.moved_by(0.0, new - v.center.y)),
        Field::Width if new > 0.0 => framed(new, v.height),
        Field::Height if new > 0.0 => framed(v.width, new),
        Field::ViewScale if new > 0.0 && !v.locked => Some(Viewport {
            scale: new,
            ..v.clone()
        }),
        Field::Locked => Some(Viewport {
            locked: new != 0.0,
            ..v.clone()
        }),
        Field::Shown => Some(Viewport {
            on: new != 0.0,
            ..v.clone()
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewport() -> Viewport {
        Viewport {
            center: Point::new(100.0, 80.0),
            width: 120.0,
            height: 60.0,
            view_center: Point::new(5000.0, 3000.0),
            scale: 0.02,
            locked: false,
            on: true,
            frozen: Vec::new(),
            ccs: loricad_core::Ccs::WORLD,
            twist: 0.0,
            clip: None,
        }
    }

    fn close(a: Point, b: Point) -> bool {
        (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
    }

    #[test]
    fn a_new_centre_moves_the_view_and_a_new_size_keeps_the_drawing_on_the_sheet() {
        let v = viewport();
        let model = Point::new(5100.0, 2900.0);
        let moved = with_value(&v, Field::X1, 130.0).unwrap();
        assert_eq!(moved.center, Point::new(130.0, 80.0));
        assert!(close(
            moved.model_to_paper(model),
            v.model_to_paper(model).translated(30.0, 0.0)
        ));
        let wider = with_value(&v, Field::Width, 200.0).unwrap();
        assert_eq!((wider.center, wider.width), (v.center, 200.0));
        assert!(close(wider.model_to_paper(model), v.model_to_paper(model)));
        assert!(with_value(&v, Field::Height, 0.0).is_none());
    }

    #[test]
    fn the_scale_is_a_ratio_and_a_locked_viewport_keeps_it() {
        let v = viewport();
        let units = loricad_core::Units::default();
        assert_eq!(
            super::super::format(&units, Unit::Ratio, value(&v, Field::ViewScale)),
            "1:50"
        );
        let scaled = with_value(&v, Field::ViewScale, 0.01).unwrap();
        assert_eq!((scaled.scale, scaled.view_center), (0.01, v.view_center));
        let locked = with_value(&v, Field::Locked, 1.0).unwrap();
        assert!(locked.locked);
        assert!(with_value(&locked, Field::ViewScale, 0.01).is_none());
        let scale_row = |v: &Viewport| {
            rows(v)
                .iter()
                .find(|r| r.field == Field::ViewScale)
                .unwrap()
                .editable
        };
        assert!(scale_row(&v) && !scale_row(&locked));
    }

    #[test]
    fn a_clipped_viewport_s_frame_is_read_only() {
        let v = Viewport {
            clip: Some(loricad_core::EntityId(7)),
            ..viewport()
        };
        let frame = rows(&v)
            .iter()
            .filter(|r| matches!(r.field, Field::X1 | Field::Width));
        assert!(frame.clone().count() == 2 && frame.into_iter().all(|r| !r.editable));
        assert_eq!(value(&v, Field::Clipped), 1.0);
        assert!(!with_value(&v, Field::Shown, 0.0).unwrap().on);
    }
}
