//! Before R2004 an owner does not list what it owns. A block gives its first
//! and last entity, a reference with attributes its first and last ATTRIB,
//! and a polyline its first and last vertex; each entity then names the next
//! (Open Design Specification §20.4.1 and §20.4.2). The readers keep the two
//! ends in place of the list, and [`resolve`] walks between them once every
//! object has been read.

use std::collections::BTreeMap;

use crate::bit::BitReader;
use crate::error::{DwgError, DwgErrorKind, DwgStage};
use crate::handles::DwgHandle;
use crate::limits::DwgLimits;
use crate::pass::{Pass, Stored};

/// Reads the first and the last handle of a chain. Both are null when the
/// owner owns nothing; one null without the other is a damaged file.
pub(crate) fn read_ends(
    h: &mut BitReader<'_>,
    base: DwgHandle,
    limits: &DwgLimits,
) -> Result<Vec<DwgHandle>, DwgError> {
    let end = |h: &mut BitReader<'_>| {
        let reference = h.handle(limits.max_handle_bytes)?;
        reference.resolve(base).map_err(|e| e.at(h.position()))
    };
    let first = end(h)?;
    let last = end(h)?;
    match (first, last) {
        (Some(first), Some(last)) => Ok(vec![first, last]),
        (None, None) => Ok(Vec::new()),
        _ => Err(h.error(DwgErrorKind::InvalidHandle)),
    }
}

/// The handles from `ends[0]` to `ends[1]`, following `next`. A chain that
/// breaks off, or runs longer than there are entities, is a damaged file.
fn walk(
    ends: &[DwgHandle],
    next: &BTreeMap<DwgHandle, Option<DwgHandle>>,
) -> Result<Vec<DwgHandle>, DwgError> {
    let [first, last] = ends else {
        return Ok(Vec::new());
    };
    let broken =
        |at: DwgHandle| DwgError::new(DwgErrorKind::InvalidHandle, DwgStage::Object).of_object(at);
    let mut out = vec![*first];
    let mut at = *first;
    while at != *last {
        at = next.get(&at).copied().flatten().ok_or_else(|| broken(at))?;
        if out.len() > next.len() {
            return Err(broken(at));
        }
        out.push(at);
    }
    Ok(out)
}

/// Replaces the ends that the readers kept with the full lists, in order.
pub(crate) fn resolve(pass: &mut Pass) -> Result<(), DwgError> {
    let next = std::mem::take(&mut pass.next);
    for block in pass.blocks.values_mut() {
        block.entities = walk(&block.entities, &next)?;
    }
    for record in pass.records.values_mut() {
        match &mut record.stored {
            Stored::Insert(insert) => {
                insert.attribute_handles = walk(&insert.attribute_handles, &next)?;
                insert.attributes = insert.attribute_handles.len() as u32;
            }
            Stored::Polyline(p) => p.vertices = walk(&p.vertices, &next)?,
            Stored::Polyline3d(p) => p.vertices = walk(&p.vertices, &next)?,
            Stored::Polyface(p) => p.vertices = walk(&p.vertices, &next)?,
            _ => {}
        }
    }
    Ok(())
}
