//! The plot style tables Plot, Page Setup and -PLOT offer: the built-in ones
//! and the `.ctb` files of the drawing's folder and of LoriCAD's, what to say
//! about the one chosen, and adding a file to LoriCAD's folder.

use std::path::{Path, PathBuf};

use loricad_commands::Wording;
use loricad_core::plot::StyleTable;
use loricad_core::plot_settings::flags;
use loricad_files::{ctb_filter, read_table, table_of, NamedTable, PlotFolders, TableError};
use loricad_ui::key;

use crate::layouts::PageDraft;
use crate::locations::Location;
use crate::state::AppState;

/// The tables there are, read when a dialog opens.
#[derive(Default)]
pub struct TableList {
    /// The files, by name.
    files: Vec<(String, NamedTable)>,
    /// Why the last file asked for was not added.
    pub problem: Option<Wording>,
}

impl TableList {
    pub fn read(folders: &PlotFolders) -> Self {
        let read = |(name, path): (String, PathBuf)| {
            let table = table_of(&name, Some(&path));
            (name, table)
        };
        Self {
            files: folders.table_files().into_iter().map(read).collect(),
            problem: None,
        }
    }

    fn file(&self, name: &str) -> Option<&(String, NamedTable)> {
        let name = name.trim();
        self.files
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
    }

    /// The table a page setup calls `name`.
    pub fn find(&self, name: &str) -> NamedTable {
        match self.file(name) {
            Some((_, table)) => table.clone(),
            None => table_of(name.trim(), None),
        }
    }

    /// The files that are not a version of a built-in table.
    pub fn others(&self) -> impl Iterator<Item = &str> {
        (self.files.iter())
            .map(|(name, _)| name.as_str())
            .filter(|name| StyleTable::named(name) == StyleTable::Unknown)
    }

    /// The name a page setup keeps for the table typed as `name`.
    pub fn stored_name(&self, name: &str) -> Option<String> {
        let own = StyleTable::named(name).file_name();
        if !own.is_empty() {
            return Some(own.to_owned());
        }
        self.file(name).map(|(name, _)| name.clone())
    }
}

/// What the user should know about a table: why it is not applied, what of
/// it is not, or that it stands in for a built-in one.
pub fn remarks(name: &str, table: &NamedTable) -> Vec<Wording> {
    let plain = |text| vec![Wording::new(text, &[])];
    match table {
        NamedTable::BuiltIn(_) => Vec::new(),
        NamedTable::Missing => plain(key!(
            "This table is neither in the drawing's folder nor in LoriCAD's: the plot keeps the drawing's colors. Its name stays in the drawing."
        )),
        NamedTable::ByName => plain(key!(
            "Named plot styles (.stb) are not applied yet: the plot keeps the drawing's colors. The table's name stays in the drawing."
        )),
        NamedTable::Unreadable { why, .. } => plain(match why {
            TableError::Unavailable => {
                key!("This table's file cannot be opened: the plot keeps the drawing's colors.")
            }
            TableError::NotATable => {
                key!("This file is not a plot style table: the plot keeps the drawing's colors.")
            }
            TableError::Damaged => {
                key!("This table's file is damaged: the plot keeps the drawing's colors.")
            }
        }),
        NamedTable::File { path, pens } => {
            let mut said = Vec::new();
            if StyleTable::named(name) != StyleTable::Unknown {
                said.push(Wording::new(
                    key!("A modified version of this table is used, from %{folder}."),
                    &[("folder", &folder_of(path))],
                ));
            }
            if pens.partly_applied {
                said.extend(plain(key!(
                    "Only this table's colors, line widths and screening are applied, not its linetypes, line ends, joins or fill patterns."
                )));
            }
            said
        }
    }
}

/// Whether the table is not there to apply: the plot is not what the page
/// setup asks for, which is an error rather than a remark.
pub fn unusable(table: &NamedTable) -> bool {
    matches!(
        table,
        NamedTable::Missing | NamedTable::ByName | NamedTable::Unreadable { .. }
    )
}

fn folder_of(path: &Path) -> String {
    let folder = path.parent().unwrap_or(path);
    folder.display().to_string()
}

/// Use the table called `name`. Choosing one asks for it to be applied, so
/// "Use plot styles" comes on with it.
pub fn choose(draft: &mut PageDraft, name: &str) {
    draft.plot.style_sheet = name.to_owned();
    if !name.is_empty() {
        draft.plot.flags |= flags::PLOT_PLOT_STYLES;
    }
}

/// Copy the table at `path` to LoriCAD's folder, unless a plot finds it where
/// it is. Returns its name, or why it was not added.
fn add(path: &Path, folders: &PlotFolders) -> Result<String, Wording> {
    let name = (path.file_name().and_then(|n| n.to_str()))
        .unwrap_or_default()
        .to_owned();
    let named = |text| Wording::new(text, &[("name", &name)]);
    match read_table(path) {
        Err(TableError::Unavailable) => return Err(named(key!("%{name} cannot be opened."))),
        Err(TableError::Damaged) => return Err(named(key!("%{name} is damaged."))),
        Err(TableError::NotATable) => {
            return Err(named(key!("%{name} is not a plot style table (.ctb).")))
        }
        Ok(_) => {}
    }
    if path
        .extension()
        .is_none_or(|e| !e.eq_ignore_ascii_case("ctb"))
    {
        return Err(named(key!("%{name} is not a plot style table (.ctb).")));
    }
    let not_copied = |why: std::io::Error| {
        Wording::new(
            key!("%{name} could not be copied to LoriCAD's folder: %{error}"),
            &[("name", &name), ("error", &why.to_string())],
        )
    };
    let Some(own) = &folders.styles else {
        return Err(not_copied(std::io::ErrorKind::NotFound.into()));
    };
    let here = path.parent();
    if [&folders.drawing, &folders.styles]
        .iter()
        .any(|f| f.as_deref() == here)
    {
        return Ok(name);
    }
    let copy = own.join(&name);
    if copy.exists() {
        let same = std::fs::read(&copy).ok() == std::fs::read(path).ok();
        if !same {
            return Err(Wording::new(
                key!("LoriCAD's folder already has another table called %{name}. Rename yours, or replace the one in %{folder}."),
                &[("name", &name), ("folder", &own.display().to_string())],
            ));
        }
    } else {
        std::fs::create_dir_all(own).map_err(not_copied)?;
        std::fs::copy(path, &copy).map_err(not_copied)?;
    }
    Ok(name)
}

impl AppState {
    /// Where a plot of the active drawing finds its files.
    pub(crate) fn plot_folders(&self) -> PlotFolders {
        PlotFolders {
            drawing: self.xref_host_dir().map(PathBuf::from),
            styles: Location::PlotStyles.resolve(&self.settings),
        }
    }

    /// Read the tables again, for a dialog that opens.
    pub(crate) fn read_plot_tables(&mut self) {
        self.command_dialogs.plot_tables = TableList::read(&self.plot_folders());
    }

    /// Ask for a `.ctb` file, add it to LoriCAD's folder and use it in the
    /// dialog that is open.
    pub fn add_plot_table(&mut self) {
        self.ask_file(Self::choose_plot_table);
    }

    fn choose_plot_table(&mut self, pass: crate::picker::Cleared) {
        let title = rust_i18n::t!("Add a Plot Style Table");
        let picked = self.picker.with(pass).open_file(&title, None, ctb_filter());
        let Some(path) = picked else {
            return;
        };
        let folders = self.plot_folders();
        let added = add(&path, &folders);
        self.read_plot_tables();
        let name = match added {
            Ok(name) => name,
            Err(why) => {
                self.command_dialogs.plot_tables.problem = Some(why);
                return;
            }
        };
        // One of the same name beside the drawing is found before it.
        let beside = folders.drawing.as_ref().map(|d| d.join(&name));
        if beside.is_some_and(|b| b != path && b.exists()) {
            self.command_dialogs.plot_tables.problem = Some(Wording::new(
                key!(
                    "%{name} was added, but the drawing's folder has its own, which is used first."
                ),
                &[("name", &name)],
            ));
        }
        if let Some(draft) = &mut self.command_dialogs.page_setup {
            choose(draft, &name);
        }
        if let Some(dialog) = &mut self.command_dialogs.plot {
            choose(&mut dialog.draft, &name);
            // The same name may now lead to a file: draw the preview again.
            (dialog.previewed, dialog.drawing) = (None, None);
        }
    }
}

#[cfg(test)]
#[path = "tables_tests.rs"]
mod tests;
