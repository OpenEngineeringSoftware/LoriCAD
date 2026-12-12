//! Importing a kind's definitions from a file: reading it, and adding what
//! was ticked in the import window (`import_window.rs`) to the library.

use loricad_content::blocks_payload::folder;
use loricad_content::library::Stored;
use rust_i18n::t;

use super::super::import::ImportTaken;
use super::super::{Env, View, Window};
use super::{fill, ShelfKind, ShelfPlace};
use crate::content_library::now;

/// A file read, and what the user has ticked of it.
pub struct Draft<D> {
    pub(super) file: String,
    pub(super) items: Vec<(D, bool)>,
    /// The file's lengths are millimetres.
    pub(super) metric: bool,
    pub(in crate::content_manager) folder: String,
    pub(super) taken: ImportTaken,
    /// Words that narrow what is shown (not what is imported).
    pub(super) search: String,
    pub(super) view: View,
    /// The definition last pointed at, whose description is shown.
    pub(super) focus: Option<String>,
}

/// Whether a file of this name holds millimetre lengths, as AutoCAD's
/// `acadiso.lin` and `acadiso.pat` do: its name says ISO.
pub fn metric_by_name(file: &str) -> bool {
    file.to_lowercase().contains("iso")
}

impl Window {
    /// Starts an import of the definitions of `text`, read from `file`. Says
    /// so in the status line instead when it has none.
    pub fn start_shelf_import<K: ShelfKind>(&mut self, file: &str, text: &str) {
        let items: Vec<(K::Def, bool)> = K::read_file(text)
            .into_iter()
            .map(|d| {
                let new = !K::Def::is_built_in(d.name());
                (d, new)
            })
            .collect();
        if items.is_empty() {
            self.status = fill(K::WORDS.none_in_file, &[("file", file)]);
            return;
        }
        let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
        let folder = folder::check_segment(stem)
            .map_or_else(|_| t!("Imported").into_owned(), |()| stem.to_owned());
        K::state(self).import = Some(Draft {
            file: file.to_owned(),
            items,
            metric: metric_by_name(file),
            folder,
            taken: ImportTaken::default(),
            search: String::new(),
            view: View::Grid,
            focus: None,
        });
        self.open_on(K::wrap(ShelfPlace::Mine(String::new())));
    }

    /// Imports what is ticked. On a failure the draft stays, to try again.
    pub(super) fn run_shelf_import<K: ShelfKind>(&mut self, env: &Env) {
        let Some(draft) = K::state(self).import.take() else {
            return;
        };
        let chosen: Vec<K::Def> = draft
            .items
            .iter()
            .filter(|(_, on)| *on)
            .map(|(d, _)| d.clone())
            .collect();
        if chosen.is_empty() {
            self.status = fill(K::WORDS.tick, &[]);
            K::state(self).import = Some(draft);
            return;
        }
        let folder = draft.folder.trim().trim_matches('/').to_owned();
        let result = env.library.with(|lib| {
            let policy = draft.taken.policy();
            lib.add_shelved(&chosen, &folder, draft.metric, policy, now())
        });
        match result {
            Ok(Ok(report)) => {
                let into = if folder.is_empty() {
                    fill(K::WORDS.mine, &[])
                } else {
                    folder.clone()
                };
                let count = report.added.len().to_string();
                let words = [("count", count.as_str()), ("into", into.as_str())];
                let mut said = fill(K::WORDS.imported, &words);
                if !report.skipped.is_empty() {
                    let skipped: Vec<String> = report
                        .skipped
                        .iter()
                        .map(|(name, why)| format!("{name} ({why})"))
                        .collect();
                    said.push(' ');
                    said.push_str(&t!("Not imported: %{names}.", names = skipped.join(", ")));
                }
                self.status = said;
                self.go(K::wrap(ShelfPlace::Mine(folder)));
            }
            Ok(Err(error)) | Err(error) => {
                self.status = crate::content_library::error_text(&error);
                K::state(self).import = Some(draft);
            }
        }
    }
}

/// The names in the import under way, and whether each is ticked.
#[cfg(test)]
pub(crate) fn draft_names<K: ShelfKind>(win: &Window) -> Vec<(String, bool)> {
    K::state_ref(win)
        .import
        .as_ref()
        .map(|d| {
            d.items
                .iter()
                .map(|(p, on)| (p.name().to_owned(), *on))
                .collect()
        })
        .unwrap_or_default()
}
