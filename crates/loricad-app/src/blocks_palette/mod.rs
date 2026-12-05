//! The Blocks palette: the blocks the user can insert, as thumbnails, with
//! the insertion options under them. One click on a block starts placing
//! it (see [`place`]). The palette docks and floats like Layers; what it
//! remembers between sessions is [`Remembered`], kept with the settings.
//!
//! Each frame the palette reads the drawing and the library once, draws
//! from that and collects [`Request`]s, which the app carries out after
//! drawing (it owns the commands).

use eframe::egui;
use loricad_content::blocks_payload::BlockUuid;
use loricad_content::library::BlockInfo;
use loricad_core::BlockId;
use loricad_ui::{icons, Theme};
use rust_i18n::t;
use serde::{Deserialize, Serialize};

use crate::content_manager::chrome::{choice, icon_button};
use crate::content_manager::thumbnails::Thumbnails;
use crate::content_manager::Env as LibraryEnv;

pub(crate) mod grid;
mod library_place;
pub mod lists;
mod options_ui;
pub mod place;
pub mod recent;
mod shelf_ui;

pub use library_place::place_from_library;
use lists::Tile;
use recent::RecentBlock;

pub use place::{InsertOptions, LiveOptions};

/// The palette's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tab {
    /// The named blocks of the open drawing.
    #[default]
    Drawing,
    /// The blocks last inserted, from the drawing or the library.
    Recent,
    /// The library's favourites.
    Favourites,
    /// The library, one top folder at a time.
    Library,
}

/// What the palette keeps from one session to the next.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Remembered {
    pub tab: Tab,
    /// Large thumbnails instead of small ones.
    pub large: bool,
    pub insert: InsertOptions,
    /// The Library tab's top folder (`""`: the blocks at the top, My blocks).
    pub shelf: String,
    /// The chip chosen under it: a folder inside it; `None` for All.
    pub chip: Option<String>,
}

/// What the palette asks of the app.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Place this block of the drawing, by name, with the palette's options.
    Insert(String),
    /// Place this library block with the palette's options.
    InsertLibrary(BlockUuid),
    /// Make a library block a favourite, or not.
    Favourite(BlockUuid, bool),
    /// Show a library block in the Content Manager.
    ShowInManager(BlockUuid),
    /// Rename a block of the drawing; the answer comes back through
    /// [`Palette::renamed`].
    Rename(BlockId, String),
    /// Open the Block Editor on it.
    Edit(BlockId),
    /// Add it to the library (the Content Manager takes it from there).
    AddToLibrary(String),
    /// Open the Content Manager.
    ContentManager,
    /// Ask where to write this block and write it, as WBLOCK does.
    Export(crate::block_export::Exported),
}

/// A block's name being typed in place of its label.
#[derive(Clone, Debug)]
struct Renaming {
    id: BlockId,
    text: String,
    /// The field has been given the keys once; it is not given them again.
    focused: bool,
}

/// What the palette holds while the program runs.
#[derive(Default)]
pub struct Palette {
    filter: String,
    renaming: Option<Renaming>,
    /// A line under the thumbnails: why a rename was refused, say.
    status: String,
    /// The insertion options as shown, which a placement under way reads.
    live: LiveOptions,
}

/// What the palette reads of the library each frame.
#[derive(Default)]
pub struct LibraryRead {
    pub blocks: Vec<BlockInfo>,
    pub folders: Vec<String>,
    pub favourites: Vec<BlockInfo>,
}

impl LibraryRead {
    pub fn take(env: &LibraryEnv) -> Result<LibraryRead, String> {
        env.library
            .with(|lib| LibraryRead {
                blocks: lib.blocks(),
                folders: lib.folders(),
                favourites: lib.favourites(),
            })
            .map_err(|e| e.to_string())
    }
}

impl Palette {
    /// The insertion options as they are now, set to `options`, for a
    /// placement to follow.
    pub fn live(&self, options: InsertOptions) -> LiveOptions {
        if let Ok(mut live) = self.live.lock() {
            *live = options;
        }
        std::sync::Arc::clone(&self.live)
    }

    /// Puts a line under the thumbnails.
    pub fn say(&mut self, text: String) {
        self.status = text;
    }

    /// A block's name is being typed: the keys are the palette's.
    pub fn renaming(&self) -> bool {
        self.renaming.is_some()
    }

    /// Takes the app's answer to [`Request::Rename`]: the field closes, or
    /// stays open with the reason under the thumbnails.
    pub fn renamed(&mut self, result: Result<Option<String>, String>) {
        match result {
            Ok(_) => {
                self.renaming = None;
                self.status.clear();
            }
            Err(why) => self.status = why,
        }
    }

    /// Draws the palette into a dock tab.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        env: &LibraryEnv,
        thumbs: &mut Thumbnails,
        kept: &mut Remembered,
        recents: &[RecentBlock],
    ) -> Vec<Request> {
        thumbs.keep_current(env);
        let library = LibraryRead::take(env);
        let mut requests = Vec::new();
        let frame = egui::Frame::new().inner_margin(egui::Margin::symmetric(6, 4));
        egui::Panel::top("blocks_palette_top")
            .frame(frame)
            .show(ui, |ui| self.top(ui, theme, kept, &mut requests));
        egui::Panel::bottom("blocks_palette_options")
            .frame(frame)
            .show(ui, |ui| {
                if !self.status.is_empty() {
                    ui.label(&self.status);
                }
                options_ui::show(ui, &mut kept.insert);
                self.live(kept.insert);
            });
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let tiles = self.tiles(ui, kept, env, &library, recents);
                    let size = grid::Size::of(kept.large);
                    grid::tiles(ui, theme, env, thumbs, &tiles, size, self, &mut requests);
                });
        });
        requests
    }

    /// The tiles of the tab shown, filtered; a line instead when there are none.
    fn tiles(
        &self,
        ui: &mut egui::Ui,
        kept: &mut Remembered,
        env: &LibraryEnv,
        library: &Result<LibraryRead, String>,
        recents: &[RecentBlock],
    ) -> Vec<Tile> {
        let doc = env.document;
        let read = match (kept.tab, library) {
            (Tab::Favourites | Tab::Library, Err(why)) => {
                ui.weak(t!("The library cannot be read: %{why}", why = why));
                return Vec::new();
            }
            (_, Ok(read)) => Some(read),
            (_, Err(_)) => None,
        };
        let empty = LibraryRead::default();
        let read = read.unwrap_or(&empty);
        let (all, none) = match kept.tab {
            Tab::Drawing => (
                lists::drawing_tiles(doc),
                t!("This drawing has no blocks. Make one with BLOCK."),
            ),
            Tab::Recent => (
                lists::recent_tiles(recents, &read.blocks, doc),
                t!("No block inserted yet."),
            ),
            Tab::Favourites => (
                lists::library_tiles(read.favourites.clone(), doc),
                t!("No favourites yet: add some from a library block's right-click menu."),
            ),
            Tab::Library => {
                let shown = shelf_ui::show(ui, kept, read);
                (
                    lists::library_tiles(shown, doc),
                    t!("No block here. Add some with the Content Manager."),
                )
            }
        };
        let tiles = lists::filtered(all.clone(), &self.filter);
        if all.is_empty() {
            ui.weak(none);
        } else if tiles.is_empty() {
            ui.weak(t!("No block matches the filter."));
        }
        tiles
    }

    fn top(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        kept: &mut Remembered,
        requests: &mut Vec<Request>,
    ) {
        let names = [t!("Drawing"), t!("Recent"), t!("Favourites"), t!("Library")];
        let tabs = [Tab::Drawing, Tab::Recent, Tab::Favourites, Tab::Library];
        let options: Vec<(Tab, &str)> = tabs
            .iter()
            .zip(&names)
            .map(|(tab, name)| (*tab, name.as_ref()))
            .collect();
        choice(ui, theme, &mut kept.tab, &options);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let buttons = 3.0 * (24.0 + ui.spacing().item_spacing.x);
            ui.allocate_ui(
                egui::vec2((ui.available_width() - buttons).max(60.0), 24.0),
                |ui| {
                    loricad_ui::widgets::text_field(ui, theme, &mut self.filter, &t!("Filter"));
                },
            );
            let soon = t!("Insert a block from a file… (coming soon)");
            icon_button(ui, theme, icons::INSERT_IMPORT, false, false, &soon);
            let manager = t!("Content Manager");
            if icon_button(ui, theme, icons::BLOCK_LIBRARY, false, true, &manager).clicked() {
                requests.push(Request::ContentManager);
            }
            let tip = t!("Large thumbnails");
            if icon_button(ui, theme, icons::HOME_VIEW_GRID, kept.large, true, &tip).clicked() {
                kept.large = !kept.large;
            }
        });
    }
}

#[cfg(test)]
mod library_tests;
#[cfg(test)]
mod tests;
