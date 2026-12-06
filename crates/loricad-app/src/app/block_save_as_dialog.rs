//! The Save Block As dialog (BSAVEAS): a name, typed or picked from the
//! drawing's blocks. A name already taken says that block will be replaced,
//! and the button says Replace.

use eframe::egui;
use loricad_ui::i18n::tr;
use loricad_ui::widgets;
use rust_i18n::t;

use super::LoriCADApp;
use crate::block_save_as::SaveAsName;

/// Height of the list of the drawing's blocks.
const LIST_H: f32 = 180.0;

impl LoriCADApp {
    pub(super) fn block_save_as_dialog(&mut self, ctx: &egui::Context) {
        let doc = &self.state.docs[self.state.active];
        let Some((edited, mut name)) = doc
            .block_edit
            .as_ref()
            .and_then(|e| Some((e.name.clone(), e.save_as.clone()?)))
        else {
            return;
        };
        // The drawing's own blocks; not anonymous ones, nor external references.
        let mut names: Vec<String> = doc.block_edit.as_ref().map_or(Vec::new(), |e| {
            let drawing = e.drawing.document();
            drawing
                .blocks()
                .iter()
                .filter(|b| !b.name.starts_with('*') && !drawing.is_xref_block(b.id))
                .map(|b| b.name.clone())
                .collect()
        });
        names.sort_by_key(|n| n.to_lowercase());
        let verdict = self.state.save_as_name(&name);
        let mut open = true;
        let (mut save, mut cancel) = (false, false);
        widgets::dialog(
            ctx,
            &self.theme,
            &t!("Save Block As"),
            &mut open,
            420.0,
            |ui| {
                ui.label(t!(
                    "Saving the block \"%{name}\" under another name; it stays as it was.",
                    name = edited
                ));
                ui.add_space(8.0);
                widgets::field_label(ui, &self.theme, &t!("Block name:"));
                let field = widgets::field_row(ui, &mut name, |_| {});
                if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    save = true;
                }
                ui.add_space(6.0);
                egui::Frame::new()
                    .stroke(egui::Stroke::new(1.0, self.theme.colors.border))
                    .inner_margin(4.0)
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(LIST_H)
                            .min_scrolled_height(LIST_H)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for block in &names {
                                    let picked = block.eq_ignore_ascii_case(name.trim());
                                    if ui.selectable_label(picked, block).clicked() {
                                        name = block.clone();
                                    }
                                }
                            });
                    });
                ui.add_space(6.0);
                let note = match &verdict {
                SaveAsName::Refused(why) => Some(tr(why).into_owned()),
                SaveAsName::Replaces(other) => Some(t!(
                    "A block called \"%{name}\" exists: it will be replaced, and its references will follow.",
                    name = other
                ).into_owned()),
                SaveAsName::Edited => Some(t!("This is the block being edited: it will be saved.").into_owned()),
                SaveAsName::New => None,
            };
                if let Some(note) = note {
                    ui.label(egui::RichText::new(note).color(self.theme.colors.text_weak));
                }
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = match verdict {
                            SaveAsName::Replaces(_) => t!("Replace"),
                            _ => t!("Save"),
                        };
                        let ready = !matches!(verdict, SaveAsName::Refused(_));
                        ui.add_enabled_ui(ready, |ui| {
                            if widgets::primary_button(ui, &self.theme, &label).clicked() {
                                save = true;
                            }
                        });
                        if widgets::secondary_button(ui, &self.theme, &t!("Cancel")).clicked() {
                            cancel = true;
                        }
                    });
                });
            },
        );
        if let Some(edit) = self.state.docs[self.state.active].block_edit.as_mut() {
            edit.save_as = Some(name.clone());
        }
        if !open || cancel {
            self.state.cancel_bsave_as();
        } else if save && !matches!(self.state.save_as_name(&name), SaveAsName::Refused(_)) {
            self.state.bsave_as_named(&name);
        }
    }
}
