//! The window for importing hatch patterns from a `.pat` file, apart from the
//! Content Manager so a large file has room: the file's patterns as tiles or
//! a list, each with its preview at the chosen unit, to tick; then the unit,
//! the folder and what to do with a name the library has. A built-in name is
//! shown but cannot be ticked: the built-in pattern is used for it.

use std::collections::HashSet;

use eframe::egui;
use loricad_content::blocks_payload::folder;
use loricad_core::hatch::{is_built_in, PatternDef};
use loricad_ui::i18n::tr;
use loricad_ui::{icons, key, Theme};
use rust_i18n::t;

use super::super::chrome;
use super::super::contents::{tile, Picture};
use super::super::import::ImportTaken;
use super::super::list::{list_header, list_row, list_widths};
use super::super::{Env, View, Window};
use super::import::PatternDraft;
use super::PatternAction;
use crate::hatch_thumbs::paint_def;

impl Window {
    /// Draws the import window while an import is under way; says what the
    /// user asked for.
    pub(in crate::content_manager) fn show_pattern_import(
        &mut self,
        ctx: &egui::Context,
        theme: &Theme,
        env: &Env,
    ) -> Vec<PatternAction> {
        let mut actions = Vec::new();
        let true_size = &mut self.patterns.true_size;
        let Some(draft) = &mut self.patterns.import else {
            return actions;
        };
        let known: HashSet<String> = env
            .library
            .with(|lib| {
                lib.patterns()
                    .iter()
                    .map(|p| p.name().to_lowercase())
                    .collect()
            })
            .unwrap_or_default();
        let mut open = true;
        egui::Window::new(t!("Import hatch patterns"))
            .id(egui::Id::unique("cm_pattern_import_window"))
            .open(&mut open)
            .default_size([800.0, 600.0])
            .min_size([520.0, 380.0])
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                draft_ui(ui, theme, draft, true_size, &known, &mut actions)
            });
        if !open {
            actions.push(PatternAction::CancelImport);
        }
        actions
    }
}

/// Whether `def` is shown with the search words `search`.
fn matches(def: &PatternDef, search: &str) -> bool {
    let words = search.trim().to_lowercase();
    words.is_empty()
        || words.split_whitespace().all(|w| {
            def.name.to_lowercase().contains(w) || def.description.to_lowercase().contains(w)
        })
}

fn draft_ui(
    ui: &mut egui::Ui,
    theme: &Theme,
    draft: &mut PatternDraft,
    true_size: &mut bool,
    known: &HashSet<String>,
    actions: &mut Vec<PatternAction>,
) {
    ui.strong(t!("Import hatch patterns from %{file}", file = draft.file));
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut draft.search)
                .hint_text(t!("Search patterns"))
                .desired_width(200.0),
        );
        if ui.small_button(t!("Select all")).clicked() {
            for (p, on) in &mut draft.patterns {
                *on = !is_built_in(&p.name);
            }
        }
        if ui.small_button(t!("Select none")).clicked() {
            draft.patterns.iter_mut().for_each(|(_, on)| *on = false);
        }
        let ticked = draft.patterns.iter().filter(|(_, on)| *on).count();
        ui.weak(t!(
            "%{ticked} of %{count} ticked",
            ticked = ticked,
            count = draft.patterns.len()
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
            ui.checkbox(true_size, t!("Real size")).on_hover_text(t!(
                "Off: a pattern too coarse to show a few repeats is drawn smaller."
            ));
        });
    });
    ui.separator();
    // The settings first, at the bottom, so the patterns take what is left
    // of the window's height and never push it taller.
    egui::Panel::bottom("cm_pattern_import_settings_panel")
        .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 6)))
        .show(ui, |ui| {
            focus_line(ui, draft);
            settings(ui, draft, actions);
        });
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| patterns_shown(ui, theme, draft, *true_size, known));
}

/// The file's patterns that the search leaves, as tiles or rows; a click
/// ticks or unticks one.
fn patterns_shown(
    ui: &mut egui::Ui,
    theme: &Theme,
    draft: &mut PatternDraft,
    true_size: bool,
    known: &HashSet<String>,
) {
    let metric = draft.metric;
    let search = draft.search.clone();
    let widths = list_widths(ui);
    if draft.view == View::List {
        list_header(
            ui,
            theme,
            widths,
            [key!("Name"), key!("Note"), key!("Description")],
        );
    }
    let mut shown = 0;
    let mut hovered = None;
    let view = draft.view;
    let each = |ui: &mut egui::Ui, def: &PatternDef, on: &mut bool| {
        let built_in = is_built_in(&def.name);
        let note = if built_in {
            t!("built in, left out").into_owned()
        } else if known.contains(&def.name.to_lowercase()) {
            t!("already in the library").into_owned()
        } else {
            String::new()
        };
        let mut seen = def.clone();
        seen.metric = metric;
        let response = if view == View::Grid {
            let r = tile(ui, theme, &def.name, *on, Picture::Hatch(&seen, true_size));
            if *on {
                chrome::paint_tick(ui.painter(), r.rect.min + egui::vec2(12.0, 12.0), theme);
            }
            if note.is_empty() {
                r
            } else {
                r.on_hover_text(note)
            }
        } else {
            let cells = [def.name.as_str(), note.as_str(), def.description.as_str()];
            let r = list_row(ui, theme, widths, *on, cells, None);
            let thumb = egui::Rect::from_center_size(
                egui::pos2(r.rect.min.x + 12.0, r.rect.center().y),
                egui::Vec2::splat(r.rect.height() - 4.0),
            );
            ui.painter().rect_filled(thumb, 2.0, theme.colors.canvas_bg);
            paint_def(ui.painter(), thumb, &seen, theme.colors.text, true_size);
            r
        };
        if response.clicked() && !built_in {
            *on = !*on;
        }
        response.hovered()
    };
    if view == View::Grid {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            for (def, on) in draft
                .patterns
                .iter_mut()
                .filter(|(d, _)| matches(d, &search))
            {
                shown += 1;
                if each(ui, def, on) {
                    hovered = Some(def.name.clone());
                }
            }
        });
    } else {
        for (def, on) in draft
            .patterns
            .iter_mut()
            .filter(|(d, _)| matches(d, &search))
        {
            shown += 1;
            if each(ui, def, on) {
                hovered = Some(def.name.clone());
            }
        }
    }
    if hovered.is_some() {
        draft.focus = hovered;
    }
    if shown == 0 {
        ui.weak(t!("No pattern matches the search."));
    }
}

/// The unit, the folder, what to do with a name the library has, and the
/// buttons.
fn settings(ui: &mut egui::Ui, draft: &mut PatternDraft, actions: &mut Vec<PatternAction>) {
    let problem = folder::check_path(
        draft.folder.trim().trim_matches('/'),
        folder::MAX_LIBRARY_DEPTH,
    )
    .err();
    egui::Grid::new("cm_pattern_import_settings")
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
            egui::ComboBox::from_id_salt("cm_pattern_import_taken")
                .selected_text(tr(draft.taken.label()))
                .show_ui(ui, |ui| {
                    for choice in ImportTaken::ALL {
                        ui.selectable_value(&mut draft.taken, choice, tr(choice.label()));
                    }
                });
            ui.end_row();
        });
    let ticked = draft.patterns.iter().any(|(_, on)| *on);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.button(t!("Cancel")).clicked() {
            actions.push(PatternAction::CancelImport);
        }
        if ui
            .add_enabled(ticked && problem.is_none(), egui::Button::new(t!("Import")))
            .clicked()
        {
            actions.push(PatternAction::RunImport);
        }
    });
}

/// The name and description of the pattern last pointed at, so a
/// description is read without opening the list view.
fn focus_line(ui: &mut egui::Ui, draft: &PatternDraft) {
    let focus = draft
        .focus
        .as_ref()
        .and_then(|name| draft.patterns.iter().find(|(p, _)| &p.name == name));
    ui.horizontal(|ui| match focus {
        Some((def, _)) => {
            ui.strong(&def.name);
            if def.description.is_empty() {
                ui.weak(t!("(no description)"));
            } else {
                ui.label(&def.description);
            }
        }
        None => {
            ui.weak(t!("Point at a pattern to read its description."));
        }
    });
    ui.separator();
}
