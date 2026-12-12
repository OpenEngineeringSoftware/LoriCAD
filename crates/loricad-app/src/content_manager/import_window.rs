//! The window for importing blocks from a drawing or block file, apart from
//! the Content Manager so a large file has room. At the top, the two ways
//! (see `import.rs`): the blocks the file holds, as tiles or a list to tick,
//! or the whole file as one block, with its picture and the name it takes.
//! Then the folder, what to do with a name the library has, and what reading
//! the file could not carry over. A way the file cannot give is greyed, with
//! the reason when pointed at. A folder's files have their own parts, in
//! `import_folder/window.rs`.

use std::collections::HashSet;

use eframe::egui;
use loricad_content::blocks_payload::folder;
use loricad_content::library::Candidate;
use loricad_core::block::block_name_problem;
use loricad_ui::i18n::tr;
use loricad_ui::{icons, key, Theme};
use rust_i18n::t;

use super::actions::Action;
use super::chrome;
use super::contents::{tile, Picture};
use super::import::{contents_text, ImportDraft, ImportMode, ImportTaken};
use super::import_folder::window::{folder_shown, folder_top};
use super::list::{list_header, list_row, list_widths};
use super::thumbnails::Thumbnails;
use super::unit_menu::unit_choice;
use super::{Env, View, Window};

impl Window {
    /// Draws the import window while an import is under way; says what the
    /// user asked for.
    pub(super) fn show_block_import(
        &mut self,
        ctx: &egui::Context,
        theme: &Theme,
        env: &Env,
    ) -> Vec<Action> {
        let mut actions = Vec::new();
        let thumbs = &mut self.thumbs;
        let Some(draft) = &mut self.import else {
            return actions;
        };
        let known: HashSet<String> = env
            .library
            .with(|lib| {
                lib.blocks()
                    .into_iter()
                    .map(|b| b.name.to_lowercase())
                    .collect()
            })
            .unwrap_or_default();
        let mut open = true;
        egui::Window::new(t!("Import blocks"))
            .id(egui::Id::unique("cm_block_import_window"))
            .open(&mut open)
            .default_size([800.0, 600.0])
            .min_size([520.0, 400.0])
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                draft_ui(ui, theme, draft, thumbs, &known, &mut actions)
            });
        if !open {
            actions.push(Action::CancelImport);
        }
        actions
    }
}

fn draft_ui(
    ui: &mut egui::Ui,
    theme: &Theme,
    draft: &mut ImportDraft,
    thumbs: &mut Thumbnails,
    known: &HashSet<String>,
    actions: &mut Vec<Action>,
) {
    if draft.mode == ImportMode::Folder {
        folder_top(ui, draft);
    } else {
        ui.strong(t!("Import from %{file}", file = draft.file));
        ui.add_space(4.0);
        ways(ui, draft);
    }
    ui.separator();
    // The settings first, at the bottom, so the blocks take what is left of
    // the window's height and never push it taller.
    egui::Panel::bottom("cm_block_import_settings_panel")
        .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 6)))
        .show(ui, |ui| settings(ui, draft, known, actions));
    match draft.mode {
        ImportMode::Blocks => {
            blocks_bar(ui, theme, draft);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| blocks_shown(ui, theme, draft, thumbs, known));
        }
        ImportMode::Whole => whole_ui(ui, theme, draft, thumbs),
        ImportMode::Folder => folder_shown(ui, theme, draft, thumbs, known),
    }
}

/// The two ways, one greyed when the file cannot give it.
fn ways(ui: &mut egui::Ui, draft: &mut ImportDraft) {
    let count = draft.candidates.len();
    let choices = [
        (
            ImportMode::Blocks,
            t!(
                "The blocks it holds (%{count}), to choose from",
                count = count
            ),
            count > 0,
            t!("The file holds no blocks."),
        ),
        (
            ImportMode::Whole,
            t!("The whole file, as one block"),
            draft.whole.is_some(),
            t!("The file has nothing in model space."),
        ),
    ];
    ui.horizontal(|ui| {
        ui.label(t!("Import"));
        for (mode, text, possible, why) in choices {
            let radio = egui::RadioButton::new(draft.mode == mode, text);
            if ui
                .add_enabled(possible, radio)
                .on_disabled_hover_text(why)
                .clicked()
            {
                draft.mode = mode;
            }
        }
    });
}

/// Search, Select all / none, the count ticked and the view.
fn blocks_bar(ui: &mut egui::Ui, theme: &Theme, draft: &mut ImportDraft) {
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut draft.search)
                .hint_text(t!("Search blocks"))
                .desired_width(200.0),
        );
        if ui.small_button(t!("Select all")).clicked() {
            draft.candidates.iter_mut().for_each(|(_, on)| *on = true);
        }
        if ui.small_button(t!("Select none")).clicked() {
            draft.candidates.iter_mut().for_each(|(_, on)| *on = false);
        }
        let ticked = draft.candidates.iter().filter(|(_, on)| *on).count();
        ui.weak(t!(
            "%{ticked} of %{count} ticked",
            ticked = ticked,
            count = draft.candidates.len()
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
        });
    });
    ui.add_space(4.0);
}

/// The file's blocks that the search leaves, as tiles or rows; a click
/// ticks or unticks one.
fn blocks_shown(
    ui: &mut egui::Ui,
    theme: &Theme,
    draft: &mut ImportDraft,
    thumbs: &mut Thumbnails,
    known: &HashSet<String>,
) {
    let words = draft.search.trim().to_lowercase();
    let widths = list_widths(ui);
    let view = draft.view;
    if view == View::List {
        list_header(
            ui,
            theme,
            widths,
            [key!("Name"), key!("Note"), key!("Contents")],
        );
    }
    let Some(drawing) = &draft.drawing else {
        return;
    };
    let mut shown = 0;
    let mut each = |ui: &mut egui::Ui, c: &Candidate, on: &mut bool| {
        let note = if known.contains(&c.name.to_lowercase()) {
            t!("already in the library").into_owned()
        } else {
            String::new()
        };
        let response = if view == View::Grid {
            let texture = thumbs.import_block(ui.ctx(), drawing, (0, Some(c.id)), c.id);
            let picture = match &texture {
                Ok(Some(t)) => Picture::Texture(t),
                Ok(None) => Picture::Empty,
                Err(()) => Picture::Pending,
            };
            let r = tile(ui, theme, &c.name, *on, picture);
            if *on {
                chrome::paint_tick(ui.painter(), r.rect.min + egui::vec2(12.0, 12.0), theme);
            }
            let tip = if note.is_empty() {
                contents_text(c)
            } else {
                format!("{}\n{note}", contents_text(c))
            };
            r.on_hover_text(tip)
        } else {
            let text = contents_text(c);
            list_row(ui, theme, widths, *on, [&c.name, &note, &text], None)
        };
        if response.clicked() {
            *on = !*on;
        }
    };
    let candidates = draft
        .candidates
        .iter_mut()
        .filter(|(c, _)| words.is_empty() || c.name.to_lowercase().contains(&words));
    if view == View::Grid {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            for (c, on) in candidates {
                shown += 1;
                each(ui, c, on);
            }
        });
    } else {
        for (c, on) in candidates {
            shown += 1;
            each(ui, c, on);
        }
    }
    if shown == 0 {
        ui.weak(t!("No block matches the search."));
    }
}

/// The whole file as one block: its picture, and the name it takes.
fn whole_ui(ui: &mut egui::Ui, theme: &Theme, draft: &mut ImportDraft, thumbs: &mut Thumbnails) {
    let Some((file, _)) = &draft.whole else {
        return;
    };
    ui.horizontal_top(|ui| {
        let size = egui::vec2(220.0, 220.0);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        ui.painter().rect_filled(rect, 4.0, theme.colors.canvas_bg);
        match thumbs.import_block(ui.ctx(), file.drawing(), (0, None), file.root()) {
            Ok(Some(texture)) => {
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                let at = rect.shrink(6.0);
                ui.painter()
                    .image(texture.id(), at, uv, egui::Color32::WHITE);
            }
            Ok(None) => {
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    t!("Nothing to show"),
                    egui::FontId::proportional(theme.font_size_body),
                    theme.colors.text_weak,
                );
            }
            Err(()) => {}
        }
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.label(t!("Block name"));
            ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width(260.0));
            if let Some(problem) = block_name_problem(draft.name.trim()) {
                ui.colored_label(egui::Color32::LIGHT_RED, tr(problem));
            }
            ui.add_space(6.0);
            let nested = draft.candidates.len();
            if nested > 0 {
                ui.weak(t!(
                    "The %{count} blocks the file holds come with it, nested in it.",
                    count = nested
                ));
            }
            ui.weak(t!("Base point: the file's insertion base point."));
        });
    });
}

/// The folder, what to do with a name the library has, the notes from
/// reading the file, and the buttons.
fn settings(
    ui: &mut egui::Ui,
    draft: &mut ImportDraft,
    known: &HashSet<String>,
    actions: &mut Vec<Action>,
) {
    let problem = folder::check_path(
        draft.folder_mut().trim().trim_matches('/'),
        folder::MAX_LIBRARY_DEPTH,
    )
    .err();
    egui::Grid::new("cm_block_import_settings")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label(t!("Into folder"));
            ui.horizontal(|ui| {
                let hint = t!("My blocks");
                let field = egui::TextEdit::singleline(draft.folder_mut())
                    .hint_text(hint)
                    .desired_width(220.0);
                ui.add(field);
                if let Some(problem) = &problem {
                    ui.colored_label(egui::Color32::LIGHT_RED, problem.to_string());
                }
            });
            ui.end_row();
            ui.label(t!("Unit"));
            unit_choice(ui, draft);
            ui.end_row();
            ui.label(t!("A name the library has"));
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("cm_block_import_taken")
                    .selected_text(tr(draft.taken.label()))
                    .show_ui(ui, |ui| {
                        for choice in ImportTaken::ALL {
                            ui.selectable_value(&mut draft.taken, choice, tr(choice.label()));
                        }
                    });
                let whole = draft.mode == ImportMode::Whole;
                if whole && known.contains(&draft.name.trim().to_lowercase()) {
                    ui.weak(t!("The library has a block of this name already."));
                }
            });
            ui.end_row();
        });
    let notes = draft.notes();
    if !notes.is_empty() {
        let title = match (notes.len(), draft.folder.is_some()) {
            (1, false) => t!("1 note from reading the file").into_owned(),
            (n, false) => t!("%{count} notes from reading the file", count = n).into_owned(),
            (1, true) => t!("1 note from reading the files").into_owned(),
            (n, true) => t!("%{count} notes from reading the files", count = n).into_owned(),
        };
        egui::CollapsingHeader::new(title)
            .id_salt("cm_block_import_notes")
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(80.0)
                    .show(ui, |ui| {
                        for note in &notes {
                            ui.weak(note);
                        }
                    });
            });
    }
    let ready = match draft.mode {
        ImportMode::Blocks => draft.candidates.iter().any(|(_, on)| *on),
        ImportMode::Whole => block_name_problem(draft.name.trim()).is_none(),
        ImportMode::Folder => draft
            .folder
            .as_ref()
            .is_some_and(|f| !f.reading() && f.ticked().next().is_some()),
    };
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.button(t!("Cancel")).clicked() {
            actions.push(Action::CancelImport);
        }
        if ui
            .add_enabled(ready && problem.is_none(), egui::Button::new(t!("Import")))
            .clicked()
        {
            actions.push(Action::RunImport);
        }
    });
}
