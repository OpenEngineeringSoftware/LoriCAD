//! Questions about files: "save changes?" before closing a drawing or the app,
//! and "open anyway?" before a large drawing is read.

use eframe::egui;
use loricad_ui::widgets;

use super::LoriCADApp;
use crate::files::{After, Choice};
use loricad_ui::key;
use rust_i18n::t;

impl LoriCADApp {
    /// Asks what to do with a block's unsaved changes before the Block
    /// Editor closes: Save, Don't Save or Cancel. Escape and the close
    /// button mean Cancel.
    pub(super) fn block_close_dialog(&mut self, ctx: &egui::Context) {
        let Some(name) = self
            .state
            .docs
            .get(self.state.active)
            .and_then(|d| d.block_edit.as_ref())
            .filter(|edit| edit.closing)
            .map(|edit| edit.name.clone())
        else {
            return;
        };
        let mut open = true;
        let mut choice = None;
        widgets::dialog(
            ctx,
            &self.theme,
            &t!("Save block changes"),
            &mut open,
            420.0,
            |ui| {
                ui.label(t!("Save changes to block \"%{name}\"?", name = name));
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(t!(
                        "Your changes to the block will be lost if you do not save them."
                    ))
                    .color(self.theme.colors.text_weak),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::primary_button(ui, &self.theme, &t!("Save")).clicked() {
                            choice = Some(Choice::Save);
                        }
                        if widgets::secondary_button(ui, &self.theme, &t!("Don't Save")).clicked() {
                            choice = Some(Choice::Discard);
                        }
                        if widgets::secondary_button(ui, &self.theme, &t!("Cancel")).clicked() {
                            choice = Some(Choice::Cancel);
                        }
                    });
                });
            },
        );
        if !open {
            choice = Some(Choice::Cancel);
        }
        if let Some(choice) = choice {
            self.state.answer_block_close(choice);
        }
    }

    /// Warns that a drawing is large before it is read: Open or Cancel.
    /// Escape and the close button mean Cancel.
    pub(super) fn large_open_dialog(&mut self, ctx: &egui::Context) {
        let Some(held) = self.state.large_open() else {
            return;
        };
        let (name, size) = (held.name(), crate::large_file::megabytes(held.bytes));
        let mut open = true;
        let mut choice = None;
        widgets::dialog(
            ctx,
            &self.theme,
            &t!("Large drawing"),
            &mut open,
            420.0,
            |ui| {
                ui.label(t!(
                    "\"%{name}\" is %{size}. Open it anyway?",
                    name = name,
                    size = size
                ));
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        t!("LoriCAD is early in development: a drawing this large may be slow to open and use a lot of memory."),
                    )
                    .color(self.theme.colors.text_weak),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::primary_button(
                            ui,
                            &self.theme,
                            &loricad_ui::i18n::tr_in(key!("file: Open")),
                        )
                        .clicked()
                        {
                            choice = Some(true);
                        }
                        if widgets::secondary_button(ui, &self.theme, &t!("Cancel")).clicked() {
                            choice = Some(false);
                        }
                    });
                });
            },
        );
        if !open {
            choice = Some(false);
        }
        if let Some(choice) = choice {
            self.state.answer_large_open(choice);
        }
    }

    /// The file can be read, but editing it requires write access.
    pub(super) fn read_only_open_dialog(&mut self, ctx: &egui::Context) {
        let Some(path) = self.state.read_only_open() else {
            return;
        };
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let holder = self.state.read_only_holder();
        let mut open = true;
        let mut choice = None;
        widgets::dialog(
            ctx,
            &self.theme,
            &t!("Drawing in use or read-only"),
            &mut open,
            440.0,
            |ui| {
                ui.label(t!(
                    "\"%{name}\" is in use or is not writable. Open it read-only?",
                    name = name
                ));
                if let Some(who) = &holder {
                    ui.label(t!("In use by %{who}.", who = who));
                }
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::primary_button(ui, &self.theme, &t!("Open Read Only")).clicked()
                        {
                            choice = Some(true);
                        }
                        if widgets::secondary_button(ui, &self.theme, &t!("Cancel")).clicked() {
                            choice = Some(false);
                        }
                    });
                });
            },
        );
        if !open {
            choice = Some(false);
        }
        if let Some(choice) = choice {
            self.state.answer_read_only_open(choice);
            ctx.request_repaint();
        }
    }

    /// Exporting a DXF over the file a flattened drawing was imported from.
    pub(super) fn export_over_dialog(&mut self, ctx: &egui::Context) {
        let Some(path) = self.state.export_over() else {
            return;
        };
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let mut open = true;
        let mut choice = None;
        widgets::dialog(
            ctx,
            &self.theme,
            &t!("Export over the original?"),
            &mut open,
            460.0,
            |ui| {
                ui.label(t!(
                    "\"%{name}\" had objects above, below or tilted off the drawing plane. LoriCAD shows them from above and does not keep their heights, so this export would lose them from the file.",
                    name = name
                ));
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::secondary_button(ui, &self.theme, &t!("Export Anyway"))
                            .clicked()
                        {
                            choice = Some(true);
                        }
                        if widgets::primary_button(ui, &self.theme, &t!("Cancel")).clicked() {
                            choice = Some(false);
                        }
                    });
                });
            },
        );
        if !open {
            choice = Some(false);
        }
        if let Some(choice) = choice {
            self.state.answer_export_over(choice);
            ctx.request_repaint();
        }
    }

    /// Asks what to do with a drawing's unsaved changes: Save, Don't Save or
    /// Cancel. Escape and the close button mean Cancel.
    pub(super) fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(after) = self.state.quit.confirm.as_ref().map(|c| c.after()) else {
            return;
        };
        if self.state.hold_confirm() {
            ctx.request_repaint();
            return;
        }
        let Some(name) = self.state.confirm_subject().map(|d| d.title.clone()) else {
            // The drawing went away behind the question: move on.
            self.state.answer_confirm(Choice::Discard);
            return;
        };
        let saving = self
            .state
            .quit
            .confirm
            .as_ref()
            .is_some_and(|c| c.saving().is_some());
        let mut open = true;
        let mut choice = None;
        widgets::dialog(
            ctx,
            &self.theme,
            &t!("Unsaved changes"),
            &mut open,
            420.0,
            |ui| {
                ui.label(match after {
                    After::Close => t!("Save changes to \"%{name}\" before closing?", name = name),
                    After::Exit => t!("Save changes to \"%{name}\" before quitting?", name = name),
                });
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(t!("Your changes will be lost if you do not save them."))
                        .color(self.theme.colors.text_weak),
                );
                ui.add_space(14.0);
                if saving {
                    ui.label(
                        egui::RichText::new(t!("Saving...")).color(self.theme.colors.text_weak),
                    );
                    return;
                }
                // Wrapped in horizontal so the right-to-left layout is one row
                // tall instead of stretching the dialog.
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::primary_button(ui, &self.theme, &t!("Save")).clicked() {
                            choice = Some(Choice::Save);
                        }
                        if widgets::secondary_button(ui, &self.theme, &t!("Don't Save")).clicked() {
                            choice = Some(Choice::Discard);
                        }
                        if widgets::secondary_button(ui, &self.theme, &t!("Cancel")).clicked() {
                            choice = Some(Choice::Cancel);
                        }
                    });
                });
            },
        );
        if !open {
            choice = Some(Choice::Cancel);
        }
        if let Some(choice) = choice {
            self.state.answer_confirm_later(choice);
            ctx.request_repaint();
        }
    }
}
