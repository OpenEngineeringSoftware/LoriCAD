//! The Properties rows of text, and numeric property edits for single-line
//! text, including its two-point modes.

use loricad_core::{arc, Point, SingleLineText, TextAlignmentMode};
use loricad_ui::key;

use super::{row, Field, Row, Unit};

/// The rows of multiline text.
pub(super) const MTEXT: &[Row] = &[
    row(Field::X1, key!("Insertion X"), Unit::Length, true),
    row(Field::Y1, key!("Insertion Y"), Unit::Length, true),
    row(Field::Angle, key!("Rotation"), Unit::Angle, true),
    row(Field::Height, key!("Text height"), Unit::Length, true),
    row(Field::Width, key!("Width"), Unit::Length, true),
];

/// The rows of single-line text and of an attribute definition.
pub(super) const ATTRIBUTE_DEFINITION: &[Row] = &[
    row(Field::X1, key!("Position X"), Unit::Length, true),
    row(Field::Y1, key!("Position Y"), Unit::Length, true),
    row(Field::Angle, key!("Rotation"), Unit::Angle, true),
    row(Field::Height, key!("Text height"), Unit::Length, true),
    row(Field::WidthFactor, key!("Width factor"), Unit::Factor, true),
    row(Field::Oblique, key!("Oblique angle"), Unit::Slant, true),
    row(Field::Backward, key!("Backwards"), Unit::Flag, true),
    row(Field::UpsideDown, key!("Upside down"), Unit::Flag, true),
];

/// Letters lean no further than this, in degrees, as in a text style.
const MOST_OBLIQUE: f64 = 85.0;

/// Whether `field` says where text is, not how it looks: those rows stay in
/// the panel's Geometry section, the others go under Text.
pub fn places_text(field: Field) -> bool {
    matches!(field, Field::X1 | Field::Y1)
}

/// `degrees` as a slant in radians, or `None` when it leans too far.
pub(super) fn oblique(degrees: f64) -> Option<f64> {
    (degrees.abs() <= MOST_OBLIQUE).then(|| degrees.to_radians())
}

const BACKWARD: u8 = 2;
const UPSIDE_DOWN: u8 = 4;

fn bit(field: Field) -> u8 {
    if field == Field::Backward {
        BACKWARD
    } else {
        UPSIDE_DOWN
    }
}

/// 1 when `field`'s bit is set in the generation `flags`, else 0.
pub(super) fn flag(flags: u8, field: Field) -> f64 {
    f64::from(flags & bit(field) != 0)
}

/// `flags` with `field`'s bit set when `new` is not zero, else cleared.
pub(super) fn with_flag(flags: u8, field: Field, new: f64) -> u8 {
    if new != 0.0 {
        flags | bit(field)
    } else {
        flags & !bit(field)
    }
}

pub(super) fn with_value(
    text: &mut SingleLineText,
    field: Field,
    new: f64,
    positive: bool,
) -> Option<()> {
    match field {
        Field::X1 => {
            if let Some(a) = &mut text.alignment {
                a.second.x += new - text.placement.position.x;
            }
            text.placement.position.x = new;
        }
        Field::Y1 => {
            if let Some(a) = &mut text.alignment {
                a.second.y += new - text.placement.position.y;
            }
            text.placement.position.y = new;
        }
        Field::Angle => set_angle(text, arc::normalize(new.to_radians())),
        Field::Height if positive => set_height(text, new),
        Field::WidthFactor if positive => set_width_factor(text, new),
        Field::Oblique => text.placement.oblique = oblique(new)?,
        Field::Backward | Field::UpsideDown => {
            text.placement.generation_flags =
                with_flag(text.placement.generation_flags, field, new);
        }
        _ => return None,
    }
    Some(())
}

fn set_angle(text: &mut SingleLineText, angle: f64) {
    if let Some(a) = &mut text.alignment {
        let length =
            (a.second.x - text.placement.position.x).hypot(a.second.y - text.placement.position.y);
        a.second = Point::new(
            text.placement.position.x + length * angle.cos(),
            text.placement.position.y + length * angle.sin(),
        );
    }
    text.placement.rotation = angle;
}

/// Text between two points grows from the first, so the second follows.
fn set_width_factor(text: &mut SingleLineText, factor: f64) {
    let first = text.placement.position;
    if let Some(a) = &mut text.alignment {
        let ratio = factor / text.placement.width_factor;
        a.second = Point::new(
            first.x + (a.second.x - first.x) * ratio,
            first.y + (a.second.y - first.y) * ratio,
        );
    }
    text.placement.width_factor = factor;
}

fn set_height(text: &mut SingleLineText, height: f64) {
    if let Some(a) = &mut text.alignment {
        match a.mode {
            TextAlignmentMode::Align => {
                let ratio = height / text.placement.height;
                a.second = Point::new(
                    text.placement.position.x + (a.second.x - text.placement.position.x) * ratio,
                    text.placement.position.y + (a.second.y - text.placement.position.y) * ratio,
                );
            }
            TextAlignmentMode::Fit => {
                text.placement.width_factor *= text.placement.height / height;
            }
        }
    }
    text.placement.height = height;
}

#[cfg(test)]
mod tests {
    use super::super::{rows, value, with_value};
    use super::*;
    use loricad_core::{Entity, TextStyleId};

    fn text() -> Entity {
        Entity::Text(Box::new(SingleLineText::new(
            Point::new(0.0, 0.0),
            2.0,
            "Hello",
            TextStyleId::STANDARD,
        )))
    }

    fn shown(entity: &Entity) -> (f64, f64) {
        (
            value(entity, Field::Backward),
            value(entity, Field::UpsideDown),
        )
    }

    #[test]
    fn text_shows_and_edits_its_own_backwards_and_upside_down() {
        assert!(rows(&text()).iter().any(|r| r.field == Field::Backward));
        let t = text();
        assert_eq!(shown(&t), (0.0, 0.0));
        let back = with_value(&t, Field::Backward, 1.0).unwrap();
        assert_eq!(shown(&back), (1.0, 0.0));
        let both = with_value(&back, Field::UpsideDown, 1.0).unwrap();
        assert_eq!(shown(&both), (1.0, 1.0));
        let Entity::Text(inner) = &both else {
            panic!("still text")
        };
        assert_eq!(inner.placement.generation_flags, 6);
        assert!(inner.projection().mirror.backward && inner.projection().mirror.upside_down);
        let neither = with_value(
            &with_value(&both, Field::Backward, 0.0).unwrap(),
            Field::UpsideDown,
            0.0,
        );
        assert_eq!(shown(&neither.unwrap()), (0.0, 0.0));
    }

    #[test]
    fn text_shows_and_edits_its_width_factor_and_slant() {
        let t = text();
        assert_eq!(value(&t, Field::WidthFactor), 1.0);
        let narrow = with_value(&t, Field::WidthFactor, 0.8).unwrap();
        assert_eq!(value(&narrow, Field::WidthFactor), 0.8);
        assert!(with_value(&t, Field::WidthFactor, 0.0).is_none());
        let leaning = with_value(&t, Field::Oblique, -15.0).unwrap();
        assert!((value(&leaning, Field::Oblique) + 15.0).abs() < 1e-9);
        assert!(with_value(&t, Field::Oblique, 90.0).is_none());
        let units = loricad_core::Units::default();
        assert_eq!(super::super::format(&units, Unit::Slant, -15.0), "-15");
        assert_eq!(
            super::super::parse(&units, Unit::Slant, "-15\u{b0}"),
            Some(-15.0)
        );
    }

    #[test]
    fn a_wider_fitted_text_still_ends_at_its_second_point() {
        let style = loricad_core::TextStyle::standard();
        let mut fitted = SingleLineText::new(Point::default(), 2.0, "Hello", TextStyleId::STANDARD);
        fitted
            .resolve_alignment(TextAlignmentMode::Fit, Point::new(12.0, 0.0), &style)
            .unwrap();
        let twice = fitted.placement.width_factor * 2.0;
        with_value_of(&mut fitted, twice);
        let end = fitted.alignment.unwrap().second.x;
        let width = fitted.projection().layout(&style).actual_width;
        assert!((end - 24.0).abs() < 1e-9 && (width - end).abs() < 1e-6);
    }

    fn with_value_of(text: &mut SingleLineText, factor: f64) {
        super::with_value(text, Field::WidthFactor, factor, true).unwrap();
    }

    #[test]
    fn other_flag_bits_are_kept() {
        assert_eq!(with_flag(0b1000_0001, Field::Backward, 1.0), 0b1000_0011);
        assert_eq!(with_flag(0b1000_0111, Field::Backward, 0.0), 0b1000_0101);
    }
}
