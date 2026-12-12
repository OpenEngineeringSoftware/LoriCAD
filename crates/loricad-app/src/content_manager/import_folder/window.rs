//! The import window's parts for a folder (see `import_folder.rs`): at the
//! top, the folder, "Include subfolders" and how far the reading has got;
//! then its files, each one block, as tiles or a list to tick. The folder,
//! unit, name and notes below are the window's own (`import_window.rs`).

use std::collections::{HashMap, HashSet};

use eframe::egui;
use loricad_ui::{icons, key, Theme};
use rust_i18n::t;

use super::super::chrome;
use super::super::contents::{tile, Picture};
use super::super::import::ImportDraft;
use super::super::list::{list_header, list_row, list_widths};
use super::super::thumbnails::Thumbnails;
use super::super::View;
use super::FolderDraft;

/// The folder's name, "Include subfolders" and the reading.
pub(in crate::content_manager) fn folder_top(ui: &mut egui::Ui, draft: &mut ImportDraft) {
    let Some(read) = &mut draft.folder else {
        return;
    };
    read.take_read();
    ui.strong(t!("Import the folder %{folder}", folder = draft.file));
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.checkbox(&mut read.subfolders, t!("Include subfolders"))
            .on_hover_text(t!(
                "Each subfolder becomes a folder of the library, inside the one the blocks go to."
            ));
        ui.add_space(12.0);
        if read.reading() {
            ui.spinner();
            match read.total {
                Some(total) => ui.weak(t!(
                    "Reading the files: %{read} of %{total}",
                    read = read.read(),
                    total = total
                )),
                None => ui.weak(t!("Looking for the files...")),
            };
        } else if !read.refused.is_empty() {
            ui.weak(t!(
                "Files not imported: %{count} (see the notes below)",
                count = read.refused.len()
            ));
        }
    });
}

/// Search, Select all / none, the count ticked and the view.
fn folder_bar(
    ui: &mut egui::Ui,
    theme: &Theme,
    search: &mut String,
    view: &mut View,
    read: &mut FolderDraft,
) {
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(search)
                .hint_text(t!("Search blocks"))
                .desired_width(200.0),
        );
        for (text, on) in [(t!("Select all"), true), (t!("Select none"), false)] {
            if ui.small_button(text).clicked() {
                let subfolders = read.subfolders;
                read.items
                    .iter_mut()
                    .filter(|i| subfolders || i.within.is_empty())
                    .for_each(|i| i.on = on);
            }
        }
        let offered = read.items.iter().filter(|i| read.offers(i)).count();
        ui.weak(t!(
            "%{ticked} of %{count} ticked",
            ticked = read.ticked().count(),
            count = offered
        ));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            chrome::segmented(
                ui,
                theme,
                view,
                &[
                    (View::List, icons::HOME_VIEW_LIST, key!("List")),
                    (View::Grid, icons::HOME_VIEW_GRID, key!("Thumbnails")),
                ],
            );
        });
    });
    ui.add_space(4.0);
}

/// The folder's files that the search leaves, as tiles or rows; a click
/// ticks or unticks one.
pub(in crate::content_manager) fn folder_shown(
    ui: &mut egui::Ui,
    theme: &Theme,
    draft: &mut ImportDraft,
    thumbs: &mut Thumbnails,
    known: &HashSet<String>,
) {
    let Some(read) = &mut draft.folder else {
        return;
    };
    folder_bar(ui, theme, &mut draft.search, &mut draft.view, read);
    let view = draft.view;
    let words = draft.search.trim().to_lowercase();
    // Names two files ticked share: the second would meet the first.
    let mut names: HashMap<String, usize> = HashMap::new();
    for item in read.ticked() {
        *names.entry(item.file.name().to_lowercase()).or_default() += 1;
    }
    let widths = list_widths(ui);
    if view == View::List {
        list_header(
            ui,
            theme,
            widths,
            [key!("Name"), key!("Note"), key!("Folder")],
        );
    }
    let subfolders = read.subfolders;
    let reading = read.reading();
    let mut shown = 0;
    let mut each = |ui: &mut egui::Ui, index: usize, item: &mut super::FolderItem| {
        let name = item.file.name().to_owned();
        let low = name.to_lowercase();
        let note = if known.contains(&low) {
            t!("already in the library").into_owned()
        } else if item.on && names.get(&low).is_some_and(|n| *n > 1) {
            t!("another file has this name").into_owned()
        } else {
            String::new()
        };
        let response = if view == View::Grid {
            let file = &item.file;
            let texture =
                thumbs.import_block(ui.ctx(), file.drawing(), (index + 1, None), file.root());
            let picture = match &texture {
                Ok(Some(t)) => Picture::Texture(t),
                Ok(None) => Picture::Empty,
                Err(()) => Picture::Pending,
            };
            let r = tile(ui, theme, &name, item.on, picture);
            if item.on {
                chrome::paint_tick(ui.painter(), r.rect.min + egui::vec2(12.0, 12.0), theme);
            }
            let tip = if note.is_empty() {
                item.path.clone()
            } else {
                format!("{}\n{note}", item.path)
            };
            r.on_hover_text(tip)
        } else {
            let within = item.within.join("/");
            list_row(ui, theme, widths, item.on, [&name, &note, &within], None)
        };
        if response.clicked() {
            item.on = !item.on;
        }
    };
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let items = read.items.iter_mut().enumerate().filter(|(_, i)| {
                (subfolders || i.within.is_empty())
                    && (words.is_empty() || i.file.name().to_lowercase().contains(&words))
            });
            if view == View::Grid {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                    for (index, item) in items {
                        shown += 1;
                        each(ui, index, item);
                    }
                });
            } else {
                for (index, item) in items {
                    shown += 1;
                    each(ui, index, item);
                }
            }
            if shown == 0 && !reading {
                if words.is_empty() {
                    ui.weak(t!("The folder has no file to import."));
                } else {
                    ui.weak(t!("No block matches the search."));
                }
            }
        });
}
