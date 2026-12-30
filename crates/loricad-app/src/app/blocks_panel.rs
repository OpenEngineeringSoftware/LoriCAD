//! The Blocks palette in its dock tab, and carrying out what it asks.

use std::sync::Arc;

use eframe::egui;

use super::panels::PanelViewer;
use crate::blocks_palette::recent::RecentBlock;
use crate::blocks_palette::{library_layer, place, LiveOptions, Request};
use crate::content_manager::Env;
use crate::defaults::EditorDefaults;
use crate::state::AppState;

impl PanelViewer<'_> {
    pub(super) fn blocks(&mut self, ui: &mut egui::Ui) {
        let defaults = Arc::clone(self.state.defaults());
        let doc = &self.state.docs[self.state.active];
        let env = Env {
            library: &defaults.library,
            document: doc.session.document(),
            revision: doc.session.revision(),
        };
        let dialogs = &mut self.state.command_dialogs;
        let thumbs = dialogs.content.thumbnails();
        let kept = &mut self.state.settings.blocks_palette;
        let recents = defaults.recent_blocks.get();
        let requests = dialogs
            .blocks
            .show(ui, self.theme, &env, thumbs, kept, &recents);
        for request in requests {
            self.state.palette_request(request);
        }
    }
}

impl PanelViewer<'_> {
    /// The Properties panel's pop-up of blocks to replace the selected
    /// references with, drawn over the panel once its rows are.
    pub(super) fn block_pick(&mut self, ctx: &egui::Context) {
        if !crate::block_pick::is_open(ctx) {
            return;
        }
        let defaults = Arc::clone(self.state.defaults());
        let doc = &self.state.docs[self.state.active];
        let env = Env {
            library: &defaults.library,
            document: doc.session.document(),
            revision: doc.session.revision(),
        };
        let editing = doc.block_edit.as_ref().map(|e| e.block);
        let thumbs = self.state.command_dialogs.content.thumbnails();
        // Pictures of a changed block go, and a few new ones are made a frame.
        thumbs.keep_current(&env);
        let picked = crate::block_pick::show(ctx, self.theme, &env, thumbs, editing);
        if let Some((block, kind)) = picked {
            let edit = crate::properties_ui::Edit::Block { block, kind };
            self.state.apply_property_edit(edit);
        }
    }
}

impl PanelViewer<'_> {
    /// The assistant's tab (here to keep `panels.rs` within the size rule).
    pub(super) fn assistant(&mut self, ui: &mut egui::Ui) {
        crate::assistant::show_panel(
            ui,
            self.theme,
            &mut self.automation.assistant,
            &self.automation.core,
            self.state,
        );
    }
}

impl AppState {
    /// Carries out what the Blocks palette asked for.
    pub(crate) fn palette_request(&mut self, request: Request) {
        match request {
            Request::Insert(name) => {
                let options = self.settings.blocks_palette.insert;
                let live = self.command_dialogs.blocks.live(options);
                self.insert_from_palette(name, live);
            }
            Request::Rename(id, name) => {
                let before = self.session().revision();
                let result = self.rename_block(id, &name);
                let after = self.session().revision();
                if let Ok(Some(old)) = &result {
                    let thumbs = self.command_dialogs.content.thumbnails();
                    thumbs.drawing_block_renamed(old, name.trim(), (before, after));
                }
                self.command_dialogs.blocks.renamed(result);
            }
            Request::Edit(id) => self.open_block_editor(id),
            Request::InsertLibrary(id) => {
                let options = self.settings.blocks_palette.insert;
                let live = self.command_dialogs.blocks.live(options);
                self.start_command("INSERT", move |ed| {
                    crate::blocks_palette::place_from_library(ed, id, live)
                });
            }
            Request::InsertFile => {
                self.ask_file(Self::insert_block_file);
            }
            Request::Favourite(id, on) => {
                let library = &self.defaults().library;
                if let Err(why) = library.with(|lib| lib.set_favourite(id, on)) {
                    self.command_dialogs.blocks.say(why.to_string());
                }
            }
            Request::ShowInManager(id) => {
                let library = &self.defaults().library;
                let folder = library.with(|lib| lib.block(id).map(|b| b.folder));
                let folder = folder.ok().flatten().unwrap_or_default();
                self.command_dialogs.content.show_library_block(id, folder);
            }
            Request::ContentManager => {
                let place = crate::content_manager::Place::default();
                self.command_dialogs.content.open_on(place);
            }
            Request::Export(which) => {
                self.ask_file(move |state, pass| {
                    if let Some(said) = state.export_block(which, pass) {
                        state.command_dialogs.blocks.say(said);
                    }
                });
            }
            Request::AddToLibrary(name) => {
                let defaults = Arc::clone(self.defaults());
                let doc = &self.docs[self.active];
                let env = Env {
                    library: &defaults.library,
                    document: doc.session.document(),
                    revision: doc.session.revision(),
                };
                self.command_dialogs.content.add_drawing_block(&name, &env);
            }
        }
    }

    /// Asks for a drawing or block file and places what it holds with the
    /// palette's options.
    fn insert_block_file(&mut self, pass: crate::picker::Cleared) {
        let directory = self.folder_for_dialogs(self.docs[self.active].path.as_deref());
        let title = rust_i18n::t!("Insert a block from a file");
        let filter = crate::blocks_palette::file_filter();
        let picker = self.picker.with(pass);
        let Some(path) = picker.open_file(&title, directory.as_deref(), filter) else {
            return;
        };
        let options = self.settings.blocks_palette.insert;
        let live = self.command_dialogs.blocks.live(options);
        self.start_command("INSERT", move |ed| {
            crate::blocks_palette::insert_from_file(ed, &path, live)
        });
    }

    /// Places the drawing's block `name` with the palette's options, read
    /// as they change. Any command running is ended first, as a ribbon
    /// button does.
    pub(crate) fn insert_from_palette(&mut self, name: String, options: LiveOptions) {
        self.start_command("INSERT", move |ed| {
            let lookup = name.clone();
            match ed.read(move |doc| doc.block_named(&lookup).cloned())? {
                Some(block) => {
                    let recent = RecentBlock::Drawing(block.name.clone());
                    let folder_layer = library_layer::of_name(&ed.defaults().library, &block.name);
                    place::place(ed, block, options, recent, folder_layer)
                }
                None => {
                    ed.say(loricad_commands::Wording::new(
                        loricad_ui::key!("Block \"%{name}\" not found."),
                        &[("name", &name)],
                    ));
                    Ok(())
                }
            }
        });
    }
}
