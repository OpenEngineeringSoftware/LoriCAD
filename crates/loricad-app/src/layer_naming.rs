//! Naming layers in the Layers panel. A layer's name turns into a field on a
//! double-click, on Rename Layer, on F2 in the selected row, and when a layer
//! is created. The whole name is selected so typing replaces it. Enter keeps the name,
//! Escape leaves it. An Enter pressed just after a name was kept with Enter
//! creates the next layer, so a list of layers is typed as name, Enter,
//! Enter, name, Enter... Anything else in between (a click, another key)
//! gives Enter back to the command line, where it repeats the last command.

use eframe::egui::{self, Event, Key, Rect, Ui};
use loricad_core::{Layer, LayerId};

use crate::layer_selection::LayerSelection;
use crate::layers::LayerEdit;
use crate::state::AppState;

/// Under which the panel keeps its state (selection, menu, rows). Fixed,
/// so the panel is the same docked or in a window of its own.
pub fn panel_id() -> egui::Id {
    egui::Id::unique("layers_panel")
}

fn renaming(id: LayerId) -> egui::Id {
    panel_id().with(("layer", id)).with("renaming")
}

/// The text field of layer `id` while it is being named.
pub fn field_id(id: LayerId) -> egui::Id {
    renaming(id).with("edit")
}

fn next_id() -> egui::Id {
    panel_id().with("enter_makes_next")
}

/// Put the name of layer `id` into a field, as a double-click does.
pub fn start(ctx: &egui::Context, id: LayerId, name: &str) {
    ctx.data_mut(|d| {
        d.insert_temp(renaming(id), true);
        d.insert_temp(renaming(id).with("text"), name.to_owned());
    });
}

/// A layer just created: it becomes the selection and its name a field.
pub fn start_new(ctx: &egui::Context, id: LayerId, name: &str) {
    let key = panel_id().with("selection");
    ctx.data_mut(|d| {
        let mut selection: LayerSelection = d.get_temp(key).unwrap_or_default();
        selection.clear();
        selection.point_at(id);
        d.insert_temp(key, selection);
    });
    start(ctx, id, name);
}

/// Do what the panel asked; a new layer opens with its name ready to be
/// typed over.
pub fn apply(state: &mut AppState, ctx: &egui::Context, edit: LayerEdit) {
    if edit != LayerEdit::New {
        return state.apply_layer_edit(edit);
    }
    let id = state.new_layer();
    if let Some(layer) = state.session().document().layer(id) {
        start_new(ctx, id, &layer.name);
    }
}

/// Whether this frame's Enter is the one that creates the next layer. The
/// command line asks first (and leaves it alone), then the panel takes it.
/// A click or any other key ends the wait.
pub fn enter_makes_next(ctx: &egui::Context) -> bool {
    if ctx.data(|d| d.get_temp::<bool>(next_id())) != Some(true) {
        return false;
    }
    let (enter, other) = ctx.input(|i| {
        let mut enter = false;
        let mut other = i.pointer.any_pressed();
        for event in &i.events {
            match event {
                Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    repeat: false,
                    ..
                } => enter = true,
                Event::Key { pressed: true, .. } | Event::Text(_) => other = true,
                _ => {}
            }
        }
        (enter, other)
    });
    if other {
        ctx.data_mut(|d| d.remove::<bool>(next_id()));
    }
    enter && !other
}

/// The panel's side of `enter_makes_next`: the Enter is used up.
pub fn take_enter(ctx: &egui::Context) -> bool {
    if !enter_makes_next(ctx) {
        return false;
    }
    ctx.data_mut(|d| d.remove::<bool>(next_id()));
    ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
    true
}

/// Whether layer `id`'s name is a field.
pub fn is_naming(ui: &Ui, id: LayerId) -> bool {
    ui.data(|d| d.get_temp::<bool>(renaming(id)))
        .unwrap_or(false)
}

/// The name field of `layer` in `cell`; reports the rename once the field
/// is left other than with Escape.
pub fn field(ui: &mut Ui, cell: Rect, layer: &Layer) -> Option<LayerEdit> {
    let key = renaming(layer.id);
    let mut text = ui
        .data(|d| d.get_temp::<String>(key.with("text")))
        .unwrap_or_else(|| layer.name.clone());
    let field = ui.put(
        cell.shrink2(egui::vec2(2.0, 1.0)),
        egui::TextEdit::singleline(&mut text).id(field_id(layer.id)),
    );
    if !field.has_focus() && !field.lost_focus() {
        // The first frames: take the keyboard, select the whole name so
        // typing replaces it, and bring the row into view.
        field.request_focus();
        let mut state = egui::TextEdit::load_state(ui.ctx(), field.id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(text.chars().count()),
            )));
        state.store(ui.ctx(), field.id);
        ui.scroll_to_rect(cell, None);
    }
    if !field.lost_focus() {
        ui.data_mut(|d| d.insert_temp(key.with("text"), text));
        return None;
    }
    ui.data_mut(|d| d.insert_temp(key, false));
    let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
    if escape {
        return None;
    }
    if enter {
        ui.data_mut(|d| d.insert_temp(next_id(), true));
    }
    Some(LayerEdit::Rename(layer.id, text))
}
