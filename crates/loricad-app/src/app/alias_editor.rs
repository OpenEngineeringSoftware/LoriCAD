//! The ALIASES dialog edits a draft and commits it to the user profile.

use eframe::egui;
use loricad_ui::{widgets, Theme};
use rust_i18n::t;

use super::LoriCADApp;
use crate::alias_settings::{AliasEdits, AliasError, Catalog};
use crate::option_language::fold;

pub(crate) struct Editor {
    catalog: Catalog,
    draft: AliasEdits,
    search: String,
    selected: Option<String>,
    form: Option<BindingForm>,
    confirm_reset: bool,
    confirm_discard: bool,
}

#[derive(Default)]
struct BindingForm {
    original: Option<String>,
    alias: String,
    command: String,
    error: Option<AliasError>,
}

#[derive(Default, PartialEq)]
enum Action {
    #[default]
    KeepOpen,
    Save,
    Close,
    AskToDiscard,
}

impl LoriCADApp {
    /// Returns whether the profile must be saved now.
    pub(super) fn alias_editor_window(&mut self, ctx: &egui::Context) -> bool {
        let Some(mut editor) = self.state.command_dialogs.aliases.take() else {
            return false;
        };
        let current = &self.state.settings.command_aliases;
        let mut open = true;
        let dirty = editor.draft != *current;
        let room = ctx.content_rect().size();
        let width = (room.x - 60.0).clamp(460.0, 620.0);
        let list_height = (room.y - 320.0).clamp(100.0, 280.0);
        let action = widgets::dialog(
            ctx,
            &self.theme,
            &t!("Command Alias Editor"),
            &mut open,
            width,
            |ui| editor.show(ui, &self.theme, list_height, dirty),
        )
        .unwrap_or_default();

        let action = if !open && action == Action::KeepOpen {
            Action::AskToDiscard
        } else {
            action
        };
        let keep_open = match action {
            Action::Save | Action::Close => false,
            Action::KeepOpen => true,
            Action::AskToDiscard if editor.confirm_discard => {
                editor.confirm_discard = false;
                true
            }
            Action::AskToDiscard if dirty || editor.form.is_some() => {
                editor.confirm_discard = true;
                true
            }
            Action::AskToDiscard => false,
        };
        if keep_open {
            self.state.command_dialogs.aliases = Some(editor);
            return false;
        }
        self.state.cmdline.focus = true;
        if action == Action::Save {
            self.state.settings.command_aliases = editor.draft;
            return true;
        }
        false
    }
}

impl Editor {
    pub(crate) fn new(current: &AliasEdits) -> Self {
        Self {
            catalog: Catalog::new(&rust_i18n::locale()),
            draft: current.clone(),
            search: String::new(),
            selected: None,
            form: None,
            confirm_reset: false,
            confirm_discard: false,
        }
    }

    fn show(&mut self, ui: &mut egui::Ui, theme: &Theme, height: f32, dirty: bool) -> Action {
        if self.confirm_discard {
            ui.label(t!("Discard unsaved alias changes?"));
            return ui
                .horizontal(|ui| {
                    if widgets::primary_button(ui, theme, &t!("Discard")).clicked() {
                        return Action::Close;
                    }
                    if widgets::secondary_button(ui, theme, &t!("Keep editing")).clicked() {
                        self.confirm_discard = false;
                    }
                    Action::KeepOpen
                })
                .inner;
        }
        if self.confirm_reset {
            ui.label(t!(
                "Restore all default aliases? Custom aliases will be removed when you save."
            ));
            ui.horizontal(|ui| {
                if widgets::primary_button(ui, theme, &t!("Reset All")).clicked() {
                    self.draft.clear();
                    self.selected = None;
                    self.confirm_reset = false;
                }
                if widgets::secondary_button(ui, theme, &t!("Cancel")).clicked() {
                    self.confirm_reset = false;
                }
            });
            return Action::KeepOpen;
        }
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text(t!("Search aliases or commands"))
                .desired_width(ui.available_width()),
        );
        ui.add_space(6.0);
        self.list(ui, height);
        ui.separator();
        if let Some(mut form) = self.form.take() {
            self.show_form(ui, theme, &mut form);
        } else {
            self.row_actions(ui, theme);
        }
        ui.separator();
        ui.horizontal(|ui| {
            let save = ui
                .add_enabled_ui(dirty && self.form.is_none(), |ui| {
                    widgets::primary_button(ui, theme, &t!("Save"))
                })
                .inner;
            if save.clicked() {
                return Action::Save;
            }
            if widgets::secondary_button(ui, theme, &t!("Cancel")).clicked() {
                return Action::AskToDiscard;
            }
            Action::KeepOpen
        })
        .inner
    }

    fn list(&mut self, ui: &mut egui::Ui, height: f32) {
        let query = fold(self.search.trim());
        let keys: std::collections::BTreeSet<_> = self
            .catalog
            .defaults
            .keys()
            .chain(self.draft.keys())
            .collect();
        egui::ScrollArea::vertical()
            .max_height(height)
            .show(ui, |ui| {
                egui::Grid::new("command-aliases")
                    .num_columns(3)
                    .min_col_width(82.0)
                    .striped(true)
                    .show(ui, |ui| {
                        ui.strong(t!("Alias"));
                        ui.strong(t!("Command"));
                        ui.strong(t!("Source"));
                        ui.end_row();
                        for key in keys {
                            let default = self.catalog.defaults.get(key);
                            let command = self.catalog.binding(&self.draft, key);
                            let disabled = command.is_none();
                            let display_id = command.or_else(|| default.map(|entry| entry.command));
                            let name = display_id.map_or("", |id| self.catalog.command_name(id));
                            let english = self
                                .catalog
                                .commands
                                .iter()
                                .find(|(id, _, _)| Some(*id) == display_id)
                                .map_or("", |(_, english, _)| *english);
                            if !key.contains(query.as_ref())
                                && !fold(name).contains(query.as_ref())
                                && !english.contains(query.as_ref())
                            {
                                continue;
                            }
                            let label = if self.draft.contains_key(key) {
                                key
                            } else {
                                default.map_or(key.as_str(), |entry| entry.alias.as_ref())
                            };
                            if ui
                                .selectable_label(self.selected.as_ref() == Some(key), label)
                                .on_hover_text(label)
                                .clicked()
                                && self.form.is_none()
                            {
                                self.selected = Some(key.clone());
                            }
                            ui.label(name);
                            ui.label(if disabled {
                                t!("User (disabled)")
                            } else if self.draft.contains_key(key) {
                                t!("User")
                            } else {
                                t!("LoriCAD")
                            });
                            ui.end_row();
                        }
                    });
            });
    }

    fn row_actions(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        ui.horizontal_wrapped(|ui| {
            if widgets::secondary_button(ui, theme, &t!("Add Alias")).clicked() {
                self.form = Some(BindingForm::default());
            }
            if let Some(key) = self.selected.as_ref() {
                let binding = self.catalog.binding(&self.draft, key);
                if let Some(id) = binding {
                    if widgets::secondary_button(ui, theme, &t!("Edit")).clicked() {
                        self.form = Some(self.edit_form(key, id));
                    }
                    if widgets::secondary_button(ui, theme, &t!("Delete")).clicked() {
                        self.catalog.remove(&mut self.draft, key);
                        if !self.catalog.defaults.contains_key(key) {
                            self.selected = None;
                        }
                    }
                }
                if let Some(key) = self.selected.as_ref() {
                    if (self.catalog.defaults.contains_key(key)
                        || binding_is_disabled(&self.draft, key))
                        && self.draft.contains_key(key)
                        && widgets::secondary_button(ui, theme, &t!("Restore Default")).clicked()
                    {
                        self.draft.remove(key);
                    }
                }
            }
            if !self.draft.is_empty()
                && widgets::secondary_button(ui, theme, &t!("Reset All")).clicked()
            {
                self.confirm_reset = true;
            }
        });
    }

    fn edit_form(&self, key: &str, command: &str) -> BindingForm {
        BindingForm {
            original: Some(key.to_owned()),
            alias: key.to_owned(),
            command: self.catalog.command_name(command).to_owned(),
            error: None,
        }
    }

    fn show_form(&mut self, ui: &mut egui::Ui, theme: &Theme, form: &mut BindingForm) {
        ui.horizontal_wrapped(|ui| {
            ui.label(t!("Alias"));
            if ui
                .add(egui::TextEdit::singleline(&mut form.alias).desired_width(100.0))
                .changed()
            {
                form.error = None;
            }
            ui.label(t!("Command"));
            if ui
                .add(egui::TextEdit::singleline(&mut form.command).desired_width(185.0))
                .changed()
            {
                form.error = None;
            }
        });
        let mut edit_existing = None;
        if let Some(error) = &form.error {
            let message = match error {
                AliasError::Invalid => t!("Start with a letter or a hyphen followed by a letter. Use letters, numbers or underscores after that."),
                AliasError::Reserved => t!("This name is reserved for a command or system variable."),
                AliasError::UnknownCommand => t!("Unknown command. Enter a full command name."),
                AliasError::InUse { command, .. } => t!("This alias already runs %{command}.", command = command),
            };
            ui.colored_label(ui.visuals().error_fg_color, message);
            if let AliasError::InUse { key, .. } = error {
                if widgets::secondary_button(ui, theme, &t!("Edit Existing Alias")).clicked() {
                    if let Some(id) = self.catalog.binding(&self.draft, key) {
                        edit_existing = Some(self.edit_form(key, id));
                    }
                }
            }
        }
        let mut done = false;
        ui.horizontal(|ui| {
            let update = if form.original.is_some() {
                t!("Update Alias")
            } else {
                t!("Add Alias")
            };
            if widgets::secondary_button(ui, theme, &update).clicked() {
                match self.catalog.set(
                    &mut self.draft,
                    form.original.as_deref(),
                    &form.alias,
                    &form.command,
                ) {
                    Ok(key) => {
                        self.selected = Some(key);
                        done = true;
                    }
                    Err(error) => form.error = Some(error),
                }
            }
            if widgets::secondary_button(ui, theme, &t!("Cancel Edit")).clicked() {
                done = true;
            }
        });
        if let Some(existing) = edit_existing {
            self.selected.clone_from(&existing.original);
            self.form = Some(existing);
        } else if !done {
            self.form = Some(std::mem::take(form));
        }
    }
}

fn binding_is_disabled(edits: &AliasEdits, key: &str) -> bool {
    edits.get(key).is_some_and(Option::is_none)
}
