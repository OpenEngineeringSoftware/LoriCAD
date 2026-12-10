//! Classic polylines in legacy DXF files.

use super::{finite, Out};
use crate::FileError;
use loricad_core::Point;

/// An old-style POLYLINE: a header, one VERTEX per point, then SEQEND.
#[allow(clippy::too_many_arguments)]
pub(super) fn polyline(
    out: &mut Out,
    common: &mut impl FnMut(&mut Out) -> Result<(), FileError>,
    layer: &str,
    points: &[Point],
    bulges: &[f64],
    widths: &[(f64, f64)],
    closed: bool,
    continuous: bool,
) -> Result<(), FileError> {
    let elevation = points.first().map_or(0.0, |p| p.z);
    let spatial = points.iter().any(|p| p.z != elevation);
    if spatial && (!bulges.is_empty() || !widths.is_empty()) {
        return Err(FileError::Unsupported(
            "a non-planar polyline cannot have DXF arc bulges or widths".into(),
        ));
    }
    out.pair(0, "POLYLINE");
    common(out)?;
    out.pair(66, 1);
    out.point3(10, 0.0, 0.0, if spatial { 0.0 } else { finite(elevation)? });
    out.pair(
        70,
        i32::from(closed) | if continuous { 128 } else { 0 } | if spatial { 8 } else { 0 },
    );
    for (i, p) in points.iter().enumerate() {
        out.pair(0, "VERTEX");
        out.pair(8, layer);
        out.point3(10, finite(p.x)?, finite(p.y)?, finite(p.z)?);
        if spatial {
            out.pair(70, 32);
        }
        // A bulge turns the segment from this vertex to the next into an arc.
        let bulge = loricad_core::bulge::at(bulges, i);
        if bulge != 0.0 {
            out.pair(42, finite(bulge)?);
        }
        // Start and end width of that same segment.
        let (start, end) = loricad_core::width::at(widths, i);
        if start != 0.0 || end != 0.0 {
            out.pair(40, finite(start)?);
            out.pair(41, finite(end)?);
        }
    }
    out.pair(0, "SEQEND");
    out.pair(8, layer);
    Ok(())
}
