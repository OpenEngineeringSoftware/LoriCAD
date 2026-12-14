//! The Customize Ribbon dialog edits a draft of the user's ribbon file
//! (`ribbon.toml`, see `ribbon_overlay.rs`) and commits it when saved.

use eframe::egui;
use loricad_ui::i18n::tr_in;
use loricad_ui::ribbon::{Item, Ribbon};
use loricad_ui::{widgets, Theme};
use rust_i18n::t;

use super::LoriCADApp;
use crate::ribbon_def::{declared_normal, ribbon_for, RibbonContext};
use crate::ribbon_overlay::{Overlay, PlaceError};
use crate::state::AppState;
use loricad_commands::Command;

/// The command, for the command table.
pub fn commands() -> Vec<Command<AppState>> {
    vec![Command::new(
        "manage.ribbon_edit",
        "Customize Ribbon",
        AppState::open_ribbon_editor,
    )
    .global()
    .when(|s| !s.modal_open())]
}

pub(crate) struct Editor {
    draft: Overlay,
    /// Every button the usual tabs declare: what a hidden one is called.
    catalog: Vec<Item>,
    tab: usize,
    selected: Option<&'static str>,
    new_panel: String,
    error: Option<PlaceError>,
    confirm_reset: bool,
    confirm_discard: bool,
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
    pub(super) fn ribbon_editor_window(&mut self, ctx: &egui::Context) {
        let dialogs = &mut self.state.command_dialogs;
        if std::mem::take(&mut dialogs.ribbon_editor_wanted) && dialogs.ribbon_editor.is_none() {
            dialogs.ribbon_editor = Some(Editor::new(self.ribbon_overlay.overlay()));
        }
        let Some(mut editor) = dialogs.ribbon_editor.take() else {
            return;
        };
        let dirty = editor.draft != *self.ribbon_overlay.overlay();
        let ribbon = editor.draft.apply(ribbon_for(RibbonContext::Normal));
        let room = ctx.content_rect().size();
        let width = (room.x - 60.0).clamp(420.0, 560.0);
        let list_height = (room.y - 340.0).clamp(100.0, 280.0);
        let mut open = true;
        let action = widgets::dialog(
            ctx,
            &self.theme,
            &t!("Customize Ribbon"),
            &mut open,
            width,
            |ui| editor.show(ui, &self.theme, &ribbon, list_height, dirty),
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
            Action::AskToDiscard if dirty => {
                editor.confirm_discard = true;
                true
            }
            Action::AskToDiscard => false,
        };
        if keep_open {
            self.state.command_dialogs.ribbon_editor = Some(editor);
            return;
        }
        self.state.cmdline.focus = true;
        if action == Action::Save {
            if let Some(dir) = crate::profile::app_data() {
                if let Err(e) = editor.draft.save(&dir) {
                    let line = format!("{}: {e}", crate::ribbon_overlay::FILE);
                    self.state.cmdline.say(line);
                }
            }
            self.ribbon_overlay.set(editor.draft);
        }
    }
}

impl Editor {
    pub(crate) fn new(current: &Overlay) -> Self {
        Self {
            draft: current.clone(),
            catalog: declared_normal().items(),
            tab: 0,
            selected: None,
            new_panel: String::new(),
            error: None,
            confirm_reset: false,
            confirm_discard: false,
        }
    }

    fn label_of(&self, command: &str) -> String {
        match self.catalog.iter().find(|i| i.command == command) {
            Some(item) => tr_in(item.label).into_owned(),
            None => command.to_owned(),
        }
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        ribbon: &Ribbon,
        height: f32,
        dirty: bool,
    ) -> Action {
        if self.confirm_discard {
            ui.label(t!("Discard unsaved ribbon changes?"));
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
                "Restore the built-in ribbon? Your changes are removed when you save."
            ));
            ui.horizontal(|ui| {
                if widgets::primary_button(ui, theme, &t!("Reset All")).clicked() {
                    self.draft = Overlay::default();
                    self.selected = None;
                    self.confirm_reset = false;
                }
                if widgets::secondary_button(ui, theme, &t!("Cancel")).clicked() {
                    self.confirm_reset = false;
                }
            });
            return Action::KeepOpen;
        }
        self.tab = self.tab.min(ribbon.tabs.len().saturating_sub(1));
        self.tab_picker(ui, ribbon);
        ui.add_space(4.0);
        self.buttons(ui, theme, ribbon, height);
        ui.separator();
        self.selection(ui, theme, ribbon);
        self.hidden(ui, theme);
        ui.separator();
        ui.horizontal(|ui| {
            let save = ui
                .add_enabled_ui(dirty, |ui| widgets::primary_button(ui, theme, &t!("Save")))
                .inner;
            if save.clicked() {
                return Action::Save;
            }
            if widgets::secondary_button(ui, theme, &t!("Cancel")).clicked() {
                return Action::AskToDiscard;
            }
            if !self.draft.is_empty()
                && widgets::secondary_button(ui, theme, &t!("Reset All")).clicked()
            {
                self.confirm_reset = true;
            }
            Action::KeepOpen
        })
        .inner
    }

    fn tab_picker(&mut self, ui: &mut egui::Ui, ribbon: &Ribbon) {
        let Some(current) = ribbon.tabs.get(self.tab) else {
            return;
        };
        ui.horizontal(|ui| {
            ui.label(t!("Tab"));
            egui::ComboBox::from_id_salt("ribbon-editor-tab")
                .selected_text(tr_in(current.title))
                .show_ui(ui, |ui| {
                    for (i, tab) in ribbon.tabs.iter().enumerate() {
                        ui.selectable_value(&mut self.tab, i, tr_in(tab.title));
                    }
                });
        });
    }

    /// The panels of the chosen tab and the buttons in them, to pick one.
    fn buttons(&mut self, ui: &mut egui::Ui, theme: &Theme, ribbon: &Ribbon, height: f32) {
        let Some(tab) = ribbon.tabs.get(self.tab) else {
            return;
        };
        let mine = self.draft.panels();
        let mut remove = None;
        egui::ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for panel in &tab.panels {
                    ui.horizontal(|ui| {
                        ui.strong(tr_in(panel.title));
                        if mine.contains(&(tab.title, panel.title))
                            && widgets::secondary_button(ui, theme, &t!("Remove my changes"))
                                .clicked()
                        {
                            remove = Some((tab.title, panel.title));
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        for item in panel.items() {
                            let on = self.selected == Some(item.command);
                            if ui.selectable_label(on, tr_in(item.label)).clicked() {
                                self.selected = Some(item.command);
                                self.error = None;
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
            });
        if let Some((tab, panel)) = remove {
            self.draft.remove_panel(tab, panel);
        }
    }

    /// What can be done with the button picked.
    fn selection(&mut self, ui: &mut egui::Ui, theme: &Theme, ribbon: &Ribbon) {
        let Some(command) = self.selected else {
            ui.label(t!("Pick a button to hide it or move it to another panel."));
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.strong(self.label_of(command));
            if widgets::secondary_button(ui, theme, &t!("Hide")).clicked() {
                self.draft.hide(command);
                self.selected = None;
            }
            egui::ComboBox::from_id_salt("ribbon-editor-move")
                .selected_text(t!("Move to panel"))
                .show_ui(ui, |ui| {
                    for tab in &ribbon.tabs {
                        for panel in &tab.panels {
                            let name = format!("{} / {}", tr_in(tab.title), tr_in(panel.title));
                            if ui.selectable_label(false, name).clicked() {
                                self.error =
                                    self.draft.place(command, tab.title, panel.title).err();
                            }
                        }
                    }
                });
        });
        let Some(tab) = ribbon.tabs.get(self.tab) else {
            return;
        };
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_panel)
                    .hint_text(t!("New panel in this tab"))
                    .desired_width(180.0),
            );
            if widgets::secondary_button(ui, theme, &t!("Move to new panel")).clicked() {
                self.error = Overlay::title(&self.new_panel)
                    .and_then(|name| self.draft.place(command, tab.title, name))
                    .err();
                if self.error.is_none() {
                    self.new_panel.clear();
                }
            }
        });
        if let Some(error) = self.error {
            let message = match error {
                PlaceError::Name => t!("A panel name is 1 to 24 characters."),
                PlaceError::Full => t!("The ribbon file is full: remove some changes first."),
            };
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
    }

    fn hidden(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        if self.draft.hidden().is_empty() {
            return;
        }
        let head = format!("{} ({})", t!("Hidden buttons"), self.draft.hidden().len());
        let mut show = None;
        egui::CollapsingHeader::new(head)
            .id_salt("ribbon-editor-hidden")
            .show(ui, |ui| {
                for command in self.draft.hidden() {
                    ui.horizontal(|ui| {
                        ui.label(self.label_of(command));
                        if widgets::secondary_button(ui, theme, &t!("Restore")).clicked() {
                            show = Some(command.clone());
                        }
                    });
                }
            });
        if let Some(command) = show {
            self.draft.unhide(&command);
        }
    }
}
