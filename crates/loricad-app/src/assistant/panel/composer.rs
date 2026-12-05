//! The bottom of the panel: what the assistant is doing, then a rounded box
//! with the text field and, under it, one row: the menu, how much to ask
//! about, which drawings, and the send button (which is Stop while a task
//! runs). With no key, the box asks for one instead.

use std::sync::Arc;

use eframe::egui;
use loricad_ui::icon_set::Icon;
use loricad_ui::{icons, Theme};
use rust_i18n::t;

use crate::assistant::{ApprovalLevel, Assistant, Drawings, Kind};
use crate::automation::AutomationCore;
use crate::state::AppState;

const INPUT_ID: &str = "assistant_input";
const KEY_ID: &str = "assistant_key";
/// Changes a task may make at "Never ask" (the core holds its own ceiling).
const AUTO_LIMIT: u32 = 20;

pub fn show(
    ui: &mut egui::Ui,
    theme: &Theme,
    assistant: &mut Assistant,
    core: &Arc<AutomationCore>,
    state: &AppState,
) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            status(ui, theme, assistant);
            if assistant.has_key() {
                input(ui, theme, assistant, core, state);
            } else {
                key_card(ui, theme, assistant);
            }
        });
}

fn status(ui: &mut egui::Ui, theme: &Theme, assistant: &Assistant) {
    let status = &assistant.chat().status;
    if status.is_empty() {
        return;
    }
    ui.horizontal(|ui| {
        ui.add(
            egui::Spinner::new()
                .size(theme.font_size_small)
                .color(theme.colors.text_weak),
        );
        ui.label(
            egui::RichText::new(status)
                .size(theme.font_size_small)
                .italics()
                .color(theme.colors.text_weak),
        );
    });
}

/// The rounded box every part of the composer sits in.
fn boxed(ui: &mut egui::Ui, theme: &Theme, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(theme.colors.input_bg)
        .stroke(egui::Stroke::new(1.0_f32, theme.colors.border))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

fn input(
    ui: &mut egui::Ui,
    theme: &Theme,
    assistant: &mut Assistant,
    core: &Arc<AutomationCore>,
    state: &AppState,
) {
    let running = assistant.chat().is_running();
    let id = egui::Id::unique(INPUT_ID);
    let mut send = false;
    boxed(ui, theme, |ui| {
        // Enter sends; Shift+Enter makes a new line. Taken before the field
        // sees it, and only while the field has the keyboard.
        if ui.memory(|m| m.has_focus(id)) {
            ui.input_mut(|i| {
                if !i.modifiers.shift && i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) {
                    send = true;
                }
            });
        }
        ui.add(
            egui::TextEdit::multiline(&mut assistant.draft)
                .id(id)
                .hint_text(t!("Ask about this drawing..."))
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .frame(egui::Frame::NONE),
        );
        // Send is placed first from the right, so a narrow panel clips the
        // options and never the button.
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let empty = assistant.draft.trim().is_empty();
                if round_button(ui, theme, running, empty && !running) {
                    if running {
                        assistant.stop();
                    } else {
                        send = true;
                    }
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    options(ui, theme, assistant);
                });
            });
        });
    });
    if send && !running {
        let text = std::mem::take(&mut assistant.draft);
        if assistant.send(&text, state, core) {
            ui.memory_mut(|m| m.request_focus(id));
        } else {
            assistant.draft = text;
        }
    }
}

/// The row under the text: the menu, how much to ask about (only when the
/// assistant may change things) and which drawings.
fn options(ui: &mut egui::Ui, theme: &Theme, assistant: &mut Assistant) {
    let small = theme.font_size_small;
    let weak = theme.colors.text_weak;
    ui.spacing_mut().item_spacing.x = 4.0;
    burger(ui, small, weak, assistant);
    if assistant.kind == Kind::Edit {
        level(ui, small, weak, assistant);
    }
    let drawings = match assistant.drawings {
        Drawings::Current => t!("Current"),
        Drawings::All => t!("All open"),
    };
    chip(ui, &drawings, small, weak, |ui| {
        if ui
            .selectable_label(assistant.drawings == Drawings::Current, t!("This drawing"))
            .clicked()
        {
            assistant.drawings = Drawings::Current;
            ui.close();
        }
        if ui
            .selectable_label(assistant.drawings == Drawings::All, t!("All open drawings"))
            .on_hover_text(t!(
                "Lets the assistant read and change every drawing you have open"
            ))
            .clicked()
        {
            assistant.drawings = Drawings::All;
            ui.close();
        }
    });
}

/// The menu of things that are not needed on every message.
fn burger(ui: &mut egui::Ui, size: f32, colour: egui::Color32, assistant: &mut Assistant) {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
        widgets.inactive.bg_stroke = egui::Stroke::NONE;
        let icon =
            egui::RichText::new(loricad_ui::icons::glyph(icons::ASSISTANT_BURGER).to_string())
                .font(egui::FontId::new(size + 3.0, loricad_ui::icon_family()))
                .color(colour);
        ui.menu_button(icon, |ui| {
            let mut review_only = assistant.kind == Kind::Review;
            if ui
                .checkbox(&mut review_only, t!("Review only"))
                .on_hover_text(t!(
                    "The assistant reads and reports, and cannot change the drawing"
                ))
                .changed()
            {
                assistant.kind = if review_only {
                    Kind::Review
                } else {
                    Kind::Edit
                };
            }
            ui.separator();
            if ui
                .button(t!("Forget this key"))
                .on_hover_text(t!(
                    "Removes it from this session and from the computer's credential store"
                ))
                .clicked()
            {
                assistant.forget_key();
                ui.close();
            }
        })
        .response
        .on_hover_text(t!("Options"));
    });
}

/// The approval level: how much the assistant asks before it changes things.
fn level(ui: &mut egui::Ui, size: f32, colour: egui::Color32, assistant: &mut Assistant) {
    let label = match assistant.level {
        ApprovalLevel::ReviewEach => t!("Each change"),
        ApprovalLevel::ApprovePlan => t!("Plan"),
        ApprovalLevel::AutoApprove { .. } => t!("Never ask"),
    };
    chip(ui, &label, size, colour, |ui| {
        let levels = [
            (
                ApprovalLevel::ReviewEach,
                t!("Each change: ask before each one"),
            ),
            (
                ApprovalLevel::ApprovePlan,
                t!("Plan: ask once, then carry it out"),
            ),
            (
                ApprovalLevel::AutoApprove { limit: AUTO_LIMIT },
                t!("Never ask: up to 20 changes, then stop"),
            ),
        ];
        for (value, name) in levels {
            if ui
                .selectable_label(assistant.level == value, name)
                .clicked()
            {
                assistant.level = value;
                ui.close();
            }
        }
    });
}

/// A small flat dropdown.
fn chip(
    ui: &mut egui::Ui,
    text: &str,
    size: f32,
    colour: egui::Color32,
    menu: impl FnOnce(&mut egui::Ui),
) {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
        widgets.inactive.bg_stroke = egui::Stroke::NONE;
        let mut label = egui::text::LayoutJob::default();
        label.append(
            text,
            0.0,
            egui::text::TextFormat {
                font_id: egui::FontId::proportional(size),
                color: colour,
                ..Default::default()
            },
        );
        label.append(
            &loricad_ui::icons::glyph(icons::ASSISTANT_MENU).to_string(),
            3.0,
            egui::text::TextFormat {
                font_id: egui::FontId::new(size, loricad_ui::icon_family()),
                color: colour,
                ..Default::default()
            },
        );
        ui.menu_button(label, menu);
    });
}

/// The round send button, or Stop while a task runs. `true` when clicked.
fn round_button(ui: &mut egui::Ui, theme: &Theme, running: bool, dim: bool) -> bool {
    let c = &theme.colors;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
    let fill = if dim {
        c.panel_raised
    } else if response.hovered() {
        c.accent_hover
    } else {
        c.accent
    };
    ui.painter().circle_filled(rect.center(), 13.0, fill);
    let (icon, tip) = if running {
        (icons::ASSISTANT_STOP, t!("Stop"))
    } else {
        (icons::ASSISTANT_SEND, t!("Send (Enter)"))
    };
    let colour = if dim {
        c.text_disabled
    } else {
        c.text_on_accent
    };
    ui.put(
        rect.shrink(6.0),
        Icon::new(icon, 14.0).padding(0.0).color(colour),
    );
    response
        .on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
        && !dim
}

/// Where a key goes when there is none: used for the session, and kept in
/// the computer's credential store if the box is ticked.
fn key_card(ui: &mut egui::Ui, theme: &Theme, assistant: &mut Assistant) {
    let id = egui::Id::unique(KEY_ID);
    let small = theme.font_size_small;
    boxed(ui, theme, |ui| {
        ui.label(
            egui::RichText::new(t!("Add your Mistral key to start"))
                .strong()
                .color(theme.colors.text),
        );
        ui.label(
            egui::RichText::new(
                t!("It is used until you close LoriCAD. Tick the box to keep it in this computer's credential store (never in a file of ours) so you are not asked again."),
            )
            .size(small)
            .color(theme.colors.text_weak),
        );
        let mut text: String = ui.data_mut(|d| d.get_temp(id).unwrap_or_default());
        let edit = ui.add(
            egui::TextEdit::singleline(&mut text)
                .password(true)
                .hint_text(t!("Paste the key"))
                .desired_width(f32::INFINITY),
        );
        let remember_id = id.with("remember");
        let mut remember: bool = ui.data_mut(|d| d.get_temp(remember_id).unwrap_or(true));
        ui.checkbox(&mut remember, t!("Remember on this computer"));
        ui.data_mut(|d| d.insert_temp(remember_id, remember));
        let submitted = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let clicked = ui
            .add_enabled(
                !text.trim().is_empty(),
                egui::Button::new(t!("Use this key")),
            )
            .clicked();
        if (submitted || clicked) && !text.trim().is_empty() {
            assistant.set_key(&text, remember);
            text.clear();
        }
        if let Some(note) = &assistant.key_note {
            ui.label(
                egui::RichText::new(note)
                    .size(small)
                    .color(theme.colors.text_weak),
            );
        }
        ui.data_mut(|d| d.insert_temp(id, text));
    });
}
