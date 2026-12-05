//! Swapping a block reference for a reference of another block, as the
//! Properties panel's Name row does: the reference keeps where it is, how it
//! is turned and scaled and its own properties; its attributes keep their
//! values by tag; the new block's dynamic values start from its defaults.

use std::sync::Arc;

use super::attribute::normalized_tag;
use super::{BlockDef, Insert};

impl Insert {
    /// This reference turned into a reference of `block`. Insertion point,
    /// rotation and scales (a mirror included) stay as they are, with no
    /// conversion between the two blocks' insert units. Each attribute of
    /// `block` takes the value of this reference's attribute with the same
    /// tag (case aside, the first one not taken yet), else its default; an
    /// attribute `block` lacks is dropped. Dynamic values start from
    /// `block`'s defaults.
    pub fn replaced_by(&self, block: Arc<BlockDef>) -> Insert {
        let mut taken = vec![false; self.attributes.len()];
        let attributes = block.new_references(|d| {
            let tag = normalized_tag(&d.tag);
            let found = self
                .attributes
                .iter()
                .enumerate()
                .find(|(i, r)| !taken[*i] && normalized_tag(&r.tag) == tag);
            match found {
                Some((i, r)) => {
                    taken[i] = true;
                    r.value.clone()
                }
                None => d.default_value.clone(),
            }
        });
        Insert {
            block,
            attributes,
            dynamic: None,
            is_xref: false,
            ..self.clone()
        }
    }
}

#[cfg(test)]
#[path = "replace_tests.rs"]
mod tests;
