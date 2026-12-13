//! The Check Spelling dialog `SPELL` opens: the word that is not in the
//! dictionary, the words round it, a box to correct it in with the
//! dictionary's suggestions under it, and the choices. It shows one word at a
//! time; the command asks again for the next. Only drawing text is checked.

use eframe::egui;
use loricad_commands::{Reply, Wants};
use loricad_core::spell::{Language, SpellChoice, SpellStep};
use loricad_ui::widgets;
use rust_i18n::t;

use super::LoriCADApp;

const WIDTH: f32 = 600.0;
/// The column of choices on the right.
const BUTTONS: f32 = 150.0;
const LIST_HEIGHT: f32 = 170.0;

/// The dialog while it is open: what is typed in the correction box. A new
/// word (a different step) starts it over with the first suggestion.
pub(crate) struct Spelling {
    shown: (String, usize, String),
    replacement: String,
}

impl Spelling {
    fn new(step: &SpellStep) -> Self {
        Self {
            shown: Self::key(step),
            replacement: step.suggestions.first().cloned().unwrap_or_default(),
        }
    }

    fn key(step: &SpellStep) -> (String, usize, String) {
        (step.word.clone(), step.done, step.before.clone())
    }
}

impl LoriCADApp {
    pub(super) fn spell_window(&mut self, ctx: &egui::Context) {
        let wanted = self
            .state
            .waiting()
            .filter(|ask| ask.wants == Wants::SpellDialog)
            .map(|ask| ask.spell.clone());
        let Some(step) = wanted.flatten() else {
            self.state.command_dialogs.spell = None;
            return;
        };
        let mut dialog = match self.state.command_dialogs.spell.take() {
            Some(d) if d.shown == Spelling::key(&step) => d,
            _ => Spelling::new(&step),
        };
        let theme = &self.theme;
        let (mut open, mut choice) = (true, None);

        widgets::dialog(ctx, theme, &t!("Check Spelling"), &mut open, WIDTH, |ui| {
            ui.horizontal_top(|ui| {
                let main =
                    (ui.available_width() - BUTTONS - ui.spacing().item_spacing.x).max(120.0);
                ui.vertical(|ui| {
                    ui.set_width(main);
                    fields(ui, &step, &mut dialog, &mut choice);
                });
                ui.vertical(|ui| {
                    ui.set_width(BUTTONS);
                    let replacement = dialog.replacement.trim().to_owned();
                    buttons(ui, theme, &replacement, &mut choice);
                });
            });
        });

        match choice {
            Some(choice) => {
                self.state.command_dialogs.spell = None;
                self.state.reply(Reply::Spell(choice));
            }
            None if !open => {
                self.state.command_dialogs.spell = None;
                self.state.reply(Reply::Spell(SpellChoice::Stop));
            }
            None => self.state.command_dialogs.spell = Some(dialog),
        }
    }
}

/// The left side: the word in its sentence, the correction, the suggestions
/// (a tall list, double-click to change) and the dictionary in use.
fn fields(
    ui: &mut egui::Ui,
    step: &SpellStep,
    dialog: &mut Spelling,
    choice: &mut Option<SpellChoice>,
) {
    ui.label(t!("Not in dictionary:"));
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        context_line(ui, step);
    });
    ui.add_space(4.0);
    ui.label(t!("Change to:"));
    ui.add(egui::TextEdit::singleline(&mut dialog.replacement).desired_width(f32::INFINITY));
    ui.add_space(4.0);
    ui.label(t!("Suggestions:"));
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::vertical()
            .max_height(LIST_HEIGHT)
            .min_scrolled_height(LIST_HEIGHT)
            .id_salt("spell_suggestions")
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if step.suggestions.is_empty() {
                    ui.weak(t!("(no suggestions)"));
                }
                for suggestion in &step.suggestions {
                    let on = dialog.replacement == *suggestion;
                    let row = ui.selectable_label(on, suggestion);
                    if row.clicked() {
                        dialog.replacement.clone_from(suggestion);
                    }
                    if row.double_clicked() {
                        *choice = Some(SpellChoice::Change(suggestion.clone()));
                    }
                }
            });
    });
    ui.add_space(4.0);
    if let Some(picked) = language_row(ui, step) {
        *choice = Some(SpellChoice::Language(picked));
    }
    ui.add_space(2.0);
    ui.weak(
        t!(
            "Checked %{done} of %{total}",
            done = step.done,
            total = step.total
        )
        .to_string(),
    );
}

/// The right side: the choices, one under another at one width.
fn buttons(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    replacement: &str,
    choice: &mut Option<SpellChoice>,
) {
    ui.with_layout(
        egui::Layout::top_down_justified(egui::Align::Center),
        |ui| {
            ui.add_space(ui.spacing().item_spacing.y + 18.0);
            if widgets::secondary_button(ui, theme, &t!("Ignore")).clicked() {
                *choice = Some(SpellChoice::Ignore);
            }
            if widgets::secondary_button(ui, theme, &t!("Ignore All")).clicked() {
                *choice = Some(SpellChoice::IgnoreAll);
            }
            if widgets::secondary_button(ui, theme, &t!("Add to Dictionary")).clicked() {
                *choice = Some(SpellChoice::Add);
            }
            ui.add_space(10.0);
            ui.add_enabled_ui(!replacement.is_empty(), |ui| {
                if widgets::primary_button(ui, theme, &t!("Change")).clicked() {
                    *choice = Some(SpellChoice::Change(replacement.to_owned()));
                }
                if widgets::secondary_button(ui, theme, &t!("Change All")).clicked() {
                    *choice = Some(SpellChoice::ChangeAll(replacement.to_owned()));
                }
            });
            ui.add_space(10.0);
            if widgets::secondary_button(ui, theme, &t!("Close")).clicked() {
                *choice = Some(SpellChoice::Stop);
            }
        },
    );
}

/// The words round the unknown one, which stands out.
fn context_line(ui: &mut egui::Ui, step: &SpellStep) {
    let normal = egui::TextFormat {
        color: ui.visuals().text_color(),
        ..Default::default()
    };
    let wrong = egui::TextFormat {
        color: ui.visuals().error_fg_color,
        underline: egui::Stroke::new(1.0, ui.visuals().error_fg_color),
        ..Default::default()
    };
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = ui.available_width();
    job.append(&step.before, 0.0, normal.clone());
    job.append(&step.word, 0.0, wrong);
    job.append(&step.after, 0.0, normal);
    ui.label(job);
}

/// The dictionary being used, when there is more than one to choose.
fn language_row(ui: &mut egui::Ui, step: &SpellStep) -> Option<Language> {
    if step.languages.len() < 2 {
        return None;
    }
    let mut picked = None;
    let name = |l: &Language| {
        step.languages
            .iter()
            .find(|(code, _)| code == l)
            .map_or_else(|| l.code().to_owned(), |(_, n)| n.clone())
    };
    ui.horizontal(|ui| {
        ui.label(t!("Dictionary:"));
        egui::ComboBox::from_id_salt("spell_language")
            .selected_text(name(&step.language))
            .show_ui(ui, |ui| {
                for (language, label) in &step.languages {
                    if ui
                        .selectable_label(*language == step.language, label)
                        .clicked()
                    {
                        picked = Some(language.clone());
                    }
                }
            });
    });
    picked
}
