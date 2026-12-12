//! Keyboard shortcuts of the command table (Delete, F3, F8, Ctrl+Z...), taken
//! once no text field owns the keyboard.

use eframe::egui;
use loricad_ui::shortcuts::consume_shortcut;

use super::LoriCADApp;

impl LoriCADApp {
    pub(super) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        // Don't steal keys while the user is typing in a text field.
        if self.state.command_dialogs.aliases.is_some()
            || self.state.read_only_open().is_some()
            || self.state.export_over().is_some()
            || self.typing_a_name_or_text()
            || !self.state.cmdline.input.is_empty()
            || (ctx.egui_wants_keyboard_input() && !command_line_focused(ctx))
        {
            return;
        }
        // The empty command line keeps the keyboard after a command typed
        // there, and a window dragged on the canvas is no click, so it keeps
        // it still: Delete erases the selection then, no other shortcut fires.
        let only_erase = ctx.egui_wants_keyboard_input();
        // Escape closes an open context menu before it cancels anything else.
        if self.state.pointer.context_menu.is_some()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.state.pointer.context_menu = None;
            return;
        }
        let clipboard = (!only_erase)
            .then(|| crate::clipboard::shortcut(ctx))
            .flatten();
        if let Some(id) = clipboard {
            return self.run(id);
        }
        let fired = ctx.input_mut(|input| {
            self.shortcuts
                .iter()
                .find(|(shortcut, id)| {
                    (!only_erase || *id == "modify.erase")
                        && crate::erase::may_fire(id, &self.state)
                        && consume_shortcut(input, shortcut)
                })
                .map(|(_, id)| *id)
        });
        if let Some(id) = fired {
            self.run(id);
        } else if !only_erase {
            self.plugin_shortcut(ctx);
        }
    }
}

/// Whether the command line's input field has the keyboard.
fn command_line_focused(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.has_focus(egui::Id::unique("command_line_input")))
}
