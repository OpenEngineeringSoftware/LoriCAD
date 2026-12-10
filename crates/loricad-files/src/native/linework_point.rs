//! Native coordinates for entities that carry elevation.

use loricad_core::Point;
use serde::{Deserialize, Serialize};

use super::entity::{from_point, invalid, point, PointDto};
use crate::FileError;

/// XYZ linework uses triples. Keep writing pairs for planar objects and
/// accept the pairs in drawings produced before elevation support.
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum LineworkPoint {
    Xyz([f64; 3]),
    Xy(PointDto),
}

impl From<Point> for LineworkPoint {
    fn from(p: Point) -> Self {
        if p.z == 0.0 {
            Self::Xy(point(p))
        } else {
            Self::Xyz([p.x, p.y, p.z])
        }
    }
}

impl LineworkPoint {
    pub(super) fn into_point(self) -> Result<Point, FileError> {
        match self {
            Self::Xy(p) => from_point(p),
            Self::Xyz([x, y, z]) => {
                let p = Point::xyz(x, y, z);
                if p.is_finite() {
                    Ok(p)
                } else {
                    invalid("a point has a non-finite coordinate")
                }
            }
        }
    }
}
