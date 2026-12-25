//! Where the app keeps its files. Every folder the user may move is a
//! [`Location`], chosen on the Settings dialog's Files page and stored in
//! [`Settings`]; one that is not set falls back to a folder beside the saved
//! settings. Code needing a folder asks here rather than building a path.

use std::path::PathBuf;

use crate::profile::app_data;
use crate::settings::Settings;
use loricad_ui::key;

/// A folder the user can point somewhere else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Location {
    /// The user's own `.lcadt` files.
    Templates,
    /// Recovery copies of unsaved drawings.
    Recovery,
    /// The Content Manager's library of the user's own blocks.
    Library,
    /// Spelling dictionaries: `<code>.aff` and `<code>.dic` pairs.
    Dictionaries,
    /// Plot style tables: `.ctb` files.
    PlotStyles,
}

impl Location {
    pub const ALL: [Location; 5] = [
        Location::Templates,
        Location::Recovery,
        Location::Library,
        Location::Dictionaries,
        Location::PlotStyles,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Templates => key!("Template folder"),
            Self::Recovery => key!("Recovery folder"),
            Self::Library => key!("Block library folder"),
            Self::Dictionaries => key!("Dictionary folder"),
            Self::PlotStyles => key!("Plot style table folder"),
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Self::Templates => key!("The .lcadt files listed when starting a new drawing."),
            Self::Recovery => {
                key!("Autosave copies of unsaved drawings. Takes effect the next time the app starts.")
            }
            Self::Library => key!("Your own blocks, kept for use in any drawing. A synced folder works; two people should not write to it at once."),
            Self::Dictionaries => {
                key!("Spelling dictionaries for more languages: a .aff and a .dic file for each, such as fr_FR.aff and fr_FR.dic.")
            }
            Self::PlotStyles => key!("Your .ctb files, offered in Plot and Page Setup. A table beside the drawing is used first."),
        }
    }

    /// The folder chosen in `settings`, if any.
    pub fn chosen(self, settings: &Settings) -> Option<&PathBuf> {
        match self {
            Self::Templates => settings.templates_dir.as_ref(),
            Self::Recovery => settings.recovery_dir.as_ref(),
            Self::Library => settings.library_dir.as_ref(),
            Self::Dictionaries => settings.dictionaries_dir.as_ref(),
            Self::PlotStyles => settings.plot_styles_dir.as_ref(),
        }
    }

    pub fn set(self, settings: &mut Settings, folder: Option<PathBuf>) {
        match self {
            Self::Templates => settings.templates_dir = folder,
            Self::Recovery => settings.recovery_dir = folder,
            Self::Library => settings.library_dir = folder,
            Self::Dictionaries => settings.dictionaries_dir = folder,
            Self::PlotStyles => settings.plot_styles_dir = folder,
        }
    }

    /// Where it is when nothing is chosen.
    pub fn default_folder(self) -> Option<PathBuf> {
        match self {
            Self::Templates => app_data().map(|d| d.join("templates")),
            Self::Recovery => app_data().map(|d| d.join("recovery")),
            Self::Library => app_data().map(|d| d.join("library")),
            Self::Dictionaries => app_data().map(|d| d.join("dictionaries")),
            Self::PlotStyles => app_data().map(|d| d.join("plot-styles")),
        }
    }

    /// The folder in use: the chosen one, else the default.
    pub fn resolve(self, settings: &Settings) -> Option<PathBuf> {
        self.chosen(settings)
            .cloned()
            .or_else(|| self.default_folder())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chosen_folder_wins_and_clearing_it_restores_the_default() {
        let mut settings = Settings::default();
        for location in Location::ALL {
            assert_eq!(location.resolve(&settings), location.default_folder());
            location.set(&mut settings, Some("chosen".into()));
            assert_eq!(location.resolve(&settings), Some("chosen".into()));
            location.set(&mut settings, None);
            assert_eq!(location.chosen(&settings), None);
        }
    }

    #[test]
    fn each_location_has_its_own_slot() {
        let mut settings = Settings::default();
        Location::Templates.set(&mut settings, Some("t".into()));
        assert_eq!(Location::Recovery.chosen(&settings), None);
        assert_eq!(settings.templates_dir, Some("t".into()));
    }
}
