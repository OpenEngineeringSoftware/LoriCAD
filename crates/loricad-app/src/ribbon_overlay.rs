//! The user's changes to the ribbon, read from `ribbon.toml` in the profile
//! folder (see "Ribbon" in docs/ARCHITECTURE.md).
//!
//! ```toml
//! format = 1
//! hide = ["annotate.leader"]       # buttons taken out of the ribbon
//!
//! [[panel]]
//! tab = "Annotate"                 # a tab of the ribbon, or a new one
//! name = "My tools"                # a panel of it (columns are added), or a new one
//! after = "Annotation"             # optional: where a new panel goes
//!
//!   [[panel.column]]
//!   kind = "stack"                 # "large", "stack" (three small buttons) or "rows"
//!   items = ["annotate.find", "dim.linear"]
//!
//!   [[panel.column]]
//!   kind = "rows"
//!   rows = [["draw.line", "draw.circle"], ["draw.arc"]]
//! ```
//!
//! The file only rearranges buttons the ribbon already has, named by command
//! id; a button put in a panel is taken from where it was. It can never
//! make the ribbon taller or wider than a window can hold: whatever it asks
//! goes through `Ribbon::fitted` like the built-in tabs, and a mistake (a command that
//! does not exist, a row too long, a bad file) is listed in `problems`, shown
//! in the command line at start-up, while the rest of the file still applies.
//! A file that cannot be read at all leaves the built-in ribbon.

use std::collections::HashSet;
use std::path::Path;

use loricad_ui::ribbon::{Cell, Column, Item, Panel, Ribbon, Tab};
use serde::{Deserialize, Serialize};

mod edit;
pub use edit::PlaceError;

/// The file's name in the profile folder.
pub const FILE: &str = "ribbon.toml";
const FORMAT: u32 = 1;
/// The longest tab, panel or `after` title, and the most panels and buttons.
const TITLE_MAX: usize = 24;
const PANELS_MAX: usize = 16;
const ITEMS_MAX: usize = 96;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hide: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    panel: Vec<PanelSpec>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PanelSpec {
    tab: String,
    name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    after: String,
    #[serde(default)]
    column: Vec<ColumnSpec>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Large,
    Stack,
    Rows,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ColumnSpec {
    kind: Kind,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    items: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rows: Vec<Vec<String>>,
}

/// A panel with its titles kept for the run (the ribbon wants `'static`
/// text; they are made once, when the file is read).
#[derive(Clone, Debug, PartialEq)]
struct Plan {
    tab: &'static str,
    name: &'static str,
    after: &'static str,
    columns: Vec<ColumnSpec>,
}

/// The overlay the ribbon is built with, and whether it changed since the
/// ribbon last was.
#[derive(Debug, Default)]
pub struct Live {
    overlay: Overlay,
    changed: bool,
}

impl Live {
    /// The overlay in the profile folder, its problems said in the command line.
    pub fn load_saying(cmdline: &mut crate::cmdline::CommandLine) -> Live {
        let (overlay, problems) = Overlay::load(crate::profile::app_data().as_deref());
        for problem in problems {
            cmdline.say(problem);
        }
        Live {
            overlay,
            changed: false,
        }
    }

    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }

    pub fn apply(&self, ribbon: Ribbon) -> Ribbon {
        self.overlay.apply(ribbon)
    }

    /// Use `overlay` from now on; the ribbon is to be built again.
    pub fn set(&mut self, overlay: Overlay) {
        self.overlay = overlay;
        self.changed = true;
    }

    /// Whether the overlay was set since this was last asked.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }
}

/// What the file asks for, checked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    hide: Vec<String>,
    panels: Vec<Plan>,
}

fn keep(text: &str) -> &'static str {
    Box::leak(text.trim().to_owned().into_boxed_str())
}

impl Overlay {
    /// The overlay in `dir`'s `ribbon.toml` and what is wrong with it. No
    /// folder or no file is no overlay and no problem.
    pub fn load(dir: Option<&Path>) -> (Overlay, Vec<String>) {
        let Some(path) = dir.map(|d| d.join(FILE)) else {
            return Default::default();
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Default::default(),
            Err(e) => return (Overlay::default(), vec![format!("{FILE}: {e}")]),
        };
        let known = crate::ribbon_def::known_commands();
        let (overlay, mut problems) = Overlay::parse(&text, &known);
        let base = crate::ribbon_def::declared_normal();
        problems.extend(overlay.apply_unfitted(base).problems());
        (overlay, problems)
    }

    /// Read `text`; `known` are the command ids a button may name.
    pub fn parse(text: &str, known: &[&str]) -> (Overlay, Vec<String>) {
        let file: File = match toml::from_str(text) {
            Ok(file) => file,
            Err(e) => {
                let why = e.message().to_owned();
                return (Overlay::default(), vec![format!("{FILE}: {why}")]);
            }
        };
        if file.format != FORMAT {
            let found = file.format;
            let line = format!("{FILE}: format {found} is not one this version reads ({FORMAT})");
            return (Overlay::default(), vec![line]);
        }
        let known: HashSet<&str> = known.iter().copied().collect();
        let mut problems = Vec::new();
        let check = |id: &String, problems: &mut Vec<String>| -> bool {
            let ok = known.contains(id.as_str());
            if !ok {
                problems.push(format!("{FILE}: no button for the command \"{id}\""));
            }
            ok
        };
        let mut overlay = Overlay::default();
        for id in &file.hide {
            if check(id, &mut problems) {
                overlay.hide.push(id.clone());
            }
        }
        let mut buttons = 0;
        for spec in file.panel {
            let long = |t: &str| t.trim().chars().count() > TITLE_MAX;
            if spec.tab.trim().is_empty() || spec.name.trim().is_empty() {
                problems.push(format!("{FILE}: a panel needs a tab and a name"));
                continue;
            }
            if long(&spec.tab) || long(&spec.name) || long(&spec.after) {
                let line = format!("{FILE}: titles are at most {TITLE_MAX} characters");
                problems.push(line);
                continue;
            }
            if overlay.panels.len() == PANELS_MAX {
                problems.push(format!("{FILE}: at most {PANELS_MAX} panels"));
                break;
            }
            let mut columns = Vec::new();
            for mut column in spec.column {
                let room = ITEMS_MAX.saturating_sub(buttons);
                let mut left = room;
                let mut take = |ids: &mut Vec<String>, problems: &mut Vec<String>| {
                    ids.retain(|id| check(id, problems));
                    if ids.len() > left {
                        problems.push(format!("{FILE}: at most {ITEMS_MAX} buttons in all"));
                        ids.truncate(left);
                    }
                    left -= ids.len();
                };
                take(&mut column.items, &mut problems);
                for row in &mut column.rows {
                    take(row, &mut problems);
                }
                buttons += room - left;
                // `kind` says which list a column reads; the other is ignored.
                match column.kind {
                    Kind::Large | Kind::Stack => column.rows.clear(),
                    Kind::Rows => column.items.clear(),
                }
                columns.push(column);
            }
            overlay.panels.push(Plan {
                tab: keep(&spec.tab),
                name: keep(&spec.name),
                after: keep(&spec.after),
                columns,
            });
        }
        (overlay, problems)
    }

    /// `ribbon` with the overlay in it, fitted.
    pub fn apply(&self, ribbon: Ribbon) -> Ribbon {
        if self.hide.is_empty() && self.panels.is_empty() {
            return ribbon;
        }
        self.apply_unfitted(ribbon).fitted()
    }

    fn apply_unfitted(&self, mut ribbon: Ribbon) -> Ribbon {
        let have = ribbon.items();
        let find = |id: &str| have.iter().find(|i| i.command == id).copied();
        // What is placed is taken from where it was.
        let mut gone: HashSet<&str> = self.hide.iter().map(String::as_str).collect();
        for column in self.panels.iter().flat_map(|p| &p.columns) {
            gone.extend(
                column
                    .items
                    .iter()
                    .chain(column.rows.iter().flatten())
                    .map(String::as_str),
            );
        }
        ribbon.remove_commands(&|id| gone.contains(id));
        for plan in &self.panels {
            let columns: Vec<Column> = plan
                .columns
                .iter()
                .flat_map(|c| columns_of(c, &find))
                .collect();
            if columns.is_empty() {
                continue;
            }
            place(&mut ribbon, plan, columns);
        }
        ribbon
    }
}

/// The ribbon column(s) `spec` stands for, from the buttons that exist.
fn columns_of(spec: &ColumnSpec, find: &dyn Fn(&str) -> Option<Item>) -> Vec<Column> {
    let items = |ids: &[String]| -> Vec<Item> { ids.iter().filter_map(|id| find(id)).collect() };
    match spec.kind {
        Kind::Large => items(&spec.items).into_iter().map(Column::Large).collect(),
        Kind::Stack => vec![Column::Stack(items(&spec.items))],
        Kind::Rows => {
            let rows = spec
                .rows
                .iter()
                .map(|row| items(row).into_iter().map(Cell::Button).collect())
                .collect();
            vec![Column::Rows(rows)]
        }
    }
}

/// Put `columns` in the panel the plan names, making the tab and panel when
/// the ribbon has none of that name.
fn place(ribbon: &mut Ribbon, plan: &Plan, columns: Vec<Column>) {
    let at = ribbon.tabs.iter().position(|t| t.title == plan.tab);
    let at = at.unwrap_or_else(|| {
        let end = ribbon
            .tabs
            .iter()
            .position(|t| t.contextual)
            .unwrap_or(ribbon.tabs.len());
        ribbon.tabs.insert(
            end,
            Tab {
                title: plan.tab,
                panels: Vec::new(),
                contextual: false,
                collapse_first: Vec::new(),
            },
        );
        end
    });
    let panels = &mut ribbon.tabs[at].panels;
    if let Some(panel) = panels.iter_mut().find(|p| p.title == plan.name) {
        panel.columns.extend(columns);
        return;
    }
    let index = panels
        .iter()
        .position(|p| !plan.after.is_empty() && p.title == plan.after)
        .map_or(panels.len(), |i| i + 1);
    panels.insert(
        index,
        Panel {
            title: plan.name,
            columns,
            ..Default::default()
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ribbon_def::{declared_normal, known_commands};

    fn parse(text: &str) -> (Overlay, Vec<String>) {
        Overlay::parse(text, &known_commands())
    }

    fn panel<'a>(ribbon: &'a Ribbon, tab: &str, name: &str) -> Option<&'a Panel> {
        let tab = ribbon.tabs.iter().find(|t| t.title == tab)?;
        tab.panels.iter().find(|p| p.title == name)
    }

    #[test]
    fn no_file_and_an_empty_overlay_change_nothing() {
        let (overlay, problems) = Overlay::load(None);
        assert!(problems.is_empty());
        let before = declared_normal();
        let after = overlay.apply(declared_normal());
        assert_eq!(before.items().len(), after.items().len());
    }

    #[test]
    fn a_bad_file_leaves_the_ribbon_and_says_why() {
        for text in ["format = ", "format = 2", "format = 1\nzzz = 1"] {
            let (overlay, problems) = parse(text);
            assert_eq!(problems.len(), 1, "{text}");
            assert!(overlay.hide.is_empty() && overlay.panels.is_empty());
        }
    }

    #[test]
    fn hiding_a_button_removes_it_and_an_unknown_command_is_reported() {
        let (overlay, problems) =
            parse("format = 1\nhide = [\"annotate.leader\", \"nonsense.thing\"]\n");
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("nonsense.thing"));
        let ribbon = overlay.apply(declared_normal());
        assert!(ribbon
            .items()
            .iter()
            .all(|i| i.command != "annotate.leader"));
    }

    #[test]
    fn a_new_panel_takes_its_buttons_from_where_they_were() {
        let text = "format = 1\n[[panel]]\ntab = \"Annotate\"\nname = \"Mine\"\nafter = \"Annotation\"\n\
                    [[panel.column]]\nkind = \"stack\"\nitems = [\"annotate.find\", \"dim.linear\"]\n";
        let (overlay, problems) = parse(text);
        assert!(problems.is_empty(), "{problems:?}");
        let ribbon = overlay.apply(declared_normal());
        let tab = ribbon.tabs.iter().find(|t| t.title == "Annotate").unwrap();
        let titles: Vec<_> = tab.panels.iter().map(|p| p.title).collect();
        assert_eq!(titles[..2], ["Annotation", "Mine"]);
        let mine = panel(&ribbon, "Annotate", "Mine").unwrap();
        assert!(matches!(&mine.columns[0], Column::Stack(s) if s.len() == 2));
        let count = |id: &str| ribbon.items().iter().filter(|i| i.command == id).count();
        assert_eq!(count("annotate.find"), 1);
        let annotation = panel(&ribbon, "Annotate", "Annotation").unwrap();
        let in_annotation = Ribbon {
            tabs: vec![Tab {
                title: "x",
                panels: vec![annotation.clone()],
                contextual: false,
                collapse_first: vec![],
            }],
        };
        assert!(in_annotation
            .items()
            .iter()
            .all(|i| i.command != "annotate.find"));
    }

    #[test]
    fn a_new_tab_goes_before_a_contextual_one() {
        let text = "format = 1\n[[panel]]\ntab = \"Mine\"\nname = \"P\"\n\
                    [[panel.column]]\nkind = \"large\"\nitems = [\"annotate.find\"]\n";
        let (overlay, _) = parse(text);
        let base = crate::ribbon_def::ribbon_for(crate::ribbon_def::RibbonContext::Layout);
        let ribbon = overlay.apply(base);
        let titles: Vec<_> = ribbon.tabs.iter().map(|t| t.title).collect();
        assert_eq!(titles[titles.len() - 2], "Mine");
        assert!(ribbon.tabs.last().unwrap().contextual);
    }

    #[test]
    fn a_column_that_asks_for_too_much_is_fitted_not_obeyed() {
        let text = "format = 1\n[[panel]]\ntab = \"Annotate\"\nname = \"Mine\"\n\
                    [[panel.column]]\nkind = \"stack\"\n\
                    items = [\"draw.line\", \"draw.circle\", \"draw.arc\", \"draw.polyline\", \"draw.rectangle\"]\n\
                    [[panel.column]]\nkind = \"rows\"\n\
                    rows = [[\"modify.move\", \"modify.copy\", \"modify.rotate\", \"modify.scale\", \"modify.mirror\", \"modify.trim\", \"modify.extend\"]]\n";
        let (overlay, problems) = parse(text);
        // Both columns are too big, which `load` would report.
        let loose = overlay.apply_unfitted(declared_normal());
        assert!(loose.problems().len() >= 2, "{:?}", loose.problems());
        assert!(problems.is_empty(), "{problems:?}");
        let ribbon = overlay.apply(declared_normal());
        assert!(ribbon.problems().is_empty());
        let mine = panel(&ribbon, "Annotate", "Mine").unwrap();
        assert!(!mine.extra.is_empty(), "the surplus is in the flyout");
    }

    #[test]
    fn titles_are_kept_short_and_panels_need_names() {
        let long = "x".repeat(TITLE_MAX + 1);
        let text = format!(
            "format = 1\n[[panel]]\ntab = \"{long}\"\nname = \"P\"\n[[panel]]\ntab = \"T\"\nname = \"\"\n"
        );
        let (overlay, problems) = parse(&text);
        assert_eq!(problems.len(), 2);
        assert!(overlay.panels.is_empty());
    }

    #[test]
    fn hiding_everything_leaves_the_tabs_and_what_the_app_draws() {
        let all: Vec<String> = known_commands()
            .iter()
            .map(|c| format!("\"{c}\""))
            .collect();
        let text = format!("format = 1\nhide = [{}]\n", all.join(","));
        let (overlay, _) = parse(&text);
        let ribbon = overlay.apply(declared_normal());
        assert_eq!(ribbon.tabs.len(), declared_normal().tabs.len(), "tabs stay");
    }
}
