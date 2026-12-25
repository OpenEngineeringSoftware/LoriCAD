//! The non-graphical record an image entity shows: the saved path, the native
//! pixel size and the default size of one pixel. Definitions are shared, so
//! several images can show one file.

/// Permanent identity of an image definition; never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RasterImageDefId(pub u64);

impl RasterImageDefId {
    /// Names no definition of any drawing (a table's ids stay below its
    /// counter): what an external reference's pictures have in the drawing
    /// that shows it, where their own drawing's ids would mean other files.
    pub const ELSEWHERE: RasterImageDefId = RasterImageDefId(u64::MAX);
}

/// The units a definition's resolution was given in (DXF group 281). An
/// unknown value is preserved as [`RasterResolutionUnits::Other`] so a DXF
/// round-trip never invents a unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RasterResolutionUnits {
    None,
    Centimeter,
    Inch,
    Other(u16),
}

impl RasterResolutionUnits {
    /// The value as DXF group 281 writes it.
    pub fn code(self) -> u16 {
        match self {
            RasterResolutionUnits::None => 0,
            RasterResolutionUnits::Centimeter => 2,
            RasterResolutionUnits::Inch => 5,
            RasterResolutionUnits::Other(raw) => raw,
        }
    }

    /// The unit a DXF group 281 value stands for; any value maps to a variant
    /// so nothing is silently dropped.
    pub fn from_code(code: u16) -> Self {
        match code {
            0 => RasterResolutionUnits::None,
            2 => RasterResolutionUnits::Centimeter,
            5 => RasterResolutionUnits::Inch,
            other => RasterResolutionUnits::Other(other),
        }
    }
}

/// A non-graphical image definition, reached from an `ImageEntity`
/// ([`crate::ImageEntity`]) by [`RasterImageDefId`].
#[derive(Clone, Debug, PartialEq)]
pub struct RasterImageDef {
    pub id: RasterImageDefId,
    /// The dictionary key / display name; unique ignoring ASCII case.
    pub name: String,
    /// The saved path exactly as the drawing stores it (full, relative or a
    /// bare file name). The core never reads the file.
    pub path: String,
    /// The native size in pixels; `(0, 0)` means the record did not carry one.
    pub size_px: (u32, u32),
    /// The default size of one pixel in drawing units (DXF 11/21); `(0, 0)`
    /// means unknown, and the entity's own U/V vectors are authoritative.
    pub pixel_size: (f64, f64),
    /// User-unloaded versus available (DXF group 280).
    pub loaded: bool,
    pub resolution_units: RasterResolutionUnits,
}
