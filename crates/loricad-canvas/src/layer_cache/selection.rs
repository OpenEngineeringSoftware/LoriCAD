//! What a large selection is: enough objects to have tiles of its own.

use std::collections::BTreeSet;

use loricad_core::EntityId;

/// Selections of at least this many entities are kept as tiles; smaller
/// ones cost less to draw than to keep.
pub(crate) const KEEP_FROM: usize = if cfg!(test) { 8 } else { 256 };

/// A number that is the same for the same set of ids and, but for a chance of
/// one in 2^64, differs for another. Cheap: one multiply for each id.
pub fn selection_hash(selection: &BTreeSet<EntityId>) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64 ^ selection.len() as u64;
    for id in selection {
        h = (h ^ id.0).wrapping_mul(0x0000_0100_0000_01b3);
        h ^= h >> 29;
    }
    h
}
