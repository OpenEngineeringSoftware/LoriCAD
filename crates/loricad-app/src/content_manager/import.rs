//! Importing blocks from a drawing or block file into the library, in either
//! of two ways: the blocks the file holds, ticked one by one (a file used as
//! a library), or the whole file as one block made of its model space, the
//! blocks it holds becoming the blocks it nests (as the Blocks palette's
//! "Insert a block from a file" reads it). The window is `import_window.rs`.

use loricad_content::blocks_payload::folder;
use loricad_content::lcblock::{in_unit, BlockFile, FileImport};
use loricad_content::library::{importable, Candidate, NameTaken};
use loricad_core::{Document, InsertUnits};

use super::import_folder::import_folder;
use super::{Env, Place, View, Window};
use crate::content_library::now;
use loricad_ui::key;
use rust_i18n::t;

/// What to do with a block whose name the library has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImportTaken {
    /// Leave it out.
    #[default]
    Skip,
    KeepBoth,
    Replace,
}

impl ImportTaken {
    pub(super) const ALL: [ImportTaken; 3] = [
        ImportTaken::Skip,
        ImportTaken::KeepBoth,
        ImportTaken::Replace,
    ];

    pub(super) fn policy(self) -> NameTaken {
        match self {
            ImportTaken::Skip => NameTaken::Cancel,
            ImportTaken::KeepBoth => NameTaken::KeepBoth,
            ImportTaken::Replace => NameTaken::Replace,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            ImportTaken::Skip => key!("Leave it out"),
            ImportTaken::KeepBoth => key!("Add under a new name"),
            ImportTaken::Replace => key!("Replace it (the old one goes to the Trash)"),
        }
    }
}

/// The two ways of importing a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportMode {
    /// The blocks the file holds, those ticked.
    Blocks,
    /// The whole file as one block.
    Whole,
    /// Each file of a folder as one block (`import_folder.rs`).
    Folder,
}

/// A file read, and what the user has chosen of it.
pub struct ImportDraft {
    pub(super) file: String,
    /// The drawing whose blocks are offered (none for a block file).
    pub(super) drawing: Option<Document>,
    pub(super) candidates: Vec<(Candidate, bool)>,
    /// The file as one block, and what making it could not carry over.
    pub(super) whole: Option<(BlockFile, Vec<String>)>,
    /// What reading the file could not carry over.
    pub(super) warnings: Vec<String>,
    pub(super) mode: ImportMode,
    /// The name the whole file is imported under.
    pub(super) name: String,
    /// Where the blocks go: a folder named after the file.
    pub(super) blocks_folder: String,
    /// Where the whole file goes: the folder the window was showing.
    pub(super) whole_folder: String,
    pub(super) taken: ImportTaken,
    /// The unit the blocks are put in; none keeps the file's.
    pub(super) unit: Option<InsertUnits>,
    /// Words that narrow the blocks shown (not what is imported).
    pub(super) search: String,
    pub(super) view: View,
    /// The folder's files, for a folder import.
    pub(super) folder: Option<super::import_folder::FolderDraft>,
}

impl ImportDraft {
    /// The folder the chosen way imports into, as typed.
    pub(super) fn folder_mut(&mut self) -> &mut String {
        match self.mode {
            ImportMode::Blocks | ImportMode::Folder => &mut self.blocks_folder,
            ImportMode::Whole => &mut self.whole_folder,
        }
    }

    /// The unit the chosen way brings from the file, or none when the
    /// blocks offered are not all in the same one.
    pub(super) fn file_unit(&self) -> Option<InsertUnits> {
        match self.mode {
            ImportMode::Whole => self
                .whole
                .as_ref()
                .and_then(|(f, _)| f.definition())
                .map(|d| d.unit),
            ImportMode::Blocks => {
                let drawing = self.drawing.as_ref()?;
                let mut units = self
                    .candidates
                    .iter()
                    .filter_map(|(c, _)| drawing.block(c.id).map(|b| b.unit));
                let first = units.next()?;
                units.all(|u| u == first).then_some(first)
            }
            ImportMode::Folder => {
                let read = self.folder.as_ref()?;
                let mut units = read.ticked().filter_map(|i| i.file.definition());
                let first = units.next()?.unit;
                units.all(|d| d.unit == first).then_some(first)
            }
        }
    }

    /// What the chosen way could not carry over.
    pub(super) fn notes(&self) -> Vec<String> {
        if let Some(read) = &self.folder {
            return read.notes();
        }
        let mut notes = self.warnings.clone();
        if let (ImportMode::Whole, Some((_, made))) = (self.mode, &self.whole) {
            notes.extend(made.iter().cloned());
        }
        notes
    }

    #[cfg(test)]
    pub(super) fn untick_all(&mut self) {
        self.candidates.iter_mut().for_each(|(_, on)| *on = false);
    }
}

impl Window {
    /// Starts an import of what `read` offers, read from `file`. The blocks
    /// the file holds are offered first when it has any, the whole file
    /// otherwise. Says so in the status line instead when it offers nothing.
    pub fn start_import(&mut self, file: &str, read: FileImport) {
        let candidates: Vec<(Candidate, bool)> = read
            .drawing
            .as_ref()
            .map(importable)
            .unwrap_or_default()
            .into_iter()
            .map(|c| (c, true))
            .collect();
        let mode = match (&read.whole, candidates.is_empty()) {
            (_, false) => ImportMode::Blocks,
            (Some(_), true) => ImportMode::Whole,
            (None, true) => {
                self.say(
                    t!(
                        "%{file} has nothing to import: no objects and no blocks.",
                        file = file
                    )
                    .into_owned(),
                );
                return;
            }
        };
        let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
        let blocks_folder = folder::check_segment(stem)
            .map_or_else(|_| t!("Imported").into_owned(), |()| stem.to_owned());
        let whole_folder = match &self.place {
            Place::Mine(path) => path.clone(),
            _ => String::new(),
        };
        let name = read
            .whole
            .as_ref()
            .map(|(f, _)| f.name().to_owned())
            .unwrap_or_default();
        self.thumbs.forget_import();
        self.import = Some(ImportDraft {
            file: file.to_owned(),
            drawing: read.drawing,
            candidates,
            whole: read.whole,
            warnings: read.warnings,
            mode,
            name,
            blocks_folder,
            whole_folder,
            taken: ImportTaken::default(),
            unit: None,
            search: String::new(),
            view: View::Grid,
            folder: None,
        });
        self.open = true;
    }

    /// Imports what was chosen. On a failure the draft stays, to try again.
    pub(super) fn run_import(&mut self, env: &Env) {
        let Some(mut draft) = self.import.take() else {
            return;
        };
        let folder = draft.folder_mut().trim().trim_matches('/').to_owned();
        let into = if folder.is_empty() {
            t!("My blocks").into_owned()
        } else {
            folder.clone()
        };
        let said = match draft.mode {
            ImportMode::Blocks => import_blocks(&draft, &folder, &into, env),
            ImportMode::Whole => import_whole(&draft, &folder, &into, env),
            ImportMode::Folder => import_folder(&draft, &folder, &into, env),
        };
        match said {
            Ok(said) => {
                self.status = said;
                self.go(Place::Mine(folder));
            }
            Err(NotImported(said)) => {
                self.status = said;
                self.import = Some(draft);
            }
        }
    }
}

/// Why nothing was imported, as said in the status line.
pub(super) struct NotImported(pub(super) String);

fn not_imported(error: impl std::fmt::Display) -> NotImported {
    NotImported(error.to_string())
}

/// Imports the ticked blocks; says what was done, or why nothing was.
fn import_blocks(
    draft: &ImportDraft,
    folder: &str,
    into: &str,
    env: &Env,
) -> Result<String, NotImported> {
    let ids: Vec<_> = draft
        .candidates
        .iter()
        .filter(|(_, on)| *on)
        .map(|(c, _)| c.id)
        .collect();
    let Some(drawing) = draft.drawing.as_ref().filter(|_| !ids.is_empty()) else {
        return Err(NotImported(t!("Tick the blocks to import.").into_owned()));
    };
    let in_unit = match draft.unit {
        Some(unit) => Some(in_unit(drawing, unit).map_err(not_imported)?),
        None => None,
    };
    let drawing = in_unit.as_ref().unwrap_or(drawing);
    let policy = draft.taken.policy();
    let result = env
        .library
        .with(|lib| lib.import(drawing, &ids, folder, policy, now()));
    let report = match result {
        Ok(Ok(report)) => report,
        Ok(Err(error)) | Err(error) => {
            return Err(NotImported(crate::content_library::error_text(&error)))
        }
    };
    let added = report.added.len();
    let mut said = if added == 1 {
        t!("Imported 1 block into %{into}.", into = into).into_owned()
    } else {
        t!(
            "Imported %{count} blocks into %{into}.",
            count = added,
            into = into
        )
        .into_owned()
    };
    if !report.skipped.is_empty() {
        let skipped: Vec<String> = report
            .skipped
            .iter()
            .map(|(name, why)| format!("{name} ({})", loricad_ui::i18n::tr(why)))
            .collect();
        said.push(' ');
        said.push_str(&t!("Not imported: %{names}.", names = skipped.join(", ")));
    }
    Ok(said)
}

/// Imports the whole file as one block under the name typed.
fn import_whole(
    draft: &ImportDraft,
    folder: &str,
    into: &str,
    env: &Env,
) -> Result<String, NotImported> {
    let Some((file, _)) = &draft.whole else {
        return Err(NotImported(
            t!("The file has nothing in model space.").into_owned(),
        ));
    };
    let mut file = file.clone();
    file.set_name(draft.name.trim()).map_err(not_imported)?;
    if let Some(unit) = draft.unit {
        file.set_unit(unit).map_err(not_imported)?;
    }
    let policy = draft.taken.policy();
    let result = env
        .library
        .with(|lib| lib.add_block_file(file, folder, policy, now()));
    match result {
        Ok(Ok(name)) => {
            Ok(t!("Imported %{name} into %{into}.", name = name, into = into).into_owned())
        }
        Ok(Err(error)) | Err(error) => Err(NotImported(crate::content_library::error_text(&error))),
    }
}

/// What a block holds, in words.
pub(super) fn contents_text(c: &Candidate) -> String {
    let objects = if c.objects == 1 {
        t!("1 object").into_owned()
    } else {
        t!("%{count} objects", count = c.objects).into_owned()
    };
    match c.contains {
        0 => objects,
        1 => t!("%{objects}, and 1 block in it", objects = objects).into_owned(),
        n => t!(
            "%{objects}, and %{count} blocks in it",
            objects = objects,
            count = n
        )
        .into_owned(),
    }
}
