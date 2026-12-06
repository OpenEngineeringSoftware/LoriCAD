//! BSAVEAS: save the block in the Block Editor under another name, as in
//! AutoCAD. The block opened stays as it was; the editor goes on with the
//! block saved, so a later BSAVE writes there. A block that already has the
//! name is replaced, and its references follow
//! (`Document::block_edit_save_as`). A block file's tab has no Save As of
//! its own: its file is saved under another name instead.

use loricad_commands::Wording;
use loricad_ui::key;

use crate::state::AppState;

/// What the typed name would do, for the dialog to say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveAsName {
    /// Why it cannot be a block's name.
    Refused(&'static str),
    /// A new block.
    New,
    /// The block being edited: Save As is then BSAVE.
    Edited,
    /// The drawing's block of that name, written as it is spelled.
    Replaces(String),
}

impl AppState {
    /// Whether BSAVEAS can run: in the Block Editor, not of a block file.
    pub fn can_bsave_as(&self) -> bool {
        let doc = &self.docs[self.active];
        doc.block_edit.is_some() && doc.lcblock.is_none()
    }

    /// BSAVEAS: open the Save Block As dialog.
    pub fn bsave_as(&mut self) {
        if !self.can_bsave_as() {
            return;
        }
        self.abort_command();
        if let Some(edit) = self.docs[self.active].block_edit.as_mut() {
            edit.save_as = Some(String::new());
        }
    }

    /// Close the dialog without saving.
    pub fn cancel_bsave_as(&mut self) {
        if let Some(edit) = self.docs[self.active].block_edit.as_mut() {
            edit.save_as = None;
        }
    }

    /// What saving under `name` would do.
    pub fn save_as_name(&self, name: &str) -> SaveAsName {
        let name = name.trim();
        let doc = &self.docs[self.active];
        let Some(edit) = doc.block_edit.as_ref() else {
            return SaveAsName::Refused(key!(
                "The block being edited is no longer in the drawing."
            ));
        };
        if let Some(problem) = loricad_core::block::block_name_problem(name) {
            return SaveAsName::Refused(problem);
        }
        let drawing = edit.drawing.document();
        match drawing.block_named(name) {
            Some(b) if b.id == edit.block => SaveAsName::Edited,
            Some(b) if drawing.is_xref_block(b.id) => {
                SaveAsName::Refused(key!("An external reference cannot be replaced by a block."))
            }
            Some(b) => SaveAsName::Replaces(b.name.clone()),
            None => SaveAsName::New,
        }
    }

    /// Save the edited block under `name` and go on editing that block.
    /// The dialog closes when it is saved. False (with a message) when it
    /// cannot be.
    pub fn bsave_as_named(&mut self, name: &str) -> bool {
        if !self.can_bsave_as() {
            return false;
        }
        let index = self.active;
        let saved = if self.save_as_name(name) == SaveAsName::Edited {
            self.bsave_at(index)
        } else {
            self.save_under(index, name)
        };
        if saved {
            self.cancel_bsave_as();
        }
        saved
    }

    fn save_under(&mut self, index: usize, name: &str) -> bool {
        let doc = &self.docs[index];
        let Some(edit) = doc.block_edit.as_ref() else {
            return false;
        };
        let drawing = edit.drawing.document();
        let (save, target) =
            match drawing.block_edit_save_as(doc.session.document(), edit.block, name) {
                Ok(done) => done,
                Err(why) => {
                    self.tell(crate::why_language::wording(why));
                    return false;
                }
            };
        let Some(name) = save
            .blocks
            .iter()
            .find(|b| b.id == target)
            .map(|b| b.name.clone())
        else {
            return false;
        };
        if !self.record_block_save(index, save, &name) {
            return false;
        }
        let doc = &mut self.docs[index];
        // The editor's drawing must not hand out the new block's id again.
        doc.session.reserve_block_ids(target.0.saturating_add(1));
        if let Some(edit) = doc.block_edit.as_mut() {
            edit.block = target;
            edit.name = name.clone();
        }
        self.tell(Wording::new(
            key!("Now editing block \"%{name}\"."),
            &[("name", &name)],
        ));
        true
    }
}

#[cfg(test)]
#[path = "block_save_as_tests.rs"]
mod tests;
