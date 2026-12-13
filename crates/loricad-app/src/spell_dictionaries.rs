//! The spelling dictionaries the app and its commands share: English built
//! in, and whatever the user's dictionary folder holds. The folder is read
//! again when it changes (the Settings dialog, or its Rescan button); a check
//! already running keeps the set it started with.

use std::path::Path;
use std::sync::{Arc, Mutex, RwLock};

use loricad_files::spell::{Dictionaries, ScanNote};

pub struct SharedDictionaries {
    current: RwLock<Arc<Dictionaries>>,
    /// What the last scan could not use.
    notes: Mutex<Vec<ScanNote>>,
}

impl Default for SharedDictionaries {
    fn default() -> Self {
        Self {
            current: RwLock::new(Arc::new(Dictionaries::built_in())),
            notes: Mutex::new(Vec::new()),
        }
    }
}

impl SharedDictionaries {
    /// The dictionaries as they are now.
    pub fn get(&self) -> Arc<Dictionaries> {
        match self.current.read() {
            Ok(guard) => Arc::clone(&guard),
            Err(poisoned) => Arc::clone(&poisoned.into_inner()),
        }
    }

    /// Start from the built-in English again and add what `folder` holds.
    pub fn reload(&self, folder: Option<&Path>) {
        let mut fresh = Dictionaries::built_in();
        let notes = folder.map(|f| fresh.scan_folder(f)).unwrap_or_default();
        let fresh = Arc::new(fresh);
        match self.current.write() {
            Ok(mut guard) => *guard = fresh,
            Err(poisoned) => *poisoned.into_inner() = fresh,
        }
        *self.notes.lock().unwrap_or_else(|e| e.into_inner()) = notes;
    }

    /// The files the last scan did not use, and why.
    pub fn notes(&self) -> Vec<ScanNote> {
        self.notes.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::spell::{Language, Speller};

    use super::*;

    #[test]
    fn reload_adds_a_folders_languages_and_reports_what_it_could_not_use() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("fr_FR.aff"), "SET UTF-8\n").unwrap();
        std::fs::write(dir.path().join("fr_FR.dic"), "1\nporte\n").unwrap();
        std::fs::write(dir.path().join("de_DE.aff"), "SET UTF-8\n").unwrap();
        let shared = SharedDictionaries::default();
        let before = shared.get();
        shared.reload(Some(dir.path()));
        let fr = Language::parse("fr").unwrap();
        assert_eq!(shared.get().check(&fr, "porte"), Some(true));
        assert_eq!(shared.notes().len(), 1);
        // A set already handed out is not changed under its holder.
        assert_eq!(before.check(&fr, "porte"), None);
        shared.reload(None);
        assert_eq!(shared.get().check(&fr, "porte"), None);
        assert!(shared.notes().is_empty());
    }
}
