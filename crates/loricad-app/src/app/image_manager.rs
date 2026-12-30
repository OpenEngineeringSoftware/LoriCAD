//! The Image Manager (`IMAGE`): the drawing's attached pictures with their
//! status, size, how many pictures show each, and their saved path, and the
//! buttons Reload, Unload, Detach and Path. Each button is one undo step.

use std::path::PathBuf;

use eframe::egui;
use loricad_canvas::ImageSlot;
use loricad_core::RasterImageDefId;
use loricad_ui::widgets;
use rust_i18n::t;

use super::LoriCADApp;
use crate::picker::Cleared;

const WIDTH: f32 = 700.0;
const LIST_HEIGHT: f32 = 220.0;
const PICTURES: (&str, &[&str]) = ("Images", &["png", "jpg", "jpeg", "bmp", "tif", "tiff"]);

/// The manager while it is open.
#[derive(Default)]
pub(crate) struct Manager {
    selected: Option<RasterImageDefId>,
    /// The path being typed for the selected picture.
    path: Option<String>,
    /// Why the last Path did not happen.
    problem: Option<String>,
}

/// What the manager shows of one definition.
struct Line {
    id: RasterImageDefId,
    name: String,
    loaded: bool,
    size: (u32, u32),
    path: String,
    uses: usize,
    status: Status,
}

enum Status {
    Unloaded,
    Loading,
    Loaded,
    Failed(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Choice {
    Reload,
    Unload,
    Detach,
    Path,
    PathOk,
    PathCancel,
    Close,
}

impl LoriCADApp {
    pub(super) fn image_manager_window(&mut self, ctx: &egui::Context) {
        let Some(mut manager) = self.state.command_dialogs.image_manager.take() else {
            return;
        };
        let lines = self.manager_lines();
        if manager
            .selected
            .is_some_and(|id| !lines.iter().any(|l| l.id == id))
        {
            manager.selected = None;
            manager.path = None;
        }
        let theme = &self.theme;
        let (mut open, mut choice) = (true, None);
        let selected = manager
            .selected
            .and_then(|id| lines.iter().find(|l| l.id == id));

        widgets::dialog(ctx, theme, &t!("Image Manager"), &mut open, WIDTH, |ui| {
            if lines.is_empty() {
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(t!("There are no pictures attached to this drawing."))
                        .color(theme.colors.text_weak),
                );
                ui.add_space(8.0);
            } else {
                egui::ScrollArea::vertical()
                    .max_height(LIST_HEIGHT)
                    .auto_shrink([false, true])
                    .show(ui, |ui| table(ui, theme, &lines, &mut manager));
            }
            ui.add_space(8.0);
            if let Some(path) = manager.path.as_mut() {
                ui.horizontal(|ui| {
                    ui.label(t!("Path:"));
                    // The buttons are laid out first, the field takes what is left.
                    let mut browse = None;
                    widgets::field_row(ui, path, |ui| {
                        if widgets::secondary_button(ui, theme, &t!("Cancel")).clicked() {
                            choice = Some(Choice::PathCancel);
                        }
                        if widgets::primary_button(ui, theme, &t!("OK")).clicked() {
                            choice = Some(Choice::PathOk);
                        }
                        browse = Cleared::button(ui, theme, &t!("Browse..."));
                    });
                    if let Some(pass) = browse {
                        let dir = selected
                            .and_then(|l| PathBuf::from(&l.path).parent().map(PathBuf::from));
                        if let Some(found) = self.state.picker.with(pass).open_file(
                            &t!("Select Image File"),
                            dir.as_deref().filter(|d| d.is_dir()),
                            PICTURES,
                        ) {
                            *path = found.to_string_lossy().into_owned();
                        }
                    }
                });
            }
            if let Some(why) = &manager.problem {
                ui.colored_label(ui.visuals().error_fg_color, why);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let has = selected.is_some() && manager.path.is_none();
                ui.add_enabled_ui(has, |ui| {
                    let unloaded = selected.is_some_and(|l| !l.loaded);
                    let reload = if unloaded { t!("Load") } else { t!("Reload") };
                    if widgets::secondary_button(ui, theme, &reload).clicked() {
                        choice = Some(Choice::Reload);
                    }
                    ui.add_enabled_ui(!unloaded, |ui| {
                        if widgets::secondary_button(ui, theme, &t!("Unload")).clicked() {
                            choice = Some(Choice::Unload);
                        }
                    });
                    if widgets::secondary_button(ui, theme, &t!("Detach")).clicked() {
                        choice = Some(Choice::Detach);
                    }
                    if widgets::secondary_button(ui, theme, &t!("Path...")).clicked() {
                        choice = Some(Choice::Path);
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::primary_button(ui, theme, &t!("Close")).clicked() {
                        choice = Some(Choice::Close);
                    }
                });
            });
        });

        let id = manager.selected;
        match (choice, id) {
            (Some(Choice::Reload), Some(id)) => self.state.image_reload(id),
            (Some(Choice::Unload), Some(id)) => self.state.image_set_loaded(id, false),
            (Some(Choice::Detach), Some(id)) => match self.state.image_detach(id) {
                Ok(()) => {
                    manager.selected = None;
                    manager.problem = None;
                }
                Err(held) => {
                    let why = t!(
                        "This picture cannot be detached, because a block holds it: %{blocks}. Remove it there in the Block Editor first.",
                        blocks = held.0.join(", ")
                    );
                    manager.problem = Some(why.into_owned());
                }
            },
            (Some(Choice::Path), Some(_)) => {
                manager.path = selected.map(|l| l.path.clone());
                manager.problem = None;
            }
            (Some(Choice::PathOk), Some(id)) => {
                let typed = manager.path.clone().unwrap_or_default();
                match self.state.image_set_path(id, &typed) {
                    Ok(()) => {
                        manager.path = None;
                        manager.problem = None;
                    }
                    Err(why) => manager.problem = Some(why),
                }
            }
            (Some(Choice::PathCancel), _) => {
                manager.path = None;
                manager.problem = None;
            }
            _ => {}
        }
        if choice != Some(Choice::Close) && open {
            self.state.command_dialogs.image_manager = Some(manager);
        }
    }

    /// One line for each definition of the open drawing.
    fn manager_lines(&self) -> Vec<Line> {
        let doc = &self.state.docs[self.state.active];
        let document = doc.session.document();
        let uses = document.raster_use_counts();
        let host = self.state.xref_host_dir().map(PathBuf::from);
        document
            .raster_defs()
            .iter()
            .map(|def| {
                let status = if !def.loaded {
                    Status::Unloaded
                } else {
                    match self.state.rasters.status(doc.uid, def.id) {
                        Some(ImageSlot::Ready(_)) => Status::Loaded,
                        Some(ImageSlot::Loading) => Status::Loading,
                        Some(ImageSlot::Failed(why)) => Status::Failed(why),
                        // Not drawn yet: say whether the file is there.
                        None => match loricad_files::resolve(&def.path, host.as_deref()) {
                            Ok(file) if file.is_file() => Status::Loaded,
                            _ => Status::Failed(t!("Not found").into_owned()),
                        },
                    }
                };
                Line {
                    id: def.id,
                    name: def.name.clone(),
                    loaded: def.loaded,
                    size: def.size_px,
                    path: def.path.clone(),
                    uses: uses.get(&def.id).copied().unwrap_or(0),
                    status,
                }
            })
            .collect()
    }
}

fn table(ui: &mut egui::Ui, theme: &loricad_ui::Theme, lines: &[Line], manager: &mut Manager) {
    egui::Grid::new("image_manager_table")
        .num_columns(5)
        .spacing([16.0, 6.0])
        .striped(true)
        .show(ui, |ui| {
            for heading in [
                t!("Name"),
                t!("Status"),
                t!("Size"),
                t!("Referenced"),
                t!("Saved Path"),
            ] {
                ui.label(egui::RichText::new(heading).color(theme.colors.text_weak));
            }
            ui.end_row();
            for line in lines {
                let on = manager.selected == Some(line.id);
                if ui.selectable_label(on, &line.name).clicked() {
                    manager.selected = Some(line.id);
                    manager.path = None;
                    manager.problem = None;
                }
                match &line.status {
                    Status::Unloaded => ui.label(t!("Unloaded")),
                    Status::Loading => ui.label(t!("Loading")),
                    Status::Loaded => ui.label(t!("Loaded")),
                    Status::Failed(why) => ui.colored_label(ui.visuals().error_fg_color, why),
                };
                ui.label(format!("{} x {}", line.size.0, line.size.1));
                ui.label(line.uses.to_string());
                ui.label(&line.path).on_hover_text(&line.path);
                ui.end_row();
            }
        });
}

#[cfg(test)]
impl LoriCADApp {
    /// For the width tests: the manager with its row for typing a path up.
    pub(in crate::app) fn open_image_path_row(&mut self) {
        let manager = Manager {
            selected: None,
            path: Some("C:/pictures/Site plan.png".into()),
            problem: None,
        };
        self.state.command_dialogs.image_manager = Some(manager);
    }
}
