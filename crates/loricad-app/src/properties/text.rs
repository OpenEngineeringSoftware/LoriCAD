//! Numeric property edits for single-line text, including its two-point modes.

use loricad_core::{arc, Point, SingleLineText, TextAlignmentMode};

use loricad_ui::key;

use super::{row, Field, Row, Unit};

pub(super) const MTEXT: &[Row] = &[
    row(Field::X1, key!("Insertion X"), Unit::Length, true),
    row(Field::Y1, key!("Insertion Y"), Unit::Length, true),
    row(Field::Z1, key!("Insertion Z"), Unit::Length, false),
    row(Field::Angle, key!("Rotation"), Unit::Angle, true),
    row(Field::Height, key!("Text height"), Unit::Length, true),
    row(Field::Width, key!("Width"), Unit::Length, true),
];

pub(super) const ATTRIBUTE_DEFINITION: &[Row] = &[
    row(Field::X1, key!("Position X"), Unit::Length, true),
    row(Field::Y1, key!("Position Y"), Unit::Length, true),
    row(Field::Angle, key!("Rotation"), Unit::Angle, true),
    row(Field::Height, key!("Text height"), Unit::Length, true),
];

pub(super) const TEXT: &[Row] = &[
    ATTRIBUTE_DEFINITION[0],
    ATTRIBUTE_DEFINITION[1],
    row(Field::Z1, key!("Position Z"), Unit::Length, false),
    ATTRIBUTE_DEFINITION[2],
    ATTRIBUTE_DEFINITION[3],
];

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
        _ => return None,
    }
    Some(())
}

fn set_angle(text: &mut SingleLineText, angle: f64) {
    if let Some(a) = &mut text.alignment {
        let length =
            (a.second.x - text.placement.position.x).hypot(a.second.y - text.placement.position.y);
        a.second = Point::xyz(
            text.placement.position.x + length * angle.cos(),
            text.placement.position.y + length * angle.sin(),
            a.second.z,
        );
    }
    text.placement.rotation = angle;
}

fn set_height(text: &mut SingleLineText, height: f64) {
    if let Some(a) = &mut text.alignment {
        match a.mode {
            TextAlignmentMode::Align => {
                let ratio = height / text.placement.height;
                a.second = Point::xyz(
                    text.placement.position.x + (a.second.x - text.placement.position.x) * ratio,
                    text.placement.position.y + (a.second.y - text.placement.position.y) * ratio,
                    a.second.z,
                );
            }
            TextAlignmentMode::Fit => {
                text.placement.width_factor *= text.placement.height / height;
            }
        }
    }
    text.placement.height = height;
}
