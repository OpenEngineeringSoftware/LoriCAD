//! What the desktop session allows (see `docs/ARCHITECTURE.md`, "Windows of
//! their own on Wayland").

use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Whether this process's windows are Wayland windows, chosen once at
/// start-up by [`choose`].
static ON_WAYLAND: OnceLock<bool> = OnceLock::new();

/// The user's choice of windows of their own through XWayland on a Wayland
/// desktop, kept in a small file next to eframe's storage: it is needed before
/// the window is made, and the storage is opened after.
const FILE: &str = "xwayland.json";

fn set(value: Option<&OsStr>) -> bool {
    value.is_some_and(|v| !v.is_empty())
}

/// Whether the desktop is a Wayland session: Linux with a Wayland display.
pub fn is_wayland_desktop(wayland: Option<&OsStr>) -> bool {
    cfg!(target_os = "linux") && set(wayland)
}

/// Whether to start on X11 rather than Wayland: on a Wayland desktop that
/// also has an X11 display (XWayland), when the user wants windows of their
/// own. Without XWayland there is nothing else to start on.
pub fn picks_x11(wayland: Option<&OsStr>, display: Option<&OsStr>, wanted: bool) -> bool {
    is_wayland_desktop(wayland) && set(display) && wanted
}

/// [`is_wayland_desktop`] for the environment of this process.
pub fn wayland_desktop() -> bool {
    is_wayland_desktop(std::env::var_os("WAYLAND_DISPLAY").as_deref())
}

/// Whether XWayland is there to start on (an X11 display beside Wayland).
pub fn has_xwayland() -> bool {
    wayland_desktop() && set(std::env::var_os("DISPLAY").as_deref())
}

/// Choose, once, whether this process runs on Wayland or X11. True when the
/// event loop must be started on X11 (winit takes Wayland whenever
/// `WAYLAND_DISPLAY` is set).
pub fn choose() -> bool {
    let x11 = picks_x11(
        std::env::var_os("WAYLAND_DISPLAY").as_deref(),
        std::env::var_os("DISPLAY").as_deref(),
        wants_xwayland(),
    );
    let _ = ON_WAYLAND.set(wayland_desktop() && !x11);
    x11
}

/// Whether this process's windows are Wayland windows.
pub fn on_wayland() -> bool {
    *ON_WAYLAND.get_or_init(wayland_desktop)
}

/// Whether dialogs and panels may be windows of their own. Wayland has no
/// window levels and winit cannot make a window the child of another there,
/// so a dialog or panel window falls behind the main one the first time the
/// drawing is clicked and cannot be brought back but by the taskbar. There
/// they stay inside the main window, whatever the user's setting says; under
/// XWayland (see [`choose`]) they may pop out.
pub fn can_pop_out() -> bool {
    !on_wayland()
}

/// The user's setting "Dialogs and panels pop out as windows", as the session
/// allows it.
pub fn pops_out(setting: bool) -> bool {
    setting && can_pop_out()
}

fn path() -> Option<PathBuf> {
    Some(crate::profile::app_data()?.join(FILE))
}

/// Whether the user wants windows of their own through XWayland; no file is
/// no (the default on a Wayland desktop keeps everything in the main window).
pub fn wants_xwayland() -> bool {
    path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(false)
}

/// Keep the user's choice for the next start.
pub fn want_xwayland(on: bool) {
    let Some(path) = path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, if on { "true" } else { "false" });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(s: &str) -> &OsStr {
        OsStr::new(s)
    }

    #[test]
    fn only_a_wayland_display_makes_a_wayland_desktop() {
        let linux = cfg!(target_os = "linux");
        assert_eq!(is_wayland_desktop(Some(os("wayland-0"))), linux);
        assert!(!is_wayland_desktop(Some(os(""))));
        assert!(!is_wayland_desktop(None));
    }

    #[test]
    fn x11_is_picked_only_when_wanted_and_xwayland_is_there() {
        let linux = cfg!(target_os = "linux");
        let w = Some(os("wayland-0"));
        assert_eq!(picks_x11(w, Some(os(":0")), true), linux);
        assert!(
            !picks_x11(w, Some(os(":0")), false),
            "the default stays on Wayland"
        );
        assert!(
            !picks_x11(w, None, true),
            "no XWayland, nothing to start on"
        );
        assert!(!picks_x11(w, Some(os("")), true));
        assert!(
            !picks_x11(None, Some(os(":0")), true),
            "plain X11 needs no choice"
        );
    }
}
