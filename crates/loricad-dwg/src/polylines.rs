//! Polylines seen from above: lightweight, old-style 2D and 3D.

use crate::entities::{LwPolylineData, Point3, Polyline2dData, Vertex2dData};
use crate::geometry::{elevation_matters, Orientation};
use crate::report::{Degradation, ImportReport, Normalization, Skipped};
use crate::shapes::{all_sane, flatten, orientation, sane, Shape};

/// Turns vertices into the shape's arrays: bulges and widths are left empty
/// when they are all zero.
fn polyline(
    o: Orientation,
    vertices: Vec<([f64; 2], f64, [f64; 2])>,
    closed: bool,
) -> Result<Shape, Skipped> {
    if vertices.len() < 2 {
        return Err(Skipped::DegeneratePolyline);
    }
    let mut points = Vec::with_capacity(vertices.len());
    let mut bulges = Vec::with_capacity(vertices.len());
    let mut widths = Vec::with_capacity(vertices.len());
    for (point, bulge, width) in vertices {
        if !all_sane(&point) || !sane(bulge) || !all_sane(&width) || width.iter().any(|&w| w < 0.0)
        {
            return Err(Skipped::InvalidGeometry);
        }
        points.push(o.point(point));
        bulges.push(o.bulge(bulge));
        widths.push(width);
    }
    if bulges.iter().all(|&b| b == 0.0) {
        bulges.clear();
    }
    if widths.iter().all(|w| w[0] == 0.0 && w[1] == 0.0) {
        widths.clear();
    }
    Ok(Shape::Polyline {
        points,
        closed,
        bulges,
        widths,
    })
}

pub(crate) fn lwpolyline(d: &LwPolylineData, report: &mut ImportReport) -> Result<Shape, Skipped> {
    if !sane(d.elevation) {
        return Err(Skipped::InvalidGeometry);
    }
    let o = orientation(d.extrusion)?;
    let scale = d
        .points
        .iter()
        .flatten()
        .fold(0.0f64, |m, v| m.max(v.abs()));
    flatten(d.elevation, scale, report);
    let constant = d.constant_width.unwrap_or(0.0);
    let vertices = d
        .points
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let bulge = d.bulges.get(i).copied().unwrap_or(0.0);
            let width = d.widths.get(i).copied().unwrap_or([constant, constant]);
            (p, bulge, width)
        })
        .collect();
    polyline(o, vertices, d.closed)
}

/// A 3D polyline seen from above: its vertices without their heights, as a
/// polyline of straight segments.
pub(crate) fn polyline3d(
    points: &[Point3],
    closed: bool,
    report: &mut ImportReport,
) -> Result<Shape, Skipped> {
    let scale = points.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
    if points.iter().any(|p| elevation_matters(p[2], scale)) {
        report.degrade(Degradation::ElevationFlattened);
    }
    let vertices = points
        .iter()
        .map(|p| ([p[0], p[1]], 0.0, [0.0; 2]))
        .collect();
    polyline(Orientation::Upright, vertices, closed)
}

/// Joins an old-style polyline and its vertices. Spline-frame control points
/// (vertex flag 16) are not on the curve and are dropped, as the vertices the
/// spline fit generated stand for it.
pub(crate) fn polyline2d(
    header: &Polyline2dData,
    vertices: &[&Vertex2dData],
    report: &mut ImportReport,
) -> Result<Shape, Skipped> {
    if !sane(header.elevation) {
        return Err(Skipped::InvalidGeometry);
    }
    let o = orientation(header.extrusion)?;
    let scale = vertices
        .iter()
        .fold(0.0f64, |m, v| m.max(v.point[0].abs()).max(v.point[1].abs()));
    flatten(header.elevation, scale, report);
    let on_curve: Vec<&Vertex2dData> = vertices
        .iter()
        .copied()
        .filter(|v| v.flags & 16 == 0)
        .collect();
    if on_curve.len() != vertices.len() {
        report.degrade(Degradation::SplineFrameVertices);
    }
    let vertices = on_curve
        .iter()
        .map(|v| {
            (
                [v.point[0], v.point[1]],
                v.bulge,
                [v.start_width, v.end_width],
            )
        })
        .collect();
    let shape = polyline(o, vertices, header.flags & 1 != 0)?;
    report.normalize(Normalization::OldPolylineJoined);
    Ok(shape)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::version::DwgVersion;

    #[test]
    fn a_3d_polyline_is_seen_from_above_and_counted() {
        let mut report = ImportReport::new(DwgVersion::R2018);
        let points = [[0.0, 0.0, 0.0], [5.0, 0.0, 3.0], [5.0, 5.0, 0.0]];
        let shape = polyline3d(&points, false, &mut report).unwrap();
        assert_eq!(
            shape,
            Shape::Polyline {
                points: vec![[0.0, 0.0], [5.0, 0.0], [5.0, 5.0]],
                closed: false,
                bulges: vec![],
                widths: vec![],
            }
        );
        assert_eq!(
            report.degraded.get(&Degradation::ElevationFlattened),
            Some(&1)
        );
        assert_eq!(
            polyline3d(&points[..1], false, &mut report),
            Err(Skipped::DegeneratePolyline)
        );
    }
}
