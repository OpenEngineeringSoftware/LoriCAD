//! Exporting one block from the Content Manager or the Blocks palette (right
//! click > Export): the block, with the blocks it holds and the layers,
//! linetypes and text styles they use, written to an `.lcblock` or a DXF, as
//! WBLOCK writes it. The drawing and the library are not changed.

use std::path::Path;

use loricad_content::blocks_payload::BlockUuid;
use loricad_content::lcblock::{BlockFile, EXTENSION};
use rust_i18n::t;

use crate::lcblock_doc::{lcblock_filter, lcblock_path, write_block_dxf};
use crate::state::AppState;
use crate::wblock_cmd::is_dxf;

/// The block to export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Exported {
    /// A block of the open drawing, by name.
    Drawing(String),
    /// A block of the library.
    Library(BlockUuid),
}

impl AppState {
    /// Asks where to write the block (an `.lcblock`, or a DXF) and writes it.
    /// Returns the line for the window's status bar, or `None` when the user
    /// cancelled. What did not carry across goes in the command line.
    pub(crate) fn export_block(
        &mut self,
        which: Exported,
        pass: crate::picker::Cleared,
    ) -> Option<String> {
        let (file, mut notes) = match self.block_file(&which) {
            Ok(made) => made,
            Err(why) => return Some(why),
        };
        let suggested = format!("{}.{EXTENSION}", file.name());
        let directory = self.folder_for_dialogs(self.docs[self.active].path.as_deref());
        let kinds = [lcblock_filter(), loricad_files::dxf_filter()];
        let chosen = self.picker.with(pass).save_as_one_of(
            &t!("Export block"),
            &suggested,
            directory.as_deref(),
            &kinds,
        )?;
        let written = if is_dxf(&chosen) {
            write_block_dxf(&file, &chosen)
                .map(|more| notes.extend(more))
                .map(|()| chosen)
        } else {
            lcblock_path(chosen).and_then(|path| match file.save(&path) {
                Ok(()) => Ok(path),
                Err(why) => Err(format!("Could not write {}: {why}", path.display())),
            })
        };
        for note in notes {
            self.cmdline.say(note);
        }
        Some(match written {
            Ok(path) => t!(
                "Block \"%{name}\" exported to %{file}.",
                name = file.name(),
                file = file_name(&path)
            )
            .into_owned(),
            Err(why) => why,
        })
    }

    /// The block as a block file, or why it cannot be made one.
    fn block_file(&self, which: &Exported) -> Result<(BlockFile, Vec<String>), String> {
        let cannot = |name: &str, why: String| {
            t!(
                "Block \"%{name}\" cannot be exported: %{why}",
                name = name,
                why = why
            )
            .into_owned()
        };
        match which {
            Exported::Drawing(name) => {
                let doc = self.session().document();
                let Some(block) = doc.block_named(name) else {
                    return Err(t!("Block \"%{name}\" not found.", name = name).into_owned());
                };
                BlockFile::from_block(doc, block.id, &[]).map_err(|e| {
                    let why = loricad_ui::i18n::tr(&e.to_string()).into_owned();
                    cannot(name, why)
                })
            }
            Exported::Library(id) => {
                let library = &self.defaults().library;
                match library.with(|lib| lib.block_file(*id)) {
                    Ok(Ok(file)) => Ok((file, Vec::new())),
                    Ok(Err(why)) | Err(why) => Err(why.to_string()),
                }
            }
        }
    }
}

/// The file's name without its folder, for the status bar.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
#[path = "block_export_tests.rs"]
mod tests;
