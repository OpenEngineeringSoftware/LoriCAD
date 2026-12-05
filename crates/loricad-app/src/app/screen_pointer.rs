//! The pointer on the whole screen, asked of the window system rather than
//! worked out from a window's events. A detached panel's window is moved under
//! the pointer while it is carried, so an event's position (relative to where
//! the window was) and the window's position (where it is now) disagree, and
//! the window overshoots; and the pointer leaving the window for one frame
//! ends egui's drag. Asking X11 where the pointer is, and whether a button is
//! held, has neither problem. Elsewhere there is no answer and the caller uses
//! egui's events (Windows works that way; Wayland lets the compositor move the
//! window).

use eframe::egui::Pos2;

/// The pointer, in pixels of the whole screen.
pub(super) struct ScreenPointer {
    pub at: Pos2,
    /// A mouse button is held.
    pub held: bool,
}

/// Where the pointer is, if the window system can say.
#[cfg(target_os = "linux")]
pub(super) fn query() -> Option<ScreenPointer> {
    x11::query()
}

/// Where the pointer is, if the window system can say.
#[cfg(not(target_os = "linux"))]
pub(super) fn query() -> Option<ScreenPointer> {
    None
}

#[cfg(target_os = "linux")]
mod x11 {
    use std::sync::OnceLock;

    use eframe::egui::Pos2;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, KeyButMask, Window};
    use x11rb::rust_connection::RustConnection;

    use super::ScreenPointer;

    /// A connection of our own to the X server and its root window, opened
    /// the first time it is asked for (none on Wayland or without a server).
    static DISPLAY: OnceLock<Option<(RustConnection, Window)>> = OnceLock::new();

    pub(super) fn query() -> Option<ScreenPointer> {
        let (conn, root) = DISPLAY
            .get_or_init(|| {
                if crate::session::on_wayland() {
                    return None;
                }
                let (conn, screen) = x11rb::connect(None).ok()?;
                let root = conn.setup().roots.get(screen)?.root;
                Some((conn, root))
            })
            .as_ref()?;
        let reply = conn.query_pointer(*root).ok()?.reply().ok()?;
        let buttons = KeyButMask::BUTTON1 | KeyButMask::BUTTON2 | KeyButMask::BUTTON3;
        Some(ScreenPointer {
            at: Pos2::new(reply.root_x.into(), reply.root_y.into()),
            held: reply.mask.intersects(buttons),
        })
    }
}
