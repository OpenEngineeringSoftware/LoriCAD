//! A tight, transparent sheet of an extracted drawing for vector exchange.

use super::{add_viewed, PlotError, PlotSheet, TOLERANCE_MM};
use crate::{Bounds, Document, Entity, Point};

/// An SVG pixel at 96 dpi. For a unitless drawing, one drawing unit is one pixel.
pub const SVG_PIXEL_MM: f64 = 25.4 / 96.0;

const MAX_VECTOR_PATHS: usize = 100_000;
const MAX_VECTOR_POINTS: usize = 250_000;

pub fn vector_selection(document: &Document) -> Result<PlotSheet, PlotError> {
    let scale = document
        .units()
        .insert
        .metres()
        .map_or(SVG_PIXEL_MM, |metres| metres * 1000.0);
    let objects = || {
        document
            .objects()
            .iter()
            .flat_map(|object| document.drawn(object))
            .filter(|object| {
                !matches!(
                    &object.entity,
                    Entity::Image(_) | Entity::Ray { .. } | Entity::Xline { .. }
                )
            })
    };
    let bounds = objects()
        .map(|object| object.bounds())
        .filter(Bounds::is_finite)
        .reduce(Bounds::union)
        .ok_or(PlotError::Invalid(
            crate::plot_plan::PlotValidationError::NothingToPlot,
        ))?;
    // Half of the widest selected stroke plus clearance around hairlines.
    let margin = objects()
        .map(|object| f64::from(document.lineweight_of(&object).mm()))
        .fold(TOLERANCE_MM, f64::max)
        * 0.5
        + TOLERANCE_MM;
    let width = (bounds.max.x - bounds.min.x) * scale + 2.0 * margin;
    let height = (bounds.max.y - bounds.min.y) * scale + 2.0 * margin;
    if !width.is_finite() || !height.is_finite() {
        return Err(PlotError::ResourceLimit);
    }
    let mut sheet = PlotSheet {
        pictures: Vec::new(),
        folder: None,
        width,
        height,
        paths: Vec::new(),
        fills: Vec::new(),
        notes: Vec::new(),
    };
    let frame = Bounds::from_points(Point::default(), Point::new(width, height));
    let window = Bounds::from_points(
        Point::new(bounds.min.x - margin / scale, bounds.min.y - margin / scale),
        Point::new(bounds.max.x + margin / scale, bounds.max.y + margin / scale),
    );
    let map = |p: Point| {
        Point::new(
            (p.x - bounds.min.x) * scale + margin,
            (p.y - bounds.min.y) * scale + margin,
        )
    };
    let mut points = 0usize;
    for object in objects() {
        if object.bounds().is_finite() {
            let first_path = sheet.paths.len();
            let first_fill = sheet.fills.len();
            add_viewed(
                &mut sheet,
                document,
                &object,
                TOLERANCE_MM / scale,
                (&map, &frame, &window),
            )?;
            points += sheet.paths[first_path..]
                .iter()
                .map(|path| path.points.len())
                .sum::<usize>();
            points += sheet.fills[first_fill..]
                .iter()
                .flat_map(|fill| &fill.contours)
                .map(Vec::len)
                .sum::<usize>();
            if points > MAX_VECTOR_POINTS
                || sheet.paths.len() + sheet.fills.len() > MAX_VECTOR_PATHS
            {
                return Err(PlotError::ResourceLimit);
            }
        }
    }
    if sheet.paths.is_empty() && sheet.fills.is_empty() {
        return Err(PlotError::Invalid(
            crate::plot_plan::PlotValidationError::NothingToPlot,
        ));
    }
    Ok(sheet)
}
