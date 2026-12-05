//! Keys watched before any other: a lone press of Ctrl, which cycles a grip
//! edit's options, Delete, which removes a polyline's vertex from its grip,
//! and the keys of a selection under way.

use eframe::egui;

use super::LoriCADApp;

impl LoriCADApp {
    /// Esc and Space go to a selection gesture under way before other tools.
    pub(super) fn watch_keys(&mut self, ctx: &egui::Context) {
        self.watch_ctrl(ctx);
        self.watch_delete(ctx);
        if !self.state.home && !self.state.modal_open() {
            let doc = &mut self.state.docs[self.state.active];
            doc.view.take_selection_keys(ctx);
        }
    }

    /// Delete on its own while a polyline's grip is edited, with nothing
    /// typed: remove the vertex or straighten the arc (taken from whatever
    /// else would have it).
    pub(super) fn watch_delete(&mut self, ctx: &egui::Context) {
        let free = !self.state.home
            && !self.state.mtext_editing()
            && !self.state.modal_open()
            && self.state.confirm.is_none();
        let pressed = ctx.input(|i| i.key_pressed(egui::Key::Delete) && i.modifiers.is_none());
        if free && pressed && self.state.delete_grip_vertex() {
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Delete));
        }
    }

    /// Ctrl pressed and released on its own cycles the options of a grip being
    /// edited (Stretch, Lengthen). Ctrl with a key or a click is a shortcut.
    pub(super) fn watch_ctrl(&mut self, ctx: &egui::Context) {
        let (down, other) = ctx.input(|i| {
            let other = i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key { pressed: true, key, .. } if !matches!(key, egui::Key::Escape)
                ) || matches!(e, egui::Event::PointerButton { pressed: true, .. })
            });
            (i.modifiers.ctrl, other)
        });
        if down && !self.ctrl_down {
            self.ctrl_alone = true;
        }
        if other {
            self.ctrl_alone = false;
        }
        let free = !self.state.home
            && !self.state.mtext_editing()
            && !self.state.modal_open()
            && self.state.confirm.is_none();
        if !down && self.ctrl_down && self.ctrl_alone && free {
            self.state.cycle_grip_option();
        }
        self.ctrl_down = down;
    }
}
