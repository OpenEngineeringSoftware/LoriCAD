//! Showing the Content Manager window and starting what it asks for.

use std::sync::Arc;

use eframe::egui;

use super::LoriCADApp;
use crate::content_manager::{Env, Request};
use crate::library_add_cmd::library_add;
use crate::library_insert_cmd::library_insert;

impl LoriCADApp {
    /// Adds the patterns of the selected hatches to My patterns, as the
    /// drawing's right-click menu does: the Content Manager opens there to
    /// say how it went, or to ask about a name that is taken.
    pub(in crate::app) fn add_selected_patterns(&mut self) {
        let names = crate::content_manager::patterns::selected_pattern_names(
            self.state.session().document(),
            self.state.selection(),
        );
        let mut window = std::mem::take(&mut self.state.command_dialogs.content);
        let defaults = Arc::clone(self.state.defaults());
        {
            let session = self.state.session();
            let env = Env {
                library: &defaults.library,
                document: session.document(),
                revision: session.revision(),
            };
            window.open_on(crate::content_manager::Place::Patterns(
                crate::content_manager::patterns::PatternPlace::Mine(String::new()),
            ));
            window.add_drawing_patterns(&names, &env);
        }
        self.state.command_dialogs.content = window;
    }

    /// Whether keys belong to text being typed that a focused field may not
    /// show: the in-place text editor, or a name or the list of units in the
    /// Content Manager (on Escape egui drops the field's focus before the
    /// window sees the key, and Escape must close the field or the list, not
    /// cancel in the drawing).
    pub(in crate::app) fn typing_a_name_or_text(&self) -> bool {
        self.state.mtext_editing()
            || self.state.command_dialogs.content.typing_a_name()
            || self.state.command_dialogs.blocks.renaming()
    }

    /// The Content Manager, while it is open. It is modeless: the drawing
    /// stays usable beside it, and a block it inserts is placed by LIBINSERT
    /// on the command line.
    pub(in crate::app) fn content_manager_window(&mut self, ctx: &egui::Context) {
        if !self.state.command_dialogs.content.open {
            return;
        }
        let mut window = std::mem::take(&mut self.state.command_dialogs.content);
        let defaults = Arc::clone(self.state.defaults());
        let requests = {
            let session = self.state.session();
            let env = Env {
                library: &defaults.library,
                document: session.document(),
                revision: session.revision(),
            };
            window.show(ctx, &self.theme, &env)
        };
        self.state.command_dialogs.content = window;
        for request in requests {
            match request {
                // Placing a block or hatching closes the window, which would
                // hide the drawing the user picks in.
                Request::Insert(id) => {
                    let on_folder_layer = self.state.settings.blocks_palette.insert.library_layer;
                    defaults.library.queue_pick(id, on_folder_layer);
                    self.state.command_dialogs.content.open = false;
                    self.state.start_command("LIBINSERT", library_insert);
                }
                Request::InsertDrawingBlock(name) => {
                    self.state.command_dialogs.content.open = false;
                    self.state.insert_drawing_block(&name);
                }
                Request::AddObjects => self.state.start_command("LIBADD", library_add),
                Request::PickImport { folder: false } => self.state.pick_blocks_to_import(),
                Request::PickImport { folder: true } => {
                    self.state.pick_folder_to_import(Some(ctx.clone()))
                }
                Request::PickPatternFile => self.state.pick_patterns_to_import(),
                Request::PickLinetypeFile => self.state.pick_linetypes_to_import(),
                Request::LoadLinetype(name, replace) => {
                    let answer = self.state.load_library_linetype(&name, replace);
                    self.state.command_dialogs.content.linetype_loaded(answer);
                }
                Request::Run(id) => self.run(id),
                Request::AddLayer(name) => self.state.add_layer_named(&name),
                Request::ShowLayers => {
                    let show = crate::dock::LayoutRequest::Show(crate::dock::PanelTab::Layers);
                    self.state.layout_request = Some(show);
                }
                Request::LoadTextStyle(name, replace) => {
                    let answer = self.state.load_library_text_style(&name, replace);
                    let window = &mut self.state.command_dialogs.content;
                    window.shelf_loaded::<loricad_content::library::TextStyles>(answer);
                }
                Request::LoadDimStyle(name, replace) => {
                    let answer = self.state.load_library_dim_style(&name, replace);
                    let window = &mut self.state.command_dialogs.content;
                    window.shelf_loaded::<loricad_content::library::DimStyles>(answer);
                }
                Request::LoadMLeaderStyle(name, replace) => {
                    let answer = self.state.load_library_mleader_style(&name, replace);
                    let window = &mut self.state.command_dialogs.content;
                    window.shelf_loaded::<loricad_content::library::MLeaderStyles>(answer);
                }
                Request::LoadTableStyle(name, replace) => {
                    let answer = self.state.load_library_table_style(&name, replace);
                    let window = &mut self.state.command_dialogs.content;
                    window.shelf_loaded::<loricad_content::library::TableStyles>(answer);
                }
                Request::Hatch(name) => {
                    let fill = crate::hatch_memory::FillChoice::Named(name.to_uppercase());
                    defaults.hatch.change(|m| {
                        m.set_fill(fill);
                        m.drawing = None;
                    });
                    self.state.command_dialogs.content.open = false;
                    self.state
                        .start_command("Hatch", crate::hatch_cmd::hatch_objects);
                }
                Request::HatchDrawing(def) => {
                    let fill = crate::hatch_memory::FillChoice::Named(def.name.to_uppercase());
                    defaults.hatch.change(|m| {
                        m.set_fill(fill);
                        m.drawing = Some(def);
                    });
                    self.state.command_dialogs.content.open = false;
                    self.state
                        .start_command("Hatch", crate::hatch_cmd::hatch_objects);
                }
                Request::Export(which) => {
                    self.state.ask_file(move |state, pass| {
                        if let Some(said) = state.export_block(which, pass) {
                            state.command_dialogs.content.say(said);
                        }
                    });
                }
                Request::RenameDrawingBlock(id, name) => {
                    let before = self.state.session().revision();
                    let result = self.state.rename_block(id, &name);
                    let after = self.state.session().revision();
                    let window = &mut self.state.command_dialogs.content;
                    window.drawing_block_renamed(result, &name, (before, after));
                }
                Request::SetDrawingBlockUnits(ids, unit) => {
                    let before = self.state.session().revision();
                    let result = self.state.set_block_units(&ids, unit);
                    let after = self.state.session().revision();
                    let window = &mut self.state.command_dialogs.content;
                    window.drawing_units_changed(result, unit, (before, after));
                }
            }
        }
    }
}
