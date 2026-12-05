//! The header of a detached panel's window, which also drags it back into the
//! dock. The window has no system title bar (see `detached_frame`), so the
//! header moves it: the window follows the pointer, shrunk to just the header
//! while it is over the main window so it does not hide the drop targets drawn
//! there, and the release says where it goes. (A system title bar would not
//! do: its move loop gives the app no release to act on.)

use eframe::egui::{self, Pos2, Vec2};
use loricad_ui::{icons, widgets, Theme};

use super::screen_pointer;
use crate::detached::LEAST;
use crate::dock::PanelTab;

/// The window while it is carried: just its header.
const CARRIED: Vec2 = Vec2::new(200.0, 28.0);

/// Where the pointer is held on the carried window: below and left of it, so
/// the window does not hide the drop target under the pointer.
const GRIP: Vec2 = Vec2::new(-14.0, 44.0);

/// The size the window had, and the pointer as last seen, while carried.
#[derive(Clone, Copy)]
struct Carry {
    size: Vec2,
    pointer: Pos2,
    /// Where in the window the pointer took hold of it.
    grab: Vec2,
    /// The window is shrunk to its header (it is over the main window).
    shrunk: bool,
}

/// Where the app records, each frame of a carry, whether the pointer is near
/// a place the window could dock (a `bool`).
pub(super) fn near_key(panel: PanelTab) -> egui::Id {
    egui::Id::unique(("panel_carry_near", panel))
}

/// A handle was dragged this frame.
pub(super) struct Moved {
    /// The pointer on the screen, in pixels of the whole screen (not points of
    /// a window: the windows involved may be on monitors of different scales).
    pub pointer: Pos2,
    pub released: bool,
}

/// Whether the app can place a window where it likes. Wayland lets only the
/// compositor do that, so there the header moves the window by asking the
/// compositor (no docking by dragging) and the dock icon is the way back.
fn can_place_windows() -> bool {
    !crate::session::on_wayland()
}

/// What the header of a window asked for.
pub(super) struct Header {
    pub dock: bool,
    pub close: bool,
    pub moved: Option<Moved>,
}

/// The header of a detached window: the panel's title, a dock icon and a close
/// button, in the tone of a docked tab bar. The title and the space beside it
/// are the handle that carries the window (a double click docks it where it
/// was).
pub(super) fn header(root: &mut egui::Ui, theme: &Theme, panel: PanelTab, title: &str) -> Header {
    let mut out = Header {
        dock: false,
        close: false,
        moved: None,
    };
    let c = &theme.colors;
    egui::Panel::top(egui::Id::unique(("panel_header", panel)))
        .frame(
            egui::Frame::NONE
                .fill(c.tab_strip())
                .inner_margin(egui::Margin::symmetric(8, 1)),
        )
        .show_separator_line(false)
        .show(root, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let side = ui.spacing().interact_size.y;
                if widgets::icon_button(
                    ui,
                    theme,
                    icons::PANEL_WINDOW_CLOSE,
                    &rust_i18n::t!("Close"),
                )
                .clicked()
                {
                    out.close = true;
                }
                if widgets::icon_button(ui, theme, icons::PANEL_DOCK, &rust_i18n::t!("Dock"))
                    .clicked()
                {
                    out.dock = true;
                }
                let space = egui::vec2(ui.available_width(), side);
                let grip = ui.allocate_response(space, egui::Sense::click_and_drag());
                let at = grip.rect.left_center();
                ui.painter().text(
                    at,
                    egui::Align2::LEFT_CENTER,
                    title,
                    egui::FontId::proportional(theme.font_size_body),
                    c.text,
                );
                // No tooltip while carrying: it would hang over the drop targets.
                let cursor = match grip.dragged() {
                    true => egui::CursorIcon::Grabbing,
                    false => egui::CursorIcon::Grab,
                };
                let grip = grip.on_hover_cursor(cursor);
                if grip.dragged() {
                    ui.ctx().set_cursor_icon(cursor);
                }
                let grip = match grip.dragged() {
                    true => grip,
                    false => grip.on_hover_text(rust_i18n::t!("Drag to dock, or double-click")),
                };
                out.dock |= grip.double_clicked();
                out.moved = carry(ui.ctx(), &grip, panel);
            });
        });
    out
}

/// Move the window with the pointer while the handle is dragged, and report
/// where the pointer is. Over the main window the window shrinks to its
/// header, so it does not hide the drop targets; away from it, it keeps its
/// size. The carry lasts while a button is held, not while egui sees a drag:
/// on X11 the pointer and button are asked of the window system
/// (`screen_pointer`), so a pointer that runs ahead of the window does not
/// drop it.
fn carry(ctx: &egui::Context, drag: &egui::Response, panel: PanelTab) -> Option<Moved> {
    if !can_place_windows() {
        // The compositor moves it; there is nowhere to dock by dragging.
        if drag.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        return None;
    }
    let key = egui::Id::unique(("panel_carry", panel));
    let ppp = ctx.pixels_per_point();
    let (pointer, held) = match screen_pointer::query() {
        Some(screen) => (Some(screen.at), screen.held),
        None => {
            // This window's events: the pointer in pixels of the whole screen.
            let (inner, local) = ctx.input(|i| (i.viewport().inner_rect, i.pointer.latest_pos()));
            let at = inner
                .zip(local)
                .map(|(r, p)| ((r.min + p.to_vec2()).to_vec2() * ppp).to_pos2());
            (at, drag.dragged())
        }
    };
    if drag.drag_started() {
        let size = ctx
            .input(|i| i.viewport().inner_rect)
            .map_or(Vec2::from(LEAST), |r| r.size());
        // Where the button went down, not where the pointer is now: egui
        // starts a drag only once the pointer has moved, by then perhaps far.
        let grab = ctx
            .input(|i| i.pointer.press_origin().or(i.pointer.latest_pos()))
            .map_or(Vec2::ZERO, |p| p.to_vec2());
        let carry = Carry {
            size,
            pointer: pointer.unwrap_or_default(),
            grab,
            shrunk: false,
        };
        ctx.data_mut(|d| {
            d.insert_temp(key, carry);
            d.remove::<bool>(near_key(panel));
        });
    }
    let mut carry: Carry = ctx.data(|d| d.get_temp(key))?;
    if !held {
        ctx.data_mut(|d| d.remove::<Carry>(key));
        if carry.shrunk {
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::from(LEAST)));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(carry.size));
        }
        return Some(Moved {
            pointer: carry.pointer,
            released: true,
        });
    }
    // Keep asking while the button is held, even with the pointer outside.
    ctx.request_repaint();
    ctx.request_repaint_of(egui::ViewportId::ROOT);
    let pointer = pointer?;
    carry.pointer = pointer;
    let main = ctx.input_for(egui::ViewportId::ROOT, |i| {
        i.viewport().inner_rect.map(|r| r * i.pixels_per_point())
    });
    // Shrunk only near somewhere it could dock, so the window keeps its
    // size (and can be placed exactly) over the rest of the drawing.
    let near = ctx.data(|d| d.get_temp::<bool>(near_key(panel))) == Some(true);
    let shrink = near && main.is_some_and(|m| m.contains(pointer));
    if shrink != carry.shrunk {
        carry.shrunk = shrink;
        let (least, size) = match shrink {
            true => (CARRIED, CARRIED),
            false => (Vec2::from(LEAST), carry.size),
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(least));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
    }
    ctx.data_mut(|d| d.insert_temp(key, carry));
    let grab = if carry.shrunk { GRIP } else { carry.grab };
    let at = (pointer.to_vec2() / ppp).to_pos2() - grab;
    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(at));
    Some(Moved {
        pointer,
        released: false,
    })
}
