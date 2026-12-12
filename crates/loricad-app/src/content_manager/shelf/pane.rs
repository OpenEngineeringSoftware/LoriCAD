//! The contents pane while a kind's place is shown: its folders and
//! definitions as tiles or a list, and the bar for typing a folder's name.

use eframe::egui;
use loricad_content::blocks_payload::folder;
use loricad_content::library::Stored;
use loricad_ui::i18n::tr;
use loricad_ui::{icons, key, Theme};
use rust_i18n::t;

use super::super::actions::Action;
use super::super::contents::{tile, Picture};
use super::super::list::{empty_state, list_header, list_row, list_widths};
use super::super::{View, Window};
use super::drawing::add_button;
use super::tree::{drop_target, Dragged};
use super::{Chosen, Item, ShelfAction, ShelfEditing, ShelfKind, ShelfPlace, ShelfSnap};

impl Window {
    pub(in crate::content_manager) fn shelf_contents<K: ShelfKind>(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        place: &ShelfPlace,
        snap: &ShelfSnap<K::Def>,
        actions: &mut Vec<Action>,
    ) {
        let without_library = matches!(place, ShelfPlace::BuiltIn | ShelfPlace::Drawing);
        if let (Some(problem), false) = (&snap.problem, without_library) {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(problem);
                ui.weak(t!(
                    "Choose the folder on Settings > Files > Block library folder."
                ));
            });
            return;
        }
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(place.title(&K::WORDS))
                    .size(theme.font_size_heading)
                    .color(theme.colors.text),
            );
            if *place == ShelfPlace::Trash && !snap.items.is_empty() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(t!("Empty the Trash")).clicked() {
                        actions.push(K::act(ShelfAction::EmptyTrash));
                    }
                });
            }
        });
        self.shelf_edit_bar::<K>(ui, actions);
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.shelf_items::<K>(ui, theme, place, snap, actions)
            });
    }

    fn shelf_items<K: ShelfKind>(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        place: &ShelfPlace,
        snap: &ShelfSnap<K::Def>,
        actions: &mut Vec<Action>,
    ) {
        if snap.subfolders.is_empty() && snap.items.is_empty() {
            let narrowed = !self.search.trim().is_empty();
            empty_state(ui, theme, narrowed, place.empty_text(&K::WORDS));
            return;
        }
        let chosen = K::state_ref(self).chosen.clone();
        let open = |path: &String| Action::Go(K::wrap(ShelfPlace::Mine(path.clone())));
        match self.view {
            View::Grid => {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                    for path in &snap.subfolders {
                        let go = tile(ui, theme, folder::name(path), false, Picture::Folder);
                        drop_target::<K>(ui, theme, &go, path, actions);
                        if go.double_clicked() {
                            actions.push(open(path));
                        }
                    }
                    for item in &snap.items {
                        let name = item.def.name();
                        let label = if item.favourite {
                            format!("\u{2605} {name}")
                        } else {
                            name.to_owned()
                        };
                        let on = chosen.as_ref() == Some(&item.chosen);
                        let paint = |p: &egui::Painter, r: egui::Rect, c: egui::Color32| {
                            K::paint(p, r, &item.def, c, false)
                        };
                        let response = tile(ui, theme, &label, on, Picture::Painted(&paint));
                        interactions::<K>(&response, item, actions);
                    }
                });
            }
            View::List => {
                let widths = list_widths(ui);
                let headings = [key!("Name"), key!("Unit"), key!("Description")];
                list_header(ui, theme, widths, headings);
                for path in &snap.subfolders {
                    let kind = t!("Folder");
                    let cells = [folder::name(path), &kind, ""];
                    let icon = Some(icons::CONTENT_FOLDER);
                    let row = list_row(ui, theme, widths, false, cells, icon);
                    drop_target::<K>(ui, theme, &row, path, actions);
                    if row.double_clicked() {
                        actions.push(open(path));
                    }
                }
                for item in &snap.items {
                    let on = chosen.as_ref() == Some(&item.chosen);
                    let unit = unit_name(K::metric(&item.def));
                    let icon = item.favourite.then_some(icons::CONTENT_FAVOURITE);
                    let cells = [item.def.name(), &unit, item.def.description()];
                    let response = list_row(ui, theme, widths, on, cells, icon);
                    interactions::<K>(&response, item, actions);
                }
            }
        }
    }

    /// The row for typing a folder's name.
    fn shelf_edit_bar<K: ShelfKind>(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let state = K::state(self);
        let (label, text) = match &mut state.editing {
            Some(ShelfEditing::NewFolder { text, .. }) => (t!("New folder name"), text),
            Some(ShelfEditing::RenameFolder { text, .. }) => (t!("Folder name"), text),
            _ => return,
        };
        let (mut accept, mut cancel) = (false, false);
        ui.horizontal(|ui| {
            ui.label(label);
            let id = egui::Id::unique((K::WORDS.id, "folder_name"));
            let typing_here = ui.memory(|m| m.has_focus(id));
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add(egui::TextEdit::singleline(text).id(id).desired_width(200.0))
                .request_focus();
            accept = ui.button(t!("OK")).clicked() || (typing_here && enter);
            cancel =
                ui.button(t!("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
        });
        let name = text.trim().to_owned();
        if cancel {
            actions.push(K::act(ShelfAction::Edit(None)));
        } else if accept {
            match &state.editing {
                Some(ShelfEditing::NewFolder { parent, .. }) => {
                    let path = folder::join(parent, &name);
                    actions.push(K::act(ShelfAction::NewFolder(path)));
                }
                Some(ShelfEditing::RenameFolder { path, .. }) => {
                    let to = folder::join(folder::parent(path), &name);
                    actions.push(K::act(ShelfAction::RenameFolder(path.clone(), to)));
                }
                _ => {}
            }
        }
    }
}

/// Click to choose, double-click to use, drag a library definition to a
/// folder, right-click for the menu.
fn interactions<K: ShelfKind>(
    response: &egui::Response,
    item: &Item<K::Def>,
    actions: &mut Vec<Action>,
) {
    let name = item.def.name().to_owned();
    if response.clicked() {
        actions.push(K::act(ShelfAction::Choose(Some(item.chosen.clone()))));
    }
    if response.double_clicked() {
        match item.chosen {
            Chosen::Trashed(_) => {}
            Chosen::Drawing(_) => actions.push(K::act(ShelfAction::InDrawing(name.clone()))),
            _ => actions.push(K::act(ShelfAction::Use(name.clone(), false))),
        }
    }
    if let Chosen::Library(id) = item.chosen {
        if response.drag_started() {
            response.dnd_set_drag_payload(Dragged::<K>::new(id));
        }
    }
    response.context_menu(|ui| {
        if let Chosen::Trashed(id) = item.chosen {
            if ui.button(t!("Restore")).clicked() {
                actions.push(K::act(ShelfAction::Restore(id)));
                ui.close();
            }
            return;
        }
        if let Chosen::Drawing(_) = item.chosen {
            if add_button::<K>(ui, item, actions) {
                ui.close();
            }
            return;
        }
        if use_and_favourite::<K>(ui, item, actions) {
            ui.close();
        }
        if let Chosen::Library(id) = item.chosen {
            if ui.button(t!("Rename")).clicked() {
                actions.push(K::act(ShelfAction::Choose(Some(item.chosen.clone()))));
                let text = name.clone();
                let editing = ShelfEditing::Rename { id, text };
                actions.push(K::act(ShelfAction::Edit(Some(editing))));
                ui.close();
            }
            if ui.button(t!("Delete")).clicked() {
                actions.push(K::act(ShelfAction::Delete(id)));
                ui.close();
            }
        }
    });
}

/// The button that does what a double-click does, and the one that makes
/// the definition a favourite or not; true when one was clicked.
pub(super) fn use_and_favourite<K: ShelfKind>(
    ui: &mut egui::Ui,
    item: &Item<K::Def>,
    actions: &mut Vec<Action>,
) -> bool {
    let name = item.def.name().to_owned();
    if ui.button(tr(K::WORDS.use_it)).clicked() {
        actions.push(K::act(ShelfAction::Use(name, false)));
        return true;
    }
    let favourite = if item.favourite {
        t!("Remove from Favourites")
    } else {
        t!("Add to Favourites")
    };
    if ui.button(favourite).clicked() {
        actions.push(K::act(ShelfAction::Favourite(name, !item.favourite)));
        return true;
    }
    false
}

pub(super) fn unit_name(metric: bool) -> String {
    if metric {
        t!("millimetres").into_owned()
    } else {
        t!("inches").into_owned()
    }
}
