//! The groups of controls the Page Setup and Plot dialogs share.

use eframe::egui;
use loricad_core::{paper_size, paper_size_name, PlotArea, PlotRotation, PAPER_SIZES};
use loricad_ui::widgets;

use loricad_core::plot_settings::{DEVICE_PDF, DEVICE_SVG};

use crate::layouts::PageDraft;
use crate::plot_controls::control_state;
use loricad_ui::i18n::{tr, tr_in};
use loricad_ui::key;
use rust_i18n::t;

const CUSTOM: &str = key!("Custom");

/// Where the plot puts the drawing: the offset from the printable corner of
/// the page as it is read, and paper millimetres per drawing unit
/// (`loricad_core::plot::placed`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app) struct Placed {
    pub origin: loricad_core::Point,
    pub scale: f64,
}

mod margins;
mod options;
mod paper_unit;
mod scale_offset;
mod stored;
mod styles;

pub(in crate::app) use options::{options_box, options_boxes};
pub(in crate::app) use paper_unit::PaperUnit;
pub(in crate::app) use stored::shade_box;

/// What can be edited, for the setup being edited.
fn controls_of(draft: &PageDraft) -> crate::plot_controls::PlotControlState {
    control_state(
        &draft.plot,
        draft.space == loricad_core::plot::PlotSpace::Model,
    )
}

/// Page Setup's left column: the device, the paper and what is plotted.
pub(in crate::app) fn left_column(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut PageDraft,
    placed: Option<Placed>,
    in_mm: bool,
) {
    widgets::group_box(ui, theme, &t!("Printer/plotter"), |ui| {
        let shown = if draft.plot.device_name == "none_device" {
            key!("None").to_owned()
        } else {
            draft.plot.device_name.clone()
        };
        widgets::dropdown(
            ui,
            theme,
            "plot_device",
            &tr(&shown),
            ui.available_width(),
            |ui| {
                for (name, stored) in [
                    (key!("None"), "none_device"),
                    (DEVICE_PDF, DEVICE_PDF),
                    (DEVICE_SVG, DEVICE_SVG),
                ] {
                    if ui
                        .selectable_label(draft.plot.device_name == stored, tr(name))
                        .clicked()
                    {
                        draft.plot.device_name = stored.into();
                    }
                }
            },
        );
        ui.small(t!("System printers are chosen in the Plot dialog."));
    });
    ui.add_space(6.0);
    paper_box(ui, theme, draft);
    ui.add_space(6.0);
    let file = [DEVICE_PDF, DEVICE_SVG].contains(&draft.plot.device_name.as_str());
    plot_box(ui, theme, draft, None, file, (placed, in_mm));
}

/// Page Setup's right column: the options, the plot style table, and what is
/// stored but not applied yet. Returns whether a table is to be added from a
/// file.
pub(in crate::app) fn right_column(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut PageDraft,
    tables: &mut crate::plot_controls::tables::TableList,
) -> bool {
    options_box(ui, theme, draft, true);
    ui.add_space(6.0);
    let add = styles::style_box(ui, theme, draft, tables, true);
    ui.add_space(6.0);
    shade_box(ui, theme, draft);
    add
}

/// Whether the sheet is a size of its own rather than a named paper.
fn is_custom(draft: &PageDraft) -> bool {
    draft.plot.canonical_media_name == CUSTOM
        || paper_size_name(draft.width, draft.height).is_none()
}

/// The paper: its name and size on one line, which way up it is on the next.
pub(in crate::app) fn paper_box(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut PageDraft,
) {
    widgets::group_box(ui, theme, &t!("Paper"), |ui| {
        let custom = is_custom(draft);
        let landscape = draft.width >= draft.height;
        let unit = PaperUnit::of(&draft.plot);
        let current = if custom {
            CUSTOM
        } else {
            paper_size_name(draft.width, draft.height).unwrap_or(CUSTOM)
        };
        ui.horizontal(|ui| {
            widgets::dropdown(ui, theme, "paper_size", &tr(current), 130.0, |ui| {
                for (name, ..) in PAPER_SIZES {
                    if ui
                        .selectable_label(!custom && *name == current, tr(name))
                        .clicked()
                    {
                        if let Some((w, h)) = paper_size(name, landscape) {
                            (draft.width, draft.height) = (w, h);
                            draft.plot.canonical_media_name = (*name).into();
                        }
                    }
                }
                if ui.selectable_label(custom, tr(CUSTOM)).clicked() {
                    draft.plot.canonical_media_name = CUSTOM.into();
                }
            });
            if custom {
                unit.field(ui, theme, &mut draft.width, false, 1.0, 64.0);
                ui.label("×");
                unit.field(ui, theme, &mut draft.height, true, 1.0, 74.0);
            } else {
                // As the page is read: 297 × 210 for landscape A4, even when
                // the paper feeds portrait and the plot is turned on it.
                let (width, height, _) = draft.page_as_read();
                ui.label(
                    egui::RichText::new(unit.size_text(width, height))
                        .color(theme.colors.text_weak),
                );
            }
        });
        orientation_row(ui, draft);
    });
}

/// Portrait or landscape, and upside-down.
fn orientation_row(ui: &mut egui::Ui, draft: &mut PageDraft) {
    let quarter = matches!(
        draft.plot.rotation,
        PlotRotation::CounterClockwise90 | PlotRotation::Clockwise90
    );
    // What lies across the page: the sheet's shape, turned by a quarter turn
    // if the plot is.
    let landscape = (draft.width >= draft.height) != quarter;
    ui.horizontal(|ui| {
        let (portrait_clicked, landscape_clicked) = (
            ui.radio(!landscape, t!("Portrait")).clicked(),
            ui.radio(landscape, t!("Landscape")).clicked(),
        );
        if (portrait_clicked && landscape) || (landscape_clicked && !landscape) {
            turn_page(draft);
        }
        let mut upside = matches!(
            draft.plot.rotation,
            PlotRotation::Degrees180 | PlotRotation::Clockwise90
        );
        if ui.checkbox(&mut upside, t!("Upside-down")).changed() {
            draft.plot.rotation = match (draft.plot.rotation, upside) {
                (PlotRotation::Degrees0 | PlotRotation::Degrees180, true) => {
                    PlotRotation::Degrees180
                }
                (PlotRotation::Degrees0 | PlotRotation::Degrees180, false) => {
                    PlotRotation::Degrees0
                }
                (_, true) => PlotRotation::Clockwise90,
                (_, false) => PlotRotation::CounterClockwise90,
            };
        }
    });
}

/// What is plotted and how big: the area, the scale and the offset as one
/// form, a caption and its controls on each row.
/// With `pick`, a Window area gets a Pick button that sets it to true.
/// For a `file` device (PDF, SVG) the margins can be changed; a printer's
/// are only shown. `placed` is where the plot puts the drawing, shown in the
/// offset and scale fields that Center and Fit turn off. `in_mm` is the
/// setting "Layouts always in mm".
pub(in crate::app) fn plot_box(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut PageDraft,
    pick: Option<&mut bool>,
    file: bool,
    (placed, in_mm): (Option<Placed>, bool),
) {
    widgets::group_box(ui, theme, &t!("Plot"), |ui| {
        let controls = controls_of(draft);
        egui::Grid::new("plot_form")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                widgets::field_label(ui, theme, &tr_in(key!("plot: Area")));
                let window = matches!(draft.plot.area, PlotArea::Window { .. });
                // The button first, from the right: the dropdown takes the rest.
                let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(
                    size,
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        if let (Some(pick), true) = (pick, window) {
                            if widgets::secondary_button(ui, theme, &t!("Pick")).clicked() {
                                *pick = true;
                            }
                        }
                        let room = ui.available_width();
                        area_dropdown(ui, theme, draft, room);
                    },
                );
                ui.end_row();
                if let PlotArea::Window { first, second } = &mut draft.plot.area {
                    for (caption, point) in
                        [(key!("plot: From"), first), (key!("plot: To"), second)]
                    {
                        widgets::field_label(ui, theme, &tr_in(caption));
                        ui.horizontal(|ui| {
                            widgets::number_field_width(ui, theme, &mut point.x, "", 1.0, 90.0);
                            widgets::number_field_width(ui, theme, &mut point.y, "", 1.0, 90.0);
                        });
                        ui.end_row();
                    }
                }
                scale_offset::scale_rows(ui, theme, draft, &controls, (placed, in_mm));
                widgets::field_label(ui, theme, &tr_in(key!("plot: Offset")));
                scale_offset::offset_row(ui, theme, draft, &controls, placed);
                ui.end_row();
                if file {
                    margins::margins_row(ui, theme, draft);
                    ui.end_row();
                }
            });
        if !file {
            margins::printer_margins(ui, draft);
        }
    });
}

fn area_dropdown(ui: &mut egui::Ui, theme: &loricad_ui::Theme, draft: &mut PageDraft, width: f32) {
    let current = area_name(&draft.plot.area);
    widgets::dropdown(ui, theme, "plot_area", &tr(current), width, |ui| {
        // Display and named views cannot be plotted yet, so they are not
        // offered; a model has no sheet to plot and no limits.
        let model = draft.space == loricad_core::plot::PlotSpace::Model;
        let choices: &[&str] = if model {
            &[key!("Extents"), key!("Window")]
        } else {
            &[
                key!("Layout"),
                key!("Extents"),
                key!("Limits"),
                key!("Window"),
            ]
        };
        for name in choices {
            if ui.selectable_label(*name == current, tr(name)).clicked() {
                draft.plot.area = match *name {
                    "Extents" => PlotArea::Extents,
                    "Limits" => PlotArea::Limits,
                    "Window" => PlotArea::Window {
                        first: loricad_core::Point::new(0.0, 0.0),
                        second: loricad_core::Point::new(draft.width, draft.height),
                    },
                    _ => PlotArea::Layout,
                };
            }
        }
    });
}

/// Turn the page a quarter: swap the sheet's sides, or, when the plot is
/// already turned on the sheet, undo that turn (keeping upside-down). The
/// margins stay with the edges of the page as it is read.
fn turn_page(draft: &mut PageDraft) {
    let (.., read) = draft.page_as_read();
    match draft.plot.rotation {
        PlotRotation::CounterClockwise90 => draft.plot.rotation = PlotRotation::Degrees0,
        PlotRotation::Clockwise90 => draft.plot.rotation = PlotRotation::Degrees180,
        _ => std::mem::swap(&mut draft.width, &mut draft.height),
    }
    margins::set_as_read(draft, read);
}

pub(super) fn area_name(area: &PlotArea) -> &'static str {
    match area {
        PlotArea::Display => key!("Display"),
        PlotArea::Extents => key!("Extents"),
        PlotArea::Limits => key!("Limits"),
        PlotArea::View(_) => key!("View"),
        PlotArea::Window { .. } => key!("Window"),
        PlotArea::Layout => key!("Layout"),
    }
}

pub(super) fn has_flag(draft: &PageDraft, flag: u16) -> bool {
    draft.plot.flags & flag != 0
}
pub(super) fn set_flag(draft: &mut PageDraft, flag: u16, on: bool) {
    if on {
        draft.plot.flags |= flag;
    } else {
        draft.plot.flags &= !flag;
    }
}
pub(super) fn flag_checkbox(ui: &mut egui::Ui, draft: &mut PageDraft, flag: u16, label: &str) {
    let mut on = has_flag(draft, flag);
    if ui.checkbox(&mut on, label).changed() {
        set_flag(draft, flag, on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::{LayoutId, PlotSettings};

    fn draft(width: f64, height: f64, rotation: PlotRotation) -> PageDraft {
        let mut plot = PlotSettings::for_layout(width, height);
        plot.rotation = rotation;
        PageDraft {
            space: loricad_core::plot::PlotSpace::Layout(LayoutId(1)),
            name: "A".into(),
            width,
            height,
            plot,
            kept_scale: (1.0, 1.0),
            own_scale: false,
        }
    }

    #[test]
    fn turning_the_page_swaps_the_sheet_and_never_also_rotates_the_plot() {
        let mut d = draft(420.0, 297.0, PlotRotation::Degrees0);
        turn_page(&mut d);
        assert_eq!(
            (d.width, d.height, d.plot.rotation),
            (297.0, 420.0, PlotRotation::Degrees0)
        );
    }

    #[test]
    fn a_plot_already_turned_on_the_sheet_is_turned_back_first() {
        let mut d = draft(420.0, 297.0, PlotRotation::CounterClockwise90);
        turn_page(&mut d);
        assert_eq!((d.width, d.plot.rotation), (420.0, PlotRotation::Degrees0));
        let mut d = draft(420.0, 297.0, PlotRotation::Clockwise90);
        turn_page(&mut d);
        assert_eq!(d.plot.rotation, PlotRotation::Degrees180);
    }
}
