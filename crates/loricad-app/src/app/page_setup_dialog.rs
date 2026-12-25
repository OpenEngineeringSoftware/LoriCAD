//! Page Setup (PAGESETUP), editing a complete per-layout plot-settings draft.

use eframe::egui;
use loricad_ui::widgets;

use super::LoriCADApp;
use crate::layouts::PageDraft;

pub(in crate::app) mod boxes;
mod preview;

use boxes::{left_column, right_column};
use rust_i18n::t;

const WIDTH: f32 = 1040.0;

enum Choice {
    Ok,
    Cancel,
}

impl LoriCADApp {
    pub(super) fn page_setup_window(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.state.command_dialogs.page_setup.take() else {
            return;
        };
        let theme = &self.theme;
        let (mut open, mut choice) = (true, None);
        let error_id = egui::Id::unique("page_setup_error");
        let error: Option<String> = ctx.data(|d| d.get_temp(error_id));
        let placed = placed_of(ctx, self.state.session().document(), &draft);
        let in_mm = self.state.settings.layouts_in_mm;
        let tables = &mut self.state.command_dialogs.plot_tables;
        let mut add_table = false;
        widgets::dialog(
            ctx,
            theme,
            &loricad_ui::i18n::tr("Page Setup"),
            &mut open,
            WIDTH,
            |ui| {
                ui.horizontal(|ui| {
                    widgets::field_label(ui, theme, &t!("Layout name:"));
                    ui.add_enabled_ui(draft.space != loricad_core::plot::PlotSpace::Model, |ui| {
                        widgets::text_field(ui, theme, &mut draft.name, &t!("Layout name"));
                    });
                });
                ui.add_space(6.0);
                // Three equal columns, each a whole number of points wide: a
                // fraction of a point made a column's content round up past it,
                // and the dialog with it.
                ui.horizontal_top(|ui| {
                    let gaps = 2.0 * ui.spacing().item_spacing.x;
                    let column = ((ui.available_width() - gaps) / 3.0).floor();
                    ui.vertical(|ui| {
                        ui.set_width(column);
                        left_column(ui, theme, &mut draft, placed, in_mm);
                    });
                    ui.vertical(|ui| {
                        ui.set_width(column);
                        add_table = right_column(ui, theme, &mut draft, tables);
                    });
                    ui.vertical(|ui| {
                        ui.set_width(column);
                        preview_column(ui, theme, &draft);
                    });
                });
                if let Some(why) = &error {
                    ui.colored_label(ui.visuals().error_fg_color, why);
                }
                ui.horizontal(|ui| {
                    if widgets::primary_button(ui, theme, &t!("OK")).clicked() {
                        choice = Some(Choice::Ok);
                    }
                    if widgets::secondary_button(ui, theme, &t!("Cancel")).clicked() {
                        choice = Some(Choice::Cancel);
                    }
                });
            },
        );
        if !open {
            choice = Some(Choice::Cancel);
        }
        match choice {
            Some(Choice::Ok) => match self.state.set_page_setup(&draft) {
                Ok(()) => {
                    ctx.data_mut(|d| d.remove_temp::<String>(error_id));
                }
                Err(why) => {
                    ctx.data_mut(|d| d.insert_temp(error_id, why));
                    self.state.command_dialogs.page_setup = Some(draft);
                }
            },
            Some(Choice::Cancel) => {
                ctx.data_mut(|d| d.remove_temp::<String>(error_id));
            }
            None => self.state.command_dialogs.page_setup = Some(draft),
        }
        if add_table {
            self.state.add_plot_table();
        }
    }
}

/// Where the plot of `draft` puts the drawing, worked out again only when
/// the draft changes (Extents plots the drawing to find it).
fn placed_of(
    ctx: &egui::Context,
    document: &loricad_core::Document,
    draft: &PageDraft,
) -> Option<boxes::Placed> {
    type Kept = (PageDraft, Option<boxes::Placed>);
    let id = egui::Id::unique("page_setup_placed");
    if let Some((kept, placed)) = ctx.data(|d| d.get_temp::<Kept>(id)) {
        if &kept == draft {
            return placed;
        }
    }
    let placed = crate::plot_job::document_with_draft(document, draft)
        .ok()
        .and_then(|copy| loricad_core::plot::placed(&copy, draft.space).ok())
        .map(|(origin, scale)| boxes::Placed { origin, scale });
    ctx.data_mut(|d| d.insert_temp::<Kept>(id, (draft.clone(), placed)));
    placed
}

fn preview_column(ui: &mut egui::Ui, theme: &loricad_ui::Theme, draft: &PageDraft) {
    widgets::group_box(ui, theme, &t!("Live preview"), |ui| {
        let size = egui::vec2(ui.available_width(), 430.0);
        let (canvas, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let painter = ui.painter_at(canvas);
        painter.rect_filled(canvas, 2.0, ui.visuals().extreme_bg_color);
        // The page as it is read, as the plot file shows it.
        let (width, height, m) = draft.page_as_read();
        let (pw, ph) = (width.max(1.0) as f32, height.max(1.0) as f32);
        let scale = ((canvas.width() - 28.0) / pw)
            .min((canvas.height() - 54.0) / ph)
            .max(0.0);
        let paper_size = egui::vec2(pw * scale, ph * scale);
        let paper =
            egui::Rect::from_center_size(canvas.center() - egui::vec2(0.0, 10.0), paper_size);
        painter.rect_filled(paper, 1.0, egui::Color32::from_gray(242));
        painter.rect_stroke(
            paper,
            1.0,
            egui::Stroke::new(1.0_f32, egui::Color32::from_gray(100)),
            egui::StrokeKind::Inside,
        );
        let printable = egui::Rect::from_min_max(
            paper.min + egui::vec2(m[0] as f32 * scale, m[3] as f32 * scale),
            paper.max - egui::vec2(m[2] as f32 * scale, m[1] as f32 * scale),
        );
        painter.rect_stroke(
            printable,
            0.0,
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(80, 150, 170)),
            egui::StrokeKind::Inside,
        );
        let content = preview::content_rect(draft, printable, scale);
        painter.rect_filled(
            content.intersect(printable),
            0.0,
            egui::Color32::from_rgba_unmultiplied(30, 155, 125, 65),
        );
        painter.rect_stroke(
            content.intersect(printable),
            0.0,
            egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(20, 135, 110)),
            egui::StrokeKind::Inside,
        );
        painter.text(
            egui::pos2(canvas.center().x, paper.max.y + 10.0),
            egui::Align2::CENTER_TOP,
            boxes::PaperUnit::of(&draft.plot).size_text(width, height),
            egui::FontId::proportional(12.0),
            ui.visuals().text_color(),
        );
        ui.small(t!(
            "White: paper · blue: printable area · green: plotted area"
        ));
    });
}
