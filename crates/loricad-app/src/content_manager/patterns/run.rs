//! What clicks on patterns ask for, and carrying it out on the library.

use loricad_content::blocks_payload::folder;
use loricad_content::library::{Library, LibraryError};

use super::super::{Env, Place, Request, Window};
use super::{Chosen, PatternEditing, PatternPlace};
use crate::content_library::now;
use rust_i18n::t;

#[derive(Clone, Debug)]
pub enum PatternAction {
    Choose(Option<Chosen>),
    /// Start HATCH with the pattern of this name.
    Hatch(String),
    /// Start HATCH with the drawing's pattern of this name, its own lines.
    HatchDrawing(String),
    /// Add the drawing's pattern of this name to My patterns; with what to
    /// do when the name is taken, once the user has said.
    AddFromDrawing(String, Option<super::super::import::ImportTaken>),
    /// Leave out the first pattern waiting to be added.
    DropWaiting,
    Edit(Option<PatternEditing>),
    Rename(i64, String),
    Describe(i64, String),
    SetMetric(i64, bool),
    /// Make a pattern, built-in or not, a favourite or not, by name.
    Favourite(String, bool),
    Move(i64, String),
    Delete(i64),
    Restore(i64),
    EmptyTrash,
    NewFolder(String),
    RenameFolder(String, String),
    DeleteFolder(String),
    /// Ask for a `.pat` file to import.
    PickFile,
    RunImport,
    CancelImport,
}

impl Window {
    /// Carries out a pattern action; returns what the app has to do.
    pub(in crate::content_manager) fn pattern_action(
        &mut self,
        action: PatternAction,
        env: &Env,
    ) -> Option<Request> {
        let state = &mut self.patterns;
        match action {
            PatternAction::Choose(chosen) => {
                if state.chosen != chosen {
                    if matches!(state.editing, Some(PatternEditing::Rename { .. })) {
                        state.editing = None;
                    }
                    state.description = None;
                }
                state.chosen = chosen;
            }
            PatternAction::Hatch(name) => return Some(Request::Hatch(name)),
            PatternAction::HatchDrawing(name) => {
                return super::drawing::used_pattern(env.document, &name)
                    .map(Request::HatchDrawing);
            }
            PatternAction::AddFromDrawing(name, None) => self.add_drawing_patterns(&[name], env),
            PatternAction::AddFromDrawing(name, Some(how)) => self.answer_waiting(env, &name, how),
            PatternAction::DropWaiting => {
                if !state.waiting.is_empty() {
                    state.waiting.remove(0);
                }
            }
            PatternAction::Edit(editing) => state.editing = editing,
            PatternAction::PickFile => return Some(Request::PickPatternFile),
            PatternAction::RunImport => self.run_pattern_import(env),
            PatternAction::CancelImport => state.import = None,
            other => {
                let result = env.library.with(|lib| self.change_patterns(lib, other));
                self.status = match result {
                    Ok(Ok(said)) => said,
                    Ok(Err(error)) | Err(error) => crate::content_library::error_text(&error),
                };
            }
        }
        None
    }

    fn change_patterns(
        &mut self,
        lib: &mut Library,
        action: PatternAction,
    ) -> Result<String, LibraryError> {
        let state = &mut self.patterns;
        Ok(match action {
            PatternAction::Rename(id, name) => {
                lib.rename_pattern(id, &name)?;
                state.editing = None;
                t!("Renamed to \"%{name}\".", name = name.trim()).into_owned()
            }
            PatternAction::Describe(id, text) => {
                lib.set_pattern_description(id, &text)?;
                state.description = None;
                t!("Description saved.").into_owned()
            }
            PatternAction::SetMetric(id, metric) => {
                lib.set_pattern_metric(id, metric)?;
                String::new()
            }
            PatternAction::Favourite(name, on) => {
                lib.set_pattern_favourite(&name, on)?;
                String::new()
            }
            PatternAction::Move(id, to) => {
                lib.move_pattern(id, &to)?;
                if to.is_empty() {
                    t!("Moved to My patterns.").into_owned()
                } else {
                    t!("Moved to %{folder}.", folder = to).into_owned()
                }
            }
            PatternAction::Delete(id) => {
                let name = lib.pattern(id).map(|p| p.name().to_owned());
                lib.delete_pattern(id, now())?;
                state.chosen = None;
                t!(
                    "\"%{name}\" moved to the Trash.",
                    name = name.unwrap_or_default()
                )
                .into_owned()
            }
            PatternAction::Restore(id) => {
                let name = lib.restore_pattern(id)?;
                state.chosen = Some(Chosen::Library(id));
                t!("\"%{name}\" restored.", name = name).into_owned()
            }
            PatternAction::EmptyTrash => {
                let n = lib.empty_pattern_trash()?;
                state.chosen = None;
                t!("%{count} removed for good.", count = n).into_owned()
            }
            PatternAction::NewFolder(path) => {
                lib.create_pattern_folder(&path)?;
                state.editing = None;
                t!("Folder %{path} made.", path = path).into_owned()
            }
            PatternAction::RenameFolder(from, to) => {
                lib.rename_pattern_folder(&from, &to)?;
                state.editing = None;
                if let Place::Patterns(PatternPlace::Mine(here)) = &self.place {
                    if let Some(moved) = folder::reroot(here, &from, &to) {
                        self.place = Place::Patterns(PatternPlace::Mine(moved));
                    }
                }
                t!("Folder renamed to %{path}.", path = to).into_owned()
            }
            PatternAction::DeleteFolder(path) => {
                lib.delete_pattern_folder(&path, now())?;
                if let Place::Patterns(PatternPlace::Mine(here)) = &self.place {
                    if folder::is_within(here, &path) {
                        let up = folder::parent(&path).to_owned();
                        self.place = Place::Patterns(PatternPlace::Mine(up));
                    }
                }
                state.chosen = None;
                t!("Folder %{path} moved to the Trash.", path = path).into_owned()
            }
            _ => String::new(),
        })
    }
}
