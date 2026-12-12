//! Splines of a DWG as the drawing's own kind.

use loricad_core::{KnotParameterization, Point, Spline};
use loricad_dwg::Shape;

use super::{point, Refused};
use crate::native::spline::MAX_FILE_SPLINE_POINTS;

/// A spline from its control frame, checked as a file's would be.
pub(super) fn spline(
    degree: u32,
    control_points: &[[f64; 2]],
    knots: &[f64],
    weights: &[f64],
    (closed, periodic): (bool, bool),
    (knot_tolerance, control_point_tolerance): (f64, f64),
) -> Result<Spline, Refused> {
    if control_points.len() > MAX_FILE_SPLINE_POINTS {
        return Err(Refused::Spline);
    }
    let spline = Spline {
        degree: u8::try_from(degree).map_err(|_| Refused::Spline)?,
        control_points: control_points.iter().map(|&p| point(p)).collect(),
        knots: knots.to_vec(),
        // Weights that are all 1 make an ordinary spline.
        weights: weights.iter().any(|w| *w != 1.0).then(|| weights.to_vec()),
        closed: closed || periodic,
        periodic,
        knot_tolerance,
        control_point_tolerance,
        fit: None,
    };
    spline.validate().map_err(|_| Refused::Spline)?;
    Ok(spline)
}

/// A spline stored by its fit points alone, fitted as AutoCAD does when no
/// end tangents are given: a cubic, natural at its ends or smooth where it
/// closes.
pub(super) fn fit_spline(shape: &Shape) -> Result<Spline, Refused> {
    let Shape::FitSpline {
        degree,
        points,
        tolerance,
        start_tangent,
        end_tangent,
        knots,
        closed,
    } = shape
    else {
        return Err(Refused::FitSpline);
    };
    let parameterization = match knots {
        None | Some(0) => KnotParameterization::Chord,
        Some(1) => KnotParameterization::SqrtChord,
        Some(2) => KnotParameterization::Uniform,
        Some(_) => return Err(Refused::FitSpline),
    };
    if *degree != 3 || start_tangent.is_some() || end_tangent.is_some() {
        return Err(Refused::FitSpline);
    }
    if points.len() > MAX_FILE_SPLINE_POINTS {
        return Err(Refused::Spline);
    }
    let through: Vec<Point> = points.iter().map(|&p| point(p)).collect();
    let made = if *closed {
        Spline::from_closed_fit_points(through, parameterization)
    } else {
        Spline::from_fit_points(through, parameterization)
    };
    let mut spline = made.map_err(|_| Refused::Spline)?;
    if let Some(fit) = spline.fit.as_mut() {
        fit.tolerance = *tolerance;
    }
    Ok(spline)
}
