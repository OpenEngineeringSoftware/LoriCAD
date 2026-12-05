//! Replacing the selected block references with another block, picked from
//! the Properties panel's Name row (see `block_pick`): one undo step.

use loricad_commands::{ModifyEntities, Wording};
use loricad_core::{BlockId, Entity, EntityKind};
use loricad_ui::key;

use crate::state::AppState;

impl AppState {
    /// Make every selected block reference (of `kind`, when the panel is
    /// narrowed to one) a reference of `block`. A reference of `block`
    /// already, or an external reference, is left alone.
    pub fn replace_block(&mut self, block: BlockId, kind: Option<EntityKind>) {
        self.interrupt_command();
        let doc = &mut self.docs[self.active];
        let document = doc.session.document();
        let Some(def) = document.block(block).cloned() else {
            return;
        };
        let changes: Vec<_> = doc
            .selection
            .iter()
            .filter_map(|&id| {
                let object = document.object(id)?;
                if kind.is_some_and(|k| object.entity.kind() != k) {
                    return None;
                }
                let Entity::Insert(insert) = &object.entity else {
                    return None;
                };
                if insert.is_xref || insert.block.id == block {
                    return None;
                }
                let new = insert.replaced_by(def.clone());
                Some((id, Entity::Insert(Box::new(new))))
            })
            .collect();
        if changes.is_empty() {
            return;
        }
        let count = changes.len();
        doc.session
            .perform(ModifyEntities::new("Replace block", changes));
        let text = if count == 1 {
            key!("%{count} block reference replaced with %{name}.")
        } else {
            key!("%{count} block references replaced with %{name}.")
        };
        self.set_message(Wording::new(
            text,
            &[("count", &count.to_string()), ("name", &def.name)],
        ));
    }
}

#[cfg(test)]
#[path = "block_replace_tests.rs"]
mod tests;
