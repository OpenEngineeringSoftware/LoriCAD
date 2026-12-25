//! The Attribute Definition dialog ATTDEF opens, laid out as AutoCAD's: the
//! modes and the insertion point on the left, the attribute and its text
//! settings on the right. OK hands the draft back to the command, which asks
//! for the point; Cancel ends the command.

use eframe::egui;
use loricad_commands::{Reply, Wants};
use loricad_core::block::attribute_draft::{DefinitionDraft, Justification};
use loricad_core::block::field_edit;
use loricad_core::TextStyleId;
use loricad_ui::i18n::tr;
use loricad_ui::icon_set::Icon;
use loricad_ui::{icons, key, widgets};
use rust_i18n::t;

use super::LoriCADApp;
use crate::field_text_edit;

const WIDTH: f32 = 560.0;
/// How the two columns share the body: the left one takes this much of the room
/// they have between them.
const LEFT_SHARE: f32 = 0.4;
/// The space between the two columns.
const COLUMN_GAP: f32 = 8.0;

/// A control AutoCAD has that LoriCAD cannot act on yet, shown switched
/// off; `label` and `why` are English, marked with `key!`.
fn unavailable(ui: &mut egui::Ui, label: &str, why: &str) {
    let mut off = false;
    ui.add_enabled(false, egui::Checkbox::new(&mut off, tr(label)))
        .on_disabled_hover_text(tr(why));
}

fn number(ui: &mut egui::Ui, value: &mut f64, enabled: bool) {
    ui.add_enabled(
        enabled,
        egui::DragValue::new(value)
            .speed(0.1)
            .fixed_decimals(4)
            .range(-1.0e9..=1.0e9),
    );
}

impl LoriCADApp {
    pub(super) fn attribute_definition_window(&mut self, ctx: &egui::Context) {
        let wanted = self
            .state
            .waiting()
            .filter(|ask| ask.wants == Wants::AttributeDefinitionDialog)
            .map(|ask| ask.attribute_definition.clone());
        let Some(start) = wanted else {
            self.state.command_dialogs.definition = None;
            return;
        };
        if self.state.command_dialogs.definition.is_none() {
            self.state.command_dialogs.definition = start.map(|d| *d);
        }
        let Some(mut draft) = self.state.command_dialogs.definition.take() else {
            return;
        };
        let styles: Vec<(TextStyleId, String)> = self
            .state
            .session()
            .document()
            .text_styles()
            .iter()
            .map(|s| (s.id, s.name.clone()))
            .collect();
        let problem = draft.problem();
        let (mut open, mut ok, mut cancel) = (true, false, false);
        let mut field = false;
        let theme = &self.theme;
        widgets::dialog(
            ctx,
            theme,
            &t!("Attribute Definition"),
            &mut open,
            WIDTH,
            |ui| {
                ui.horizontal_top(|ui| {
                    // What the body has, less the gaps, shared between the columns.
                    let room =
                        ui.available_width() - COLUMN_GAP - 2.0 * ui.spacing().item_spacing.x;
                    let left = (room * LEFT_SHARE).floor();
                    ui.vertical(|ui| {
                        ui.set_width(left);
                        modes(ui, theme, &mut draft);
                        ui.add_space(6.0);
                        insertion(ui, theme, &mut draft);
                    });
                    ui.add_space(COLUMN_GAP);
                    ui.vertical(|ui| {
                        ui.set_width(room - left);
                        field = attribute(ui, theme, &mut draft);
                        ui.add_space(6.0);
                        text_settings(ui, theme, &mut draft, &styles);
                    });
                });
                ui.add_space(4.0);
                unavailable(
                    ui,
                    key!("Align below previous attribute definition"),
                    key!("LoriCAD does not have this yet."),
                );
                ui.add_space(6.0);
                // Nothing is said about a tag before one is typed.
                if let Some(why) = problem.as_ref().filter(|_| !draft.tag.trim().is_empty()) {
                    ui.colored_label(ui.visuals().error_fg_color, tr(why));
                }
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(problem.is_none(), |ui| {
                        ok = widgets::primary_button(ui, theme, &t!("OK")).clicked();
                    });
                    cancel = widgets::secondary_button(ui, theme, &t!("Cancel")).clicked();
                    ui.add_enabled_ui(false, |ui| {
                        widgets::secondary_button(ui, theme, &t!("Help"));
                    });
                });
            },
        );
        open &= !cancel;
        if ok {
            self.state
                .reply(Reply::AttributeDefinition(Box::new(draft)));
        } else if field {
            self.state
                .reply(Reply::AttributeDefinitionField(Box::new(draft)));
        } else if !open {
            self.state.cancel_command();
        } else {
            self.state.command_dialogs.definition = Some(draft);
        }
    }
}

fn modes(ui: &mut egui::Ui, theme: &loricad_ui::Theme, draft: &mut DefinitionDraft) {
    widgets::group_box(ui, theme, &t!("Mode"), |ui| {
        ui.checkbox(&mut draft.invisible, t!("Invisible"));
        ui.checkbox(&mut draft.constant, t!("Constant"));
        // A constant attribute is never asked for, so it is not verified or preset.
        ui.add_enabled(
            !draft.constant,
            egui::Checkbox::new(&mut draft.verify, t!("Verify")),
        );
        ui.add_enabled(
            !draft.constant,
            egui::Checkbox::new(&mut draft.preset, t!("Preset")),
        );
        ui.checkbox(&mut draft.lock_position, t!("Lock position"));
        ui.checkbox(&mut draft.multiline, t!("Multiple lines"));
    });
}

fn insertion(ui: &mut egui::Ui, theme: &loricad_ui::Theme, draft: &mut DefinitionDraft) {
    widgets::group_box(ui, theme, &t!("Insertion Point"), |ui| {
        ui.checkbox(&mut draft.on_screen, t!("Specify on-screen"));
        let typed = !draft.on_screen;
        egui::Grid::new("attdef_point")
            .num_columns(2)
            .show(ui, |ui| {
                ui.add_enabled(typed, egui::Label::new("X:"));
                number(ui, &mut draft.x, typed);
                ui.end_row();
                ui.add_enabled(typed, egui::Label::new("Y:"));
                number(ui, &mut draft.y, typed);
                ui.end_row();
                // The drawing is flat.
                ui.add_enabled(false, egui::Label::new("Z:"));
                let mut z = 0.0;
                number(ui, &mut z, false);
                ui.end_row();
            });
    });
}

/// The tag, the prompt and the default. Returns whether the default's field
/// button was clicked.
fn attribute(ui: &mut egui::Ui, theme: &loricad_ui::Theme, draft: &mut DefinitionDraft) -> bool {
    let mut field = false;
    widgets::group_box(ui, theme, &t!("Attribute"), |ui| {
        egui::Grid::new("attdef_attribute")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                ui.label(t!("Tag:"));
                let tag = ui.add(
                    egui::TextEdit::singleline(&mut draft.tag).desired_width(ui.available_width()),
                );
                if !tag.has_focus() && draft.tag.is_empty() {
                    tag.request_focus();
                }
                ui.end_row();
                ui.add_enabled(!draft.constant, egui::Label::new(t!("Prompt:")));
                ui.add_enabled(
                    !draft.constant,
                    egui::TextEdit::singleline(&mut draft.prompt)
                        .desired_width(ui.available_width()),
                );
                ui.end_row();
                ui.label(t!("Default:"));
                // One cell of the grid, whatever is laid out in it.
                field = ui.scope(|ui| default_value(ui, theme, draft)).inner;
                ui.end_row();
            });
    });
    field
}

/// The default, text and data fields, with the button that puts a field in
/// it. Returns whether that was clicked.
fn default_value(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut DefinitionDraft,
) -> bool {
    let mut runs = field_edit::runs_of(&draft.default_value);
    let mut icon = Icon::new(icons::INSERT_FIELD, 14.0).button();
    if draft.default_value.has_fields() {
        icon = icon.color(theme.colors.accent_text);
    }
    let id = egui::Id::unique("attdef_default");
    // Enter starts a new line of a multiline default, whose box grows
    // downwards from the button.
    let (align, show): (_, fn(&mut _, &_, _, &mut _, _) -> _) = if draft.multiline {
        (egui::Align::Min, field_text_edit::show_lines)
    } else {
        (egui::Align::Center, field_text_edit::show)
    };
    let mut place = egui::Rect::NOTHING;
    let edited = widgets::field_row_with(
        ui,
        align,
        |ui| {
            let side = egui::Vec2::splat(ui.spacing().interact_size.y);
            place = ui.allocate_exact_size(side, egui::Sense::hover()).0;
        },
        |ui, room| show(ui, theme, id, &mut runs, room),
    );
    // Drawn after the field, so that Tab goes from the prompt to the default
    // and then to its button.
    let clicked = ui
        .put(place, icon)
        .on_hover_text(t!("Insert a field"))
        .clicked();
    if edited.response.changed() {
        draft.default_value = field_edit::text_of(&runs);
    }
    if edited.caret.is_some() {
        draft.caret = edited.caret;
    }
    clicked
}

fn text_settings(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut DefinitionDraft,
    styles: &[(TextStyleId, String)],
) {
    widgets::group_box(ui, theme, &t!("Text Settings"), |ui| {
        egui::Grid::new("attdef_text")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                ui.label(t!("Justification:"));
                egui::ComboBox::from_id_salt("attdef_justification")
                    .width(ui.available_width())
                    .selected_text(tr(draft.justification.label()))
                    .show_ui(ui, |ui| {
                        for j in Justification::ALL {
                            ui.selectable_value(&mut draft.justification, j, tr(j.label()));
                        }
                    });
                ui.end_row();
                ui.label(t!("Text style:"));
                let shown = styles
                    .iter()
                    .find(|(id, _)| *id == draft.style)
                    .map_or("?", |(_, name)| name.as_str());
                egui::ComboBox::from_id_salt("attdef_style")
                    .width(ui.available_width())
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for (id, name) in styles {
                            ui.selectable_value(&mut draft.style, *id, name);
                        }
                    });
                ui.end_row();
                ui.label("");
                unavailable(
                    ui,
                    key!("Annotative"),
                    key!("Annotative text is not built yet."),
                );
                ui.end_row();
                ui.label(t!("Text height:"));
                ui.horizontal(|ui| {
                    number(ui, &mut draft.height, true);
                    pick_button(ui);
                });
                ui.end_row();
                ui.label(t!("Rotation:"));
                ui.horizontal(|ui| {
                    number(ui, &mut draft.rotation, true);
                    pick_button(ui);
                });
                ui.end_row();
                // Only multiline text wraps.
                let lines = draft.multiline;
                ui.add_enabled(lines, egui::Label::new(t!("Boundary width:")));
                ui.horizontal(|ui| {
                    number(ui, &mut draft.boundary_width, lines);
                    pick_button(ui);
                });
                ui.end_row();
            });
    });
}

/// The button that picks a size or angle on the screen.
fn pick_button(ui: &mut egui::Ui) {
    ui.add_enabled(false, egui::Button::new("\u{271B}"))
        .on_disabled_hover_text(t!(
            "Picking on the screen from this dialog is not built yet."
        ));
}

#[cfg(test)]
mod tests {
    use loricad_core::block::AttributeFlags;

    use super::*;

    /// The Attribute group laid out in `room` points for some frames: its
    /// width and the default's box.
    fn lay_out(room: f32, multiline: bool) -> (f32, egui::Rect) {
        let ctx = egui::Context::default();
        let theme = loricad_ui::Theme::default();
        let mut draft = DefinitionDraft::new(AttributeFlags(0), false, 2.5, TextStyleId::STANDARD);
        draft.multiline = multiline;
        let mut width = 0.0;
        for _ in 0..4 {
            ctx.run_pass(egui::RawInput::default(), |ctx| {
                egui::Area::new(egui::Id::unique("group")).show(ctx, |ui| {
                    ui.set_width(room);
                    let group = ui.scope(|ui| attribute(ui, &theme, &mut draft));
                    width = group.response.rect.width();
                });
            })
            .drop_without_applying_deltas();
        }
        let id = egui::Id::unique("attdef_default");
        let field = ctx.read_response(id).map(|r| r.rect);
        (width, field.expect("the box was drawn"))
    }

    #[test]
    fn the_default_leaves_room_for_its_button_and_the_group_keeps_its_width() {
        for multiline in [false, true] {
            let (width, field) = lay_out(330.0, multiline);
            assert!(width <= 330.5, "the group is {width} wide");
            assert!(field.width() > 150.0, "the box is {field:?}");
        }
    }
}
