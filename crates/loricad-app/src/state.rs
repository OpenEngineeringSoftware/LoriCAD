//! Application state that commands operate on. No UI code here.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use crate::cmdline::CommandLine;
use crate::defaults::CommandDefaults;
use crate::dock::LayoutRequest;
use crate::image_transparency_cmd::{in_colour as is_in_colour, left_in_colour};
use crate::io::Io;
use crate::object_group::{takes, Group};
use crate::picker::FilePicker;
use crate::properties::{self, Field};
use crate::recent::RecentFiles;
use crate::settings::Settings;
use loricad_canvas::View;
use loricad_commands::Wording;
use loricad_commands::{Action, Runner, Session};
use loricad_core::EntityId;
use loricad_ui::key;

/// One open drawing.
pub struct Doc {
    /// Identifies the drawing for as long as it is open, even as tabs close
    /// and shift (an index would not).
    pub uid: u64,
    /// The name shown on its tab: the file's name, or "Drawing1".
    pub title: String,
    /// The native file it was opened from or last saved to.
    pub path: Option<PathBuf>,
    /// Access to the source file, including an imported drawing's origin.
    pub(crate) file_access: Option<crate::drawing_access::Access>,
    /// Objects of an imported file that were shown from above, their heights
    /// lost (`Loaded::flattened`); zero for any other drawing.
    pub(crate) flattened_on_open: usize,
    pub session: Session,
    pub view: View,
    pub dynamic_input: crate::dynamic_input::DynamicInputState,
    /// Selected objects. Ids that an edit, undo or redo removes from the
    /// drawing drop out of it; the rest stay selected.
    pub selection: BTreeSet<EntityId>,
    /// Where the history stood when its recovery copy was last written.
    pub autosaved: Option<u64>,
    /// The in-place text editor, while the running command waits on it.
    pub mtext_editor: Option<crate::mtext_editor::MTextEditor>,
    /// The block being edited in the Block Editor, with the drawing set
    /// aside meanwhile (see `block_editor.rs`).
    pub block_edit: Option<Box<crate::block_editor::BlockEdit>>,
    /// Set when the tab is an `.lcblock` file: the Block Editor is all there is
    /// (see `lcblock_doc.rs`).
    pub lcblock: Option<Box<crate::lcblock_doc::Link>>,
    /// Stands in for "no drawing open" so there is always something for the
    /// rest of the app to point at. It has no tab and is never saved.
    pub placeholder: bool,
    /// Where a recovered drawing came from. It is not the drawing's file
    /// (`path` is none, so Save asks where): only where Save As starts, until
    /// the drawing is saved.
    pub recovery_origin: Option<PathBuf>,
    /// What a ZOOM command started in this drawing asked for.
    pub zoom_to: crate::zoom_cmd::ZoomSlot,
}

impl Doc {
    pub fn new(uid: u64, title: String, session: Session) -> Self {
        Self {
            uid,
            title,
            path: None,
            file_access: None,
            flattened_on_open: 0,
            session,
            view: View::default(),
            dynamic_input: Default::default(),
            selection: BTreeSet::new(),
            autosaved: None,
            mtext_editor: None,
            block_edit: None,
            lcblock: None,
            placeholder: false,
            recovery_origin: None,
            zoom_to: Default::default(),
        }
    }

    /// Whether it has changes that are not in its file. Unsaved changes in
    /// the Block Editor are not in the drawing yet, so they do not count.
    pub fn is_modified(&self) -> bool {
        // A block file has no drawing of its own: what is unsaved is what
        // the Block Editor holds.
        if self.lcblock.is_some() {
            return self.session.is_modified();
        }
        self.drawing().is_modified()
    }

    /// Forget selected ids that are no longer in the drawing or can no longer
    /// be selected (their layer was hidden, frozen or locked). A viewport
    /// that was given an outline is picked by it from then on.
    pub(crate) fn prune_selection(&mut self) {
        let document = &self.session.document();
        let outlined: Vec<(EntityId, EntityId)> = (self.selection.iter())
            .filter_map(|&id| Some((id, document.viewport(id)?.clip?)))
            .filter(|(_, outline)| document.object(*outline).is_some())
            .collect();
        for (viewport, outline) in outlined {
            self.selection.remove(&viewport);
            self.selection.insert(outline);
        }
        self.selection.retain(|&id| {
            document
                .object(id)
                .is_some_and(|o| document.is_selectable(o))
        });
    }
}

pub struct AppState {
    pub docs: Vec<Doc>,
    /// User settings; commands such as the grid and snap toggles edit them.
    pub settings: Settings,
    pub active: usize,
    /// The Home tab is the one showing (see `home.rs`).
    pub home: bool,
    /// Feedback line for the status bar, in English.
    pub message: String,
    /// Its wording when it has values, to show it translated.
    pub message_wording: Option<loricad_commands::Wording>,
    /// Where the pointer is and what it snaps to (`pointer_state.rs`).
    pub pointer: crate::pointer_state::PointerState,
    /// The dialogs commands open, while they are open: what they hold.
    pub command_dialogs: crate::dialogs::CommandDialogs,
    /// Panel layout change asked for by a command; the app applies it.
    pub layout_request: Option<LayoutRequest>,
    pub cmdline: CommandLine,
    /// The command in progress that asks through the `Editor`, if any.
    pub(crate) runner: Option<Runner>,
    /// What commands remember between uses, shared with every command run.
    pub(crate) defaults: Arc<CommandDefaults>,
    /// Index of the drawing that command works on.
    pub(crate) run_doc: usize,
    pub(crate) next_doc_number: usize,
    pub(crate) next_doc_uid: u64,
    pub recent: RecentFiles,
    /// Files picked to stand in for a missing recent entry, until they open.
    pub(crate) locate: Vec<(std::path::PathBuf, crate::recent::RecentId)>,
    /// Where to ask for a Home-page picture after a drawing opens or saves;
    /// none in tests.
    pub previews: Option<crate::previews::PreviewHandle>,
    /// The textures of the raster pictures in the open drawings.
    pub rasters: crate::raster_cache::RasterCache,
    /// Finds the points of pictures to snap to.
    pub raster_features: crate::raster_features::FeatureFinder,
    /// Where the user's templates are kept.
    pub templates_dir: Option<std::path::PathBuf>,
    pub(crate) picker: Box<dyn FilePicker>,
    /// Unsaved changes at the close (`quit_state.rs`).
    pub quit: crate::quit_state::QuitState,
    /// Autosave and crash recovery for this run (`autosave.rs`).
    pub(crate) autosave: crate::autosave::AutosaveState,
    /// The worker that reads and writes files off the UI thread.
    pub(crate) io: Io,
    /// The external-reference read under way for the running command: its
    /// job and the request it answers.
    pub(crate) xref_job: Option<(u64, loricad_core::XrefLoadRequest)>,
    /// Drawings being written, files being read, and the questions asked
    /// before opening one (`file_open.rs`).
    pub(crate) opens: crate::file_open::FileOpens,
    /// Block Editor requests from commands (see `block_editor.rs`).
    pub(crate) block_requests: crate::block_editor::BlockEditRequests,
    /// `settings.select_groups` as a running command sees it.
    pub(crate) group_selection: crate::selection::GroupSelection,
    /// What automation and the command history keep (`automation/state.rs`).
    pub(crate) automation: crate::automation::AutomationState,
    /// What Copy and Cut last put aside.
    pub(crate) clipboard: crate::clipboard::ClipboardSlot,
    /// The optional frame-time readout over the canvas.
    pub frame_readout: crate::frame_readout::Readout,
}

impl AppState {
    pub fn new() -> Self {
        let mut state = Self {
            docs: Vec::new(),
            settings: Settings::default(),
            active: 0,
            home: false,
            message: String::new(),
            message_wording: None,
            pointer: Default::default(),
            command_dialogs: Default::default(),
            layout_request: None,
            cmdline: CommandLine::default(),
            runner: None,
            defaults: Arc::default(),
            run_doc: 0,
            next_doc_number: 1,
            next_doc_uid: 1,
            recent: RecentFiles::default(),
            locate: Vec::new(),
            previews: None,
            rasters: Default::default(),
            raster_features: Default::default(),
            templates_dir: None,
            picker: crate::files::default_picker(),
            quit: Default::default(),
            autosave: Default::default(),
            io: crate::files::default_io(),
            xref_job: None,
            opens: Default::default(),
            block_requests: Default::default(),
            group_selection: Default::default(),
            automation: Default::default(),
            clipboard: Default::default(),
            frame_readout: Default::default(),
        };
        state.new_document();
        state
    }

    /// Note what changed since the last look, for `events.poll`.
    pub(crate) fn observe_events(&mut self) {
        let running = self.runner.as_ref().map(|r| r.name().to_owned());
        self.automation.events.observe(
            &self.docs,
            self.automation.command_serial,
            running.as_deref(),
        );
    }

    pub fn session(&self) -> &Session {
        &self.docs[self.active].session
    }

    /// Run an undoable edit on the active drawing. An edit made from outside
    /// a running command (a panel, a shortcut) ends that command first, so it
    /// never works on a drawing that changed under it.
    pub fn perform(&mut self, action: impl Action + 'static) {
        self.interrupt_command();
        let doc = &mut self.docs[self.active];
        doc.session.perform(action);
        doc.prune_selection();
    }

    /// Set one property on every selected entity (one undo step). Entities
    /// keep their positions, so the selection survives the edit. `kind`
    /// limits the edit to one kind of entity (the panel's type filter).
    pub fn set_property(&mut self, field: Field, label: &str, new: f64, kind: Option<Group>) {
        self.interrupt_command();
        let host = self.xref_host_dir();
        let mut in_colour = 0;
        let catalogue = &self.automation.plugin_objects;
        let doc = &mut self.docs[self.active];
        let mut changes = Vec::new();
        let picked = doc.selection.iter().copied();
        for id in crate::viewport_frames::as_shown(doc.session.document(), picked) {
            let document = doc.session.document();
            let object = document.object(id);
            let Some(object) = object.filter(|o| takes(kind, catalogue, document, o)) else {
                continue;
            };
            let old = &object.entity;
            // Rows the object does not have, or cannot edit, leave it alone.
            if !properties::can_edit(object, field) {
                continue;
            }
            if field == Field::Transparency
                && new != 0.0
                && is_in_colour(document, old, host.as_deref())
            {
                in_colour += 1;
                continue;
            }
            match properties::with_object_value(document, object, field, new) {
                Some(next) if next != *old => changes.push((id, next)),
                Some(_) => {}
                None if properties::is_level(field) => {
                    self.set_message(key!(
                        "Brightness, contrast and fade must be between 0 and 100."
                    ));
                    return;
                }
                None => {
                    let said = Wording::new(key!("%{label} must be a number above zero"), &[]);
                    self.set_message(said.part("label", Wording::plain(label)));
                    return;
                }
            }
        }
        let left = (in_colour > 0).then(|| left_in_colour(in_colour));
        if changes.is_empty() {
            if let Some(left) = left {
                self.set_message(left);
            }
            return;
        }
        let document = doc.session.document();
        let per = properties::shown_per(document, document.active_layout(), field.unit());
        let value = properties::format(document.units(), field.unit(), new / per);
        self.modify_rescaling(&format!("Change {label}"), changes);
        let said = Wording::new(key!("%{label} set to %{value}"), &[("value", &value)]);
        let said = said.part("label", Wording::plain(label));
        self.set_message(left.unwrap_or(said));
    }

    pub fn undo(&mut self) -> Option<String> {
        // An edit still waiting for a plugin goes with its command: that is
        // the undo, not the step before it too.
        if self.command_running() && self.docs[self.active].session.awaits_review() {
            let step = self.docs[self.active].session.history().undo_name();
            self.interrupt_command();
            return step;
        }
        self.interrupt_command();
        let doc = &mut self.docs[self.active];
        let step = doc.session.undo();
        doc.prune_selection();
        step.map(|s| s.name)
    }

    pub fn redo(&mut self) -> Option<String> {
        self.interrupt_command();
        let doc = &mut self.docs[self.active];
        let step = doc.session.redo();
        doc.prune_selection();
        step.map(|s| s.name)
    }

    /// Whether Esc has something to back out of: a running command, file work
    /// that is taking long, or a selection.
    pub fn can_cancel(&self) -> bool {
        self.command_running()
            || self.cmdline.sysvar.is_some()
            || self.file_work_stalled()
            || self.docs[self.active].view.has_warm_grips()
            || self.has_selection_or_pick()
    }

    /// Esc: cancel the running command, else a half-typed variable prompt, else
    /// give up on slow file work, else
    /// clear the selection.
    pub fn cancel(&mut self) {
        if self.command_running() {
            self.esc_in_command();
        } else if self.end_sysvar_prompt() {
            self.cmdline.say(key!("*Cancel*"));
        } else if self.file_work_stalled() {
            self.cancel_file_work();
        } else if self.clear_warm_grips() {
            // Grips picked with Shift: the first Esc only drops those.
        } else {
            self.clear_selection_and_pick();
        }
    }

    pub fn new_document(&mut self) {
        let title = format!("Drawing{}", self.next_doc_number);
        self.next_doc_number += 1;
        self.abort_command();
        // A new drawing's Model tab plots with the default margins.
        let mut document = loricad_core::Document::default();
        let mut plot = document.model_plot().clone();
        plot.margins_mm = [self.settings.plot_margins_mm; 4];
        document.set_model_plot(plot);
        document.set_zone_sizing(Some(true));
        self.push_document(title, Session::with_document(document));
    }

    /// Open a tab for `session` and make it the active one.
    pub(crate) fn push_document(&mut self, title: String, session: Session) -> &mut Doc {
        let uid = self.next_doc_uid;
        self.next_doc_uid += 1;
        self.docs.retain(|d| !d.placeholder);
        self.home = false;
        self.docs.push(Doc::new(uid, title, session));
        self.active = self.docs.len() - 1;
        &mut self.docs[self.active]
    }
}

/// Helpers for tests that need a drawing with something in it.
#[cfg(test)]
mod test_support {
    use loricad_commands::AddEntity;
    use loricad_core::Entity;

    use super::AppState;

    impl AppState {
        /// Add a finished entity to the active drawing (undoable).
        pub fn add_entity(&mut self, entity: Entity) {
            self.message = format!("Added {}", entity.kind().display_name());
            self.perform(AddEntity::new(entity));
        }
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{Entity, Point};

    use super::*;

    #[test]
    fn starts_with_one_document() {
        let state = AppState::new();
        assert_eq!(state.docs.len(), 1);
        assert_eq!(state.docs[0].title, "Drawing1");
    }

    #[test]
    fn new_documents_get_increasing_numbers_and_become_active() {
        let mut state = AppState::new();
        state.new_document();
        assert_eq!(state.docs[1].title, "Drawing2");
        assert_eq!(state.active, 1);
    }

    #[test]
    fn closing_the_last_document_leaves_the_home_page() {
        let mut state = AppState::new();
        state.close_document(0);
        assert!(!state.has_drawings());
        assert!(state.home);
        assert_eq!(
            state.docs.len(),
            1,
            "a placeholder keeps the app pointing somewhere"
        );
    }

    #[test]
    fn closing_keeps_active_in_range() {
        let mut state = AppState::new();
        state.new_document();
        state.new_document();
        state.close_document(2);
        assert_eq!(state.active, 1);
        assert_eq!(state.docs.len(), 2);
    }

    #[test]
    fn click_select_is_sticky_and_shift_removes() {
        let mut state = AppState::new();
        let (a, b) = (EntityId(2), EntityId(5));
        state.click_select(Some(a), false);
        state.click_select(Some(b), false);
        assert_eq!(
            state.selection().iter().copied().collect::<Vec<_>>(),
            [a, b]
        );
        // Clicking a selected entity again keeps it; a shift-click on empty
        // space changes nothing.
        state.click_select(Some(a), false);
        state.click_select(None, true);
        assert_eq!(state.selection().len(), 2);
        state.click_select(Some(a), true);
        assert_eq!(state.selection().iter().copied().collect::<Vec<_>>(), [b]);
        // A plain click on empty space clears it, as Esc does.
        state.click_select(None, false);
        assert!(state.selection().is_empty());
    }

    fn state_with_circles(radii: &[f64]) -> AppState {
        let mut state = AppState::new();
        for &radius in radii {
            state.add_entity(Entity::Circle {
                center: Point::new(0.0, 0.0),
                radius,
            });
        }
        state
    }

    /// Ids of the objects at the given draw-order positions.
    fn ids(state: &AppState, positions: &[usize]) -> Vec<EntityId> {
        let objects = state.session().document().objects();
        positions.iter().map(|&i| objects[i].id).collect()
    }

    fn radii(state: &AppState) -> Vec<f64> {
        state
            .session()
            .document()
            .objects()
            .iter()
            .map(|o| properties::value(&o.entity, Field::Radius))
            .collect()
    }

    #[test]
    fn set_property_edits_all_selected_and_undoes_in_one_step() {
        let mut state = state_with_circles(&[1.0, 2.0, 3.0]);
        let picked = ids(&state, &[0, 2]);
        state.select_ids(picked, false);
        state.set_property(Field::Radius, "Radius", 7.0, None);
        assert_eq!(radii(&state), [7.0, 2.0, 7.0]);
        // The selection survives an edit.
        assert_eq!(state.selection().len(), 2);
        state.undo();
        assert_eq!(radii(&state), [1.0, 2.0, 3.0]);
        state.redo();
        assert_eq!(radii(&state), [7.0, 2.0, 7.0]);
    }

    #[test]
    fn set_property_kind_filter_leaves_other_kinds_alone() {
        let mut state = state_with_circles(&[1.0, 2.0]);
        state.add_entity(Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 0.0),
        });
        state.select_all();
        state.set_property(
            Field::Radius,
            "Radius",
            9.0,
            Some(loricad_core::EntityKind::Circle.into()),
        );
        let objects = state.session().document().objects();
        assert_eq!(properties::value(&objects[0].entity, Field::Radius), 9.0);
        assert_eq!(properties::value(&objects[1].entity, Field::Radius), 9.0);
        assert_eq!(objects[2].entity.kind(), loricad_core::EntityKind::Line);
    }

    #[test]
    fn set_property_rejects_bad_values_and_skips_no_ops() {
        let mut state = state_with_circles(&[1.0]);
        let picked = ids(&state, &[0]);
        state.select_ids(picked, false);
        state.set_property(Field::Radius, "Radius", -2.0, None);
        assert_eq!(radii(&state), [1.0]);
        assert!(state.message.contains("above zero"));
        // Setting the current value adds no undo step.
        state.set_property(Field::Radius, "Radius", 1.0, None);
        state.undo(); // undoes the circle itself
        assert!(state.session().document().is_empty());
    }

    #[test]
    fn select_ids_adds_and_shift_removes() {
        let mut state = AppState::new();
        let id = EntityId;
        state.select_ids([id(1), id(2), id(3)], false);
        state.select_ids([id(2), id(9)], true);
        assert_eq!(
            state.selection().iter().copied().collect::<Vec<_>>(),
            [id(1), id(3)]
        );
    }

    #[test]
    fn selection_survives_undo_and_redo_of_edits_and_drops_erased_objects() {
        let mut state = state_with_circles(&[1.0, 2.0]);
        state.select_all();
        state.set_property(Field::Radius, "Radius", 5.0, None);
        state.undo();
        assert_eq!(
            state.selection().len(),
            2,
            "undoing an edit keeps the selection"
        );
        state.redo();
        assert_eq!(state.selection().len(), 2);

        // Undoing the second circle's creation drops only that one.
        state.undo(); // radius edit
        state.undo(); // second circle
        assert_eq!(state.selection().len(), 1);
        state.redo();
        assert_eq!(state.selection().len(), 1, "redo does not re-select");
    }
}
