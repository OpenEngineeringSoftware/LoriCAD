//! The Automation page of the Settings dialog.

use eframe::egui;
use loricad_ui::{widgets, Theme};

use crate::settings::Settings;
use rust_i18n::t;

/// One open connection as the page shows it.
pub struct ConnectionRow {
    pub id: u64,
    pub client: String,
    pub write: bool,
    /// May run the commands marked safe (zoom, grid and snap, select all)
    /// and start commands for the user to finish.
    pub commands: bool,
    /// May open, save and export files in the approved folders.
    pub files: bool,
}

pub fn page(
    ui: &mut egui::Ui,
    theme: &Theme,
    draft: &mut Settings,
    connections: &mut [ConnectionRow],
    request: &mut Option<crate::settings_ui::FolderRequest>,
) {
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        server_groups(ui, theme, draft);
        let ui = &mut cols[1];
        connection_groups(ui, theme, draft, connections, request);
    });
}

fn server_groups(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    widgets::group_box(ui, theme, &t!("MCP server (experimental)"), |ui| {
        ui.checkbox(
            &mut draft.automation_enabled,
            t!("Let AI assistants work with the open drawings"),
        );
        ui.label(
            egui::RichText::new(
                t!("Starts a local, per-user endpoint that the loricad-mcp program connects to. A connection can only read until you tick Allow changes for it below; each change it makes is one undo step. Turn this off to disconnect everything. (Setting LORICAD_AUTOMATION=1 turns it on for one run without saving.)"),
            )
            .size(theme.font_size_small)
            .color(theme.colors.text_weak),
        );
    });
    ui.add_space(6.0);
    widgets::group_box(
        ui,
        theme,
        &t!("Connect an assistant"),
        |ui| match super::setup::sidecar_path() {
            Some(program) => {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!("Program: {}", program.display()))
                            .size(theme.font_size_small),
                    )
                    .truncate(),
                )
                .on_hover_text(program.display().to_string());
                if widgets::secondary_button(ui, theme, &t!("Copy MCP config")).clicked() {
                    ui.ctx().copy_text(super::setup::config_snippet(&program));
                }
                ui.label(
                    egui::RichText::new(
                        t!("Paste it into your assistant's MCP settings (see docs/mcp.md), then restart the assistant."),
                    )
                    .size(theme.font_size_small)
                    .color(theme.colors.text_weak),
                );
            }
            None => {
                ui.label(
                    egui::RichText::new(
                        t!("The loricad-mcp program is not next to this one. Build it with cargo build --release -p loricad-mcp, or use a release that includes it."),
                    )
                    .size(theme.font_size_small)
                    .color(theme.colors.text_weak),
                );
            }
        },
    );
}

fn connection_groups(
    ui: &mut egui::Ui,
    theme: &Theme,
    draft: &mut Settings,
    connections: &mut [ConnectionRow],
    request: &mut Option<crate::settings_ui::FolderRequest>,
) {
    widgets::group_box(ui, theme, &t!("Connections"), |ui| {
        if connections.is_empty() {
            ui.label(
                egui::RichText::new(t!("None"))
                    .size(theme.font_size_small)
                    .color(theme.colors.text_weak),
            );
        }
        for row in connections.iter_mut() {
            ui.horizontal(|ui| {
                ui.label(&row.client);
                ui.checkbox(&mut row.write, t!("Allow changes"));
                ui.checkbox(&mut row.commands, t!("Allow commands"));
                ui.checkbox(&mut row.files, t!("Allow files"));
            });
        }
    });
    ui.add_space(6.0);
    widgets::group_box(ui, theme, &t!("Approved folders"), |ui| {
        ui.label(
            egui::RichText::new(
                t!("A connection with Allow files can open and write files only inside these folders. Replacing an existing file asks you first."),
            )
            .size(theme.font_size_small)
            .color(theme.colors.text_weak),
        );
        let mut remove = None;
        for (i, root) in draft.automation_roots.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(root.display().to_string());
                if ui.small_button(t!("Remove")).clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            draft.automation_roots.remove(i);
        }
        let add = crate::picker::Cleared::button(ui, theme, &t!("Add folder..."));
        if let Some(pass) = add {
            *request = Some(crate::settings_ui::FolderRequest::Approve(pass));
        }
    });
}
