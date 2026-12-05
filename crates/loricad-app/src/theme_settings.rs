//! The Appearance page of the Settings dialog: the palette, the interface
//! scale and the colours the canvas paints with. Edits the draft like the other pages.

use eframe::egui;
use loricad_canvas::{CanvasStyle, Crosshair, Space};
use loricad_core::LayoutId;
use loricad_ui::{widgets, Palette, Theme};
use rust_i18n::t;

use crate::canvas_style::{canvas_style, contrast};
use crate::colour_row;
use crate::mark_colours::{Mark, MarkColours};
use crate::settings::{Settings, UI_SCALES};
use crate::theme_preview::preview;

/// The warning shown beside a colour that is hard to see, and what a click
/// on it does.
fn hard_to_see(click: &str) -> String {
    format!(
        "{}
{click}",
        t!("May be difficult to see against the background")
    )
}

/// Colours: the palette, the crosshair, then for the Model tab and for
/// layouts in turn the background (or paper) and each mark.
pub fn page(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    let colors = Theme::with_palette(draft.palette).colors;
    let sheet = Space::Paper(LayoutId(1));
    let (model, layout) = (
        canvas_style(&colors, Space::Model, draft),
        canvas_style(&colors, sheet, draft),
    );
    let id = egui::Id::unique("theme_context");
    let mut layouts: bool = ui.data_mut(|d| d.get_temp(id)).unwrap_or(false);
    let faint = draft.crosshair_color.is_some_and(|[r, g, b]| {
        let c = egui::Color32::from_rgb(r, g, b);
        contrast(c, model.background) < 3.0 || contrast(c, layout.background) < 3.0
    });
    ui.columns(2, |cols| {
        // Left: the colours of one kind of space, chosen above them.
        cols[0].horizontal(|ui| {
            ui.selectable_value(&mut layouts, false, t!("Model space"));
            ui.selectable_value(&mut layouts, true, t!("Layouts"));
        });
        cols[0].data_mut(|d| d.insert_temp(id, layouts));
        let (now, space) = if layouts {
            (layout.clone(), sheet)
        } else {
            (model.clone(), Space::Model)
        };
        let mut plain = draft.clone();
        *marks_of(&mut plain, layouts) = MarkColours::default();
        let derived = canvas_style(&colors, space, &plain);
        widgets::group_box(&mut cols[0], theme, &t!("Colours"), |ui| {
            let [r, g, b, _] = colors.canvas_bg.to_array();
            let background = (!layouts).then_some((&mut draft.model_background, [r, g, b]));
            let marks = if layouts {
                &mut draft.layout_marks
            } else {
                &mut draft.model_marks
            };
            mark_rows(ui, theme, background, marks, &derived, &now);
        });
        // Right: what is not per space, and a sample of the draft.
        widgets::group_box(&mut cols[1], theme, &t!("Color theme"), |ui| {
            for palette in Palette::ALL {
                ui.radio_value(
                    &mut draft.palette,
                    palette,
                    loricad_ui::i18n::tr(palette.label()),
                );
            }
        });
        cols[1].add_space(6.0);
        widgets::group_box(&mut cols[1], theme, &t!("Interface scale"), |ui| {
            ui.horizontal(|ui| {
                widgets::field_label(ui, theme, &t!("Scale user interface elements to"));
                widgets::dropdown(
                    ui,
                    theme,
                    "ui_scale",
                    &format!("{}%", draft.ui_scale_percent),
                    90.0,
                    |ui| {
                        for percent in UI_SCALES {
                            ui.selectable_value(
                                &mut draft.ui_scale_percent,
                                percent,
                                format!("{percent}%"),
                            );
                        }
                    },
                );
            });
        });
        cols[1].add_space(6.0);
        widgets::group_box(&mut cols[1], theme, &t!("Crosshair colour"), |ui| {
            let [r, g, b, _] = Crosshair::OFF_WHITE.to_array();
            let warn = faint.then(|| hard_to_see(&t!("Click to use the automatic colour.")));
            let fix = colour_row::row(
                ui,
                theme,
                &mut draft.crosshair_color,
                [r, g, b],
                &t!("Automatic"),
                &t!("Choose the crosshair colour"),
                warn.as_deref(),
            );
            if fix {
                draft.crosshair_color = None;
            }
        });
        if layouts {
            cols[1].add_space(6.0);
            crate::paper_colour::settings_group(&mut cols[1], theme, draft);
        }
        cols[1].add_space(6.0);
        preview(&mut cols[1], &now, draft.crosshair().color);
    });
}

fn marks_of(settings: &mut Settings, layouts: bool) -> &mut MarkColours {
    if layouts {
        &mut settings.layout_marks
    } else {
        &mut settings.model_marks
    }
}

/// One row for each mark: its name, then its colour, with a warning sign when
/// the colour the user set is hard to see on the background.
fn mark_rows(
    ui: &mut egui::Ui,
    theme: &Theme,
    background: Option<(&mut Option<[u8; 3]>, [u8; 3])>,
    marks: &mut MarkColours,
    derived: &CanvasStyle,
    now: &CanvasStyle,
) {
    egui::Grid::new("mark_colours").show(ui, |ui| {
        if let Some((value, default)) = background {
            ui.label(t!("Background"));
            colour_row::row(
                ui,
                theme,
                value,
                default,
                &t!("Default"),
                &t!("Choose model space background colour"),
                None,
            );
            ui.end_row();
        }
        for mark in Mark::ALL {
            let warn = marks
                .hard_to_see(mark, now)
                .then(|| hard_to_see(&t!("Click to adjust it.")));
            ui.label(mark.label());
            let fix = colour_row::row(
                ui,
                theme,
                marks.get_mut(mark),
                MarkColours::default_of(mark, derived),
                &t!("Default"),
                &t!("Choose a colour"),
                warn.as_deref(),
            );
            if fix {
                marks.adjust(mark, now.background);
            }
            ui.end_row();
        }
    });
}
