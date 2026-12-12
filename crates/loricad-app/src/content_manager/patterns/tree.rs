//! The patterns' part of the tree, in its own tab: My patterns with its
//! folders, Built-in, Favourites, Recent and Trash.

use eframe::egui;
use loricad_content::blocks_payload::folder;
use loricad_ui::i18n::tr;
use loricad_ui::{icons, key, Theme};
use rust_i18n::t;

use super::super::actions::Action;
use super::super::chrome;
use super::super::Place;
use super::{PatternAction, PatternEditing, PatternPlace, PatternSnap};

/// What is dragged when a library pattern is: its id.
#[derive(Clone, Copy, Debug)]
pub struct DraggedPattern(pub i64);

pub fn show(
    ui: &mut egui::Ui,
    theme: &Theme,
    place: &Place,
    snap: &PatternSnap,
    actions: &mut Vec<Action>,
) {
    let here = match place {
        Place::Patterns(p) => Some(p),
        _ => None,
    };
    folder_node(ui, theme, here, snap, "", actions);
    let rows = [
        (
            PatternPlace::Drawing,
            icons::CONTENT_DRAWING,
            key!("This drawing"),
            None,
        ),
        (
            PatternPlace::BuiltIn,
            icons::DRAW_HATCH,
            key!("Built-in"),
            None,
        ),
        (
            PatternPlace::Favourites,
            icons::CONTENT_FAVOURITE,
            key!("Favourites"),
            Some(snap.favourites),
        ),
        (
            PatternPlace::Recent,
            icons::CONTENT_RECENT,
            key!("Recent"),
            None,
        ),
        (
            PatternPlace::Trash,
            icons::CONTENT_TRASH,
            key!("Trash"),
            Some(snap.trash),
        ),
    ];
    for (target, icon, label, count) in rows {
        let on = here == Some(&target);
        // Two rows of the tree have the same words: their ids must differ.
        let response = ui
            .push_id(("cm_pattern_row", label), |ui| {
                chrome::nav_row(ui, theme, icon, &tr(label), count, on)
            })
            .inner;
        if response.clicked() {
            actions.push(Action::Go(Place::Patterns(target)));
        }
    }
}

fn go(path: &str) -> Action {
    Action::Go(Place::Patterns(PatternPlace::Mine(path.to_owned())))
}

fn folder_node(
    ui: &mut egui::Ui,
    theme: &Theme,
    here: Option<&PatternPlace>,
    snap: &PatternSnap,
    path: &str,
    actions: &mut Vec<Action>,
) {
    let mine = t!("My patterns");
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
    let on = matches!(here, Some(PatternPlace::Mine(p)) if folder::same(p, path));
    let mut row = |ui: &mut egui::Ui| {
        let response = chrome::nav_row(ui, theme, icons::CONTENT_FOLDER, label, None, on);
        if response.clicked() {
            actions.push(go(path));
        }
        drop_target(ui, theme, &response, path, actions);
        folder_menu(&response, path, actions);
    };
    if kids.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(ui.spacing().indent);
            row(ui);
        });
        return;
    }
    let id = ui.make_persistent_id(("cm_pattern_folder", path.to_lowercase()));
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, path.is_empty())
        .show_header(ui, |ui| row(ui))
        .body(|ui| {
            for kid in kids {
                folder_node(ui, theme, here, snap, kid, actions);
            }
        });
}

/// A pattern dragged from the contents and dropped on a folder (in the tree
/// or among the contents) moves there.
pub(super) fn drop_target(
    ui: &egui::Ui,
    theme: &Theme,
    response: &egui::Response,
    path: &str,
    actions: &mut Vec<Action>,
) {
    if response.dnd_hover_payload::<DraggedPattern>().is_some() {
        ui.painter().rect_stroke(
            response.rect,
            3.0,
            egui::Stroke::new(1.5_f32, theme.colors.accent),
            egui::StrokeKind::Inside,
        );
    }
    if let Some(dropped) = response.dnd_release_payload::<DraggedPattern>() {
        actions.push(Action::Pattern(PatternAction::Move(
            dropped.0,
            path.to_owned(),
        )));
    }
}

fn folder_menu(response: &egui::Response, path: &str, actions: &mut Vec<Action>) {
    response.context_menu(|ui| {
        if ui.button(t!("New folder")).clicked() {
            actions.push(go(path));
            actions.push(Action::Pattern(PatternAction::Edit(Some(
                PatternEditing::NewFolder {
                    parent: path.to_owned(),
                    text: String::new(),
                },
            ))));
            ui.close();
        }
        if !path.is_empty() {
            if ui.button(t!("Rename")).clicked() {
                actions.push(Action::Pattern(PatternAction::Edit(Some(
                    PatternEditing::RenameFolder {
                        path: path.to_owned(),
                        text: folder::name(path).to_owned(),
                    },
                ))));
                ui.close();
            }
            if ui.button(t!("Delete (patterns go to the Trash)")).clicked() {
                actions.push(Action::Pattern(PatternAction::DeleteFolder(
                    path.to_owned(),
                )));
                ui.close();
            }
        }
    });
}
