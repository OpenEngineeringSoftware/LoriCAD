//! The Files page of Settings: the folders the app uses, autosave, plot
//! margins and the file types card.

use eframe::egui;
use loricad_ui::{widgets, Theme};

use crate::locations::Location;
use crate::settings::{Settings, AUTOSAVE_CHOICES};
use crate::settings_ui::FolderRequest;
use loricad_ui::key;
use rust_i18n::t;

/// How an autosave interval reads in the list.
fn autosave_label(minutes: u32) -> String {
    match minutes {
        0 => loricad_ui::i18n::tr_in(key!("autosave: Off")).into_owned(),
        1 => t!("1 minute").into_owned(),
        n => t!("%{count} minutes", count = n).into_owned(),
    }
}

/// Width of the name column of the folder rows.
const NAME_WIDTH: f32 = 130.0;

/// One folder on one row: its name, where it points now, then Browse and
/// Default; the note sits beneath.
fn location_row(
    ui: &mut egui::Ui,
    theme: &Theme,
    draft: &mut Settings,
    location: Location,
    request: &mut Option<FolderRequest>,
) {
    let (text, set) = match location.chosen(draft) {
        Some(folder) => (folder.display().to_string(), true),
        None => (
            location.default_folder().map_or_else(
                || t!("Chosen by the system").into_owned(),
                |d| d.display().to_string(),
            ),
            false,
        ),
    };
    ui.horizontal(|ui| {
        ui.add_sized(
            [NAME_WIDTH, ui.spacing().interact_size.y],
            egui::Label::new(loricad_ui::i18n::tr(location.label())),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_enabled_ui(set, |ui| {
                if widgets::secondary_button(ui, theme, &t!("Default")).clicked() {
                    location.set(draft, None);
                }
            });
            if widgets::file_button(ui, theme, &t!("Browse...")) {
                *request = Some(FolderRequest::Choose(location));
            }
            let color = if set {
                theme.colors.text
            } else {
                theme.colors.text_weak
            };
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(egui::RichText::new(text).color(color)).truncate());
            });
        });
    });
    ui.horizontal(|ui| {
        ui.add_space(NAME_WIDTH + ui.spacing().item_spacing.x);
        ui.label(
            egui::RichText::new(loricad_ui::i18n::tr(location.note()))
                .size(theme.font_size_small)
                .color(theme.colors.text_weak),
        );
    });
}

pub(crate) fn files(
    ui: &mut egui::Ui,
    theme: &Theme,
    draft: &mut Settings,
    request: &mut Option<FolderRequest>,
) {
    widgets::group_box(ui, theme, &t!("Folders"), |ui| {
        for (i, location) in Location::ALL.into_iter().enumerate() {
            if i > 0 {
                ui.add_space(8.0);
            }
            location_row(ui, theme, draft, location, request);
        }
    });
    ui.add_space(6.0);
    widgets::group_box(ui, theme, &t!("Plugin folders"), |ui| {
        crate::plugins::page::folders(ui, theme, NAME_WIDTH);
    });
    ui.add_space(6.0);
    widgets::group_box(ui, theme, &t!("Autosave"), |ui| {
        widgets::field_label(
            ui,
            theme,
            &t!("Keep a recovery copy of unsaved drawings every"),
        );
        let width = ui.available_width().min(160.0);
        widgets::dropdown(
            ui,
            theme,
            "autosave_minutes",
            &autosave_label(draft.autosave_minutes),
            width,
            |ui| {
                for minutes in AUTOSAVE_CHOICES {
                    ui.selectable_value(
                        &mut draft.autosave_minutes,
                        minutes,
                        autosave_label(minutes),
                    );
                }
            },
        );
        ui.label(
            egui::RichText::new(t!(
                "If the app closes unexpectedly, you are offered these copies at the next start."
            ))
            .size(theme.font_size_small)
            .color(theme.colors.text_weak),
        );
    });
    ui.add_space(6.0);
    widgets::group_box(ui, theme, &t!("Plot"), |ui| {
        ui.horizontal(|ui| {
            widgets::field_label(ui, theme, &t!("Default margins"));
            let margin = &mut draft.plot_margins_mm;
            widgets::number_field_width(ui, theme, margin, "mm", 0.1, 80.0);
            *margin = margin.clamp(0.0, 100.0);
        });
        ui.label(
            egui::RichText::new(
                t!("For PDF and SVG plots of a new drawing, and of a drawing whose printer is not on this computer."),
            )
            .size(theme.font_size_small)
            .color(theme.colors.text_weak),
        );
    });
    crate::file_types::card(ui, theme);
}
