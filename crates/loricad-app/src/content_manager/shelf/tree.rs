//! A kind's part of the tree, in its own tab: My ... with its folders,
//! This drawing, Built-in, Favourites, Recent and Trash.

use std::marker::PhantomData;

use eframe::egui;
use loricad_content::blocks_payload::folder;
use loricad_ui::i18n::tr;
use loricad_ui::{icons, key, Theme};
use rust_i18n::t;

use super::super::actions::Action;
use super::super::chrome;
use super::super::Place;
use super::{ShelfAction, ShelfEditing, ShelfKind, ShelfPlace, ShelfSnap};

/// What is dragged when a library definition of kind `K` is: its id.
pub struct Dragged<K>(pub i64, PhantomData<fn() -> K>);

impl<K> Dragged<K> {
    pub fn new(id: i64) -> Self {
        Self(id, PhantomData)
    }
}

pub fn show<K: ShelfKind>(
    ui: &mut egui::Ui,
    theme: &Theme,
    place: &Place,
    snap: &ShelfSnap<K::Def>,
    actions: &mut Vec<Action>,
) {
    let words = &K::WORDS;
    let here = K::unwrap(place);
    folder_node::<K>(ui, theme, here, snap, "", actions);
    let rows = [
        (
            ShelfPlace::Drawing,
            icons::CONTENT_DRAWING,
            key!("This drawing"),
            None,
        ),
        (ShelfPlace::BuiltIn, words.icon, key!("Built-in"), None),
        (
            ShelfPlace::Favourites,
            icons::CONTENT_FAVOURITE,
            key!("Favourites"),
            Some(snap.favourites),
        ),
        (
            ShelfPlace::Recent,
            icons::CONTENT_RECENT,
            key!("Recent"),
            None,
        ),
        (
            ShelfPlace::Trash,
            icons::CONTENT_TRASH,
            key!("Trash"),
            Some(snap.trash),
        ),
    ];
    for (target, icon, label, count) in rows {
        let on = here == Some(&target);
        // Rows of the tree have the same words: their ids must differ.
        let response = ui
            .push_id((words.id, label), |ui| {
                chrome::nav_row(ui, theme, icon, &tr(label), count, on)
            })
            .inner;
        if response.clicked() {
            actions.push(Action::Go(K::wrap(target)));
        }
    }
}

fn go<K: ShelfKind>(path: &str) -> Action {
    Action::Go(K::wrap(ShelfPlace::Mine(path.to_owned())))
}

fn folder_node<K: ShelfKind>(
    ui: &mut egui::Ui,
    theme: &Theme,
    here: Option<&ShelfPlace>,
    snap: &ShelfSnap<K::Def>,
    path: &str,
    actions: &mut Vec<Action>,
) {
    let mine = tr(K::WORDS.mine);
    let label = if path.is_empty() {
        &mine
    } else {
        folder::name(path)
    };
    let kids: Vec<&String> = snap
        .folders
        .iter()
        .filter(|f| folder::same(folder::parent(f), path))
        .collect();
    let on = matches!(here, Some(ShelfPlace::Mine(p)) if folder::same(p, path));
    let mut row = |ui: &mut egui::Ui| {
        let response = chrome::nav_row(ui, theme, icons::CONTENT_FOLDER, label, None, on);
        if response.clicked() {
            actions.push(go::<K>(path));
        }
        drop_target::<K>(ui, theme, &response, path, actions);
        folder_menu::<K>(&response, path, actions);
    };
    if kids.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(ui.spacing().indent);
            row(ui);
        });
        return;
    }
    let id = ui.make_persistent_id((K::WORDS.id, "folder", path.to_lowercase()));
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, path.is_empty())
        .show_header(ui, |ui| row(ui))
        .body(|ui| {
            for kid in kids {
                folder_node::<K>(ui, theme, here, snap, kid, actions);
            }
        });
}

/// A definition dragged from the contents and dropped on a folder (in the
/// tree or among the contents) moves there.
pub(super) fn drop_target<K: ShelfKind>(
    ui: &egui::Ui,
    theme: &Theme,
    response: &egui::Response,
    path: &str,
    actions: &mut Vec<Action>,
) {
    if response.dnd_hover_payload::<Dragged<K>>().is_some() {
        ui.painter().rect_stroke(
            response.rect,
            3.0,
            egui::Stroke::new(1.5_f32, theme.colors.accent),
            egui::StrokeKind::Inside,
        );
    }
    if let Some(dropped) = response.dnd_release_payload::<Dragged<K>>() {
        actions.push(K::act(ShelfAction::Move(dropped.0, path.to_owned())));
    }
}

fn folder_menu<K: ShelfKind>(response: &egui::Response, path: &str, actions: &mut Vec<Action>) {
    response.context_menu(|ui| {
        if ui.button(t!("New folder")).clicked() {
            actions.push(go::<K>(path));
            actions.push(K::act(ShelfAction::Edit(Some(ShelfEditing::NewFolder {
                parent: path.to_owned(),
                text: String::new(),
            }))));
            ui.close();
        }
        if !path.is_empty() {
            if ui.button(t!("Rename")).clicked() {
                actions.push(K::act(ShelfAction::Edit(Some(
                    ShelfEditing::RenameFolder {
                        path: path.to_owned(),
                        text: folder::name(path).to_owned(),
                    },
                ))));
                ui.close();
            }
            if ui.button(tr(K::WORDS.delete_folder)).clicked() {
                actions.push(K::act(ShelfAction::DeleteFolder(path.to_owned())));
                ui.close();
            }
        }
    });
}
