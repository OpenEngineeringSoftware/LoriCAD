//! Find and Replace over the text of a drawing: the pure part.
//!
//! Reads the same places as the spell check (`spell::slots_of`) and puts a
//! replacement back the same way, so format codes are never damaged. A
//! search string is plain text or a pattern with wildcards ([`Query`]).

mod blocks;
mod matcher;
mod scan;

#[cfg(test)]
mod tests;

pub use blocks::{block_entity, block_items, with_block_text, BlockEdits, BlockItem};
pub use matcher::{Options, Query};
pub use scan::{find_all, items, replace_all, Hit, Kinds, Reach, Replaced, Target};
