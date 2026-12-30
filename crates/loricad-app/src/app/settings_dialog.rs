//! The Settings dialog window and applying what it edits.

use eframe::egui;
use loricad_ui::widgets;
use loricad_ui::Theme;

mod content_manager_window;

use super::LoriCADApp;
use crate::locations::Location;
use crate::settings::Settings;
use crate::settings_ui::{self, FolderRequest};
use rust_i18n::t;

#[derive(Clone, Copy)]
enum DialogAction {
    Ok,
    Apply,
    Cancel,
}

impl LoriCADApp {
    /// The dialogs and managers that open over the drawing, each of which
    /// shows itself only while its flag is set.
    pub(super) fn tool_windows(&mut self, ctx: &egui::Context) {
        widgets::set_dialogs_in_windows(
            ctx,
            crate::session::pops_out(self.state.settings.popout_windows),
        );
        self.settings_window(ctx);
        self.units_window(ctx);
        self.properties_window(ctx);
        self.point_style_window(ctx);
        self.power_select_window(ctx);
        self.find_window(ctx);
        self.overkill_window(ctx);
        self.attribute_definition_window(ctx);
        self.attribute_editor_window(ctx);
        self.attribute_values_window(ctx);
        self.block_dialog_window(ctx);
        self.field_dialog_window(ctx);
        self.plugin_form_window(ctx);
        self.plugin_windows(ctx);
        self.xref_attach_window(ctx);
        self.image_attach_window(ctx);
        self.image_adjust_window(ctx);
        self.image_manager_window(ctx);
        self.table_insert_window(ctx);
        self.spell_window(ctx);
        self.table_style_manager_window(ctx);
        self.layer_state_manager_window(ctx);
        self.purge_window(ctx);
        self.linetype_window(ctx);
        self.text_style_window(ctx);
        self.dim_manager_window(ctx);
        self.dim_style_window(ctx);
        self.mleader_windows(ctx);
        self.page_setup_window(ctx);
        self.plot_dialog_window(ctx);
        self.content_manager_window(ctx);
    }

    /// Settings dialog, opened by `manage.settings`. Edits a draft copy;
    /// OK / Apply commit it, Cancel / Escape / X discard it.
    pub(super) fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.state.command_dialogs.settings_open {
            self.settings_draft = None;
            self.spell_draft = None;
            self.plugins_rescan = true;
            return;
        }
        // Looked for each time the dialog opens, so a plugin dropped into
        // its folder shows after closing and reopening Settings.
        if std::mem::take(&mut self.plugins_rescan) {
            self.plugins_known = crate::plugins::discover(
                crate::plugins::bundled_dir().as_deref(),
                crate::plugins::user_dir().as_deref(),
            );
        }
        let mut draft = self
            .settings_draft
            .take()
            .unwrap_or_else(|| self.state.settings.clone());
        let defaults = self.state.defaults().clone();
        let mut spell = self
            .spell_draft
            .take()
            .unwrap_or_else(|| defaults.spell.get());
        let infos = defaults.dictionaries.get().infos();
        let notes = defaults.dictionaries.notes();
        let dictionary_folder = Location::Dictionaries
            .resolve(&draft)
            .map(|f| f.display().to_string());
        let mut open = true;
        let mut tab = self.settings_tab;
        let mut action = None;
        let dirty = draft != self.state.settings || spell != defaults.spell.get();
        let document = self.state.docs[self.state.active].title.clone();
        // The in-app assistant's permissions are chosen where it is used,
        // not in this list of outside programs.
        let mut connections = self.connection_rows();
        let shown: Vec<(bool, bool, bool)> = connections
            .iter()
            .map(|c| (c.write, c.commands, c.files))
            .collect();
        let mut request = None;
        let mut spell_page = crate::spell_settings_ui::Page {
            memory: &mut spell,
            infos: &infos,
            notes: &notes,
            folder: dictionary_folder,
            rescan: false,
            add: None,
        };
        let plugin_request = std::cell::RefCell::new(None);
        // As a window of its own the dialog is as big as the monitor allows,
        // not the main window; inside the main window, as that allows.
        let room = match crate::session::pops_out(self.state.settings.popout_windows) {
            true => ctx.input(|i| i.viewport().monitor_size),
            false => None,
        }
        .unwrap_or_else(|| ctx.content_rect().size());
        // Fixed, so the dialog does not change size between tabs: tall enough
        // for Display and Drafting, the longest pages, and smaller on short
        // screens.
        let page_height = (room.y - 230.0).clamp(100.0, 500.0);
        let width = (room.x - 80.0).clamp(360.0, 880.0);

        widgets::dialog(ctx, &self.theme, &t!("Settings"), &mut open, width, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(t!("Current drawing:")).color(self.theme.colors.text_weak),
                );
                ui.label(document);
            });
            ui.add_space(8.0);
            widgets::tabbed_page(
                ui,
                &self.theme,
                &mut tab,
                &settings_ui::tabs()
                    .iter()
                    .map(AsRef::as_ref)
                    .collect::<Vec<_>>(),
                page_height,
                |ui, i| {
                    egui::ScrollArea::vertical()
                        .max_height(page_height)
                        .show(ui, |ui| {
                            settings_ui::page(
                                ui,
                                &self.theme,
                                i,
                                &mut draft,
                                settings_ui::Extras {
                                    connections: &mut connections,
                                    plugins: &crate::plugins::page::View {
                                        found: &self.plugins_known,
                                        runner: &self.plugin_runner,
                                        icons: &self.plugin_icons,
                                        request: &plugin_request,
                                    },
                                    request: &mut request,
                                    spell: &mut spell_page,
                                },
                            );
                        });
                },
            );
            ui.add_space(12.0);
            action = self.settings_footer(ui, tab, &draft, dirty).or(action);
        });

        self.settings_tab = tab;
        let (mut rescan, add) = (spell_page.rescan, spell_page.add);
        if let Some(pass) = add {
            let folder = Location::Dictionaries.resolve(&draft);
            if let Some((said, changed)) = crate::spell_settings_ui::add_dictionary(
                &mut *self.state.picker,
                folder.as_deref(),
                pass,
            ) {
                self.state.message = said;
                rescan |= changed;
            }
        }
        self.apply_connection_switches(&connections, &shown);
        if rescan {
            defaults
                .dictionaries
                .reload(Location::Dictionaries.resolve(&draft).as_deref());
            ctx.request_repaint();
        }
        if let Some(request) = request {
            match request {
                FolderRequest::Approve(pass) => draft.approve_folder(self.state.picker.with(pass)),
                FolderRequest::Choose(location, pass) => {
                    draft.choose_folder(location, self.state.picker.with(pass));
                }
            }
            // The list above was drawn before the folder came back.
            ctx.request_repaint();
        }
        if let Some(asked) = plugin_request.into_inner() {
            self.plugin_request(asked);
            ctx.request_repaint();
        }
        if !open {
            action = Some(DialogAction::Cancel);
        }
        self.finish_settings(ctx, action, draft, spell);
    }

    /// Do what the buttons asked: commit the draft (Apply, OK), drop it
    /// (Cancel) or keep it for the next frame.
    fn finish_settings(
        &mut self,
        ctx: &egui::Context,
        action: Option<DialogAction>,
        draft: Settings,
        spell: crate::spell_memory::Memory,
    ) {
        let defaults = self.state.defaults().clone();
        match action {
            Some(DialogAction::Apply) => {
                self.apply_settings(ctx, draft.sanitized());
                defaults.spell.change(|m| *m = spell.clone());
                self.settings_draft = Some(self.state.settings.clone());
                self.spell_draft = Some(spell);
            }
            Some(DialogAction::Ok) => {
                self.apply_settings(ctx, draft.sanitized());
                defaults.spell.change(|m| *m = spell);
                self.state.command_dialogs.settings_open = false;
                self.settings_draft = None;
            }
            Some(DialogAction::Cancel) => {
                self.state.command_dialogs.settings_open = false;
                self.settings_draft = None;
            }
            None => {
                self.settings_draft = Some(draft);
                self.spell_draft = Some(spell);
            }
        }
    }

    /// The row of buttons under the pages. On the Plugins page its left says
    /// what OK will start and stop. The button pressed, if one was.
    fn settings_footer(
        &self,
        ui: &mut egui::Ui,
        tab: usize,
        draft: &crate::settings::Settings,
        dirty: bool,
    ) -> Option<DialogAction> {
        let note = (tab == settings_ui::PLUGINS_TAB)
            .then(|| crate::plugins::page::pending(&self.plugins_known, &self.plugin_runner, draft))
            .flatten();
        let mut action = None;
        egui::Sides::new().shrink_left().truncate().show(
            ui,
            |ui| {
                if let Some(note) = note {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(note)
                                .size(self.theme.font_size_small)
                                .color(self.theme.colors.text_weak),
                        )
                        .truncate(),
                    );
                }
            },
            |ui| {
                ui.add_enabled_ui(dirty, |ui| {
                    if widgets::secondary_button(ui, &self.theme, &t!("Apply")).clicked() {
                        action = Some(DialogAction::Apply);
                    }
                });
                if widgets::secondary_button(ui, &self.theme, &t!("Cancel")).clicked() {
                    action = Some(DialogAction::Cancel);
                }
                if widgets::primary_button(ui, &self.theme, &t!("OK")).clicked() {
                    action = Some(DialogAction::Ok);
                }
            },
        );
        action
    }

    /// The write, command and file switches are the user's, and take effect
    /// at once.
    fn apply_connection_switches(
        &self,
        rows: &[crate::automation::ConnectionRow],
        before: &[(bool, bool, bool)],
    ) {
        let host = &self.automation.core;
        for (row, was) in rows.iter().zip(before) {
            if row.write != was.0 {
                host.set_write(row.id, row.write);
            }
            if row.commands != was.1 {
                host.set_commands(row.id, row.commands);
            }
            if row.files != was.2 {
                host.set_files(row.id, row.files);
            }
        }
    }

    /// The outside programs connected to automation, for the Automation page.
    fn connection_rows(&self) -> Vec<crate::automation::ConnectionRow> {
        self.automation
            .core
            .grants()
            .into_iter()
            .filter(|(_, g)| !g.in_process)
            .map(|(id, g)| crate::automation::ConnectionRow {
                id,
                client: g.client_name,
                write: g.scopes.contains(&loricad_api::Scope::DrawingWrite),
                commands: g.scopes.contains(&loricad_api::Scope::CommandInvoke),
                files: g.scopes.contains(&loricad_api::Scope::FileWrite),
            })
            .collect()
    }

    /// Make `new` the active settings, updating the theme and UI scale if
    /// they changed. Saved with the rest of the app state on exit.
    fn apply_settings(&mut self, ctx: &egui::Context, mut new: Settings) {
        // The ribbon's, which may have changed since the dialog opened.
        new.viewport_scales = self.state.settings.viewport_scales.clone();
        if new.palette != self.state.settings.palette {
            self.theme = Theme::with_palette(new.palette);
            self.theme.apply(ctx);
        }
        if new.ui_scale_percent != self.state.settings.ui_scale_percent {
            ctx.set_zoom_factor(new.zoom_factor());
        }
        if new.language != self.state.settings.language {
            crate::language::apply(new.language.as_deref());
        }
        if crate::session::wayland_desktop()
            && new.popout_windows != self.state.settings.popout_windows
        {
            crate::session::want_xwayland(new.popout_windows);
        }
        self.state.use_folders_of(&new);
        self.state.set_settings(new);
    }
}
