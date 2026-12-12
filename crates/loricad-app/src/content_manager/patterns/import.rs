//! Importing hatch patterns from a `.pat` file: reading it, and adding what
//! was ticked in the import window (`import_window.rs`) to the library.

use loricad_content::blocks_payload::folder;
use loricad_core::hatch::{is_built_in, PatternCatalog, PatternDef};

use super::super::import::ImportTaken;
use super::super::{Env, Place, Window};
use super::PatternPlace;
use crate::content_library::now;
use rust_i18n::t;

/// A `.pat` file read, and what the user has ticked of it.
pub struct PatternDraft {
    pub(super) file: String,
    pub(super) patterns: Vec<(PatternDef, bool)>,
    /// The file's sizes are millimetres.
    pub(super) metric: bool,
    pub(super) folder: String,
    pub(super) taken: ImportTaken,
    /// Words that narrow what is shown (not what is imported).
    pub(super) search: String,
    pub(super) view: super::super::View,
    /// The pattern last pointed at, whose description is shown.
    pub(super) focus: Option<String>,
}

/// Whether a `.pat` file of this name holds millimetre sizes, as AutoCAD's
/// `acadiso.pat` does: its name says ISO.
pub fn metric_by_name(file: &str) -> bool {
    file.to_lowercase().contains("iso")
}

impl Window {
    /// Starts an import of the patterns of `text`, read from `file`. Says so in
    /// the status line instead when it has none.
    pub fn start_pattern_import(&mut self, file: &str, text: &str) {
        let patterns: Vec<(PatternDef, bool)> = PatternCatalog::parse(text)
            .patterns
            .into_iter()
            .map(|p| {
                let new = !is_built_in(&p.name);
                (p, new)
            })
            .collect();
        if patterns.is_empty() {
            self.status = t!("%{file} has no hatch patterns.", file = file).into_owned();
            return;
        }
        let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
        let folder = folder::check_segment(stem)
            .map_or_else(|_| t!("Imported").into_owned(), |()| stem.to_owned());
        self.patterns.import = Some(PatternDraft {
            file: file.to_owned(),
            patterns,
            metric: metric_by_name(file),
            folder,
            taken: ImportTaken::default(),
            search: String::new(),
            view: super::super::View::Grid,
            focus: None,
        });
        self.open_on(Place::Patterns(PatternPlace::Mine(String::new())));
    }

    /// Imports what is ticked. On a failure the draft stays, to try again.
    pub(super) fn run_pattern_import(&mut self, env: &Env) {
        let Some(draft) = self.patterns.import.take() else {
            return;
        };
        let chosen: Vec<PatternDef> = draft
            .patterns
            .iter()
            .filter(|(_, on)| *on)
            .map(|(p, _)| p.clone())
            .collect();
        if chosen.is_empty() {
            self.status = t!("Tick the patterns to import.").into_owned();
            self.patterns.import = Some(draft);
            return;
        }
        let folder = draft.folder.trim().trim_matches('/').to_owned();
        let result = env.library.with(|lib| {
            lib.add_patterns(&chosen, &folder, draft.metric, draft.taken.policy(), now())
        });
        match result {
            Ok(Ok(report)) => {
                let into = if folder.is_empty() {
                    t!("My patterns").into_owned()
                } else {
                    folder.clone()
                };
                let mut said = t!(
                    "Imported %{count} patterns into %{into}.",
                    count = report.added.len(),
                    into = into
                )
                .into_owned();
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
                self.go(Place::Patterns(PatternPlace::Mine(folder)));
            }
            Ok(Err(error)) | Err(error) => {
                self.status = crate::content_library::error_text(&error);
                self.patterns.import = Some(draft);
            }
        }
    }
}

#[cfg(test)]
pub(super) fn draft_names(win: &Window) -> Vec<(String, bool)> {
    win.patterns
        .import
        .as_ref()
        .map(|d| {
            d.patterns
                .iter()
                .map(|(p, on)| (p.name.clone(), *on))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
pub(super) fn draft_metric(win: &Window) -> Option<bool> {
    win.patterns.import.as_ref().map(|d| d.metric)
}
