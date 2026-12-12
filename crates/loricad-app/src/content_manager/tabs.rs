//! The tabs along the top of the window: Blocks, Hatch patterns and
//! Linetypes. The tab follows the place shown, so whatever opens the window
//! on a place (the CONTENTMANAGER command on My blocks, adding a drawing's
//! patterns on My patterns...) opens it on that place's tab. The tree on the
//! left shows only the chosen tab's part, and a tab clicked again goes back
//! to the place last shown in it.

use eframe::egui;
use loricad_ui::{key, Theme};

use super::actions::Action;
use loricad_core::linetype::LinetypeDef;

use super::patterns::{PatternPlace, PatternSnap};
use super::shelf::{ShelfKind, ShelfPlace, ShelfSnap};
use super::snapshot::Snapshot;
use super::{Linetypes, Place, Window};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Blocks,
    Patterns,
    Linetypes,
}

const TABS: [Tab; 3] = [Tab::Blocks, Tab::Patterns, Tab::Linetypes];
const LABELS: [&str; 3] = [
    key!("Blocks"),
    key!("Hatch patterns"),
    <Linetypes as ShelfKind>::WORDS.heading,
];

impl Tab {
    /// The tab `place` belongs to.
    pub fn of(place: &Place) -> Tab {
        match place {
            Place::Patterns(_) => Tab::Patterns,
            Place::Linetypes(_) => Tab::Linetypes,
            _ => Tab::Blocks,
        }
    }

    fn index(self) -> usize {
        TABS.iter().position(|t| *t == self).unwrap_or(0)
    }

    /// Where a tab never shown before opens: the top of the user's own part.
    fn home(self) -> Place {
        match self {
            Tab::Blocks => Place::Mine(String::new()),
            Tab::Patterns => Place::Patterns(PatternPlace::Mine(String::new())),
            Tab::Linetypes => Place::Linetypes(ShelfPlace::Mine(String::new())),
        }
    }
}

/// The place last shown in each tab.
#[derive(Default)]
pub struct Visited([Option<Place>; 3]);

impl Visited {
    /// Notes that `place` is shown.
    pub fn note(&mut self, place: &Place) {
        self.0[Tab::of(place).index()] = Some(place.clone());
    }

    /// Where clicking `tab` goes.
    pub fn target(&self, tab: Tab) -> Place {
        self.0[tab.index()].clone().unwrap_or_else(|| tab.home())
    }
}

impl Window {
    /// The tabs, drawn as the Blocks palette's are; a click on another one
    /// asks to go to its last place.
    pub(super) fn tab_row(&self, ui: &mut egui::Ui, theme: &Theme, actions: &mut Vec<Action>) {
        let shown = Tab::of(&self.place);
        let mut chosen = shown;
        let options: Vec<(Tab, &str)> = TABS.into_iter().zip(LABELS).collect();
        ui.add_space(2.0);
        super::chrome::choice(ui, theme, &mut chosen, &options);
        ui.add_space(2.0);
        if chosen != shown {
            actions.push(Action::Go(self.visited.target(chosen)));
        }
    }

    /// The tree on the left: the chosen tab's places.
    pub(super) fn tree_panel(
        &self,
        ui: &mut egui::Ui,
        theme: &Theme,
        snap: &Snapshot,
        patterns: &PatternSnap,
        lines: &ShelfSnap<LinetypeDef>,
        actions: &mut Vec<Action>,
    ) {
        let place = &self.place;
        egui::Panel::left("cm_tree")
            .default_size(190.0)
            .size_range(130.0..=360.0)
            .show(ui, |ui| {
                egui::ScrollArea::both().show(ui, |ui| match Tab::of(place) {
                    Tab::Blocks => super::tree::show(ui, theme, place, snap, actions),
                    Tab::Patterns => {
                        super::patterns::tree::show(ui, theme, place, patterns, actions)
                    }
                    Tab::Linetypes => {
                        super::shelf::tree::show::<Linetypes>(ui, theme, place, lines, actions)
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_has_its_tab() {
        assert_eq!(Tab::of(&Place::Drawing), Tab::Blocks);
        assert_eq!(Tab::of(&Place::Trash), Tab::Blocks);
        let pattern = Place::Patterns(PatternPlace::BuiltIn);
        assert_eq!(Tab::of(&pattern), Tab::Patterns);
        let line = Place::Linetypes(ShelfPlace::Trash);
        assert_eq!(Tab::of(&line), Tab::Linetypes);
    }

    #[test]
    fn a_tab_goes_back_to_its_last_place_or_home() {
        let mut visited = Visited::default();
        assert_eq!(visited.target(Tab::Patterns), Tab::Patterns.home());
        visited.note(&Place::Patterns(PatternPlace::BuiltIn));
        visited.note(&Place::Favourites);
        let back = Place::Patterns(PatternPlace::BuiltIn);
        assert_eq!(visited.target(Tab::Patterns), back);
        assert_eq!(visited.target(Tab::Blocks), Place::Favourites);
        assert_eq!(visited.target(Tab::Linetypes), Tab::Linetypes.home());
    }
}
