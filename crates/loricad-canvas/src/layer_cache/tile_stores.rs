//! The tile stores of a view, one for each place the drawing is painted (the
//! model tab, each viewport of a sheet, each sheet): see `tiles.rs`.

use std::collections::HashMap;

use loricad_core::{LayoutId, ViewportId};

use super::{CacheStats, TileStore};

/// Where the drawing is painted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Slot {
    /// The model tab, or model space reached through a viewport.
    Model,
    /// The model as one viewport of a sheet shows it.
    Viewport(ViewportId),
    /// What is drawn on the sheet itself.
    Sheet(LayoutId),
}

/// A store not painted for this many passes is let go, so a sheet that is no
/// longer shown does not keep its memory .
const IDLE_PASSES: u64 = 600;

/// Where tiles are kept: a place the drawing is painted, and either its
/// lines or the highlight of a large selection (by the selection's hash).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Place {
    pub slot: Slot,
    pub selected: Option<u64>,
}

impl Place {
    pub fn lines(slot: Slot) -> Self {
        Self {
            slot,
            selected: None,
        }
    }
}

#[derive(Default)]
pub(crate) struct TileStores {
    stores: HashMap<Place, (TileStore, u64)>,
}

impl TileStores {
    /// The store for `place`, made if there is none, noted as used on `pass`;
    /// stores idle for long are let go, and so is the highlight of another
    /// selection in the same slot.
    pub fn get(&mut self, place: Place, pass: u64) -> &mut TileStore {
        self.stores.retain(|p, (_, used)| {
            let other_selection = p.slot == place.slot
                && p.selected.is_some()
                && place.selected.is_some()
                && p.selected != place.selected;
            *p == place || (!other_selection && pass.saturating_sub(*used) < IDLE_PASSES)
        });
        let (store, used) = self.stores.entry(place).or_default();
        *used = pass;
        store
    }

    pub fn store_mut(&mut self, place: Place) -> Option<&mut TileStore> {
        self.stores.get_mut(&place).map(|(s, _)| s)
    }

    /// Let go of the highlight tiles of `slot`: nothing large is selected.
    pub fn forget_selected(&mut self, slot: Slot) {
        self.stores
            .retain(|p, _| p.slot != slot || p.selected.is_none());
    }

    pub fn clear(&mut self) {
        self.stores.clear();
    }

    /// What the stores have done, added to `stats`.
    pub fn add_to(&self, stats: &mut CacheStats) {
        for (store, _) in self.stores.values() {
            stats.builds += store.builds;
            stats.bytes += store.bytes();
            stats.moved += store.moved;
            stats.rebuilding = stats.rebuilding.or(store.rebuilding);
        }
    }

    #[cfg(test)]
    pub fn slots(&self) -> usize {
        self.stores.len()
    }
}
