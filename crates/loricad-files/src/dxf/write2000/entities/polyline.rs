//! Lightweight and classic 3D polyline output for DXF R2000.

use super::{finite, hex, FileError, Handles, Out};

/// A classic 3D polyline with owned WCS vertices.
pub(super) fn polyline3d(
    out: &mut Out,
    handles: &mut Handles,
    owner: u32,
    layer: &str,
    points: &[loricad_core::Point],
    closed: bool,
    paper: bool,
) -> Result<(), FileError> {
    out.pair(100, "AcDb3dPolyline");
    out.pair(66, 1);
    out.point3(10, 0.0, 0.0, 0.0);
    out.pair(70, 8 | i32::from(closed));
    let child = |out: &mut Out, handle: u32, name: &str| {
        out.pair(0, name);
        out.pair(5, hex(handle));
        out.pair(330, hex(owner));
        out.pair(100, "AcDbEntity");
        if paper {
            out.pair(67, 1);
        }
        out.pair(8, layer);
    };
    for p in points {
        child(out, handles.next(), "VERTEX");
        out.pair(100, "AcDbVertex");
        out.pair(100, "AcDb3dPolylineVertex");
        out.point3(10, finite(p.x)?, finite(p.y)?, finite(p.z)?);
        out.pair(70, 32);
    }
    child(out, handles.next(), "SEQEND");
    Ok(())
}

pub(super) fn lwpolyline(
    out: &mut Out,
    points: &[loricad_core::Point],
    bulges: &[f64],
    widths: &[(f64, f64)],
    closed: bool,
    continuous: bool,
) -> Result<(), FileError> {
    out.pair(100, "AcDbPolyline");
    out.pair(90, points.len());
    if let Some(point) = points.first().filter(|p| p.z != 0.0) {
        out.pair(38, finite(point.z)?);
    }
    out.pair(70, i32::from(closed) | if continuous { 128 } else { 0 });
    for (i, p) in points.iter().enumerate() {
        out.pair(10, finite(p.x)?);
        out.pair(20, finite(p.y)?);
        let (start, end) = loricad_core::width::at(widths, i);
        if start != 0.0 || end != 0.0 {
            out.pair(40, finite(start)?);
            out.pair(41, finite(end)?);
        }
        let bulge = loricad_core::bulge::at(bulges, i);
        if bulge != 0.0 {
            out.pair(42, finite(bulge)?);
        }
    }
    Ok(())
}
