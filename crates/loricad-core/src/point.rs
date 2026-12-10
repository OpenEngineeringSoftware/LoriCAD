//! Drawing coordinates. Planar callers use a zero elevation.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self::xyz(x, y, 0.0)
    }

    pub const fn xyz(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub fn distance_3d(self, other: Self) -> f64 {
        (self.x - other.x)
            .hypot(self.y - other.y)
            .hypot(self.z - other.z)
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
}
