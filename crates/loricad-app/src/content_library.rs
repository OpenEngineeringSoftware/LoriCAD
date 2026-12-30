//! The library the commands and the Content Manager window share: one
//! `loricad_content::library::Library`, opened on first use in the folder of
//! `Location::Library` and closed again when that folder changes.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use loricad_content::library::{Library, LibraryError};

/// A block the Content Manager has chosen for the next LIBINSERT.
#[derive(Clone, Copy, Debug)]
pub struct Pick {
    pub id: loricad_content::blocks_payload::BlockUuid,
    /// It goes on its folder's layer, if that has one (the Blocks palette's
    /// Library layer).
    pub on_folder_layer: bool,
}

#[derive(Default)]
struct Inner {
    folder: Option<PathBuf>,
    library: Option<Library>,
    /// What opening said that the user has not been told yet.
    notices: Vec<String>,
    /// Counts the times the library was let go, so what is kept about one
    /// library is not taken for another's.
    generation: u32,
    pick: Option<Pick>,
    /// How LIBINSERT settles a block the drawing has under another
    /// definition, once the user said to keep that answer for the session.
    clash: Option<loricad_core::BlockClash>,
}

#[derive(Default)]
pub struct LibraryHandle {
    inner: Mutex<Inner>,
}

impl LibraryHandle {
    /// Use the library in `folder` from now on (`None`: there is none). The
    /// library in memory is let go when the folder is not the one it is in.
    pub fn set_folder(&self, folder: Option<PathBuf>) {
        let mut inner = self.lock();
        if inner.folder != folder {
            inner.library = None;
            inner.folder = folder;
            inner.generation += 1;
        }
    }

    /// Tells a picture of the library's blocks whether it is out of date.
    pub fn stamp(&self) -> u64 {
        let inner = self.lock();
        let generation = u64::from(inner.generation);
        let revision = inner
            .library
            .as_ref()
            .map_or(0, |l| u64::from(l.revision()));
        generation << 32 | revision
    }

    /// The next LIBINSERT places this block without asking for a name, on the
    /// layer of its folder if `on_folder_layer` says so and it has one.
    pub fn queue_pick(
        &self,
        id: loricad_content::blocks_payload::BlockUuid,
        on_folder_layer: bool,
    ) {
        self.lock().pick = Some(Pick {
            id,
            on_folder_layer,
        });
    }

    /// The answer kept for this session, if the user chose to keep one.
    pub fn remembered_clash(&self) -> Option<loricad_core::BlockClash> {
        self.lock().clash
    }

    /// Keeps `how` for the rest of this session (`None` forgets it).
    pub fn remember_clash(&self, how: Option<loricad_core::BlockClash>) {
        self.lock().clash = how;
    }

    pub fn take_pick(&self) -> Option<Pick> {
        self.lock().pick.take()
    }

    /// Runs `f` on the library, opening it first if need be. An error means it
    /// could not be opened (no folder, or damaged files that were left alone).
    pub fn with<R>(&self, f: impl FnOnce(&mut Library) -> R) -> Result<R, LibraryError> {
        let mut inner = self.lock();
        if inner.library.is_none() {
            let folder = inner
                .folder
                .clone()
                .ok_or_else(|| LibraryError::Io("there is no library folder".into()))?;
            let library = open_library(&folder)?;
            inner.notices.extend(library.notices().iter().cloned());
            inner.library = Some(library);
        }
        match inner.library.as_mut() {
            Some(library) => Ok(f(library)),
            None => Err(LibraryError::NotFound),
        }
    }

    /// What opening the library said, once: say it to the user.
    pub fn take_notices(&self) -> Vec<String> {
        std::mem::take(&mut self.lock().notices)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Opens the library in `folder`. The app's own tests do not wait for the disk:
/// on a CI runner that took some of them over a minute.
fn open_library(folder: &Path) -> Result<Library, LibraryError> {
    if cfg!(test) {
        Library::open_unsynced(folder)
    } else {
        Library::open(folder)
    }
}

impl crate::state::AppState {
    /// Use the folders `settings` names (or their defaults) for templates and
    /// the block library.
    /// Asks for a drawing or block file and offers it to the Content
    /// Manager for import: the blocks it holds, or the file as one block. The
    /// file is read here, before the window is shown, so a big DWG holds the
    /// app for as long as opening it would.
    pub(crate) fn pick_blocks_to_import(&mut self) {
        self.ask_file(Self::import_blocks);
    }

    fn import_blocks(&mut self, pass: crate::picker::Cleared) {
        const FILES: crate::picker::Filter = (
            "Drawings and block files",
            loricad_content::lcblock::IMPORT_EXTENSIONS,
        );
        let title = rust_i18n::t!("Import blocks");
        let Some(path) = self.picker.with(pass).open_file(&title, None, FILES) else {
            return;
        };
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let content = &mut self.command_dialogs.content;
        match loricad_content::lcblock::read_for_import(&path) {
            Ok(read) => content.start_import(&file, read),
            Err(error) => content.say(
                rust_i18n::t!(
                    "Could not read %{file}: %{error}",
                    file = file,
                    error = error.to_string()
                )
                .into_owned(),
            ),
        }
    }

    /// Asks for a folder and offers its drawing and block files to the
    /// Content Manager for import, each as a block. The files are read on a
    /// thread of their own; `ctx`, when given, is woken as each one comes.
    pub(crate) fn pick_folder_to_import(&mut self, ctx: Option<eframe::egui::Context>) {
        self.ask_file(move |state, pass| {
            let title = rust_i18n::t!("Import a folder of blocks");
            if let Some(path) = state.picker.with(pass).folder(&title) {
                let content = &mut state.command_dialogs.content;
                content.start_folder_import(&path, ctx);
            }
        });
    }

    /// Asks for a `.pat` file and offers its hatch patterns to the Content
    /// Manager for import.
    pub(crate) fn pick_patterns_to_import(&mut self) {
        self.ask_file(Self::import_patterns);
    }

    fn import_patterns(&mut self, pass: crate::picker::Cleared) {
        const PAT: crate::picker::Filter = ("Hatch patterns", &["pat"]);
        let title = rust_i18n::t!("Import hatch patterns");
        let Some(path) = self.picker.with(pass).open_file(&title, None, PAT) else {
            return;
        };
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let content = &mut self.command_dialogs.content;
        match std::fs::read(&path) {
            // A .pat file written on Windows may not be UTF-8: its
            // descriptions are what could be lost, never the numbers.
            Ok(bytes) => content.start_pattern_import(&file, &String::from_utf8_lossy(&bytes)),
            Err(error) => content.say(
                rust_i18n::t!(
                    "Could not read %{file}: %{error}",
                    file = file,
                    error = error.to_string()
                )
                .into_owned(),
            ),
        }
    }

    pub(crate) fn use_folders_of(&mut self, settings: &crate::settings::Settings) {
        use crate::locations::Location;
        self.templates_dir = Location::Templates.resolve(settings);
        self.defaults
            .library
            .set_folder(Location::Library.resolve(settings));
        self.defaults
            .dictionaries
            .reload(Location::Dictionaries.resolve(settings).as_deref());
    }
}

/// Seconds since 1970, for the Trash.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// What a library error says, in the user's language. The library crate
/// writes its errors in English; the window shows them through this.
pub fn error_text(error: &LibraryError) -> String {
    use rust_i18n::t;
    match error {
        LibraryError::Io(why) => t!(
            "The library could not be read or written: %{why}",
            why = why
        )
        .into_owned(),
        LibraryError::Corrupt(why) => t!("The library is damaged: %{why}", why = why).into_owned(),
        LibraryError::NotFound => t!("That is no longer in the library.").into_owned(),
        LibraryError::NameTaken(name) => t!(
            "The library already has a block called %{name}.",
            name = name
        )
        .into_owned(),
        LibraryError::InUse(parents) => {
            t!("It is part of %{names}.", names = parents.join(", ")).into_owned()
        }
        other => loricad_ui::i18n::tr(&other.to_string()).into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_opens_on_first_use_and_follows_the_folder() {
        let handle = LibraryHandle::default();
        assert!(handle.with(|_| ()).is_err(), "no folder yet");
        let dir = tempfile::tempdir().expect("temp dir");
        handle.set_folder(Some(dir.path().join("a")));
        assert_eq!(handle.with(|l| l.blocks().len()).ok(), Some(0));
        assert!(dir.path().join("a").join("library.sqlite").is_file());
        handle.set_folder(Some(dir.path().join("b")));
        assert_eq!(handle.with(|l| l.blocks().len()).ok(), Some(0));
        assert!(dir.path().join("b").is_dir());
        assert!(handle.take_notices().is_empty());
    }
}
