//! The window for importing a kind's definitions from a file, apart from the
//! Content Manager so a large file has room: the file's definitions as tiles
//! or a list, each with its picture, to tick; then the unit, the folder and
//! what to do with a name the library has. A built-in name is shown but
//! cannot be ticked: the built-in definition is used for it.

use std::collections::HashSet;

use eframe::egui;
use loricad_content::blocks_payload::folder;
use loricad_content::library::Stored;
use loricad_ui::i18n::tr;
use loricad_ui::{icons, key, Theme};
use rust_i18n::t;

use super::super::chrome;
use super::super::contents::{tile, Picture};
use super::super::import::ImportTaken;
use super::super::list::{list_header, list_row, list_widths};
use super::super::{Env, View, Window};
use super::{fill, Draft, ShelfAction, ShelfKind};

impl Window {
    /// Draws the import window of kind `K` while an import is under way;
    /// says what the user asked for.
    pub(in crate::content_manager) fn show_shelf_import<K: ShelfKind>(
        &mut self,
        ctx: &egui::Context,
        theme: &Theme,
        env: &Env,
    ) -> Vec<ShelfAction> {
        let mut actions = Vec::new();
        let state = K::state(self);
        let true_size = &mut state.true_size;
        let Some(draft) = &mut state.import else {
            return actions;
        };
        let known: HashSet<String> = env
            .library
            .with(|lib| {
                let live = lib.live::<K::Def>();
                live.iter().map(|p| p.name().to_lowercase()).collect()
            })
            .unwrap_or_default();
        let mut open = true;
        egui::Window::new(tr(K::WORDS.import_title))
            .id(egui::Id::unique((K::WORDS.id, "import_window")))
            .open(&mut open)
            .default_size([800.0, 600.0])
            .min_size([520.0, 380.0])
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                draft_ui::<K>(ui, theme, draft, true_size, &known, &mut actions)
            });
        if !open {
            actions.push(ShelfAction::CancelImport);
        }
        actions
    }
}

/// Whether `def` is shown with the search words `search`.
fn matches<D: Stored>(def: &D, search: &str) -> bool {
    let words = search.trim().to_lowercase();
    let name = def.name().to_lowercase();
    let description = def.description().to_lowercase();
    words.is_empty()
        || words
            .split_whitespace()
            .all(|w| name.contains(w) || description.contains(w))
}

fn draft_ui<K: ShelfKind>(
    ui: &mut egui::Ui,
    theme: &Theme,
    draft: &mut Draft<K::Def>,
    true_size: &mut bool,
    known: &HashSet<String>,
    actions: &mut Vec<ShelfAction>,
) {
    let words = &K::WORDS;
    ui.strong(fill(words.import_from, &[("file", &draft.file)]));
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut draft.search)
                .hint_text(tr(words.search))
                .desired_width(200.0),
        );
        if ui.small_button(t!("Select all")).clicked() {
            for (d, on) in &mut draft.items {
                *on = !K::Def::is_built_in(d.name());
            }
        }
        if ui.small_button(t!("Select none")).clicked() {
            draft.items.iter_mut().for_each(|(_, on)| *on = false);
        }
        let ticked = draft.items.iter().filter(|(_, on)| *on).count();
        ui.weak(t!(
            "%{ticked} of %{count} ticked",
            ticked = ticked,
            count = draft.items.len()
        ));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            chrome::segmented(
                ui,
                theme,
                &mut draft.view,
                &[
                    (View::List, icons::HOME_VIEW_LIST, key!("List")),
                    (View::Grid, icons::HOME_VIEW_GRID, key!("Thumbnails")),
                ],
            );
            if K::REAL_SIZE {
                ui.checkbox(true_size, t!("Real size")).on_hover_text(t!(
                    "Off: a pattern too coarse to show a few repeats is drawn smaller."
                ));
            }
        });
    });
    ui.separator();
    // The settings first, at the bottom, so the definitions take what is
    // left of the window's height and never push it taller.
    egui::Panel::bottom((words.id, "import_settings_panel"))
        .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 6)))
        .show(ui, |ui| {
            focus_line::<K>(ui, draft);
            settings::<K>(ui, draft, actions);
        });
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| shown::<K>(ui, theme, draft, *true_size, known));
}

/// The file's definitions that the search leaves, as tiles or rows; a click
/// ticks or unticks one.
fn shown<K: ShelfKind>(
    ui: &mut egui::Ui,
    theme: &Theme,
    draft: &mut Draft<K::Def>,
    true_size: bool,
    known: &HashSet<String>,
) {
    let metric = draft.metric;
    let search = draft.search.clone();
    let widths = list_widths(ui);
    let view = draft.view;
    if view == View::List {
        let headings = [key!("Name"), key!("Note"), key!("Description")];
        list_header(ui, theme, widths, headings);
    }
    let mut count = 0;
    let mut hovered = None;
    let mut each = |ui: &mut egui::Ui, def: &K::Def, on: &mut bool| {
        count += 1;
        let built_in = K::Def::is_built_in(def.name());
        let note = if built_in {
            t!("built in, left out").into_owned()
        } else if known.contains(&def.name().to_lowercase()) {
            t!("already in the library").into_owned()
        } else {
            String::new()
        };
        let mut seen = def.clone();
        seen.set_metric(metric);
        let paint = |p: &egui::Painter, r: egui::Rect, c: egui::Color32| {
            K::paint(p, r, &seen, c, true_size)
        };
        let response = if view == View::Grid {
            let r = tile(ui, theme, def.name(), *on, Picture::Painted(&paint));
            if *on {
                chrome::paint_tick(ui.painter(), r.rect.min + egui::vec2(12.0, 12.0), theme);
            }
            if note.is_empty() {
                r
            } else {
                r.on_hover_text(note)
            }
        } else {
            let cells = [def.name(), note.as_str(), def.description()];
            let r = list_row(ui, theme, widths, *on, cells, None);
            let thumb = egui::Rect::from_center_size(
                egui::pos2(r.rect.min.x + 12.0, r.rect.center().y),
                egui::Vec2::splat(r.rect.height() - 4.0),
            );
            ui.painter().rect_filled(thumb, 2.0, theme.colors.canvas_bg);
            paint(ui.painter(), thumb, theme.colors.text);
            r
        };
        if response.clicked() && !built_in {
            *on = !*on;
        }
        if response.hovered() {
            hovered = Some(def.name().to_owned());
        }
    };
    let items = draft.items.iter_mut().filter(|(d, _)| matches(d, &search));
    if view == View::Grid {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            for (def, on) in items {
                each(ui, def, on);
            }
        });
    } else {
        for (def, on) in items {
            each(ui, def, on);
        }
    }
    if hovered.is_some() {
        draft.focus = hovered;
    }
    if count == 0 {
        ui.weak(tr(K::WORDS.no_match));
    }
}

/// The unit, the folder, what to do with a name the library has, and the
/// buttons.
fn settings<K: ShelfKind>(
    ui: &mut egui::Ui,
    draft: &mut Draft<K::Def>,
    actions: &mut Vec<ShelfAction>,
) {
    let problem = folder::check_path(
        draft.folder.trim().trim_matches('/'),
        folder::MAX_LIBRARY_DEPTH,
    )
    .err();
    egui::Grid::new((K::WORDS.id, "import_settings"))
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label(t!("Sizes in"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut draft.metric, true, t!("millimetres"));
                ui.radio_value(&mut draft.metric, false, t!("inches"));
            });
            ui.end_row();
            ui.label(t!("Into folder"));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut draft.folder).desired_width(220.0));
                if let Some(problem) = &problem {
                    ui.colored_label(egui::Color32::LIGHT_RED, problem.to_string());
                }
            });
            ui.end_row();
            ui.label(t!("A name the library has"));
            egui::ComboBox::from_id_salt((K::WORDS.id, "import_taken"))
                .selected_text(tr(draft.taken.label()))
                .show_ui(ui, |ui| {
                    for choice in ImportTaken::ALL {
                        ui.selectable_value(&mut draft.taken, choice, tr(choice.label()));
                    }
                });
            ui.end_row();
        });
    let ticked = draft.items.iter().any(|(_, on)| *on);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.button(t!("Cancel")).clicked() {
            actions.push(ShelfAction::CancelImport);
        }
        let import = egui::Button::new(t!("Import"));
        if ui
            .add_enabled(ticked && problem.is_none(), import)
            .clicked()
        {
            actions.push(ShelfAction::RunImport);
        }
    });
}

/// The name and description of the definition last pointed at, so a
/// description is read without opening the list view.
fn focus_line<K: ShelfKind>(ui: &mut egui::Ui, draft: &Draft<K::Def>) {
    let focus = draft
        .focus
        .as_ref()
        .and_then(|name| draft.items.iter().find(|(d, _)| d.name() == name));
    ui.horizontal(|ui| match focus {
        Some((def, _)) => {
            ui.strong(def.name());
            if def.description().is_empty() {
                ui.weak(t!("(no description)"));
            } else {
                ui.label(def.description());
            }
        }
        None => {
            ui.weak(tr(K::WORDS.point_at));
        }
    });
    ui.separator();
}
