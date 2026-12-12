//! Importing a folder into the library, each drawing or block file in it
//! becoming one block: the whole file, as "The whole file, as one block"
//! makes it (see `import.rs`). A folder used as a library: the subfolders
//! become folders of the library, inside the one the files go to. The files
//! are read on a thread of their own, so the window stays awake while a
//! folder of DWGs is read; the window's parts for it are in `window.rs`.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

use loricad_content::blocks_payload::folder;
use loricad_content::lcblock::{read_for_import, BlockFile, IMPORT_EXTENSIONS};

use super::import::{ImportDraft, ImportMode, ImportTaken, NotImported};
use super::{Env, View, Window};
use crate::content_library::now;
use rust_i18n::t;

pub(super) mod window;

/// A file of the folder that can be imported, and whether it is ticked.
pub struct FolderItem {
    /// Where it is in the folder chosen, as `Screws/M6.dxf`.
    pub(super) path: String,
    /// The subfolders it is in, from the folder chosen down.
    pub(super) within: Vec<String>,
    pub(super) file: BlockFile,
    /// What reading it could not carry over.
    pub(super) notes: Vec<String>,
    pub(super) on: bool,
}

/// What the reading thread says: how many files there are, then each file.
enum Read {
    Count(usize),
    File(String, Vec<String>, Result<FileRead, String>),
}

/// A file read: the file as one block and its notes, or the reason it has
/// nothing to import, with its notes.
type FileRead = Result<(Box<BlockFile>, Vec<String>), (String, Vec<String>)>;

/// A folder being read, or read, and what the user has chosen of it.
pub struct FolderDraft {
    pub(super) items: Vec<FolderItem>,
    /// The files that cannot be imported, and why.
    pub(super) refused: Vec<(String, String)>,
    pub(super) subfolders: bool,
    /// How many files there are to read, once known.
    pub(super) total: Option<usize>,
    reading: Option<Receiver<Read>>,
}

impl FolderDraft {
    /// Whether the files are still being read.
    pub(super) fn reading(&self) -> bool {
        self.reading.is_some()
    }

    /// How many files have been read.
    pub(super) fn read(&self) -> usize {
        self.items.len() + self.refused.len()
    }

    /// Whether `item` is among those offered: one in a subfolder only when
    /// subfolders are included.
    pub(super) fn offers(&self, item: &FolderItem) -> bool {
        self.subfolders || item.within.is_empty()
    }

    /// The files offered and ticked.
    pub(super) fn ticked(&self) -> impl Iterator<Item = &FolderItem> {
        self.items.iter().filter(|i| i.on && self.offers(i))
    }

    /// Takes what the thread has read so far.
    pub(super) fn take_read(&mut self) {
        let Some(rx) = self.reading.take() else {
            return;
        };
        loop {
            match rx.try_recv() {
                Ok(read) => self.note(read),
                Err(TryRecvError::Empty) => break self.reading = Some(rx),
                Err(TryRecvError::Disconnected) => break,
            }
        }
    }

    /// Waits until every file is read.
    #[cfg(test)]
    pub(super) fn finish_reading(&mut self) {
        if let Some(rx) = self.reading.take() {
            rx.iter().for_each(|read| self.note(read));
        }
    }

    fn note(&mut self, read: Read) {
        match read {
            Read::Count(n) => self.total = Some(n),
            Read::File(path, within, Ok(Ok((file, notes)))) => self.items.push(FolderItem {
                path,
                within,
                file: *file,
                notes,
                on: true,
            }),
            Read::File(path, _, Ok(Err((why, notes)))) => {
                let mut why = why;
                for note in notes {
                    why.push_str("; ");
                    why.push_str(&note);
                }
                self.refused.push((path, why));
            }
            Read::File(path, _, Err(why)) => self.refused.push((path, why)),
        }
    }

    /// What reading the files could not carry over, each with its file.
    pub(super) fn notes(&self) -> Vec<String> {
        let refused = self.refused.iter().map(|(path, why)| {
            t!("%{file} not imported: %{why}", file = path, why = why).into_owned()
        });
        let items = self.items.iter().filter(|i| self.offers(i));
        let notes = items.flat_map(|i| i.notes.iter().map(|n| format!("{}: {n}", i.path)));
        refused.chain(notes).collect()
    }
}

/// The files `root` holds that can be imported, its own first and then
/// those of each subfolder, by name; as paths from `root`, `/` between.
fn files_in(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![String::new()];
    while !folders.is_empty() {
        let mut next = Vec::new();
        for within in folders {
            let Ok(entries) = std::fs::read_dir(root.join(&within)) else {
                continue;
            };
            let mut entries: Vec<_> = entries.flatten().collect();
            entries.sort_by_key(|e| e.file_name().to_string_lossy().to_lowercase());
            for entry in entries {
                let name = entry.file_name().to_string_lossy().into_owned();
                let path = if within.is_empty() {
                    name
                } else {
                    format!("{within}/{name}")
                };
                if entry.file_type().is_ok_and(|t| t.is_dir()) {
                    next.push(path);
                } else if importable(&path) {
                    found.push(path);
                }
            }
        }
        folders = next;
    }
    found
}

fn importable(path: &str) -> bool {
    let extension = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    extension.is_some_and(|e| IMPORT_EXTENSIONS.contains(&e.as_str()))
}

/// Reads each file of `root` and sends it, until `tx`'s window is closed.
fn read_all(root: PathBuf, tx: std::sync::mpsc::Sender<Read>, ctx: Option<eframe::egui::Context>) {
    let files = files_in(&root);
    let mut sent = tx.send(Read::Count(files.len())).is_ok();
    for path in files {
        if !sent {
            return;
        }
        let mut within: Vec<String> = path.split('/').map(str::to_owned).collect();
        within.pop();
        let read = read_for_import(&root.join(&path))
            .map(|read| match read.whole {
                Some((file, made)) => Ok((Box::new(file), [read.warnings, made].concat())),
                None => Err((t!("nothing in model space").into_owned(), read.warnings)),
            })
            .map_err(|error| error.to_string());
        sent = tx.send(Read::File(path, within, read)).is_ok();
        if let Some(ctx) = &ctx {
            ctx.request_repaint();
        }
    }
}

impl Window {
    /// Starts an import of the files of folder `root`, read on a thread of
    /// their own (`ctx`, when given, is told as each one comes).
    pub fn start_folder_import(&mut self, root: &Path, ctx: Option<eframe::egui::Context>) {
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (tx, rx) = channel();
        let from = root.to_owned();
        std::thread::spawn(move || read_all(from, tx, ctx));
        let blocks_folder = folder::check_segment(&name)
            .map_or_else(|_| t!("Imported").into_owned(), |()| name.clone());
        self.thumbs.forget_import();
        self.import = Some(ImportDraft {
            file: name,
            drawing: None,
            candidates: Vec::new(),
            whole: None,
            warnings: Vec::new(),
            mode: ImportMode::Folder,
            name: String::new(),
            blocks_folder,
            whole_folder: String::new(),
            taken: ImportTaken::default(),
            unit: None,
            search: String::new(),
            view: View::Grid,
            folder: Some(FolderDraft {
                items: Vec::new(),
                refused: Vec::new(),
                subfolders: true,
                total: None,
                reading: Some(rx),
            }),
        });
        self.open = true;
    }
}

/// The library folder `item` goes to, under `into`: its subfolders, as far
/// as the library's depth allows and while their names are ones a library
/// folder can have.
pub(super) fn folder_of(into: &str, item: &FolderItem) -> String {
    let mut path = into.to_owned();
    for name in &item.within {
        let deeper = folder::join(&path, name);
        if folder::check_segment(name).is_err()
            || folder::check_path(&deeper, folder::MAX_LIBRARY_DEPTH).is_err()
        {
            break;
        }
        path = deeper;
    }
    path
}

/// Imports the files ticked, each as one block; says what was done, or why
/// nothing was.
pub(super) fn import_folder(
    draft: &ImportDraft,
    into_folder: &str,
    into: &str,
    env: &Env,
) -> Result<String, NotImported> {
    let Some(read) = &draft.folder else {
        return Err(NotImported(t!("Tick the blocks to import.").into_owned()));
    };
    if read.ticked().next().is_none() {
        return Err(NotImported(t!("Tick the blocks to import.").into_owned()));
    }
    let policy = draft.taken.policy();
    let mut added = 0;
    let mut skipped = Vec::new();
    for item in read.ticked() {
        let mut file = item.file.clone();
        let unit = match draft.unit {
            Some(unit) => file.set_unit(unit).map_err(|e| e.to_string()),
            None => Ok(()),
        };
        let folder = folder_of(into_folder, item);
        let result = unit.and_then(|()| {
            env.library
                .with(|lib| lib.add_block_file(file, &folder, policy, now()))
                .and_then(|r| r)
                .map_err(|e| crate::content_library::error_text(&e))
        });
        match result {
            Ok(_) => added += 1,
            Err(why) => skipped.push(format!("{} ({why})", item.path)),
        }
    }
    if added == 0 {
        let names = skipped.join(", ");
        return Err(NotImported(
            t!("Not imported: %{names}.", names = names).into_owned(),
        ));
    }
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
    if !skipped.is_empty() {
        said.push(' ');
        said.push_str(&t!("Not imported: %{names}.", names = skipped.join(", ")));
    }
    Ok(said)
}
