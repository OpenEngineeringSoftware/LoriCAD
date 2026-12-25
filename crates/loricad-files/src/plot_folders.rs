//! The folders a plot reads from, and the plot style tables in them.
//!
//! A drawing keeps only the name of its table. The file is looked for beside
//! the drawing, then in LoriCAD's own folder. The name comes from the drawing,
//! so it is only ever compared with the names in those folders, never made
//! into a path.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use loricad_core::plot::{PenTable, PlotSpace, StyleTable};
use loricad_core::Document;

use crate::ctb::{read_ctb, TableError, MAX_FILE};

/// The most tables listed from a folder.
const MAX_LISTED: usize = 500;

/// Where a plot finds the files its drawing names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlotFolders {
    /// The drawing's own folder: pictures by a relative path, and tables.
    pub drawing: Option<PathBuf>,
    /// LoriCAD's folder of plot style tables.
    pub styles: Option<PathBuf>,
}

/// What the name of a plot style table leads to.
#[derive(Clone, Debug, PartialEq)]
pub enum NamedTable {
    /// One of LoriCAD's own, or none. A file with the name of a built-in
    /// table counts as it while nothing in it was changed.
    BuiltIn(StyleTable),
    File {
        path: PathBuf,
        pens: PenTable,
    },
    /// No such file.
    Missing,
    /// A `.stb`: a style for each layer and object, which no plot applies yet.
    ByName,
    Unreadable {
        path: PathBuf,
        why: TableError,
    },
}

/// The name and extension of a plot style table.
pub fn ctb_filter() -> (&'static str, &'static [&'static str]) {
    ("Plot style table", &["ctb"])
}

/// The table in the file at `path`.
pub fn read_table(path: &Path) -> Result<PenTable, TableError> {
    let file = fs::File::open(path).map_err(|_| TableError::Unavailable)?;
    let mut bytes = Vec::new();
    (file.take(MAX_FILE + 1).read_to_end(&mut bytes)).map_err(|_| TableError::Unavailable)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(TableError::NotATable);
    }
    read_ctb(&bytes)
}

fn has_extension(name: &str, extension: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(extension))
}

/// The `.ctb` files of `folder`, by name.
fn files_in(folder: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<_> = (entries.flatten())
        .filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry.path())))
        .filter(|(name, path)| has_extension(name, "ctb") && path.is_file())
        .take(MAX_LISTED)
        .collect();
    found.sort_by_key(|(name, _)| name.to_lowercase());
    found
}

impl PlotFolders {
    /// The files that can be used, the drawing's folder first; a name found
    /// there hides the same one in LoriCAD's.
    pub fn table_files(&self) -> Vec<(String, PathBuf)> {
        let mut all: Vec<(String, PathBuf)> = Vec::new();
        for folder in [&self.drawing, &self.styles].into_iter().flatten() {
            for (name, path) in files_in(folder) {
                if !all.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name)) {
                    all.push((name, path));
                }
            }
        }
        all
    }

    /// The table a page setup calls `name`.
    pub fn table(&self, name: &str) -> NamedTable {
        let name = name.trim();
        // Without a table there is nothing to look for in the folders.
        if name.is_empty() {
            return NamedTable::BuiltIn(StyleTable::None);
        }
        let files = self.table_files();
        let file = files.iter().find(|(n, _)| n.eq_ignore_ascii_case(name));
        table_of(name, file.map(|(_, path)| path.as_path()))
    }

    /// The pens the plot of `space` needs from a file, if its page setup
    /// names a table that is in one.
    pub fn pens(&self, document: &Document, space: PlotSpace) -> Option<PenTable> {
        let settings = match space {
            PlotSpace::Model => document.model_plot(),
            PlotSpace::Layout(id) => &document.layout(id)?.plot,
        };
        match self.table(&settings.style_sheet) {
            NamedTable::File { pens, .. } => Some(pens),
            _ => None,
        }
    }
}

/// What `name` is, with the file found for it.
pub fn table_of(name: &str, file: Option<&Path>) -> NamedTable {
    let built_in = StyleTable::named(name);
    match (file.map(|path| (path, read_table(path))), built_in) {
        (Some((_, Ok(pens))), own) if pens.same_as_built_in() == Some(own) => {
            NamedTable::BuiltIn(own)
        }
        (Some((path, Ok(pens))), _) => NamedTable::File {
            path: path.to_owned(),
            pens,
        },
        (Some((path, Err(why))), StyleTable::Unknown) => NamedTable::Unreadable {
            path: path.to_owned(),
            why,
        },
        (None, StyleTable::Unknown) if has_extension(name, "stb") => NamedTable::ByName,
        (None, StyleTable::Unknown) => NamedTable::Missing,
        // A built-in table does not need its file.
        (_, own) => NamedTable::BuiltIn(own),
    }
}

#[cfg(test)]
#[path = "plot_folders_tests.rs"]
mod tests;
