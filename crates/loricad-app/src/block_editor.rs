//! The Block Editor: BEDIT, BSAVE and BCLOSE.
//!
//! As in AutoCAD, the Block Editor takes over the drawing's tab: the
//! drawing's own session, view and selection are set aside, and the tab
//! edits a drawing that holds only the block's objects, base point at the
//! origin (`Document::block_editor_document`). Every ordinary command, undo
//! and panel works there unchanged. BSAVE writes the block back into the
//! drawing as one undo step of the drawing (`Document::block_edit_save`);
//! BCLOSE puts the drawing back, asking first when there are unsaved
//! changes. File work (save, autosave, the close questions) always uses the
//! drawing's own session (`Doc::drawing`), never the editor's.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use loricad_canvas::View;
use loricad_commands::{
    AddLayer, Cancelled, Editor, ModifyEntities, ModifyLayers, Session, SetBlocks,
    SetRasterDefinitions,
};
use loricad_core::block::{Affine, BlockEditSave};
use loricad_core::{BlockId, Document, Entity, EntityId};

use crate::insert_cmd::choose_block;
use crate::state::{AppState, Doc};
use loricad_commands::Wording;
use loricad_ui::key;

/// A block being edited, and the drawing set aside meanwhile.
pub struct BlockEdit {
    pub block: BlockId,
    /// The selected insert's block-to-drawing map in REFEDIT.
    pub reference_transform: Option<Affine>,
    pub name: String,
    /// The drawing's own session, untouched until a save.
    pub drawing: Session,
    view: View,
    selection: BTreeSet<EntityId>,
    /// Asking whether to save the block's changes before closing.
    pub closing: bool,
    /// The name typed in the Save Block As dialog, while it is open.
    pub save_as: Option<String>,
}

/// What a command, running on its own thread, asks the app to do with the
/// Block Editor once it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockEditRequest {
    Open(BlockId),
    OpenReference { doc: u64, entity: EntityId },
    CloseReference { doc: u64, save: bool },
}

pub type BlockEditRequests = Arc<Mutex<Vec<BlockEditRequest>>>;

fn push(requests: &BlockEditRequests, request: BlockEditRequest) {
    if let Ok(mut list) = requests.lock() {
        list.push(request);
    }
}

/// Ask the app to open the Block Editor on `id` when the command ends.
pub(crate) fn request_edit(ed: &Editor, id: BlockId) {
    if let Some(requests) = ed
        .context()
        .get::<std::sync::Mutex<Vec<BlockEditRequest>>>()
    {
        push(&requests, BlockEditRequest::Open(id));
    }
}

impl Doc {
    /// The drawing's own session: the one files are saved from. While a
    /// block is edited, `session` is the Block Editor's.
    pub fn drawing(&self) -> &Session {
        self.block_edit
            .as_ref()
            .map_or(&self.session, |b| &b.drawing)
    }

    pub fn drawing_mut(&mut self) -> &mut Session {
        match self.block_edit.as_mut() {
            Some(edit) => &mut edit.drawing,
            None => &mut self.session,
        }
    }

    /// Leave the Block Editor without saving: the drawing's session, view
    /// and selection come back. Returns the block's name, or `None` when
    /// no block was being edited.
    fn end_block_edit(&mut self) -> Option<String> {
        let BlockEdit {
            name,
            drawing,
            view,
            selection,
            reference_transform,
            ..
        } = *self.block_edit.take()?;
        self.session = drawing;
        let camera = self.view.camera;
        self.view = view;
        if reference_transform.is_some() {
            self.view.camera = camera;
        }
        self.selection = selection;
        self.prune_selection();
        self.dynamic_input.clear();
        self.mtext_editor = None;
        Some(name)
    }
}

impl AppState {
    /// Whether the active drawing is in the Block Editor.
    pub fn in_block_editor(&self) -> bool {
        self.docs[self.active].block_edit.is_some()
    }

    /// BEDIT: edit the block of the selected reference, or ask which block.
    pub fn bedit(&mut self) {
        if self.in_block_editor() {
            self.message = key!("The Block Editor is already open.").to_owned();
            return;
        }
        let doc = &self.docs[self.active];
        let picked = doc
            .selection
            .iter()
            .find_map(|id| match doc.session.document().get(*id) {
                Some(Entity::Insert(i)) => Some(i.block.id),
                _ => None,
            });
        if let Some(id) = picked {
            return self.open_block_editor(id);
        }
        let requests = self.block_requests.clone();
        self.start_command("BEDIT", move |ed| {
            if let Some(block) = choose_block(ed)? {
                push(&requests, BlockEditRequest::Open(block.id));
            }
            Ok(())
        });
    }

    /// Open the Block Editor on block `id` in the active drawing.
    pub fn open_block_editor(&mut self, id: BlockId) {
        self.abort_command();
        let doc = &mut self.docs[self.active];
        if doc.block_edit.is_some() {
            return;
        }
        let document = &doc.session.document();
        if document.is_xref_block(id) {
            self.message = key!(
                "An external reference cannot be edited in place; detach it or edit the source drawing."
            )
            .to_owned();
            return;
        }
        let (Some(editor), Some(block)) = (document.block_editor_document(id), document.block(id))
        else {
            self.message = key!("That block is not in this drawing.").to_owned();
            return;
        };
        let name = block.name.clone();
        self.begin_block_edit(id, name.clone(), editor, None);
        self.tell(Wording::new(
            key!("Editing block \"%{name}\". The origin is its base point. BSAVE saves it, BCLOSE closes the Block Editor."),
            &[("name", &name)],
        ));
    }

    fn begin_block_edit(
        &mut self,
        id: BlockId,
        name: String,
        editor: Document,
        reference: Option<(EntityId, Affine)>,
    ) {
        self.abort_command();
        let doc = &mut self.docs[self.active];
        let drawing = std::mem::replace(&mut doc.session, Session::with_document(editor));
        let view = std::mem::take(&mut doc.view);
        let selection = std::mem::take(&mut doc.selection);
        doc.dynamic_input.clear();
        if let Some((entity, _)) = reference {
            doc.view.camera = view.camera;
            doc.view
                .set_reference_context(drawing.shared_document(), entity, drawing.draw_token());
        } else {
            doc.view.request_zoom_extents();
        }
        doc.block_edit = Some(Box::new(BlockEdit {
            block: id,
            reference_transform: reference.map(|(_, transform)| transform),
            name,
            drawing,
            view,
            selection,
            closing: false,
            save_as: None,
        }));
    }

    /// BSAVE: write the edited block back into the drawing, as one undo step
    /// of the drawing, and keep editing. False (with a message) when it
    /// cannot be saved.
    pub fn bsave(&mut self) -> bool {
        self.bsave_at(self.active)
    }

    /// BSAVE for tab `index`. In a block file's tab it writes the file too.
    pub(crate) fn bsave_at(&mut self, index: usize) -> bool {
        let doc = &mut self.docs[index];
        let Some(edit) = doc.block_edit.as_mut() else {
            return false;
        };
        let drawing = edit.drawing.document();
        let editor = doc.session.document();
        let prepared = match edit.reference_transform {
            Some(transform) => drawing.reference_edit_save(editor, edit.block, transform),
            None => drawing.block_edit_save(editor, edit.block),
        };
        let save = match prepared {
            Ok(save) => save,
            Err(why) => {
                self.tell(crate::why_language::wording(why));
                return false;
            }
        };
        // A name changed in the ribbon is the one saved.
        let name = save
            .blocks
            .iter()
            .find(|b| b.id == edit.block)
            .map_or_else(|| edit.name.clone(), |b| b.name.clone());
        let saved = self.record_block_save(index, save, &name);
        if let Some(edit) = self.docs[index].block_edit.as_mut().filter(|_| saved) {
            edit.name = name;
        }
        saved
    }

    /// Records `save` in the drawing of tab `index` as the block called
    /// `name`, as one undo step, writes a block file, and says what was done.
    pub(crate) fn record_block_save(
        &mut self,
        index: usize,
        save: BlockEditSave,
        name: &str,
    ) -> bool {
        let doc = &mut self.docs[index];
        let Some(edit) = doc.block_edit.as_mut() else {
            return false;
        };
        let mut notes: Vec<Wording> = save
            .notes
            .iter()
            .map(|n| crate::why_language::wording(n))
            .collect();
        for action in &save.removed_actions {
            notes.push(Wording::new(
                key!("Action \"%{action}\" was removed: none of its objects is left."),
                &[("action", &action.to_string())],
            ));
        }
        if save.states_changed > 0 {
            notes.push(Wording::count(
                save.states_changed,
                key!("%{count} reference adjusted to the new parameters and value sets."),
                key!("%{count} references adjusted to the new parameters and value sets."),
            ));
        }
        let step = format!("Save block {name}");
        let saved = edit.drawing.transaction(&step, move |tx| {
            for layer in save.new_layers {
                tx.perform(AddLayer::new(layer));
            }
            if !save.changed_layers.is_empty() {
                tx.perform(ModifyLayers::new("Layers", save.changed_layers));
            }
            if let Some((defs, next)) = save.rasters {
                tx.perform(SetRasterDefinitions::new(defs, next));
            }
            tx.perform(SetBlocks::new("Block", save.blocks));
            if !save.objects.is_empty() {
                tx.perform(ModifyEntities::new("Redefine block", save.objects));
            }
            Ok::<_, Cancelled>(())
        });
        if saved.is_err() {
            return false;
        }
        if doc.lcblock.is_some() {
            if let Err(why) = doc.write_lcblock() {
                self.tell(why);
                return false;
            }
        }
        self.docs[index].session.mark_saved();
        self.tell(Wording::new(
            key!("Block \"%{name}\" saved."),
            &[("name", name)],
        ));
        for note in notes {
            self.tell(note);
        }
        true
    }

    /// Put the drawing back, saving the block first when `save` (and staying
    /// in the Block Editor if that fails).
    pub fn close_block_editor(&mut self, save: bool) {
        let in_place = self.in_reference_editor();
        if save && (!in_place || self.docs[self.active].session.is_modified()) && !self.bsave() {
            return;
        }
        self.abort_command();
        if let Some(name) = self.docs[self.active].end_block_edit() {
            self.set_message(Wording::new(
                if in_place {
                    key!("Closed reference editing for \"%{name}\".")
                } else {
                    key!("Closed the Block Editor for \"%{name}\".")
                },
                &[("name", &name)],
            ));
        }
    }

    /// Before drawing `index` closes or the app quits: leave its Block
    /// Editor if nothing there is unsaved. Otherwise switch to it and say
    /// what to do, and return false: the close waits.
    pub(crate) fn leave_block_editor(&mut self, index: usize) -> bool {
        let Some(doc) = self.docs.get_mut(index) else {
            return true;
        };
        // A block file's tab is closed whole, by the usual question.
        if doc.lcblock.is_some() {
            return true;
        }
        let Some(name) = doc.block_edit.as_ref().map(|e| e.name.clone()) else {
            return true;
        };
        if !doc.session.is_modified() {
            if index == self.run_doc {
                self.abort_command();
            }
            self.docs[index].end_block_edit();
            return true;
        }
        self.active = index;
        self.ask_to_save_block(index);
        self.tell(Wording::new(
            key!("Block \"%{name}\" has unsaved changes: save or discard them, then close again."),
            &[("name", &name)],
        ));
        false
    }

    /// Carry out what commands asked of the Block Editor. Called after the
    /// running command is polled.
    pub(crate) fn take_block_requests(&mut self) {
        if self.is_running("REFEDIT") || self.is_running("REFCLOSE") {
            return;
        }
        let requests = match self.block_requests.lock() {
            Ok(mut list) => std::mem::take(&mut *list),
            Err(_) => return,
        };
        for request in requests {
            match request {
                BlockEditRequest::Open(id) => self.open_block_editor(id),
                BlockEditRequest::OpenReference { doc, entity }
                    if self.docs[self.active].uid == doc =>
                {
                    self.open_reference_editor(entity);
                }
                BlockEditRequest::CloseReference { doc, save }
                    if self.docs[self.active].uid == doc && self.in_reference_editor() =>
                {
                    self.close_block_editor(save);
                }
                _ => {}
            }
        }
    }
}

mod close;
mod reference;

#[cfg(test)]
#[path = "block_editor_tests.rs"]
mod tests;
