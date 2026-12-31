//! The Properties rows of an attached picture, in AutoCAD's words: its
//! levels, its placement and what of it shows. Its width, height and scale
//! are one size, so typing any of them keeps the picture's proportions and
//! its insertion point. Its name and saved path belong to its definition:
//! see `properties_ui/image_rows.rs`.

use loricad_core::{Document, ImageEntity, RasterImageDef, RasterResolutionUnits};
use loricad_ui::key;

use super::{row, Field, Row, Unit};

/// The rows, and whether the clip can be switched: only with a boundary.
macro_rules! rows {
    ($clip:expr) => {
        &[
            row(Field::Brightness, key!("Brightness"), Unit::Count, true),
            row(Field::Contrast, key!("Contrast"), Unit::Count, true),
            row(Field::Fade, key!("Fade"), Unit::Count, true),
            row(Field::X1, key!("Position X"), Unit::Length, true),
            row(Field::Y1, key!("Position Y"), Unit::Length, true),
            row(Field::Angle, key!("Rotation"), Unit::Angle, true),
            row(Field::Width, key!("Width"), Unit::Length, true),
            row(Field::Height, key!("Height"), Unit::Length, true),
            row(Field::Scale, key!("Scale"), Unit::Factor, true),
            row(Field::Shown, key!("Show image"), Unit::Flag, true),
            row(Field::Clipped, key!("Show clipped"), Unit::Flag, $clip),
            row(
                Field::Transparency,
                key!("Background transparency"),
                Unit::Flag,
                true,
            ),
        ]
    };
}

const WHOLE: &[Row] = rows!(false);
const BOUNDED: &[Row] = rows!(true);

pub(super) fn rows(i: &ImageEntity) -> &'static [Row] {
    if i.clip.is_some() {
        BOUNDED
    } else {
        WHOLE
    }
}

/// A picture's levels, which go from 0 to 100.
pub fn is_level(field: Field) -> bool {
    matches!(field, Field::Brightness | Field::Contrast | Field::Fade)
}

fn flag(on: bool) -> f64 {
    if on {
        1.0
    } else {
        0.0
    }
}

/// Every value but the scale, which needs the definition ([`scale`]).
pub(super) fn value(i: &ImageEntity, field: Field) -> f64 {
    match field {
        Field::Brightness => f64::from(i.brightness),
        Field::Contrast => f64::from(i.contrast),
        Field::Fade => f64::from(i.fade),
        Field::X1 => i.insertion.x,
        Field::Y1 => i.insertion.y,
        Field::Angle => i.angle().to_degrees(),
        Field::Width => i.width_units(),
        Field::Height => i.height_units(),
        Field::Shown => flag(i.show),
        Field::Clipped => flag(i.clipping && i.clip.is_some()),
        Field::Transparency => flag(i.transparency),
        _ => f64::NAN,
    }
}

/// The scale as `IMAGEATTACH` counts it: how many times its real size the
/// picture is shown at or, when its file carries no resolution, how many
/// drawing units a pixel measures.
pub(super) fn scale(document: &Document, i: &ImageEntity) -> f64 {
    let pixel = document.raster_def(i.def).and_then(real_pixel);
    i.width_units() / f64::from(i.size_px.0) / pixel.unwrap_or(1.0)
}

/// The real width of a pixel in drawing units, when the definition knows it.
/// Without a resolution AutoCAD writes one over the picture's width, which is
/// no real size: its own scale is then the width in drawing units, but the
/// same picture must not read 1 or 300 by the program that saved it.
fn real_pixel(def: &RasterImageDef) -> Option<f64> {
    let size = def.pixel_size.0;
    let known = def.resolution_units != RasterResolutionUnits::None;
    (known && size.is_finite() && size > 0.0).then_some(size)
}

/// `i` made `new / old` times as large about its insertion point.
pub(super) fn resized(i: &ImageEntity, old: f64, new: f64) -> Option<ImageEntity> {
    let factor = new / old;
    if new <= 0.0 || !factor.is_finite() {
        return None;
    }
    let out = i.scaled(i.insertion, factor);
    out.validate().is_ok().then_some(out)
}

/// `i` with `field` set to `new`, or `None` when that is not allowed.
pub(super) fn with_value(i: &ImageEntity, field: Field, new: f64) -> Option<ImageEntity> {
    let mut out = i.clone();
    let level = || (0.0..=100.0).contains(&new).then(|| new.round() as u8);
    match field {
        Field::Brightness => out.brightness = level()?,
        Field::Contrast => out.contrast = level()?,
        Field::Fade => out.fade = level()?,
        Field::X1 => out.insertion.x = new,
        Field::Y1 => out.insertion.y = new,
        Field::Angle => out = i.rotated(i.insertion, new.to_radians() - i.angle()),
        Field::Width => return resized(i, i.width_units(), new),
        Field::Height => return resized(i, i.height_units(), new),
        Field::Shown => out.show = new != 0.0,
        Field::Clipped if i.clip.is_some() => out.clipping = new != 0.0,
        Field::Transparency => out.transparency = new != 0.0,
        _ => return None,
    }
    out.validate().is_ok().then_some(out)
}

#[cfg(test)]
#[path = "image_tests.rs"]
mod tests;
