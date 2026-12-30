//! An `.lcblock` file open in a tab. It opens in the Block Editor and nowhere
//! else: the tab holds a small drawing that is only the file's container (the
//! block and what it nests), set aside exactly as when a block of a drawing is
//! edited (`block_editor.rs`), and the editor never leaves it. Save is BSAVE
//! plus writing the file; BCLOSE closes the tab.

use std::path::{Path, PathBuf};

use loricad_commands::Session;
use loricad_content::lcblock::{BlockFile, EXTENSION};
use loricad_ui::key;

use crate::files::display_name;
use crate::state::{AppState, Doc};
use loricad_commands::Wording;

/// What a block file tab remembers of its file: the block as it was read or
/// last saved, which keeps its id and tags when the edited block is written.
pub struct Link {
    pub file: BlockFile,
}

/// Whether `path` names a block file.
pub fn is_lcblock(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

/// `path` as a block file's: a name with no extension gets `.lcblock`; any
/// other extension is refused.
pub fn lcblock_path(path: PathBuf) -> Result<PathBuf, String> {
    match path.extension() {
        None => Ok(path.with_extension(EXTENSION)),
        Some(_) if is_lcblock(&path) => Ok(path),
        Some(_) => Err(format!("A block file's name ends in .{EXTENSION}.")),
    }
}

pub fn lcblock_filter() -> (&'static str, &'static [&'static str]) {
    ("LoriCAD block", &[EXTENSION])
}

/// Writes `file` as a DXF to `path` (AutoCAD's WBLOCK layout, with our marker:
/// see `BlockFile::to_dxf`). Returns what did not carry across.
pub(crate) fn write_block_dxf(file: &BlockFile, path: &Path) -> Result<Vec<String>, String> {
    let (bytes, notes) = file.to_dxf().map_err(|e| e.to_string())?;
    std::fs::write(path, bytes).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    Ok(notes)
}

impl Doc {
    /// Writes the block the editor holds into the file, as it is saved in the
    /// container. Nothing is written when it is not a block file's tab.
    pub(crate) fn write_lcblock(&mut self) -> Result<(), String> {
        let (Some(link), Some(edit), Some(path)) = (
            self.lcblock.as_ref(),
            self.block_edit.as_ref(),
            self.path.clone(),
        ) else {
            return Err("This is not a block file.".to_owned());
        };
        let next = link
            .file
            .with_drawing(edit.drawing.document().clone())
            .map_err(|e| format!("Could not save {}: {e}", path.display()))?;
        let lock = match self.lock_for_save(&path) {
            Ok(Some(lock)) => Ok(lock),
            Ok(None) => crate::drawing_access::DrawingLock::acquire(&path),
            Err(error) => Err(error),
        }
        .map_err(|e| format!("Could not save {}: {e}", path.display()))?;
        lock.with_replacement(|path| {
            next.save(path)
                .map_err(|e| std::io::Error::other(e.to_string()))
        })
        .map_err(|e| format!("Could not save {}: {e}", path.display()))?;
        self.lcblock = Some(Box::new(Link { file: next }));
        self.file_access = Some(crate::drawing_access::Access::Writable(lock));
        Ok(())
    }
}

impl AppState {
    /// Open the block file at `path` in a tab, in the Block Editor. It is read
    /// at once: a block file is small beside a drawing. Returns whether it
    /// opened; a failure is said in the status bar.
    pub(crate) fn open_lcblock(&mut self, path: &Path) -> bool {
        use crate::drawing_access::{Access, OpenMode};

        match Access::request(path, OpenMode::Ask) {
            Ok(Some(access)) => self.open_lcblock_with_access(path, access),
            Ok(None) => {
                self.queue_read_only(path.to_owned());
                true
            }
            Err(error) => {
                self.report_open_error(path, &error);
                false
            }
        }
    }

    pub(crate) fn open_lcblock_with_access(
        &mut self,
        path: &Path,
        access: crate::drawing_access::Access,
    ) -> bool {
        let file = match BlockFile::load(path) {
            Ok(file) => file,
            Err(error) => {
                self.report_open_error(path, &error);
                return false;
            }
        };
        self.abort_command();
        let root = file.root();
        let title = display_name(path);
        let mut drawing = file.drawing().clone();
        drawing.new_objects_by_layer();
        let session = Session::with_document(drawing);
        let doc = self.install_document(title.clone(), session);
        let read_only = access.is_read_only();
        doc.path = Some(path.to_owned());
        doc.file_access = Some(access);
        doc.lcblock = Some(Box::new(Link { file }));
        self.open_block_editor(root);
        self.commit_recent(path);
        if read_only {
            self.report_read_only(&title);
        }
        true
    }

    /// Export the block file in the active tab as a DXF, for other CAD
    /// programs. It is the block as last saved: changes in the editor are not
    /// in it, so they are asked to be saved first.
    pub(crate) fn export_lcblock_dxf(&mut self, pass: crate::picker::Cleared) -> bool {
        let doc = &self.docs[self.active];
        let Some(link) = doc.lcblock.as_ref() else {
            return false;
        };
        if doc.is_modified() {
            self.tell("Save the block first (BSAVE), then export it.");
            return false;
        }
        let file = link.file.clone();
        let suggested = format!("{}.dxf", file.name());
        let directory = self.folder_for_dialogs(doc.path.as_deref());
        let Some(chosen) = self.picker.with(pass).save(
            "Export DXF",
            &suggested,
            directory.as_deref(),
            loricad_files::dxf_filter(),
        ) else {
            return false;
        };
        let path = chosen.with_extension("dxf");
        match write_block_dxf(&file, &path) {
            Ok(notes) => {
                for note in notes {
                    self.cmdline.say(note);
                }
                self.tell(Wording::new(
                    key!("Exported %{name}"),
                    &[("name", &display_name(&path))],
                ));
                true
            }
            Err(why) => {
                self.tell(why);
                false
            }
        }
    }

    /// Save the block file in tab `index`: BSAVE, which writes the file too.
    pub(crate) fn save_lcblock(&mut self, index: usize) -> bool {
        let uid = self.docs[index].uid;
        let asked = self.quit.confirm.as_ref().and_then(|c| c.saving()) == Some(uid);
        let saved = self.bsave_at(index);
        if saved && asked {
            self.next_pending();
        }
        saved
    }

    /// Ask where to save the block file in tab `index`, and save it there.
    pub(crate) fn save_lcblock_as(&mut self, index: usize, pass: crate::picker::Cleared) -> bool {
        let doc = &self.docs[index];
        let name = doc
            .lcblock
            .as_ref()
            .map_or_else(|| doc.title.clone(), |l| l.file.name().to_owned());
        let suggested = format!("{name}.{EXTENSION}");
        let directory = self.folder_for_dialogs(doc.path.as_deref());
        let Some(chosen) = self.picker.with(pass).save(
            "Save block as",
            &suggested,
            directory.as_deref(),
            lcblock_filter(),
        ) else {
            return false;
        };
        let path = match lcblock_path(chosen) {
            Ok(path) => path,
            Err(why) => {
                self.tell(why);
                return false;
            }
        };
        let doc = &mut self.docs[index];
        let before = (
            doc.path.take(),
            std::mem::replace(&mut doc.title, display_name(&path)),
        );
        doc.path = Some(path);
        if self.save_lcblock(index) {
            return true;
        }
        let doc = &mut self.docs[index];
        (doc.path, doc.title) = before;
        false
    }
}

#[cfg(test)]
#[path = "lcblock_doc_tests.rs"]
mod tests;
