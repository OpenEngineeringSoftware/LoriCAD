//! The Content Manager window: the user's block library beside the drawing. Tabs for blocks,
//! hatch patterns and linetypes (`tabs.rs`); a tree on the left with the chosen tab's places
//! (for blocks: My blocks and its folders, This drawing, Favourites, Recent, Trash), the blocks
//! of the chosen place as thumbnails or a list, and the chosen block's details below. It is
//! modeless: it stays open while the user draws. The state of the library is
//! `loricad_content::library`; this module only shows it and turns clicks into actions on it.
//!
//! Each frame the window takes a [`snapshot::Snapshot`] of what it shows, draws
//! from that, and collects [`actions::Action`]s, which are carried out after
//! drawing, so no drawing code changes the library halfway through a frame.

use eframe::egui;
use loricad_content::blocks_payload::BlockUuid;
use loricad_core::{BlockId, Document};
use loricad_ui::Theme;

use crate::content_library::LibraryHandle;

mod actions;
mod block_menu;
pub(crate) mod chrome;
mod contents;
mod details;
mod drawing;
mod filter;
mod import;
mod import_folder;
mod import_window;
mod linetype_drawing;
mod linetypes;
mod list;
mod name_edit;
pub(crate) mod patterns;
pub(crate) mod shelf;
mod snapshot;
mod tabs;
pub(crate) mod thumbnails;
mod toolbar;
mod tree;
mod unit_menu;

use actions::Action;
pub use linetypes::{Linetypes, Loaded};
use rust_i18n::t;
use shelf::ShelfKind;
use snapshot::Snapshot;

/// What the window is showing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// My blocks, in this folder (`""` for the top).
    Mine(String),
    Drawing,
    Favourites,
    Recent,
    Trash,
    /// A place of the hatch patterns' part of the tree.
    Patterns(patterns::PatternPlace),
    /// A place of the linetypes' part of the tree.
    Linetypes(shelf::ShelfPlace),
}

impl Default for Place {
    fn default() -> Self {
        Place::Mine(String::new())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Grid,
    List,
}

/// What is chosen in the contents pane.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Selected {
    #[default]
    Nothing,
    Block(BlockUuid),
    /// A block of the open drawing, by name.
    Drawing(String),
    Trashed(u64),
}

/// A name being typed: a new folder's, or a folder's, a library block's or
/// a block of the open drawing's new name.
#[derive(Clone, Debug)]
pub enum Editing {
    NewFolder { parent: String, text: String },
    RenameFolder { path: String, text: String },
    RenameBlock { id: BlockUuid, text: String },
    RenameDrawingBlock { id: BlockId, text: String },
}

/// What the window asks of the app, which owns the commands.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Start LIBINSERT on this block.
    Insert(BlockUuid),
    /// Start INSERT on this block of the open drawing, by name.
    InsertDrawingBlock(String),
    /// Start LIBADD (on the selected objects, if any).
    AddObjects,
    /// Ask for a drawing file (or a folder, each file a block) to import.
    PickImport { folder: bool },
    /// Rename a block of the open drawing (one undo step); the answer comes
    /// back through [`Window::drawing_block_renamed`].
    RenameDrawingBlock(BlockId, String),
    /// Put a block of the open drawing in another unit (one undo step); the
    /// answer comes back through [`Window::drawing_block_changed`].
    SetDrawingBlockUnit(BlockId, loricad_core::InsertUnits),
    /// Ask where to write this block and write it, as WBLOCK does.
    Export(crate::block_export::Exported),
    /// Start HATCH with the pattern of this name.
    Hatch(String),
    /// Start HATCH with this pattern of the open drawing, its own lines
    /// rather than those of the built-in or library pattern of its name.
    HatchDrawing(loricad_core::hatch::PatternDef),
    /// Ask for a `.pat` file and offer its patterns for import.
    PickPatternFile,
    /// Load the linetype of this name into the drawing; the flag says the
    /// user agreed to replace one of the same name. The answer comes back
    /// through [`Window::linetype_loaded`].
    LoadLinetype(String, bool),
    /// Ask for a `.lin` file and offer its linetypes for import.
    PickLinetypeFile,
}

/// What the window reads of the app.
pub struct Env<'a> {
    pub library: &'a LibraryHandle,
    pub document: &'a Document,
    /// Changes whenever the drawing does, so pictures of its blocks are redrawn.
    pub revision: u64,
}

#[derive(Default)]
pub struct Window {
    pub open: bool,
    place: Place,
    back: Vec<Place>,
    forward: Vec<Place>,
    search: String,
    view: View,
    selected: Selected,
    editing: Option<Editing>,
    status: String,
    /// A block of the drawing whose name the library already has, waiting
    /// for the user to say what to do.
    taken: Option<String>,
    thumbs: thumbnails::Thumbnails,
    details: details::Buffers,
    filter: filter::Filter,
    import: Option<import::ImportDraft>,
    /// The list of units of a drawing block's details is open.
    unit_menu: bool,
    patterns: patterns::PatternState,
    linetypes: shelf::ShelfState<loricad_core::linetype::LinetypeDef>,
    /// The place last shown in each tab.
    visited: tabs::Visited,
}

impl Window {
    /// Puts a line in the status bar.
    pub fn say(&mut self, text: String) {
        self.status = text;
        self.open = true;
    }

    /// Takes the app's answer to [`Request::RenameDrawingBlock`]: the old
    /// name (`None` when it was unchanged) and the drawing's revisions before
    /// and after. The name bar closes and the block stays chosen under its
    /// new name, with its picture; or the bar stays open with the reason in
    /// the status line.
    pub fn drawing_block_renamed(
        &mut self,
        result: Result<Option<String>, String>,
        name: &str,
        revisions: (u64, u64),
    ) {
        let name = name.trim();
        match result {
            Ok(renamed) => {
                self.editing = None;
                self.selected = Selected::Drawing(name.to_owned());
                if let Some(old) = renamed {
                    self.thumbs.drawing_block_renamed(&old, name, revisions);
                    self.status = t!(
                        "Block \"%{old}\" renamed to \"%{name}\".",
                        old = old,
                        name = name
                    )
                    .into_owned();
                }
            }
            Err(why) => self.status = why,
        }
    }

    /// Opens the window on This drawing with block `id` being renamed, as
    /// its pencil does.
    #[cfg(test)]
    pub(crate) fn start_drawing_rename(&mut self, id: BlockId, name: &str) {
        self.open_on(Place::Drawing);
        self.selected = Selected::Drawing(name.to_owned());
        self.editing = Some(Editing::RenameDrawingBlock {
            id,
            text: name.to_owned(),
        });
    }

    /// Whether the window has the keys: a name is being typed (a block's or
    /// a folder's), or the list of units is open.
    pub fn typing_a_name(&self) -> bool {
        let editing = self.patterns.editing.is_some() || self.linetypes.editing.is_some();
        self.open && (self.editing.is_some() || self.unit_menu || editing)
    }

    /// Takes the app's answer to [`Request::SetDrawingBlockUnit`]: what to
    /// say (`None` when nothing changed) and the drawing's revisions before
    /// and after. No picture shows a unit, so the pictures are kept.
    pub fn drawing_block_changed(
        &mut self,
        result: Result<Option<String>, String>,
        revisions: (u64, u64),
    ) {
        match result {
            Ok(Some(said)) => {
                self.thumbs.drawing_unchanged(revisions);
                self.status = said;
            }
            Ok(None) => {}
            Err(why) => self.status = why,
        }
    }

    /// Opens the window on My blocks with a new folder being named there, as
    /// its New folder button does.
    #[cfg(test)]
    pub(crate) fn start_new_folder(&mut self) {
        self.open_on(Place::Mine(String::new()));
        self.editing = Some(Editing::NewFolder {
            parent: String::new(),
            text: String::new(),
        });
    }

    /// Opens the window on This drawing with block `name` chosen.
    #[cfg(test)]
    pub(crate) fn show_drawing_block(&mut self, name: &str) {
        self.open_on(Place::Drawing);
        self.selected = Selected::Drawing(name.to_owned());
    }

    /// Whether a block's name field is open.
    #[cfg(test)]
    pub(crate) fn renaming(&self) -> bool {
        matches!(
            self.editing,
            Some(Editing::RenameBlock { .. } | Editing::RenameDrawingBlock { .. })
        )
    }

    /// The pictures of blocks, which the Blocks palette shares.
    pub fn thumbnails(&mut self) -> &mut thumbnails::Thumbnails {
        &mut self.thumbs
    }

    /// Adds block `name` of the drawing to the library, as This drawing's
    /// right-click menu does: the window opens on My blocks, where the
    /// block lands, to say how it went, or to ask what to do when the
    /// library has the name already.
    pub fn add_drawing_block(&mut self, name: &str, env: &Env) {
        self.open_on(Place::Mine(String::new()));
        let action = Action::AddFromDrawing(name.to_owned(), actions::Taken::Cancel);
        self.apply(vec![action], env);
    }

    /// Opens the window on library block `id`, in its `folder`, chosen.
    pub fn show_library_block(&mut self, id: BlockUuid, folder: String) {
        self.open_on(Place::Mine(folder));
        self.selected = Selected::Block(id);
    }

    /// Opens the window on `place`.
    pub fn open_on(&mut self, place: Place) {
        self.open = true;
        self.go(place);
    }

    fn go(&mut self, place: Place) {
        if self.place != place {
            let from = std::mem::replace(&mut self.place, place);
            self.back.push(from);
            self.forward.clear();
        }
        self.selected = Selected::Nothing;
        self.editing = None;
        self.patterns.chosen = None;
        self.patterns.editing = None;
        self.linetypes.chosen = None;
        self.linetypes.editing = None;
        self.linetypes.offer = None;
    }

    /// Draws the window if it is open and says what the user asked the app to do.
    pub fn show(&mut self, ctx: &egui::Context, theme: &Theme, env: &Env) -> Vec<Request> {
        if !self.open {
            return Vec::new();
        }
        let snapshot = Snapshot::take(self, env);
        self.visited.note(&self.place);
        self.unit_menu = false;
        self.thumbs.keep_current(env);
        let mut actions = Vec::new();
        let mut open = true;
        let c = &theme.colors;
        let frame = egui::Frame::new()
            .fill(c.panel_bg)
            .stroke(egui::Stroke::new(1.0_f32, c.border))
            .corner_radius(egui::CornerRadius::same(theme.radius + 3))
            .shadow(ctx.global_style().visuals.window_shadow);
        egui::Window::new(t!("Content Manager"))
            .id(egui::Id::unique("content_manager_window"))
            .open(&mut open)
            .frame(frame)
            .default_size([840.0, 560.0])
            .min_size([560.0, 340.0])
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| self.ui(ui, theme, env, &snapshot, &mut actions));
        self.open = open;
        let asked = self.show_block_import(ctx, theme, env);
        actions.extend(asked);
        let asked = self.show_pattern_import(ctx, theme, env);
        actions.extend(asked.into_iter().map(Action::Pattern));
        let asked = self.show_shelf_import::<Linetypes>(ctx, theme, env);
        actions.extend(asked.into_iter().map(Action::Linetype));
        self.apply(actions, env)
    }

    fn ui(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        env: &Env,
        snap: &Snapshot,
        actions: &mut Vec<Action>,
    ) {
        let pattern_place = match &self.place {
            Place::Patterns(p) => Some(p.clone()),
            _ => None,
        };
        let shown = pattern_place
            .clone()
            .unwrap_or(patterns::PatternPlace::BuiltIn);
        let patterns = patterns::PatternSnap::take(&shown, &self.patterns, &self.search, env);
        let line_place = Linetypes::unwrap(&self.place).cloned();
        let shown = line_place.clone().unwrap_or(shelf::ShelfPlace::BuiltIn);
        let lines = shelf::take::<Linetypes>(&shown, &self.linetypes, &self.search, env);
        egui::Panel::top("cm_toolbar").show(ui, |ui| {
            self.toolbar(ui, theme, &snap.units, actions);
        });
        egui::Panel::top("cm_tabs").show(ui, |ui| self.tab_row(ui, theme, actions));
        egui::Panel::bottom("cm_status").show(ui, |ui| {
            self.status_bar(ui, snap, &patterns, &lines, actions);
        });
        self.tree_panel(ui, theme, snap, &patterns, &lines, actions);
        egui::Panel::bottom("cm_details")
            .exact_size(self.details_height(snap, pattern_place.is_some() || line_place.is_some()))
            .resizable(false)
            .frame(room(ui, 4))
            .show(ui, |ui| match (&pattern_place, &line_place) {
                (Some(_), _) => self.pattern_details(ui, theme, &patterns, actions),
                (_, Some(_)) => self.shelf_details::<Linetypes>(ui, theme, &lines, actions),
                _ => self.details_pane(ui, theme, env, snap, actions),
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(ui.style()).inner_margin(egui::Margin::symmetric(8, 4)),
            )
            .show(ui, |ui| match (&pattern_place, &line_place) {
                (Some(place), _) => self.pattern_contents(ui, theme, place, &patterns, actions),
                (_, Some(place)) => {
                    self.shelf_contents::<Linetypes>(ui, theme, place, &lines, actions)
                }
                _ => self.contents_pane(ui, theme, env, snap, actions),
            });
    }
}

/// A panel's usual frame with a little room round what is in it.
fn room(ui: &egui::Ui, vertical: i8) -> egui::Frame {
    egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(8, vertical))
}

#[cfg(test)]
mod import_tests;
#[cfg(test)]
mod tests;
