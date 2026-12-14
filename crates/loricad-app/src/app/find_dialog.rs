//! The Find and Replace window (`FIND`). It stays open while the drawing is
//! worked on: the matches are listed as the search string is typed, a click
//! on one shows it in the drawing, and the buttons find, replace and
//! replace all. The work is `find_replace.rs`.

use eframe::egui;
use loricad_core::find_text::{Hit, Target};
use loricad_core::spell::Slot;
use loricad_ui::i18n::tr;
use loricad_ui::widgets;
use rust_i18n::t;

use super::LoriCADApp;
use crate::find_replace::Where;

const WIDTH: f32 = 560.0;
const LIST_HEIGHT: f32 = 190.0;

/// What a button asked for.
#[derive(Default)]
struct Pressed {
    previous: bool,
    next: bool,
    replace: bool,
    replace_all: bool,
    selection: bool,
    go: Option<usize>,
}

fn kind_name(slot: Slot) -> String {
    match slot {
        Slot::Text => t!("Text"),
        Slot::MText => t!("Multiline text"),
        Slot::DimText => t!("Dimension"),
        Slot::MLeader => t!("Multileader text"),
        Slot::Cell(_) => t!("Table"),
        Slot::Attribute(_) => t!("Attribute"),
    }
    .to_string()
}

impl LoriCADApp {
    pub(super) fn find_window(&mut self, ctx: &egui::Context) {
        if !self.state.command_dialogs.find.open {
            return;
        }
        self.state.find_refresh();
        let doc = self.state.session().document();
        let spaces: Vec<String> = (self.state.command_dialogs.find.hits.iter())
            .map(|h| match &h.target {
                Target::Block {
                    name, xref: None, ..
                } => t!("Block %{name}", name = name).to_string(),
                Target::Block { name, .. } => t!("Xref %{name}", name = name).to_string(),
                Target::Object(_) => match h.layout.and_then(|l| doc.layout(l)) {
                    Some(layout) => layout.name.clone(),
                    None => t!("Model").to_string(),
                },
            })
            .collect();
        let theme = &self.theme;
        let find = &mut self.state.command_dialogs.find;
        let (mut open, mut pressed) = (true, Pressed::default());
        widgets::dialog(
            ctx,
            theme,
            &t!("Find and Replace"),
            &mut open,
            WIDTH,
            |ui| {
                fields(ui, find, &mut pressed);
                ui.add_space(8.0);
                ui.columns(2, |columns| {
                    widgets::group_box(&mut columns[0], theme, &t!("Search options"), |ui| {
                        ui.checkbox(&mut find.options.match_case, t!("Match case"));
                        ui.checkbox(&mut find.options.whole_words, t!("Find whole words only"));
                        ui.checkbox(&mut find.options.wildcards, t!("Use wildcards"))
                            .on_hover_text(t!(
                                "* any run of characters, ? any one character, # a digit, @ a letter, \\ the next character as it is"
                            ));
                        ui.checkbox(&mut find.reach.hidden, t!("Include hidden layers"));
                        // Definitions belong to the whole drawing.
                        ui.add_enabled_ui(find.place == Where::Drawing, |ui| {
                            ui.checkbox(&mut find.reach.blocks, t!("Search blocks"));
                            ui.checkbox(&mut find.reach.xrefs, t!("Search xrefs"));
                        });
                    });
                    widgets::group_box(&mut columns[1], theme, &t!("Text types"), |ui| {
                        let kinds = &mut find.reach.kinds;
                        ui.checkbox(&mut kinds.text, t!("Single-line and multiline text"));
                        ui.checkbox(&mut kinds.dimension, t!("Dimension and leader text"));
                        ui.checkbox(&mut kinds.table, t!("Table text"));
                        ui.checkbox(&mut kinds.attribute, t!("Block attribute values"));
                    });
                });
                ui.add_space(8.0);
                buttons(ui, theme, find.hits.is_empty(), &mut pressed);
                ui.add_space(8.0);
                results(ui, find, &spaces, &mut pressed);
            },
        );
        if !open {
            self.state.command_dialogs.find.open = false;
        }
        if pressed.selection {
            self.state.find_use_selection();
        }
        if pressed.replace_all {
            self.state.find_replace_all();
        } else if pressed.replace {
            self.state.find_replace_one();
        } else if pressed.next {
            self.state.find_step(true);
        } else if pressed.previous {
            self.state.find_step(false);
        } else if let Some(i) = pressed.go {
            self.state.find_go(i);
        }
    }
}

/// The two text boxes and where to look.
fn fields(ui: &mut egui::Ui, find: &mut crate::find_replace::Find, pressed: &mut Pressed) {
    ui.label(t!("Find what:"));
    let what = ui.add(egui::TextEdit::singleline(&mut find.what).desired_width(f32::INFINITY));
    if find.focus {
        what.request_focus();
        find.focus = false;
    }
    if what.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        pressed.next = true;
        what.request_focus();
    }
    ui.add_space(4.0);
    ui.label(t!("Replace with:"));
    ui.add(egui::TextEdit::singleline(&mut find.with).desired_width(f32::INFINITY));
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(t!("Find where:"));
        let name = |place: Where, count: usize| match place {
            Where::Drawing => t!("Entire drawing").to_string(),
            Where::Space => t!("Current space").to_string(),
            Where::Objects => t!("Selected objects (%{count})", count = count).to_string(),
        };
        let count = find.objects.len();
        egui::ComboBox::from_id_salt("find_where")
            .width(190.0)
            .selected_text(name(find.place, count))
            .show_ui(ui, |ui| {
                for place in [Where::Drawing, Where::Space] {
                    ui.selectable_value(&mut find.place, place, name(place, count));
                }
                ui.add_enabled_ui(count > 0, |ui| {
                    ui.selectable_value(
                        &mut find.place,
                        Where::Objects,
                        name(Where::Objects, count),
                    );
                });
            });
        if ui
            .button(t!("Use selection"))
            .on_hover_text(t!("Look only in the objects selected now"))
            .clicked()
        {
            pressed.selection = true;
        }
    });
}

fn buttons(ui: &mut egui::Ui, theme: &loricad_ui::Theme, none: bool, pressed: &mut Pressed) {
    ui.horizontal(|ui| {
        ui.add_enabled_ui(!none, |ui| {
            if widgets::secondary_button(ui, theme, &t!("Previous")).clicked() {
                pressed.previous = true;
            }
            if widgets::primary_button(ui, theme, &t!("Find Next")).clicked() {
                pressed.next = true;
            }
            if widgets::secondary_button(ui, theme, &t!("Replace")).clicked() {
                pressed.replace = true;
            }
            if widgets::secondary_button(ui, theme, &t!("Replace All")).clicked() {
                pressed.replace_all = true;
            }
        });
    });
}

/// The list of matches, and how many there are.
fn results(
    ui: &mut egui::Ui,
    find: &crate::find_replace::Find,
    spaces: &[String],
    pressed: &mut Pressed,
) {
    let summary = if find.what.is_empty() {
        String::new()
    } else if find.hits.is_empty() {
        if find.note.is_empty() {
            t!("Nothing found.").to_string()
        } else {
            String::new()
        }
    } else {
        t!("%{count} found", count = find.hits.len()).to_string()
    };
    ui.horizontal(|ui| {
        ui.label(summary);
        if !find.note.is_empty() {
            ui.weak(tr(&find.note));
        }
    });
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::vertical()
            .max_height(LIST_HEIGHT)
            .min_scrolled_height(LIST_HEIGHT)
            .id_salt("find_results")
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (i, (hit, space)) in find.hits.iter().zip(spaces).enumerate() {
                    let on = find.current == Some(i);
                    let row = ui.selectable_label(on, line(ui, hit, space));
                    if row.clicked() {
                        pressed.go = Some(i);
                    }
                    if on && pressed.go.is_none() {
                        row.scroll_to_me(None);
                    }
                }
            });
    });
}

/// One match: where it is, and the words round it with the match marked.
fn line(ui: &egui::Ui, hit: &Hit, space: &str) -> egui::text::LayoutJob {
    let weak = egui::TextFormat {
        color: ui.visuals().weak_text_color(),
        ..Default::default()
    };
    let normal = egui::TextFormat {
        color: ui.visuals().text_color(),
        ..Default::default()
    };
    let found = egui::TextFormat {
        color: ui.visuals().strong_text_color(),
        underline: egui::Stroke::new(1.0, ui.visuals().strong_text_color()),
        ..Default::default()
    };
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    job.wrap.max_rows = 1;
    job.append(
        &format!("{space} · {}   ", kind_name(hit.target.slot())),
        0.0,
        weak,
    );
    job.append(&hit.before, 0.0, normal.clone());
    job.append(&hit.found, 0.0, found);
    job.append(&hit.after, 0.0, normal);
    job
}
