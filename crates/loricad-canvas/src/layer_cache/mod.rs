//! The kept picture of a drawing: tiles made alone, on threads of their own,
//! and kept between frames (`tiles.rs`, `tile_stores.rs`).
//!
//! Painting is immediate: every frame turns every visible entity into egui
//! shapes and egui into triangles, even when only the pointer moved. A drawing
//! of [`AUTO_MIN_OBJECTS`] objects or more is instead painted from tiles: the
//! plain entities of each square of the screen drawn into an image once, and
//! drawn again until something they depend on changes. Selected and hovered
//! entities are drawn live on top (a large selection from tiles of its own).
//!
//! What they depend on is the `LayerKey`: the drawing (its session and
//! revision, see `Session::draw_token`; an edit remakes only the tiles it
//! touched), the space, the layers frozen in the viewport, the camera, the
//! canvas, the colours and the settings that change the picture. The tiles
//! are used only when the app has given the view a drawing token, so a caller
//! that cannot say when the drawing changes draws as before.
//!
//! Audit of what plain painting reads (keep in step when painting changes):
//! the document (token), `camera` (key), `hidden` (key), `point_style` (key),
//! `CanvasStyle::entity` (key), the painter's clip (key), the hatch cache
//! (checks its own entries by content) and the picture cache of small text
//! (kept alive by the tile's `Piece`, see `text_raster::hold_textures`).
//! Nothing else is read: pointer sizes and the other style colours are only
//! used for grips, snaps and highlights, which are drawn live (or, for a
//! large selection, from tiles of their own).

mod ahead;
mod bitmap;
mod capture;
mod covered;
mod key;
mod piece;
mod raster;
#[cfg(test)]
mod raster_tests;
mod selection;
mod tile_stores;
pub(crate) mod tiles;
#[cfg(test)]
mod tiles_tests;

#[cfg(test)]
pub(crate) use bitmap::rasterise_pieces;
pub(crate) use bitmap::{make_on as make_image_on, Bitmap, Geometry};
pub(crate) use capture::{capture, tessellate, Tess};
pub(crate) use covered::covered;
pub(crate) use key::{Inputs, LayerKey};
pub(crate) use piece::Piece;
#[cfg(test)]
pub(crate) use raster::Rastered;
pub use selection::selection_hash;
pub(crate) use selection::KEEP_FROM;
pub(crate) use tile_stores::{Place, Slot, TileStores};
pub(crate) use tiles::{Coord, Entry, TileStore};

/// Drawings with fewer objects than this are painted directly in Automatic
/// mode: making and keeping tiles costs more than it saves.
pub const AUTO_MIN_OBJECTS: usize = 5_000;
/// The most memory the kept tiles may take, unless the user sets another.
pub const DEFAULT_MEMORY_LIMIT: usize = 512 << 20;

/// Whether the drawing's picture is kept between frames.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CacheMode {
    /// Kept for drawings of [`AUTO_MIN_OBJECTS`] or more.
    #[default]
    Automatic,
    /// Kept for every drawing.
    On,
    /// Never kept: every frame is painted from the drawing.
    Off,
}

/// How long the view must stand still before new tiles are started after a
/// zoom, unless the user sets another. Long enough to span the gap between the
/// notches of a wheel turned quickly, so tiles are not made between each.
pub const DEFAULT_SETTLE_MS: u32 = 50;

/// How the tiles behave; set by the app from its settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CacheConfig {
    pub mode: CacheMode,
    /// Bytes of tiles that may be kept.
    pub memory_limit: usize,
    /// Milliseconds the view stands still before new tiles are started.
    pub settle_ms: u32,
}

impl Default for CacheConfig {
    fn default() -> Self {
        Self {
            mode: CacheMode::default(),
            memory_limit: DEFAULT_MEMORY_LIMIT,
            settle_ms: DEFAULT_SETTLE_MS,
        }
    }
}

impl CacheConfig {
    /// Whether a drawing of `objects` objects is painted through tiles.
    pub fn wants(&self, objects: usize) -> bool {
        match self.mode {
            CacheMode::Automatic => objects >= AUTO_MIN_OBJECTS,
            CacheMode::On => true,
            CacheMode::Off => false,
        }
    }
}

/// What the tiles have done, for the performance readout and for tests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheStats {
    /// Tiles made.
    pub builds: u64,
    /// Frames drawn from the generation before, moved, while new tiles are made.
    pub moved: u64,
    /// Bytes of tiles kept now.
    pub bytes: usize,
    /// How much of what is on screen is made, in percent, while it is not all.
    pub rebuilding: Option<u8>,
}
