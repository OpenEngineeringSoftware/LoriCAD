//! What -PLOT asks about plot styles, as AutoCAD does: whether to plot with
//! them, then the table's name.

use loricad_commands::{Cancelled, Editor};
use loricad_core::plot::StyleTable;
use loricad_core::plot_settings::flags;
use loricad_core::PlotSettings;
use loricad_files::PlotFolders;
use loricad_ui::key;

use crate::plot_controls::tables::{remarks, TableList};
use crate::plot_line::{set_flag, text, yes_no};
use crate::plot_line_said::{refuse, say_names, NO_STYLE_TABLE};

/// What is typed for no table, as in AutoCAD.
const NO_TABLE: &str = ".";

/// The table a typed name means, as a page setup keeps it: a built-in one or
/// a file in any case, with or without `.ctb`; the drawing's own (`current`);
/// empty for none.
fn resolve_table(typed: &str, current: &str, tables: &TableList) -> Option<String> {
    let typed = typed.trim();
    if typed == NO_TABLE {
        return Some(String::new());
    }
    if typed.eq_ignore_ascii_case(current.trim()) {
        return Some(current.to_owned());
    }
    [typed.to_owned(), format!("{typed}.ctb")]
        .iter()
        .find_map(|name| tables.stored_name(name))
}

pub(crate) fn ask_styles(
    ed: &Editor,
    plot: &mut PlotSettings,
    folders: &PlotFolders,
) -> Result<(), Cancelled> {
    let on = yes_no(
        ed,
        key!("Plot with plot styles?"),
        plot.flags & flags::PLOT_PLOT_STYLES != 0,
    )?;
    set_flag(plot, flags::PLOT_PLOT_STYLES, on);
    if !on {
        return Ok(());
    }
    let tables = TableList::read(folders);
    let current = plot.style_sheet.clone();
    let shown = if current.trim().is_empty() {
        NO_TABLE
    } else {
        &current
    };
    loop {
        let message = key!("Enter plot style table name or [?] (enter . for none)");
        let answer = text(ed, message, shown)?;
        if answer == "?" {
            let mut names: Vec<String> = (StyleTable::BUILT_IN.iter())
                .map(|t| t.file_name().to_owned())
                .chain(tables.others().map(str::to_owned))
                .collect();
            if !current.trim().is_empty() && tables.stored_name(&current).is_none() {
                names.push(current.clone());
            }
            say_names(ed, key!("Plot style tables: %{names}"), &names);
        } else if let Some(name) = resolve_table(&answer, &current, &tables) {
            for remark in remarks(&name, &tables.find(&name)) {
                ed.say(remark);
            }
            plot.style_sheet = name;
            return Ok(());
        } else {
            refuse(ed, NO_STYLE_TABLE, &answer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_is_found_with_or_without_its_extension_in_any_case() {
        let named = |typed| resolve_table(typed, "Bureau.ctb", &TableList::default());
        assert_eq!(named("Monochrome"), Some("monochrome.ctb".into()));
        assert_eq!(named(" GRAYSCALE.CTB "), Some("grayscale.ctb".into()));
        assert_eq!(named("."), Some(String::new()));
        assert_eq!(named("bureau.ctb"), Some("Bureau.ctb".into()));
        for unknown in ["", "office.ctb", "monochrome.stb"] {
            assert_eq!(named(unknown), None, "{unknown:?}");
        }
    }
}
