//! Changing an [`Overlay`] from the ribbon editor, and writing it back as
//! `ribbon.toml`. Every change keeps the limits [`Overlay::parse`] holds a
//! file to, so what the editor makes is always a file that reads back whole.

use std::path::Path;

use super::{keep, ColumnSpec, File, Kind, Overlay, PanelSpec, Plan};
use super::{FILE, FORMAT, ITEMS_MAX, PANELS_MAX, TITLE_MAX};

/// Buttons in a stack column the editor makes (the ribbon's limit).
const STACK: usize = loricad_ui::ribbon::MAX_ROWS;

/// Why a button could not be put in a panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceError {
    /// A tab or panel name that is empty or too long.
    Name,
    /// The overlay already holds as many panels or buttons as a file may.
    Full,
}

impl Overlay {
    /// Whether the overlay changes nothing.
    pub fn is_empty(&self) -> bool {
        self.hide.is_empty() && self.panels.is_empty()
    }

    /// The commands whose buttons are hidden.
    pub fn hidden(&self) -> &[String] {
        &self.hide
    }

    /// The (tab, panel) of every panel the overlay adds to or makes.
    pub fn panels(&self) -> Vec<(&'static str, &'static str)> {
        self.panels.iter().map(|p| (p.tab, p.name)).collect()
    }

    /// A tab or panel name as typed, kept for the run, or why not.
    pub fn title(text: &str) -> Result<&'static str, PlaceError> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > TITLE_MAX {
            return Err(PlaceError::Name);
        }
        Ok(keep(text))
    }

    /// Hide the button of `command`, wherever it is.
    pub fn hide(&mut self, command: &str) {
        self.unplace(command);
        if !self.hide.iter().any(|h| h == command) {
            self.hide.push(command.to_owned());
        }
    }

    /// Show the button of `command` again.
    pub fn unhide(&mut self, command: &str) {
        self.hide.retain(|h| h != command);
    }

    /// Put the button of `command` in the panel `panel` of `tab`, which is
    /// made when the ribbon has none of that name, taking the button from where
    /// it was.
    pub fn place(
        &mut self,
        command: &str,
        tab: &'static str,
        panel: &'static str,
    ) -> Result<(), PlaceError> {
        let backup = self.clone();
        let done = self.place_in(command, tab, panel);
        if done.is_err() {
            *self = backup;
        }
        done
    }

    fn place_in(
        &mut self,
        command: &str,
        tab: &'static str,
        panel: &'static str,
    ) -> Result<(), PlaceError> {
        self.unplace(command);
        self.unhide(command);
        let at = match self
            .panels
            .iter()
            .position(|p| p.tab == tab && p.name == panel)
        {
            Some(at) => at,
            None => {
                if self.panels.len() >= PANELS_MAX {
                    return Err(PlaceError::Full);
                }
                self.panels.push(Plan {
                    tab,
                    name: panel,
                    after: "",
                    columns: Vec::new(),
                });
                self.panels.len() - 1
            }
        };
        if self.button_count() >= ITEMS_MAX {
            return Err(PlaceError::Full);
        }
        let columns = &mut self.panels[at].columns;
        let room = columns
            .iter_mut()
            .rev()
            .find(|c| c.kind == Kind::Stack && c.items.len() < STACK);
        match room {
            Some(column) => column.items.push(command.to_owned()),
            None => columns.push(ColumnSpec {
                kind: Kind::Stack,
                items: vec![command.to_owned()],
                rows: Vec::new(),
            }),
        }
        Ok(())
    }

    /// Take `command` out of the panels the overlay makes (its button goes
    /// back where the ribbon has it), and what that leaves empty.
    fn unplace(&mut self, command: &str) {
        for plan in &mut self.panels {
            for column in &mut plan.columns {
                column.items.retain(|i| i != command);
                for row in &mut column.rows {
                    row.retain(|i| i != command);
                }
                column.rows.retain(|row| !row.is_empty());
            }
            plan.columns
                .retain(|c| !(c.items.is_empty() && c.rows.is_empty()));
        }
        self.panels.retain(|p| !p.columns.is_empty());
    }

    /// Drop the panel the overlay makes or adds to; its buttons go back.
    pub fn remove_panel(&mut self, tab: &str, name: &str) {
        self.panels.retain(|p| !(p.tab == tab && p.name == name));
    }

    /// Buttons the panels of the overlay hold.
    fn button_count(&self) -> usize {
        self.panels
            .iter()
            .flat_map(|p| &p.columns)
            .map(|c| c.items.len() + c.rows.iter().map(Vec::len).sum::<usize>())
            .sum()
    }

    /// The overlay as the text of `ribbon.toml`.
    pub fn to_toml(&self) -> String {
        let file = File {
            format: FORMAT,
            hide: self.hide.clone(),
            panel: self
                .panels
                .iter()
                .map(|p| PanelSpec {
                    tab: p.tab.to_owned(),
                    name: p.name.to_owned(),
                    after: p.after.to_owned(),
                    column: p.columns.clone(),
                })
                .collect(),
        };
        // A plain tree of strings always serialises; an empty file is the
        // overlay that changes nothing.
        toml::to_string(&file).unwrap_or_default()
    }

    /// Write the overlay to `dir`'s `ribbon.toml`; an overlay that changes
    /// nothing removes the file.
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        let path = dir.join(FILE);
        if self.is_empty() {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        std::fs::create_dir_all(dir)?;
        std::fs::write(path, self.to_toml())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ribbon_def::{declared_normal, known_commands};

    #[test]
    fn what_the_editor_makes_reads_back_the_same() {
        let mut overlay = Overlay::default();
        overlay.hide("annotate.leader");
        for id in [
            "annotate.find",
            "dim.linear",
            "annotate.spell",
            "annotate.text",
        ] {
            overlay.place(id, "Annotate", "Mine").unwrap();
        }
        overlay.place("draw.line", "Fresh", "Tools").unwrap();
        let text = overlay.to_toml();
        let (again, problems) = Overlay::parse(&text, &known_commands());
        assert!(problems.is_empty(), "{problems:?}\n{text}");
        assert_eq!(again, overlay);
    }

    #[test]
    fn placing_fills_a_stack_to_three_then_starts_another() {
        let mut overlay = Overlay::default();
        for id in [
            "annotate.find",
            "dim.linear",
            "annotate.spell",
            "annotate.text",
        ] {
            overlay.place(id, "Annotate", "Mine").unwrap();
        }
        let sizes: Vec<_> = overlay.panels[0]
            .columns
            .iter()
            .map(|c| c.items.len())
            .collect();
        assert_eq!(sizes, [3, 1]);
        assert!(overlay.apply(declared_normal()).problems().is_empty());
    }

    #[test]
    fn moving_a_button_again_takes_it_from_the_first_panel() {
        let mut overlay = Overlay::default();
        overlay.place("annotate.find", "Annotate", "One").unwrap();
        overlay.place("dim.linear", "Annotate", "One").unwrap();
        overlay.place("annotate.find", "Annotate", "Two").unwrap();
        let in_one: Vec<_> = overlay.panels[0].columns[0].items.iter().collect();
        assert_eq!(in_one, ["dim.linear"]);
        overlay.place("dim.linear", "Annotate", "Two").unwrap();
        assert_eq!(
            overlay.panels(),
            [("Annotate", "Two")],
            "an empty panel goes"
        );
    }

    #[test]
    fn hiding_a_placed_button_unplaces_it_and_showing_it_does_not_place_it() {
        let mut overlay = Overlay::default();
        overlay.place("annotate.find", "Annotate", "One").unwrap();
        overlay.hide("annotate.find");
        assert!(overlay.panels.is_empty());
        assert_eq!(overlay.hidden(), ["annotate.find"]);
        overlay.unhide("annotate.find");
        assert!(overlay.is_empty());
    }

    #[test]
    fn a_full_overlay_refuses_and_stays_as_it_was() {
        let mut overlay = Overlay::default();
        let commands = known_commands();
        for (n, command) in commands.iter().take(PANELS_MAX).enumerate() {
            let name = Overlay::title(&format!("P{n}")).unwrap();
            overlay.place(command, "Annotate", name).unwrap();
        }
        let before = overlay.clone();
        assert_eq!(
            overlay.place(commands[PANELS_MAX], "Annotate", "Another"),
            Err(PlaceError::Full)
        );
        assert_eq!(overlay, before);
        assert_eq!(Overlay::title("  "), Err(PlaceError::Name));
        assert_eq!(
            Overlay::title(&"x".repeat(TITLE_MAX + 1)),
            Err(PlaceError::Name)
        );
    }

    #[test]
    fn saving_writes_the_file_and_an_empty_overlay_removes_it() {
        let dir = std::env::temp_dir().join(format!("loricad_ribbon_{}", std::process::id()));
        let mut overlay = Overlay::default();
        overlay.hide("annotate.leader");
        overlay.save(&dir).unwrap();
        let (loaded, problems) = Overlay::load(Some(&dir));
        assert!(problems.is_empty());
        assert_eq!(loaded, overlay);
        Overlay::default().save(&dir).unwrap();
        assert!(!dir.join(FILE).exists());
        Overlay::default().save(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
