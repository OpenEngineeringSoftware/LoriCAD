//! The bar above the window's panes (back, forward, up, search, filters,
//! Import, Add to library, the view) and the status line under them.

use eframe::egui;
use loricad_ui::{icons, Theme};

use super::actions::{self, Action};
use super::chrome;
use super::patterns::{PatternAction, PatternPlace, PatternSnap};
use super::shelf::{ShelfAction, ShelfKind, ShelfPlace, ShelfSnap};
use super::snapshot::Snapshot;
use super::{Place, View, Window};
use loricad_ui::i18n::tr;
use loricad_ui::key;
use rust_i18n::t;

impl Window {
    pub(super) fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        units: &[loricad_core::InsertUnits],
        actions: &mut Vec<Action>,
    ) {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            // For a kind other than blocks: the search's hint, the Import
            // button's tip and what it asks for.
            let kind = match &self.place {
                Place::Patterns(_) => Some((
                    key!("Search patterns"),
                    key!("Add hatch patterns from a .pat file"),
                    Action::Pattern(PatternAction::PickFile),
                )),
                Place::Linetypes(_) => {
                    let words = &super::Linetypes::WORDS;
                    let pick = Action::Linetype(ShelfAction::PickFile);
                    Some((words.search, words.import_tip, pick))
                }
                _ => None,
            };
            let up = match &self.place {
                Place::Mine(p)
                | Place::Patterns(PatternPlace::Mine(p))
                | Place::Linetypes(ShelfPlace::Mine(p)) => !p.is_empty(),
                _ => false,
            };
            let nav = [
                (
                    icons::CONTENT_BACK,
                    !self.back.is_empty(),
                    key!("Back"),
                    Action::Back,
                ),
                (
                    icons::CONTENT_FORWARD,
                    !self.forward.is_empty(),
                    key!("Forward"),
                    Action::Forward,
                ),
                (icons::CONTENT_UP, up, key!("Up one level"), Action::Up),
            ];
            for (icon, enabled, tip, action) in nav {
                if chrome::icon_button(ui, theme, icon, false, enabled, tip).clicked() {
                    actions.push(action);
                }
            }
            ui.add_space(6.0);
            ui.allocate_ui(egui::vec2(240.0, 24.0), |ui| {
                let hint = match &kind {
                    Some((search, _, _)) => tr(search),
                    None => t!("Search blocks"),
                };
                loricad_ui::widgets::text_field(ui, theme, &mut self.search, &hint);
            });
            if kind.is_none() {
                self.filter.menu(ui, theme, units);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some((_, tip, pick)) = &kind {
                    if ui.button(t!("Import")).on_hover_text(tr(tip)).clicked() {
                        actions.push(pick.clone());
                    }
                } else {
                    import_menu(ui, actions);
                }
                if kind.is_none()
                    && ui
                        .button(t!("Add to library"))
                        .on_hover_text(t!(
                            "Add the selected objects, or a block of this drawing (LIBADD)"
                        ))
                        .clicked()
                {
                    actions.push(Action::AddObjects);
                }
                ui.add_space(6.0);
                chrome::segmented(
                    ui,
                    theme,
                    &mut self.view,
                    &[
                        (View::List, icons::HOME_VIEW_LIST, key!("List")),
                        (View::Grid, icons::HOME_VIEW_GRID, key!("Thumbnails")),
                    ],
                );
            });
        });
        ui.add_space(2.0);
    }

    pub(super) fn status_bar(
        &mut self,
        ui: &mut egui::Ui,
        snap: &Snapshot,
        patterns: &PatternSnap,
        lines: &ShelfSnap<loricad_core::linetype::LinetypeDef>,
        actions: &mut Vec<Action>,
    ) {
        ui.horizontal(|ui| {
            if self.pattern_taken_bar(ui, actions)
                || self.shelf_waiting::<super::Linetypes>(ui, actions)
            {
                return;
            }
            if let Some(name) = self.taken.clone() {
                ui.label(t!("The library already has \"%{name}\":", name = name));
                if ui.button(t!("Keep both")).clicked() {
                    actions.push(Action::AddFromDrawing(
                        name.clone(),
                        actions::Taken::KeepBoth,
                    ));
                }
                if ui.button(t!("Replace it")).clicked() {
                    actions.push(Action::AddFromDrawing(
                        name.clone(),
                        actions::Taken::Replace,
                    ));
                }
                if ui.button(t!("Cancel")).clicked() {
                    actions.push(Action::DropOffer);
                }
            } else if self.shelf_offer::<super::Linetypes>(ui, actions) {
            } else if self.status.is_empty() {
                let text = match &self.place {
                    Place::Patterns(_) => {
                        let count = patterns.subfolders.len() + patterns.items.len();
                        t!("%{count} items", count = count).into_owned()
                    }
                    Place::Linetypes(_) => {
                        let count = lines.subfolders.len() + lines.items.len();
                        t!("%{count} items", count = count).into_owned()
                    }
                    _ => snap.count_text(self),
                };
                ui.weak(text);
            } else {
                ui.label(&self.status);
            }
        });
    }
}

/// The blocks' Import button: a file's blocks, or a folder's files.
fn import_menu(ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    let menu = ui.menu_button(t!("Import"), |ui| {
        let file = ui
            .button(t!("A file..."))
            .on_hover_text(t!("Add blocks from a drawing file: .lcad, DXF or DWG"));
        if file.clicked() {
            actions.push(Action::ImportFile);
            ui.close();
        }
        let folder = ui
            .button(t!("A folder..."))
            .on_hover_text(t!("Add each drawing file of a folder as a block"));
        if folder.clicked() {
            actions.push(Action::ImportFolder);
            ui.close();
        }
    });
    menu.response
        .on_hover_text(t!("Add blocks from a file or a folder"));
}
