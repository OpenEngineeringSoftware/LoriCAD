//! 3DFACE (§20.4.30): three or four corners, each with a height, and flags
//! that hide edges. Seen from above it is the outline of its visible edges.

use crate::entities::Point3;
use crate::error::DwgError;
use crate::geometry::elevation_matters;
use crate::object::ObjectStreams;
use crate::report::{Degradation, ImportReport, Skipped};
use crate::shapes::{all_sane, Shape};
use crate::version::DwgVersion;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Face3dData {
    pub corners: [Point3; 4],
    /// Bit i set: the edge from corner i to the next is not drawn.
    pub hidden: u16,
}

pub(crate) fn read_face3d(s: &mut ObjectStreams<'_>) -> Result<Face3dData, DwgError> {
    let version = s.version();
    let d = &mut s.data;
    if version < DwgVersion::R2000 {
        let corners = [d.bd3()?, d.bd3()?, d.bd3()?, d.bd3()?];
        return Ok(Face3dData {
            corners,
            hidden: d.bs()?,
        });
    }
    let no_flags = d.bit()?;
    let z_is_zero = d.bit()?;
    let x = d.rd()?;
    let y = d.rd()?;
    let z = if z_is_zero { 0.0 } else { d.rd()? };
    let mut corners = [[x, y, z]; 4];
    for i in 1..4 {
        let before = corners[i - 1];
        corners[i] = [d.dd(before[0])?, d.dd(before[1])?, d.dd(before[2])?];
    }
    let hidden = if no_flags { 0 } else { d.bs()? };
    Ok(Face3dData { corners, hidden })
}

pub(crate) fn face3d(d: &Face3dData, report: &mut ImportReport) -> Result<Shape, Skipped> {
    let coords: Vec<f64> = d.corners.iter().flatten().copied().collect();
    if !all_sane(&coords) {
        return Err(Skipped::InvalidGeometry);
    }
    let scale = coords.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    if d.corners.iter().any(|c| elevation_matters(c[2], scale)) {
        report.degrade(Degradation::ElevationFlattened);
    }
    Ok(Shape::Face {
        corners: d.corners.map(|c| [c[0], c[1]]),
        hidden: (d.hidden & 15) as u8,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::ImportReport;

    fn report() -> ImportReport {
        ImportReport::new(DwgVersion::R2000)
    }

    #[test]
    fn a_raised_face_keeps_its_plan_corners_and_reports_the_flattening() {
        let mut report = report();
        let data = Face3dData {
            corners: [
                [0.0, 0.0, 5.0],
                [4.0, 0.0, 6.0],
                [4.0, 3.0, 7.0],
                [4.0, 3.0, 7.0],
            ],
            hidden: 0b1_0001,
        };
        let shape = face3d(&data, &mut report).unwrap();
        assert_eq!(
            shape,
            Shape::Face {
                corners: [[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [4.0, 3.0]],
                hidden: 1
            }
        );
        assert!(report
            .degraded
            .contains_key(&Degradation::ElevationFlattened));
    }

    #[test]
    fn a_non_finite_corner_is_invalid() {
        let data = Face3dData {
            corners: [[f64::NAN, 0.0, 0.0]; 4],
            hidden: 0,
        };
        assert_eq!(face3d(&data, &mut report()), Err(Skipped::InvalidGeometry));
    }
}
