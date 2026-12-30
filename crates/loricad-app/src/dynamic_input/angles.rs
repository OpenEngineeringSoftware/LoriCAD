//! Angle fields: the number shown for a direction, and back.
use loricad_core::units::{format_angle, parse_angle};
use loricad_core::{AngleFormat, Units};

use crate::coordinates::Reading;

/// The number an angle field holds for the world direction `direction`:
/// degrees measured in the coordinate system, from the base angle, or for an
/// amount to turn by (`turn`), from the system's X axis.
pub(super) fn angle_field(direction: f64, turn: bool, reading: Reading) -> f64 {
    let units = &reading.units;
    let local = reading.ccs.angle_from_world(direction);
    let from = if turn {
        units.from_display_angle(0.0)
    } else {
        0.0
    };
    units.to_display_angle(local + from).to_degrees()
}

/// [`angle_field`] as the field shows it: half a turn either way, so 270
/// reads as -90.
pub(super) fn shown_angle(direction: f64, turn: bool, reading: Reading) -> f64 {
    let degrees = angle_field(direction, turn, reading).rem_euclid(360.0);
    if degrees > 180.0 {
        degrees - 360.0
    } else {
        degrees
    }
}

/// The world direction of an angle field holding `degrees` (see
/// [`angle_field`]).
pub(super) fn field_direction(degrees: f64, turn: bool, reading: Reading) -> f64 {
    let units = &reading.units;
    let from = if turn {
        units.from_display_angle(0.0)
    } else {
        0.0
    };
    reading
        .ccs
        .angle_to_world(units.from_display_angle(degrees.to_radians()) - from)
}

/// The units an included angle reads in: the drawing's angle format, but
/// from no base angle and counter-clockwise; bearings, which mean nothing for
/// an amount of turn, read as plain degrees.
pub(crate) fn sweep_units(units: &Units) -> Units {
    let mut units = *units;
    units.base_angle = 0.0;
    units.clockwise = false;
    if units.angle == AngleFormat::Surveyor {
        units.angle = AngleFormat::DecimalDegrees;
    }
    units
}

/// The degrees of an included angle typed as `text`.
pub(super) fn parse_sweep(units: &Units, text: &str) -> Option<f64> {
    parse_angle(&sweep_units(units), text).map(f64::to_degrees)
}

/// An included angle of `degrees` written in the drawing's angle format.
pub(super) fn sweep_text(degrees: f64, units: &Units) -> String {
    format_angle(&sweep_units(units), degrees.to_radians())
}
