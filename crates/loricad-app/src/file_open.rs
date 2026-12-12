//! Opening a drawing, including confirmation before read-only access.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use loricad_commands::{Session, Wording};
use loricad_files::{FileError, Loaded};
use loricad_ui::key;

use crate::drawing_access::{Access, OpenMode};
use crate::files::{display_name, same_file};
use crate::io::Done;
use crate::state::AppState;

/// What is being written or read now, and the files waiting on a question
/// before they open.
#[derive(Default)]
pub struct FileOpens {
    /// Drawings (by uid) being written right now.
    pub(crate) saving: Vec<u64>,
    /// Files being read right now.
    pub(crate) opening: Vec<PathBuf>,
    /// Files waiting for the answer to the read-only question.
    pub(crate) read_only: std::collections::VecDeque<PathBuf>,
    /// Who holds the drawing the read-only question is about, read once.
    pub(crate) holder: Option<(PathBuf, Option<String>)>,
    /// Large files waiting for the user to say whether to open them.
    pub(crate) large: Vec<crate::large_file::LargeOpen>,
    /// A DXF export that would overwrite the file a flattened drawing (by
    /// uid: tabs can change while the question is up) was imported from,
    /// waiting for the user to say whether to go on.
    pub(crate) export_over: Option<(u64, PathBuf)>,
}

/// What an opened drawing's unit calls for: a `MEASUREMENT` that was put
/// right ([`Loaded::measurement_corrected`]), and a drawing with no unit,
/// which the status bar lets the user give one.
fn unit_notes(loaded: &Loaded) -> Vec<&'static str> {
    let units = loaded.document.units();
    let unitless = units.insert == loricad_core::InsertUnits::UNITLESS;
    let mut notes = Vec::new();
    if loaded.measurement_corrected {
        notes.push(match (unitless, units.metric()) {
            (true, _) => key!("This drawing has no unit but used the imperial hatch sizes (MEASUREMENT 0): it now uses the metric sizes. Existing hatches do not change."),
            (false, true) => key!("This drawing is in a metric unit but used the imperial hatch sizes (MEASUREMENT 0): it now uses the metric sizes. Existing hatches do not change."),
            (false, false) => key!("This drawing is in an imperial unit but used the metric hatch sizes (MEASUREMENT 1): it now uses the imperial sizes. Existing hatches do not change."),
        });
    }
    if unitless {
        notes.push(key!(
            "This drawing has no unit: choose one by clicking \"Unitless\" in the status bar."
        ));
    }
    notes
}

impl AppState {
    /// File > New: a new drawing, and the message that says so.
    pub(crate) fn new_drawing(&mut self) {
        self.new_document();
        let title = self.docs[self.active].title.clone();
        self.set_message(Wording::new(key!("Created %{name}"), &[("name", &title)]));
    }

    pub(crate) fn begin_open(&mut self, path: &Path) -> Option<u64> {
        self.begin_open_with_mode(path, OpenMode::Ask)
    }

    pub(crate) fn begin_unattended_open(&mut self, path: &Path) -> Option<u64> {
        self.begin_open_with_mode(path, OpenMode::Unattended)
    }

    fn begin_open_with_mode(&mut self, path: &Path, mode: OpenMode) -> Option<u64> {
        if self
            .opens
            .opening
            .iter()
            .chain(&self.opens.read_only)
            .any(|p| same_file(p, path))
        {
            return None;
        }
        self.opens.opening.push(path.to_owned());
        let read = self.io.track_open(path);
        self.set_message(Wording::new(
            key!("Opening %{name}..."),
            &[("name", &display_name(path))],
        ));
        let path = path.to_owned();
        let previews = self.previews.clone();
        Some(self.submit_cancellable(move |cancelled| {
            let access = if cancelled.load(Ordering::Relaxed) {
                Err(FileError::Cancelled)
            } else if loricad_files::format_for(&path).is_none() {
                Err(FileError::UnknownFormat(path.clone()))
            } else {
                Access::request(&path, mode).map_err(FileError::from)
            };
            let result = match access {
                Ok(Some(access)) => read(&path, cancelled).map(|loaded| (loaded, access)),
                Ok(None) => return Done::OpenReadOnlyPrompt(path),
                Err(error) => Err(error),
            };
            if let (Some(previews), Ok((loaded, _))) = (&previews, &result) {
                previews.request_unless_stored(&path, || loaded.document.clone());
            }
            Done::Opened {
                result: Box::new(result),
                path,
            }
        }))
    }

    pub(crate) fn forget_open(&mut self, path: &Path) {
        self.opens.opening.retain(|p| p != path);
        self.io.open_progress.remove(path);
    }

    pub(crate) fn queue_read_only(&mut self, path: PathBuf) {
        if !self.opens.read_only.iter().any(|p| same_file(p, &path)) {
            self.opens.read_only.push_back(path);
        }
    }

    pub(crate) fn read_only_open(&self) -> Option<&Path> {
        self.opens.read_only.front().map(PathBuf::as_path)
    }

    /// Who the lock file says holds the drawing in the read-only question.
    pub(crate) fn read_only_holder(&mut self) -> Option<String> {
        let path = self.opens.read_only.front()?;
        if self.opens.holder.as_ref().map(|(p, _)| p) != Some(path) {
            let who = crate::sidecar::holder_of(path)
                .map(|h| h.describe())
                .filter(|who| !who.is_empty());
            self.opens.holder = Some((path.clone(), who));
        }
        self.opens.holder.as_ref().and_then(|(_, who)| who.clone())
    }

    /// The file a DXF export would overwrite, if the user is being asked.
    pub(crate) fn export_over(&self) -> Option<&Path> {
        self.opens
            .export_over
            .as_ref()
            .map(|(_, path)| path.as_path())
    }

    /// The answer to the question about overwriting the source of a
    /// flattened drawing: go on with the export, or leave it.
    pub(crate) fn answer_export_over(&mut self, go_on: bool) {
        let Some((uid, path)) = self.opens.export_over.take() else {
            return;
        };
        // The drawing may have been closed behind the question.
        let index = self.docs.iter().position(|d| d.uid == uid);
        match index.filter(|_| go_on) {
            Some(index) => {
                self.begin_export_of(index, &path);
                // The file now holds what the drawing shows.
                self.docs[index].flattened_on_open = 0;
            }
            None => self.tell(key!("Export cancelled.").to_owned()),
        }
    }

    pub(crate) fn answer_read_only_open(&mut self, open: bool) {
        let Some(path) = self.opens.read_only.pop_front() else {
            return;
        };
        if !open {
            self.locate.retain(|(p, _)| p != &path);
            self.tell(key!("Open cancelled.").to_owned());
        } else if crate::lcblock_doc::is_lcblock(&path) {
            self.open_lcblock_with_access(&path, Access::ReadOnly(path.clone()));
        } else {
            self.begin_open_with_mode(&path, OpenMode::ReadOnly);
        }
    }

    pub(crate) fn report_open_error(&mut self, path: &Path, error: &dyn std::fmt::Display) {
        self.locate.retain(|(p, _)| p != path);
        self.tell(Wording::new(
            key!("Could not open %{name}: %{error}"),
            &[
                ("name", &path.display().to_string()),
                ("error", &error.to_string()),
            ],
        ));
    }

    pub(crate) fn finish_open(&mut self, path: &Path, result: Result<(Loaded, Access), FileError>) {
        self.forget_open(path);
        let (mut loaded, access) = match result {
            Ok(success) => success,
            Err(error) => {
                self.report_open_error(path, &error);
                return;
            }
        };
        // Opened by some other route while it was being read: use that tab.
        if let Some(i) = self
            .docs
            .iter()
            .position(|d| d.source_path().is_some_and(|p| same_file(p, path)))
        {
            self.active = i;
            self.commit_recent(path);
            return;
        }
        self.abort_command();
        self.refresh_loaded(&mut loaded.document, path);
        let title = display_name(path);
        let read_only = access.is_read_only();
        for warning in &loaded.warnings {
            self.cmdline.say(warning.clone());
        }
        for note in unit_notes(&loaded) {
            self.cmdline.say(Wording::plain(note));
        }
        // Keep an editable DXF attached only when import lost nothing: no
        // warnings, and no heights flattened (Save would write them away).
        let keep_dxf_path = loaded.warnings.is_empty()
            && loaded.flattened == 0
            && loricad_files::format_for(path).is_some_and(|format| format.extensions() == ["dxf"]);
        if loaded.imported && !keep_dxf_path {
            // An incomplete import or a format we only read needs its own file.
            let objects = loaded.document.len();
            let flattened = loaded.flattened;
            let session = Session::recovered(loaded.document);
            let doc = self.install_document(title, session);
            doc.file_access = Some(access);
            doc.flattened_on_open = flattened;
            doc.show_as_saved();
            self.commit_recent(path);
            let text = if loaded.warnings.is_empty() {
                key!("Imported %{file}: %{objects}")
            } else {
                key!("Imported %{file}: %{objects} (see the command line for what was left out)")
            };
            let file = path.file_name().map_or_else(
                || path.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            let said = Wording::new(text, &[("file", &file)]);
            self.tell(said.part("objects", crate::text::objects(objects)));
            if read_only {
                self.report_read_only(&file);
            }
            return;
        }
        let session = Session::with_document(loaded.document);
        let doc = self.install_document(title.clone(), session);
        doc.path = Some(path.to_owned());
        doc.file_access = Some(access);
        doc.show_as_saved();
        self.commit_recent(path);
        if read_only {
            self.report_read_only(&title);
        } else {
            self.set_message(Wording::new(key!("Opened %{name}"), &[("name", &title)]));
        }
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{Document, InsertUnits, Units};

    use super::*;

    fn loaded(code: i64, measurement_corrected: bool) -> Loaded {
        let mut document = Document::default();
        document.set_units(Units {
            insert: InsertUnits::from_code(code).unwrap(),
            ..Units::default()
        });
        Loaded {
            document,
            warnings: Vec::new(),
            imported: true,
            measurement_corrected,
            flattened: 0,
        }
    }

    #[test]
    fn an_opened_drawing_is_told_about_its_unit_only_when_needed() {
        assert!(unit_notes(&loaded(4, false)).is_empty());
        let mm = unit_notes(&loaded(4, true));
        assert!(mm.len() == 1 && mm[0].contains("metric unit"), "{mm:?}");
        let inches = unit_notes(&loaded(1, true));
        assert!(inches[0].contains("imperial unit"), "{inches:?}");
        let unitless = unit_notes(&loaded(0, false));
        assert!(unitless.len() == 1 && unitless[0].contains("status bar"));
        assert_eq!(unit_notes(&loaded(0, true)).len(), 2);
    }
}
