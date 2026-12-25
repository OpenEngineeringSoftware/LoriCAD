//! The plot options the Page Setup and Plot dialogs share.

use eframe::egui;
use loricad_core::plot_settings::flags;
use loricad_ui::widgets;
use rust_i18n::t;

use super::{controls_of, flag_checkbox, has_flag, set_flag, styles};
use crate::layouts::PageDraft;
use crate::plot_controls::tables::TableList;

/// The Plot dialog's: the plot style table, then the options. Returns whether
/// a table is to be added from a file.
pub(in crate::app) fn options_boxes(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut PageDraft,
    tables: &mut TableList,
) -> bool {
    let add = styles::style_box(ui, theme, draft, tables, false);
    ui.add_space(6.0);
    options_box(ui, theme, draft, false);
    add
}

/// The plot options in two columns. `full` adds the one that no 2D plot
/// applies (hiding), shown disabled.
pub(in crate::app) fn options_box(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut PageDraft,
    full: bool,
) {
    widgets::group_box(ui, theme, &t!("Options"), |ui| {
        let controls = controls_of(draft);
        ui.columns(2, |columns| {
            flag_checkbox(
                &mut columns[0],
                draft,
                flags::PRINT_LINEWEIGHTS,
                &t!("Plot lineweights"),
            );
            flag_checkbox(
                &mut columns[0],
                draft,
                flags::SCALE_LINEWEIGHTS,
                &t!("Scale lineweights"),
            );
            let mut paper_last = !has_flag(draft, flags::DRAW_VIEWPORTS_FIRST);
            let changed = columns[1]
                .add_enabled_ui(controls.can_paperspace_order, |ui| {
                    ui.checkbox(&mut paper_last, t!("Paperspace last"))
                        .changed()
                })
                .inner;
            if changed {
                set_flag(draft, flags::DRAW_VIEWPORTS_FIRST, !paper_last);
            }
            columns[1].add_enabled_ui(controls.can_paperspace_order, |ui| {
                flag_checkbox(
                    ui,
                    draft,
                    flags::PLOT_VIEWPORT_BORDERS,
                    &t!("Viewport borders"),
                );
            });
            flag_checkbox(
                &mut columns[0],
                draft,
                flags::PLOT_PLOT_STYLES,
                &t!("Use plot styles"),
            );
            if full {
                columns[1]
                    .add_enabled_ui(controls.can_hide_paperspace, |ui| {
                        flag_checkbox(ui, draft, flags::PLOT_HIDDEN, &t!("Hide paperspace"));
                    })
                    .response
                    .on_disabled_hover_text(t!("There are no hidden lines to remove in 2D."));
            }
        });
    });
}
