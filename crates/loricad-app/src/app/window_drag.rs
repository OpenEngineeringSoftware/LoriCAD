//! Moving the main window by its header. The system's own move loop (`StartDrag`)
//! gives snapping to edges and restoring a maximized window by pulling it down,
//! but it starts a frame or more after the press and keeps the pointer's offset
//! from then, so after a quick flick the pointer trails the window. So on the
//! first movement the window is first placed under the pointer, keeping the
//! point that was pressed under it, and the move is then handed over. Wayland
//! lets only the compositor place a window, so there it is only handed over.

use eframe::egui::{self, Pos2, Vec2, ViewportCommand};

use super::screen_pointer;

/// Where in the window the press landed, in points.
#[derive(Clone, Copy)]
struct Grab(Vec2);

/// Call each frame with the header's handle.
pub(super) fn carry(ctx: &egui::Context, handle: &egui::Response) {
    let key = handle.id.with("window_grab");
    let (pressed, down, local) = ctx.input(|i| {
        (
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.latest_pos(),
        )
    });
    if crate::session::on_wayland() {
        if handle.drag_started_by(egui::PointerButton::Primary) {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        return;
    }
    if pressed && handle.contains_pointer() {
        if let Some(local) = local {
            ctx.data_mut(|d| d.insert_temp(key, Grab(local.to_vec2())));
        }
    }
    let Some(Grab(grab)) = ctx.data(|d| d.get_temp::<Grab>(key)) else {
        return;
    };
    if !down {
        ctx.data_mut(|d| d.remove::<Grab>(key));
        return;
    }
    if !ctx.input(|i| i.pointer.delta() != Vec2::ZERO) {
        return;
    }
    // First movement: put the window where the press put the pointer, then let
    // the system carry it, so its snapping and restore-by-pulling still work.
    // A maximized window is left to the system to restore.
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if !maximized {
        if let Some(pointer) = screen_points(ctx, local) {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pointer - grab));
        }
    }
    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    ctx.data_mut(|d| d.remove::<Grab>(key));
}

/// The pointer on the screen in points: asked of the window system where it
/// can say, else this window's position plus the pointer's place in it.
fn screen_points(ctx: &egui::Context, local: Option<Pos2>) -> Option<Pos2> {
    if let Some(screen) = screen_pointer::query() {
        return Some((screen.at.to_vec2() / ctx.pixels_per_point()).to_pos2());
    }
    let inner = ctx.input(|i| i.viewport().inner_rect)?;
    Some(inner.min + local?.to_vec2())
}
