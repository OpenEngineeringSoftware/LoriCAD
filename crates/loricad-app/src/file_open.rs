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

impl AppState {
    pub(crate) fn begin_open(&mut self, path: &Path) -> Option<u64> {
        self.begin_open_with_mode(path, OpenMode::Ask)
    }

    pub(crate) fn begin_unattended_open(&mut self, path: &Path) -> Option<u64> {
        self.begin_open_with_mode(path, OpenMode::Unattended)
    }

    fn begin_open_with_mode(&mut self, path: &Path, mode: OpenMode) -> Option<u64> {
        if self
            .opening
            .iter()
            .chain(&self.read_only_opens)
            .any(|p| same_file(p, path))
        {
            return None;
        }
        self.opening.push(path.to_owned());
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
        self.opening.retain(|p| p != path);
        self.io.open_progress.remove(path);
    }

    pub(crate) fn queue_read_only(&mut self, path: PathBuf) {
        if !self.read_only_opens.iter().any(|p| same_file(p, &path)) {
            self.read_only_opens.push_back(path);
        }
    }

    pub(crate) fn read_only_open(&self) -> Option<&Path> {
        self.read_only_opens.front().map(PathBuf::as_path)
    }

    /// Who the lock file says holds the drawing in the read-only question.
    pub(crate) fn read_only_holder(&mut self) -> Option<String> {
        let path = self.read_only_opens.front()?;
        if self.read_only_holder.as_ref().map(|(p, _)| p) != Some(path) {
            let who = crate::sidecar::holder_of(path)
                .map(|h| h.describe())
                .filter(|who| !who.is_empty());
            self.read_only_holder = Some((path.clone(), who));
        }
        self.read_only_holder
            .as_ref()
            .and_then(|(_, who)| who.clone())
    }

    pub(crate) fn answer_read_only_open(&mut self, open: bool) {
        let Some(path) = self.read_only_opens.pop_front() else {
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
        if loaded.imported {
            // An exchange format (DXF, DWG): it opens as a new drawing that
            // has no file of its own yet, so it counts as unsaved.
            let objects = loaded.document.len();
            let session = Session::recovered(loaded.document);
            let doc = self.install_document(title, session);
            doc.file_access = Some(access);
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
