//! The clipboard's keys: Ctrl+C, Ctrl+X, Ctrl+V and Ctrl+Shift+V.

use eframe::egui;

use super::system;

/// The command for a Ctrl+C, Ctrl+X or Ctrl+V this frame. egui turns those
/// into events instead of key presses, so the shortcut table never sees them.
pub fn shortcut(ctx: &egui::Context) -> Option<&'static str> {
    ctx.input_mut(|input| {
        let mut found = None;
        let mut vector_paste = None;
        let shifted = input.modifiers.shift;
        input.events.retain(|e| {
            let id = match e {
                egui::Event::Copy => "edit.copy_clip",
                egui::Event::Cut => "edit.cut",
                egui::Event::Paste(_) => paste_shortcut(shifted),
                egui::Event::Key {
                    key: egui::Key::V | egui::Key::Paste,
                    pressed: false,
                    modifiers,
                    ..
                } if modifiers.command => {
                    vector_paste = Some(paste_shortcut(modifiers.shift));
                    return true;
                }
                _ => return true,
            };
            found = Some(id);
            false
        });
        found.or_else(|| vector_paste.filter(|_| system::has_vector_only()))
    })
}

fn paste_shortcut(shift: bool) -> &'static str {
    if shift {
        "edit.paste_block"
    } else {
        "edit.paste"
    }
}
