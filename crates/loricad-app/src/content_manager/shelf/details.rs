//! The details pane while a kind's place is shown: the chosen definition's
//! picture, name, description, unit and buttons; and the question asked when
//! the drawing has a definition of the same name with another pattern.

use eframe::egui;
use loricad_content::library::Stored;
use loricad_ui::i18n::tr;
use loricad_ui::Theme;
use rust_i18n::t;

use super::super::actions::Action;
use super::super::name_edit::{name_line, NameEdit};
use super::super::Window;
use super::pane::{unit_name, use_and_favourite};
use super::{Chosen, Item, ShelfAction, ShelfEditing, ShelfKind, ShelfSnap};

impl Window {
    pub(in crate::content_manager) fn shelf_details<K: ShelfKind>(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        snap: &ShelfSnap<K::Def>,
        actions: &mut Vec<Action>,
    ) {
        ui.add_space(4.0);
        let Some(item) = &snap.chosen else {
            ui.weak(tr(K::WORDS.details_hint));
            return;
        };
        ui.horizontal_top(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(120.0, 120.0), egui::Sense::hover());
            let c = &theme.colors;
            ui.painter().rect_filled(rect, 3.0, c.canvas_bg);
            K::paint(ui.painter(), rect.shrink(4.0), &item.def, c.text, false);
            ui.add_space(8.0);
            ui.vertical(|ui| self.shelf_facts::<K>(ui, theme, item, actions));
        });
    }

    fn shelf_facts<K: ShelfKind>(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        item: &Item<K::Def>,
        actions: &mut Vec<Action>,
    ) {
        let name = item.def.name().to_owned();
        let said = K::facts(&item.def);
        let facts = |ui: &mut egui::Ui| {
            ui.weak(&said);
        };
        let metric = K::metric(&item.def);
        match &item.chosen {
            Chosen::Library(id) => {
                let id = *id;
                let typing = match &mut K::state(self).editing {
                    Some(ShelfEditing::Rename { id: on, text }) if *on == id => Some(text),
                    _ => None,
                };
                match name_line(ui, theme, &name, facts, typing) {
                    NameEdit::Start => {
                        let editing = ShelfEditing::Rename { id, text: name };
                        actions.push(K::act(ShelfAction::Edit(Some(editing))));
                    }
                    NameEdit::Accept(text) => actions.push(K::act(ShelfAction::Rename(id, text))),
                    NameEdit::Cancel => actions.push(K::act(ShelfAction::Edit(None))),
                    NameEdit::Nothing => {}
                }
                self.shelf_description::<K>(ui, id, item.def.description(), actions);
                ui.horizontal(|ui| {
                    ui.label(t!("Sizes in"));
                    let mut chosen = metric;
                    ui.radio_value(&mut chosen, true, t!("millimetres"));
                    ui.radio_value(&mut chosen, false, t!("inches"));
                    if chosen != metric {
                        actions.push(K::act(ShelfAction::SetMetric(id, chosen)));
                    }
                });
                ui.horizontal(|ui| {
                    use_and_favourite::<K>(ui, item, actions);
                    if ui.button(t!("Delete")).clicked() {
                        actions.push(K::act(ShelfAction::Delete(id)));
                    }
                });
            }
            Chosen::BuiltIn(_) => {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&name)
                            .size(theme.font_size_heading)
                            .color(theme.colors.text),
                    );
                    facts(ui);
                });
                ui.label(item.def.description());
                ui.weak(t!("Built in, sizes in %{unit}.", unit = unit_name(metric)));
                ui.horizontal(|ui| use_and_favourite::<K>(ui, item, actions));
            }
            Chosen::Drawing(_) => self.shelf_drawn_facts::<K>(ui, theme, item, actions),
            Chosen::Trashed(id) => {
                ui.strong(&name);
                ui.label(item.def.description());
                if ui.button(t!("Restore")).clicked() {
                    actions.push(K::act(ShelfAction::Restore(*id)));
                }
            }
        }
    }

    /// The description, saved when Enter is pressed or the field is left.
    fn shelf_description<K: ShelfKind>(
        &mut self,
        ui: &mut egui::Ui,
        id: i64,
        saved: &str,
        actions: &mut Vec<Action>,
    ) {
        let text = match &mut K::state(self).description {
            Some((on, text)) if *on == id => text,
            buffer => &mut buffer.insert((id, saved.to_owned())).1,
        };
        let response = ui.add(
            egui::TextEdit::singleline(text)
                .hint_text(t!("Description"))
                .desired_width(320.0),
        );
        if response.lost_focus() && text.trim() != saved {
            actions.push(K::act(ShelfAction::Describe(id, text.clone())));
        } else if !response.has_focus() && text.as_str() != saved {
            // The definition changed elsewhere (renamed, restored...).
            *text = saved.to_owned();
        }
    }

    /// The question in the status line when the drawing has a definition of
    /// the name being loaded with another pattern; true when it is shown.
    pub(in crate::content_manager) fn shelf_offer<K: ShelfKind>(
        &self,
        ui: &mut egui::Ui,
        actions: &mut Vec<Action>,
    ) -> bool {
        let Some(name) = K::state_ref(self).offer.clone() else {
            return false;
        };
        ui.label(t!(
            "The drawing already has \"%{name}\" with another pattern:",
            name = name
        ));
        if ui.button(t!("Replace it")).clicked() {
            actions.push(K::act(ShelfAction::Use(name, true)));
        }
        if ui.button(t!("Cancel")).clicked() {
            actions.push(K::act(ShelfAction::DropOffer));
        }
        true
    }
}
