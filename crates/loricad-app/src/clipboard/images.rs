//! Pictures among what is copied and pasted. A picture is a file outside the
//! drawing, so what travels is where that file is: in full on the clipboard,
//! then written for the drawing it is pasted into.

use std::path::Path;

use loricad_commands::{PasteDrawing, Place, ReorderObjects, Transaction};
use loricad_core::{Document, Entity, EntityId, XrefPathType};
use loricad_files::{full_saved_path, CarriedPaths};

use super::Clipboard;

impl Clipboard {
    /// This copy, taken from a drawing in `folder`, with full paths.
    pub(super) fn with_full_paths(mut self, folder: Option<&Path>) -> Self {
        self.drawing
            .move_reference_paths(&|path| full_saved_path(path, folder));
        self
    }

    /// This copy with its paths written for `target`, a drawing in `folder`
    /// whose new references take the form `form`.
    pub(super) fn with_paths_for(
        mut self,
        target: &Document,
        folder: Option<&Path>,
        form: XrefPathType,
    ) -> Self {
        let carried = CarriedPaths::into(target, folder, form);
        self.drawing
            .move_reference_paths(&|path| carried.path(path));
        self
    }
}

/// Do `paste`, then put its pictures behind the lines, where IMAGEATTACH puts
/// a new one: last in, they would cover the whole drawing.
pub(super) fn paste_in(tx: &mut Transaction, paste: PasteDrawing) {
    let before = tx.document().len();
    tx.perform(paste);
    pictures_to_back(tx, before);
}

/// Put the pictures among the last objects, from place `first`, behind the
/// lines.
pub(crate) fn pictures_to_back(tx: &mut Transaction, first: usize) {
    let pictures: Vec<EntityId> = (tx.document().objects().iter().skip(first))
        .filter(|o| matches!(o.entity, Entity::Image(_)))
        .map(|o| o.id)
        .collect();
    if !pictures.is_empty() {
        tx.perform(ReorderObjects::new(pictures, Place::Back));
    }
}

#[cfg(test)]
#[path = "images_tests.rs"]
mod tests;
