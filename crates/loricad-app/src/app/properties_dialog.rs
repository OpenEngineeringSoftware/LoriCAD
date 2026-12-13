//! The Drawing Properties dialog (DWGPROPS): the title, subject, author,
//! keywords, comments and hyperlink base of the drawing, which data fields
//! can show. It edits a draft copy; OK commits it as one undo step, Cancel,
//! Escape and the X drop it.

use eframe::egui::{self, vec2};
use loricad_ui::{widgets, Theme};

use super::LoriCADApp;
use rust_i18n::t;

const WIDTH: f32 = 460.0;
const LABEL: f32 = 110.0;

/// A label and a one-line field.
fn line(ui: &mut egui::Ui, theme: &Theme, label: &str, value: &mut String) {
    ui.horizontal(|ui| {
        ui.add_sized(vec2(LABEL, theme.control_height), egui::Label::new(label));
        widgets::text_field(ui, theme, value, "");
    });
    ui.add_space(4.0);
}

/// The language the drawing's text is spell-checked in: the user's own
/// choice (empty), or one of the dictionaries installed.
fn spelling_language(
    ui: &mut egui::Ui,
    theme: &Theme,
    languages: &[loricad_files::spell::DictionaryInfo],
    code: &mut String,
) {
    ui.horizontal(|ui| {
        ui.add_sized(
            vec2(LABEL, theme.control_height),
            egui::Label::new(t!("Spelling language:")),
        );
        let shown = languages
            .iter()
            .find(|i| i.language.code() == code.as_str())
            .map_or_else(|| t!("Use my setting").into_owned(), |i| i.name.clone());
        let width = ui.available_width().min(240.0);
        widgets::dropdown(ui, theme, "drawing_spell_language", &shown, width, |ui| {
            if ui
                .selectable_label(code.is_empty(), t!("Use my setting"))
                .clicked()
            {
                code.clear();
            }
            for info in languages {
                let on = info.language.code() == code.as_str();
                if ui.selectable_label(on, &info.name).clicked() {
                    *code = info.language.code().to_owned();
                }
            }
        });
    });
}

impl LoriCADApp {
    /// The window opened by `format.properties`.
    pub(super) fn properties_window(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.state.command_dialogs.properties.take() else {
            return;
        };
        let (mut open, mut ok, mut cancel) = (true, false, false);
        let theme = &self.theme;
        let languages = self.state.defaults().dictionaries.get().infos();
        widgets::dialog(
            ctx,
            theme,
            &t!("Drawing Properties"),
            &mut open,
            WIDTH,
            |ui| {
                widgets::group_box(ui, theme, &t!("Summary"), |ui| {
                    line(ui, theme, &t!("Title:"), &mut draft.title);
                    line(ui, theme, &t!("Subject:"), &mut draft.subject);
                    line(ui, theme, &t!("Author:"), &mut draft.author);
                    line(ui, theme, &t!("Keywords:"), &mut draft.keywords);
                    ui.horizontal_top(|ui| {
                        ui.add_sized(
                            vec2(LABEL, theme.control_height),
                            egui::Label::new(t!("Comments:")),
                        );
                        ui.add(
                            egui::TextEdit::multiline(&mut draft.comments)
                                .desired_rows(4)
                                .desired_width(ui.available_width()),
                        );
                    });
                    ui.add_space(4.0);
                    line(ui, theme, &t!("Hyperlink base:"), &mut draft.hyperlink_base);
                    spelling_language(ui, theme, &languages, &mut draft.spell_language);
                });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ok = widgets::primary_button(ui, theme, &t!("OK")).clicked();
                    cancel = widgets::secondary_button(ui, theme, &t!("Cancel")).clicked();
                });
            },
        );
        if ok {
            self.state.set_drawing_properties(draft);
        } else if !(cancel || !open) {
            self.state.command_dialogs.properties = Some(draft);
        }
    }
}
