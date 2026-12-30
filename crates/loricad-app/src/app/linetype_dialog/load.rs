//! The Load or Reload Linetypes window: where the definitions on offer come
//! from (the stock library, the user's Content Manager library, or a `.lin`
//! file the user picks), which of them are ticked, and what loading does to
//! the draft table. Stock and library definitions are sized for the
//! drawing's `MEASUREMENT`, as the Content Manager loads them; a file's are
//! taken as written. A definition the table has with another pattern is
//! offered as a replacement, as AutoCAD's Reload does, and is replaced only
//! when ticked; one it already has exactly is shown as loaded.

use eframe::egui::{self, Sense};
use loricad_content::library::Shelved;
use loricad_core::linetype::{lin, LinetypeDef, Loaded};
use loricad_core::StrokeElement;
use loricad_ui::i18n::tr_in;
use loricad_ui::{key, widgets};

use super::{paint_row, paint_sample, Choice, Draft, LIST_HEIGHT, LOAD_WIDTH, ROW_HEIGHT};
use crate::app::LoriCADApp;
use crate::picker::Cleared;
use crate::state::AppState;
use crate::text::plural;
use rust_i18n::t;

/// The kind of file the Load window's File button asks for.
pub(in crate::app) const LIN_FILTER: crate::picker::Filter = ("Linetype files", &["lin"]);

/// One definition on offer.
struct Offer {
    name: String,
    description: String,
    elements: Vec<StrokeElement>,
    /// The library folder it is in (`""` for the top); `None` outside the
    /// library.
    folder: Option<String>,
}

impl Offer {
    /// `def`, sized for a drawing whose `MEASUREMENT` is `metric`.
    fn sized(def: &LinetypeDef, metric: bool, folder: Option<String>) -> Self {
        Self {
            name: def.name.clone(),
            description: def.description.clone(),
            elements: def.for_drawing(metric),
            folder,
        }
    }
}

/// Where the offers come from.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Origin {
    Stock,
    Library,
    File,
}

/// What the Load window is offering.
pub(in crate::app) struct LoadState {
    /// "Stock library", "My library", or the file's name.
    source: String,
    origin: Origin,
    offers: Vec<Offer>,
    ticked: Vec<bool>,
    /// Entries the file held that could not be read, one line each.
    unreadable: Vec<String>,
    /// How many offers had text or shape elements that were left out.
    dashes_only: usize,
}

impl LoadState {
    /// The stock library, sized for a drawing whose `MEASUREMENT` is
    /// `metric`.
    pub(in crate::app) fn stock(metric: bool) -> Self {
        let offers = LinetypeDef::stock()
            .iter()
            .map(|d| Offer::sized(d, metric, None))
            .collect();
        Self::offering(t!("Stock library").into_owned(), Origin::Stock, offers)
    }

    /// The library's live linetypes, folder by folder (the top first), sized
    /// for a drawing whose `MEASUREMENT` is `metric`.
    pub(in crate::app) fn library(mut live: Vec<Shelved<LinetypeDef>>, metric: bool) -> Self {
        live.sort_by_cached_key(|s| {
            (
                !s.folder.is_empty(),
                s.folder.to_lowercase(),
                s.definition.name.to_lowercase(),
            )
        });
        let dashes_only = live.iter().filter(|s| s.definition.complex).count();
        let offers = live
            .iter()
            .map(|s| Offer::sized(&s.definition, metric, Some(s.folder.clone())))
            .collect();
        let mut state = Self::offering(t!("My library").into_owned(), Origin::Library, offers);
        state.dashes_only = dashes_only;
        state
    }

    fn offering(source: String, origin: Origin, offers: Vec<Offer>) -> Self {
        Self {
            source,
            origin,
            ticked: vec![false; offers.len()],
            offers,
            unreadable: Vec::new(),
            dashes_only: 0,
        }
    }

    /// The definitions in the bytes of a `.lin` file called `name`.
    pub(in crate::app) fn from_file(name: &str, bytes: &[u8]) -> Self {
        let file = lin::parse_bytes(bytes);
        let unreadable = file
            .notes
            .iter()
            .filter(|n| n.skipped)
            .map(|n| match &n.name {
                Some(entry) => format!("{entry} (line {}): {}", n.line, n.message),
                None => format!("line {}: {}", n.line, n.message),
            })
            .collect();
        let dashes_only = file.entries.iter().filter(|e| e.complex).count();
        let offers: Vec<Offer> = file
            .entries
            .into_iter()
            .map(|e| Offer {
                name: e.name,
                description: e.description,
                elements: e.elements,
                folder: None,
            })
            .collect();
        let mut state = Self::offering(name.to_owned(), Origin::File, offers);
        state.unreadable = unreadable;
        state.dashes_only = dashes_only;
        state
    }

    /// The ticked names that go into the Content Manager's Recent once
    /// loaded: stock and library ones (a file's are not in the library).
    pub(in crate::app) fn recent(&self) -> Vec<String> {
        if self.origin == Origin::File {
            return Vec::new();
        }
        let ticked = self.offers.iter().zip(&self.ticked).filter(|(_, t)| **t);
        ticked.map(|(o, _)| o.name.clone()).collect()
    }

    /// Load what is ticked into `draft`. Returns the status line to show.
    pub(in crate::app) fn apply(self, draft: &mut Draft) -> String {
        let (mut added, mut replaced) = (0, 0);
        for (offer, _) in self.offers.into_iter().zip(self.ticked).filter(|(_, t)| *t) {
            match draft
                .table
                .load_definition(&offer.name, &offer.description, offer.elements)
            {
                Ok(Loaded::Added(_)) => added += 1,
                Ok(Loaded::Replaced(_)) => replaced += 1,
                Ok(Loaded::Unchanged(_)) | Err(_) => {}
            }
        }
        let mut line = format!("Loaded {}", plural(added, "linetype"));
        if replaced > 0 {
            line.push_str(&format!(", replaced {replaced}"));
        }
        line
    }
}

/// Ask for a `.lin` file and offer what it holds; says why on the status bar
/// when it cannot be read.
pub(super) fn choose_lin_file(state: &mut AppState, draft: &mut Draft, pass: Cleared) {
    let Some(path) =
        state
            .picker
            .with(pass)
            .open_file(&t!("Select Linetype File"), None, LIN_FILTER)
    else {
        return;
    };
    let name = path.file_name().map_or_else(
        || t!("linetype file").into_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    match std::fs::read(&path) {
        Ok(bytes) => draft.load = Some(LoadState::from_file(&name, &bytes)),
        Err(error) => state.message = format!("Could not read {name}: {error}"),
    }
}

impl LoriCADApp {
    /// The window itself; returns what the user chose, if anything.
    pub(super) fn load_window(&mut self, ctx: &egui::Context, draft: &mut Draft) -> Option<Choice> {
        let (mut open, mut choice) = (true, None);
        let theme = &self.theme;
        let Draft { table, load, .. } = draft;
        let Some(state) = load.as_mut() else {
            return Some(Choice::LoadCancel);
        };
        widgets::dialog(
            ctx,
            theme,
            &t!("Load or Reload Linetypes"),
            &mut open,
            LOAD_WIDTH,
            |ui| {
                ui.horizontal(|ui| {
                    widgets::field_label(ui, theme, &t!("Source:"));
                    ui.label(&state.source);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(pass) = Cleared::button(ui, theme, &t!("File...")) {
                            choice = Some(Choice::LoadFile(pass));
                        }
                        if widgets::secondary_button(ui, theme, &t!("My library")).clicked() {
                            choice = Some(Choice::LoadLibrary);
                        }
                        if widgets::secondary_button(ui, theme, &t!("Stock library")).clicked() {
                            choice = Some(Choice::LoadStock);
                        }
                    });
                });
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .max_height(LIST_HEIGHT + 40.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if state.offers.is_empty() {
                            ui.label(match state.origin {
                                Origin::Library => t!("Your library has no linetypes yet."),
                                _ => t!("There are no linetypes to load in this file."),
                            });
                        }
                        let mut folder = None;
                        for (offer, ticked) in state.offers.iter().zip(&mut state.ticked) {
                            if offer.folder.is_some() && offer.folder.as_ref() != folder {
                                folder = offer.folder.as_ref();
                                folder_heading(ui, theme, offer.folder.as_deref());
                            }
                            let exists = table.named(&offer.name).is_some();
                            let changes = table.would_change(&offer.name, &offer.elements);
                            let (rect, response) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), ROW_HEIGHT),
                                Sense::click(),
                            );
                            if response.clicked() && changes {
                                *ticked = !*ticked;
                            }
                            if response.hovered() {
                                ui.painter().rect_filled(rect, 2.0, theme.colors.hover);
                            }
                            let mark = match (changes, exists) {
                                (false, _) => Some(tr_in(key!("linetype: Loaded"))),
                                (true, true) => Some(tr_in(key!("linetype: Replaces"))),
                                (true, false) => None,
                            };
                            // The texts stop short of the box's column.
                            paint_row(
                                ui,
                                theme,
                                rect.with_max_x(rect.right() - BOX_COLUMN),
                                &offer.name,
                                &offer.description,
                                mark.as_deref(),
                            );
                            paint_sample(ui, theme, rect, &offer.elements);
                            if changes {
                                paint_box(ui, theme, rect, *ticked);
                            }
                        }
                    });
                notes(ui, theme, state);
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if widgets::primary_button(ui, theme, &t!("OK")).clicked() {
                        choice = Some(Choice::LoadOk);
                    }
                    if widgets::secondary_button(ui, theme, &t!("Cancel")).clicked() {
                        choice = Some(Choice::LoadCancel);
                    }
                });
            },
        );
        if !open {
            choice = Some(Choice::LoadCancel);
        }
        choice
    }
}

/// The name of the library folder the rows below are in.
fn folder_heading(ui: &mut egui::Ui, theme: &loricad_ui::Theme, folder: Option<&str>) {
    let name = match folder {
        Some("") | None => t!("My linetypes"),
        Some(path) => path.into(),
    };
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(name)
            .size(theme.font_size_small)
            .color(theme.colors.text_weak)
            .strong(),
    );
}

/// The width kept at a row's right for its tick box.
const BOX_COLUMN: f32 = 26.0;

/// A row's tick box, painted at its right: the row itself takes the click,
/// so a font that lacks the ballot-box characters cannot leave it blank.
fn paint_box(ui: &egui::Ui, theme: &loricad_ui::Theme, row: egui::Rect, ticked: bool) {
    let side = 14.0;
    let centre = egui::pos2(row.right() - 8.0 - side / 2.0, row.center().y);
    let square = egui::Rect::from_center_size(centre, egui::vec2(side, side));
    let painter = ui.painter();
    if ticked {
        painter.rect_filled(square, 3.0, theme.colors.accent);
        let tick = vec![
            centre + egui::vec2(-4.0, 0.0),
            centre + egui::vec2(-1.0, 3.0),
            centre + egui::vec2(4.5, -3.5),
        ];
        painter.add(egui::Shape::line(
            tick,
            egui::Stroke::new(2.0, theme.colors.text_on_accent),
        ));
    } else {
        painter.rect_stroke(
            square,
            3.0,
            egui::Stroke::new(1.0, theme.colors.border_strong),
            egui::StrokeKind::Inside,
        );
    }
}

/// What the file held that is not on offer as it was written.
fn notes(ui: &mut egui::Ui, theme: &loricad_ui::Theme, state: &LoadState) {
    if !state.unreadable.is_empty() {
        ui.add_space(4.0);
        let count = plural(state.unreadable.len(), "definition");
        ui.label(
            egui::RichText::new(format!("{count} in this file could not be read."))
                .size(theme.font_size_small)
                .color(theme.colors.text_weak),
        )
        .on_hover_text(state.unreadable.join("\n"));
    }
    if state.dashes_only > 0 {
        ui.add_space(4.0);
        let count = plural(state.dashes_only, "linetype");
        ui.label(
            egui::RichText::new(t!(
                "%{count} with text or shapes will be drawn as plain dashes.",
                count = count
            ))
            .size(theme.font_size_small)
            .color(theme.colors.text_weak),
        );
    }
}

#[cfg(test)]
#[path = "load_tests.rs"]
mod tests;
