//! The plot style table of a page setup: the built-in ones by what they do,
//! the files by their names, and one from the drawing that is not found.

use eframe::egui;
use loricad_core::plot::StyleTable;
use loricad_core::plot_settings::flags;
use loricad_files::NamedTable;
use loricad_ui::i18n::{tr, tr_in};
use loricad_ui::{key, widgets};
use rust_i18n::t;

use super::{controls_of, flag_checkbox, has_flag};
use crate::layouts::PageDraft;
use crate::message_language::shown;
use crate::plot_controls::tables::{choose, remarks, unusable, TableList};

/// What a built-in table is called in the list; nothing for one that is not.
fn label(table: StyleTable) -> Option<&'static str> {
    Some(match table {
        StyleTable::None => key!("plot style table: None"),
        StyleTable::Acad => key!("In color (acad.ctb)"),
        StyleTable::Monochrome => key!("Black and white (monochrome.ctb)"),
        StyleTable::Grayscale => key!("Grayscale (grayscale.ctb)"),
        StyleTable::Unknown => return None,
    })
}

/// What the table called `name` is called in the list. An office's own
/// version of a built-in one may do anything, so it goes by its file name.
fn shown_name(name: &str, tables: &TableList) -> String {
    match tables.find(name) {
        NamedTable::BuiltIn(table) => label(table).map(tr_in).unwrap_or_default().into_owned(),
        _ => name.to_owned(),
    }
}

/// What the user should know about the table chosen, and whether it is an
/// error.
fn about(draft: &PageDraft, tables: &TableList) -> (Vec<String>, bool) {
    let name = &draft.plot.style_sheet;
    let table = tables.find(name);
    if table == NamedTable::BuiltIn(StyleTable::None) {
        (Vec::new(), false)
    } else if !has_flag(draft, flags::PLOT_PLOT_STYLES) {
        let off = t!("Not applied: \"Use plot styles\" is off.").into_owned();
        (vec![off], false)
    } else {
        let said = remarks(name, &table).iter().map(shown).collect();
        (said, unusable(&table))
    }
}

/// The list and the button that adds a file to it. Returns whether the
/// button was pressed.
fn table_row(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut PageDraft,
    tables: &mut TableList,
) -> bool {
    let current = draft.plot.style_sheet.trim().to_owned();
    let mut chosen = None;
    let row = egui::vec2(ui.available_width(), theme.control_height);
    let from_right = egui::Layout::right_to_left(egui::Align::Center);
    let add = ui.allocate_ui_with_layout(row, from_right, |ui| {
        let add = widgets::secondary_button(ui, theme, &t!("Add..."))
            .on_hover_text(t!(
                "Copy a .ctb file, such as one from AutoCAD's Plot Styles folder, to LoriCAD's folder and use it."
            ))
            .clicked();
        let (selected, width) = (shown_name(&current, tables), ui.available_width());
        // A long file name is cut short: it would widen the dialog.
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        widgets::dropdown(ui, theme, "plot_style_table", &selected, width, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            let known = tables.stored_name(&current).is_some() || current.is_empty();
            if !known {
                // The drawing's own stays in the list while it is the choice.
                let _ = ui.selectable_label(true, &selected);
            }
            let built_in = [StyleTable::None].into_iter().chain(StyleTable::BUILT_IN);
            let built_in = built_in.map(|table| -> &str { table.file_name() });
            for name in built_in.chain(tables.others()) {
                let picked = current.eq_ignore_ascii_case(name);
                let text = shown_name(name, tables);
                if ui.selectable_label(picked, text).clicked() {
                    chosen = Some(name.to_owned());
                }
            }
        });
        add
    });
    if let Some(name) = chosen {
        choose(draft, &name);
        tables.problem = None;
    }
    add.inner
}

/// `full` adds "Display plot styles", which no layout does yet, shown
/// disabled. Returns whether a table is to be added from a file.
pub(super) fn style_box(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut PageDraft,
    tables: &mut TableList,
    full: bool,
) -> bool {
    let mut add = false;
    widgets::group_box(ui, theme, &t!("Plot style table (pen assignments)"), |ui| {
        add = table_row(ui, theme, draft, tables);
        let (lines, error) = about(draft, tables);
        for line in lines {
            let mut text = egui::RichText::new(line).small();
            if error {
                text = text.color(ui.visuals().error_fg_color);
            }
            ui.label(text);
        }
        if let Some(problem) = &tables.problem {
            ui.colored_label(ui.visuals().error_fg_color, shown(problem));
        }
        if full {
            let shows = controls_of(draft).can_display_styles;
            ui.add_enabled_ui(shows, |ui| {
                flag_checkbox(
                    ui,
                    draft,
                    flags::SHOW_PLOT_STYLES,
                    &t!("Display plot styles"),
                );
            })
            .response
            .on_disabled_hover_text(tr(key!(
                "Plot styles are applied when plotting and in the plot preview, not on the screen."
            )));
        }
    });
    add
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::page_setup_dialog::boxes::set_flag;
    use loricad_core::{LayoutId, PlotSettings};

    fn draft(table: &str, on: bool) -> PageDraft {
        let mut plot = PlotSettings::for_layout(297.0, 210.0);
        plot.style_sheet = table.into();
        let mut draft = PageDraft {
            space: loricad_core::plot::PlotSpace::Layout(LayoutId(1)),
            name: "A".into(),
            width: 297.0,
            height: 210.0,
            plot,
            kept_scale: (1.0, 1.0),
            own_scale: false,
        };
        set_flag(&mut draft, flags::PLOT_PLOT_STYLES, on);
        draft
    }

    #[test]
    fn choosing_a_table_applies_it_and_none_leaves_the_option() {
        let mut d = draft("", false);
        choose(&mut d, StyleTable::Monochrome.file_name());
        assert_eq!(d.plot.style_sheet, "monochrome.ctb");
        assert_eq!(StyleTable::in_use(&d.plot), StyleTable::Monochrome);
        let mut d = draft("bureau.ctb", false);
        choose(&mut d, StyleTable::None.file_name());
        assert_eq!(d.plot.style_sheet, "");
        assert!(!has_flag(&d, flags::PLOT_PLOT_STYLES));
    }

    #[test]
    fn a_table_that_does_nothing_says_why() {
        let none = TableList::default();
        let about = |table, on| about(&draft(table, on), &none);
        assert_eq!(about("", false), (Vec::new(), false));
        assert_eq!(about("monochrome.ctb", true), (Vec::new(), false));
        let off = about("monochrome.ctb", false);
        let missing = about("bureau.ctb", true);
        let by_name = about("bureau.stb", true);
        assert!([&off, &missing, &by_name]
            .iter()
            .all(|said| said.0.len() == 1));
        assert_eq!([off.1, missing.1, by_name.1], [false, true, true]);
        assert!(off != missing && missing != by_name);
        assert_eq!(about("bureau.ctb", false), off);
    }
}
