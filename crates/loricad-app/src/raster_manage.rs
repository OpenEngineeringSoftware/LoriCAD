//! What the Image Manager does to the drawing's picture definitions: unload,
//! reload, detach and change the path. Each is one undo step on the open
//! drawing, made from outside a command (the manager's buttons).

use std::path::Path;

use loricad_commands::SetRasterDefinitions;
use loricad_core::{Entity, RasterImageDefId};
use loricad_ui::key;

use crate::state::AppState;

/// The names of the blocks that hold a picture, which keep it attached.
#[derive(Debug, PartialEq)]
pub(crate) struct HeldByBlocks(pub Vec<String>);

impl AppState {
    /// Unload (`loaded` false) or load a definition: its pictures stay in
    /// the drawing, frame only, and the file is not read while unloaded.
    pub(crate) fn image_set_loaded(&mut self, id: RasterImageDefId, loaded: bool) {
        let title = if loaded { "Load image" } else { "Unload image" };
        self.edit_image_defs(title, move |defs| {
            let def = defs.iter_mut().find(|d| d.id == id)?;
            (def.loaded != loaded).then(|| def.loaded = loaded)
        });
    }

    /// Load the definition if it is unloaded, and read its file again.
    pub(crate) fn image_reload(&mut self, id: RasterImageDefId) {
        self.image_set_loaded(id, true);
        let uid = self.docs[self.active].uid;
        self.rasters.reload(uid, id);
        self.look_again(id);
    }

    /// Find the snap points of a definition's picture again.
    fn look_again(&mut self, id: RasterImageDefId) {
        let uid = self.docs[self.active].uid;
        self.session().document().raster_features().forget(id);
        self.raster_features.forget(uid, id);
    }

    /// Remove a definition and every picture that shows it. Refused while a
    /// block holds one, as that would change the block. The block being
    /// edited (`BEDIT`) does not count: its pictures are objects there.
    pub(crate) fn image_detach(&mut self, id: RasterImageDefId) -> Result<(), HeldByBlocks> {
        let doc = &self.docs[self.active];
        let edited = doc.block_edit.as_ref().map(|edit| edit.block);
        let document = doc.session.document();
        let holding: Vec<String> = (document.blocks_showing(id).iter())
            .filter(|b| Some(b.id) != edited)
            .map(|b| b.name.clone())
            .collect();
        if !holding.is_empty() {
            return Err(HeldByBlocks(holding));
        }
        self.interrupt_command();
        let doc = &mut self.docs[self.active];
        let _ = doc.session.transaction("Detach image", |tx| {
            let document = tx.document();
            let mut defs = document.raster_defs().to_vec();
            let next = document.next_raster_def_id();
            let pictures: Vec<_> = document
                .objects()
                .iter()
                .filter(|o| matches!(&o.entity, Entity::Image(i) if i.def == id))
                .map(|o| o.id)
                .collect();
            defs.retain(|d| d.id != id);
            tx.remove(pictures);
            tx.perform(SetRasterDefinitions::new(defs, next));
            Ok::<(), ()>(())
        });
        doc.prune_selection();
        let uid = doc.uid;
        self.rasters.reload(uid, id);
        Ok(())
    }

    /// Point a definition at another file. The new file must be a picture of
    /// the same size, since the drawing's pictures are placed by pixels.
    /// Says why not, in the user's language, when it cannot.
    pub(crate) fn image_set_path(
        &mut self,
        id: RasterImageDefId,
        typed: &str,
    ) -> Result<(), String> {
        let host = self.xref_host_dir();
        if let Some(why) = crate::xref_source::source_problem(typed, host.as_deref()) {
            return Err(why);
        }
        let host = host.as_deref().map(Path::new);
        let file = loricad_files::resolve(typed.trim(), host).map_err(|e| e.to_string())?;
        let probe = loricad_raster::probe(&file).map_err(|e| e.to_string())?;
        let known = self
            .session()
            .document()
            .raster_def(id)
            .map(|d| d.size_px)
            .ok_or_else(|| key!("That picture is no longer in the drawing.").to_owned())?;
        if (probe.width, probe.height) != known {
            return Err(rust_i18n::t!(
                "The new file is %{new} pixels; this picture is %{old}.",
                new = format!("{} x {}", probe.width, probe.height),
                old = format!("{} x {}", known.0, known.1)
            )
            .into_owned());
        }
        let path_type = self.xref_defaults().path_type;
        let (saved, _, _) = loricad_files::format_saved_path(&file, host, path_type);
        self.edit_image_defs("Change image path", move |defs| {
            let def = defs.iter_mut().find(|d| d.id == id)?;
            (def.path != saved).then(|| def.path = saved)
        });
        let uid = self.docs[self.active].uid;
        self.rasters.reload(uid, id);
        self.look_again(id);
        Ok(())
    }

    /// Change the definition table as one undo step when `change` says it
    /// changed something.
    fn edit_image_defs(
        &mut self,
        title: &'static str,
        change: impl FnOnce(&mut Vec<loricad_core::RasterImageDef>) -> Option<()>,
    ) {
        self.interrupt_command();
        let doc = &mut self.docs[self.active];
        let document = doc.session.document();
        let mut defs = document.raster_defs().to_vec();
        let next = document.next_raster_def_id();
        if change(&mut defs).is_some() {
            let _ = doc.session.transaction(title, |tx| {
                tx.perform(SetRasterDefinitions::new(defs, next));
                Ok::<(), ()>(())
            });
        }
    }
}

#[cfg(test)]
#[path = "raster_manage_tests.rs"]
mod tests;
