//! Owned polyline vertices in the DWG object streams.

use super::{point3, Point3, Polyline2dData};
use crate::error::{DwgError, DwgErrorKind};
use crate::handles::DwgHandle;
use crate::limits::{check, DwgLimits};
use crate::object::ObjectStreams;

/// 2D POLYLINE (§20.4.16): the header, and from the handle stream the handles
/// of its vertices (the SEQEND handle after them is not needed).
pub(crate) fn read_polyline2d(
    s: &mut ObjectStreams<'_>,
    limits: &DwgLimits,
) -> Result<Polyline2dData, DwgError> {
    let d = &mut s.data;
    let flags = d.bs()?;
    let curve_type = d.bs()?;
    d.bd()?; // default start width
    d.bd()?; // default end width
    d.thickness()?;
    let elevation = d.bd()?;
    let extrusion = d.extrusion()?;
    let vertices = polyline_handles(s, limits, DwgHandle(0))?;
    Ok(Polyline2dData {
        flags,
        curve_type,
        elevation,
        extrusion,
        vertices,
    })
}

/// 3D POLYLINE and VERTEX (§20.4.17 and §20.4.12).
pub(crate) fn read_polyline3d(
    s: &mut ObjectStreams<'_>,
    base: DwgHandle,
    limits: &DwgLimits,
) -> Result<(bool, Vec<DwgHandle>), DwgError> {
    s.data.rc()?; // spline flag; stored vertices carry the visible chain
    let closed = s.data.rc()? & 1 != 0;
    Ok((closed, polyline_handles(s, limits, base)?))
}

pub(crate) fn read_vertex3d(s: &mut ObjectStreams<'_>) -> Result<(u8, Point3), DwgError> {
    let flags = s.data.rc()?;
    Ok((flags, point3(&mut s.data)?))
}

fn polyline_handles(
    s: &mut ObjectStreams<'_>,
    limits: &DwgLimits,
    base: DwgHandle,
) -> Result<Vec<DwgHandle>, DwgError> {
    let owned = s.data.bl()?;
    check(
        s.data.stage(),
        "polyline vertices",
        u64::from(owned),
        limits.max_collection_items,
    )?;
    let h = &mut s.handles;
    if u64::from(owned) * 8 > h.remaining() {
        return Err(h.error(DwgErrorKind::Truncated));
    }
    let mut vertices = Vec::with_capacity(owned as usize);
    for _ in 0..owned {
        let reference = h.handle(limits.max_handle_bytes)?;
        let handle = reference.resolve(base).map_err(|e| e.at(h.position()))?;
        vertices.push(handle.ok_or_else(|| h.error(DwgErrorKind::InvalidHandle))?);
    }
    Ok(vertices)
}
