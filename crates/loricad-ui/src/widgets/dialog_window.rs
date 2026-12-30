//! A dialog shown as a real OS window instead of a window inside the main one.
//! The user chooses it in Settings, Display; `containers::dialog` chooses
//! between the two. Without a choice made on the context, a dialog is a window
//! inside the main one.

use egui::{Margin, Ui};

use super::placement;

use crate::Theme;

fn mode_id() -> egui::Id {
    egui::Id::unique("dialogs_in_windows")
}

/// Choose where dialogs open, for what `ctx` shows: `true` is their own OS
/// windows. Kept on the context, so two contexts (two tests) do not share it.
pub fn set_dialogs_in_windows(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(mode_id(), on));
}

/// Keep the window `ctx` is drawing above the main window while this program
/// is the active one, and an ordinary window when another program is (so it
/// does not cover that program). `key` is the window's own, to remember which
/// it is in.
pub fn keep_above_main(ctx: &egui::Context, key: egui::Id) {
    let mine = ctx.input(|i| i.viewport().focused).unwrap_or(false);
    let root = ctx
        .input_for(egui::ViewportId::ROOT, |i| i.viewport().focused)
        .unwrap_or(false);
    // Let down while a system window (a file dialog) opens: see `file_button`.
    let down = super::file_button::let_down(ctx);
    if down {
        // Another pass is needed to raise the window again.
        ctx.request_repaint();
    }
    let top = (mine || root) && !down;
    if ctx.data(|d| d.get_temp::<bool>(key)) != Some(top) {
        ctx.data_mut(|d| d.insert_temp(key, top));
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        }));
    }
}

fn epoch_id() -> egui::Id {
    egui::Id::unique("dialog_positions_epoch")
}

fn epoch(ctx: &egui::Context) -> u64 {
    ctx.data(|d| d.get_temp::<u64>(epoch_id())).unwrap_or(0)
}

/// Forget where dialog windows were left, so the next one opens in the middle
/// of the main window: for a dialog left on a monitor that has gone.
pub fn bring_dialogs_back(ctx: &egui::Context) {
    let next = epoch(ctx) + 1;
    ctx.data_mut(|d| d.insert_temp(epoch_id(), next));
}

/// The pixels (of the whole screen) at which a window of `size` points has its
/// top-left corner when it is in the middle of the main window.
fn centred_px(ctx: &egui::Context, size: egui::Vec2) -> Option<egui::Pos2> {
    let main = ctx.input(|i| i.viewport().outer_rect)?;
    let ppp = ctx.pixels_per_point();
    Some(((main.center().to_vec2() - size / 2.0) * ppp).to_pos2())
}

pub(super) fn viewport_mode(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(mode_id())).unwrap_or(false)
}

/// The dialog as its own OS window (an immediate viewport): the same body,
/// in a native frame the user can drag to another monitor and make wider
/// (never narrower than `width`): the body follows the window's width, and
/// the size is kept for the session. Never shorter than its content, so its
/// buttons are never cut off, less what the content stretched to fill a
/// window made taller (see `stretch`): that part gives way when it is made
/// shorter again.
pub(super) fn dialog_window<R>(
    ctx: &egui::Context,
    theme: &Theme,
    title: &str,
    open: &mut bool,
    width: f32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let c = &theme.colors;
    let margin = 16.0;
    let size_id = egui::Id::unique(("dialog_vp_size", title));
    let known = ctx.data(|d| d.get_temp::<egui::Vec2>(size_id));
    let size = known.unwrap_or(egui::vec2(width + 2.0 * margin, 160.0));
    let min_height_id = egui::Id::unique(("dialog_vp_min_height", title));
    let min_height = ctx
        .data(|d| d.get_temp::<f32>(min_height_id))
        .unwrap_or(1.0);
    // Position, in pixels of the whole screen (see `placement`): where it was
    // last left, else centred over the main window. Fixed for as long as the
    // dialog stays open, so it does not fight the user's drag.
    let pass = ctx.cumulative_pass_nr();
    let seen_id = egui::Id::unique(("dialog_vp_seen", title));
    let last_pos_id = egui::Id::unique(("dialog_vp_last_pos", title));
    let start_id = egui::Id::unique(("dialog_vp_start", title));
    let centred_id = egui::Id::unique(("dialog_vp_centred", title));
    let placed_id = egui::Id::unique(("dialog_vp_placed", title));
    let epoch_now = epoch(ctx);
    let seen = ctx.data(|d| d.get_temp::<u64>(seen_id));
    ctx.data_mut(|d| d.insert_temp(seen_id, pass));
    let fresh = !matches!(seen, Some(s) if s + 1 >= pass);
    if fresh {
        let remembered = ctx
            .data(|d| d.get_temp::<(egui::Pos2, u64)>(last_pos_id))
            .filter(|(_, e)| *e == epoch_now)
            .map(|(p, _)| p);
        let start = remembered.or_else(|| centred_px(ctx, size));
        placement::forget(ctx, placed_id);
        ctx.data_mut(|d| d.insert_temp(centred_id, remembered.is_none()));
        ctx.data_mut(|d| match start {
            Some(p) => {
                d.insert_temp(start_id, p);
            }
            None => d.remove::<egui::Pos2>(start_id),
        });
    }
    let builder = egui::ViewportBuilder::default()
        .with_title(title)
        .with_inner_size(opening_size(ctx, title, fresh, size))
        .with_min_inner_size(egui::vec2(width + 2.0 * margin, min_height))
        .with_resizable(true)
        .with_minimize_button(false)
        .with_maximize_button(false)
        .with_window_level(egui::WindowLevel::AlwaysOnTop);
    let id = egui::ViewportId::from_hash_of(("dialog_vp", title));
    let mut add = Some(add_contents);
    let mut result = None;
    let mut used = None;
    let mut stretched = 0.0;
    let spill_id = egui::Id::unique(("dialog_vp_spill", title));
    ctx.show_viewport_immediate(id, builder, |root, _class| {
        let ctx = &root.ctx().clone();
        keep_above_main(ctx, egui::Id::unique(("dialog_vp_top", title)));
        // Put where it is meant to be, by commands from in here, where the
        // window's own scale is known; remember where it is only once it is.
        let placed = match ctx.data(|d| d.get_temp::<egui::Pos2>(start_id)) {
            Some(at) => placement::settle(ctx, placed_id, at),
            None => true,
        };
        if let (true, Some(outer)) = (placed, ctx.input(|i| i.viewport().outer_rect)) {
            let at = (outer.min.to_vec2() * ctx.pixels_per_point()).to_pos2();
            ctx.data_mut(|d| d.insert_temp(last_pos_id, (at, epoch_now)));
        }
        let window = ctx.input(|i| i.viewport().inner_rect);
        let inside = window.map_or(width, |r| r.width() - 2.0 * margin);
        // The height the body has, for a dialog that grows a list to fill
        // a window made taller (see `room`).
        if let Some(r) = window {
            let room = (r.height() - 2.0 * margin).max(0.0);
            ctx.data_mut(|d| d.insert_temp(room_id(title), room));
        }
        let spill = ctx.data(|d| d.get_temp::<f32>(spill_id)).unwrap_or(0.0);
        let body = body_width(width, inside, spill);
        {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(c.panel_bg)
                        .inner_margin(Margin::same(margin as i8)),
                )
                .show(root, |ui| {
                    // The panel fills the window, so its own size says nothing
                    // about the content; measure the content in a scope of its own.
                    let content = ui.scope(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(theme.unit, theme.unit * 0.5);
                        ui.set_width(body);
                        begin_stretch(ctx);
                        let inner = add.take().map(|f| f(ui));
                        (inner, end_stretch(ctx))
                    });
                    let (inner, grew) = content.inner;
                    result = inner;
                    stretched = grew;
                    let spill = (content.response.rect.width() - body).max(0.0);
                    ctx.data_mut(|d| d.insert_temp(spill_id, spill));
                    let size =
                        content.response.rect.size() + egui::vec2(2.0 * margin, 2.0 * margin);
                    let least = lowest_height(size.y, grew);
                    ctx.data_mut(|d| d.insert_temp(min_height_id, least));
                    used = Some(size);
                });
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            *open = false;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.any_popup_open() {
            *open = false;
        }
    });
    if let Some(used) = used {
        if known != Some(used) {
            ctx.data_mut(|d| d.insert_temp(size_id, used));
            if let Some(size) = resize_to(used, stretched) {
                ctx.send_viewport_cmd_to(id, egui::ViewportCommand::InnerSize(size));
            }
            // A first guess of the size centred it; centre it on the real one.
            let centred =
                known.is_none() && ctx.data(|d| d.get_temp::<bool>(centred_id)) == Some(true);
            if let (true, Some(at)) = (centred, centred_px(ctx, used)) {
                ctx.data_mut(|d| d.insert_temp(start_id, at));
            }
        }
    }
    result
}

fn room_id(title: &str) -> egui::Id {
    egui::Id::unique(("dialog_vp_room", title))
}

/// The height the body of dialog `title` has in its own window, which the
/// user may have made taller than the content needs: a dialog with a list
/// can grow the list to fill it. None for a dialog drawn inside the main
/// window, whose height always follows its content.
pub fn room(ctx: &egui::Context, title: &str) -> Option<f32> {
    ctx.data(|d| d.get_temp::<f32>(room_id(title)))
}

/// Forget the height of dialog `title`'s window: it is drawn inside the main
/// window now.
pub(super) fn forget_room(ctx: &egui::Context, title: &str) {
    ctx.data_mut(|d| d.remove::<f32>(room_id(title)));
}

fn stretch_id() -> egui::Id {
    egui::Id::unique("dialog_vp_stretch")
}

/// Start counting what the dialog being drawn stretches (see `stretch`).
fn begin_stretch(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(stretch_id(), 0.0_f32));
}

/// Stop counting, and what the dialog stretched.
fn end_stretch(ctx: &egui::Context) -> f32 {
    ctx.data_mut(|d| d.remove_temp::<f32>(stretch_id()))
        .unwrap_or(0.0)
}

/// Say, from inside a dialog's body, that `extra` points of it are only
/// there to fill a window the user made taller (a list grown to the window):
/// the window may be made that much shorter than the content again, the part
/// stretched giving way (the list then scrolls). Without it, a dialog in its
/// own window is never shorter than its content, so its buttons are never cut
/// off. Does nothing for a dialog drawn inside the main window, which always
/// follows its content.
pub fn stretch(ctx: &egui::Context, extra: f32) {
    let counting = ctx.data(|d| d.get_temp::<f32>(stretch_id()));
    if let Some(sum) = counting {
        let sum = sum + extra.max(0.0);
        ctx.data_mut(|d| d.insert_temp(stretch_id(), sum));
    }
}

/// The size dialog `title`'s window opens at: `size` when it opens
/// (`fresh`), and the same for as long as it stays open. egui resizes a
/// window whenever the size its builder asks for changes; asking for the
/// content's size each frame would resize it behind `resize_to`'s back.
fn opening_size(ctx: &egui::Context, title: &str, fresh: bool, size: egui::Vec2) -> egui::Vec2 {
    let id = egui::Id::unique(("dialog_vp_opening_size", title));
    match ctx.data(|d| d.get_temp::<egui::Vec2>(id)) {
        Some(opened) if !fresh => opened,
        _ => {
            ctx.data_mut(|d| d.insert_temp(id, size));
            size
        }
    }
}

/// The size to make a dialog's window when its content changed size: the
/// content's, unless the content stretched to fill the window. Then the
/// window leads and the content follows it: making the window the content's
/// size would fight the user's drag, the content catching up a frame late,
/// and rounding to whole pixels would shrink it a little each time.
fn resize_to(used: egui::Vec2, stretched: f32) -> Option<egui::Vec2> {
    (stretched <= 0.0).then_some(used)
}

/// The least height a dialog's window may be made: all of its content
/// (`content`, margins included) but what was stretched, and never nothing.
fn lowest_height(content: f32, stretched: f32) -> f32 {
    (content - stretched.max(0.0)).max(1.0)
}

/// The width the dialog's body is laid out to: as wide as the window the
/// user may have widened, less what the content took beyond the body last
/// time (`spill`). The window is made wide enough for all of the content,
/// so a body that followed the window would widen with any spill, and the
/// window with it, on every frame: the dialog crept to the right.
fn body_width(width: f32, inside: f32, spill: f32) -> f32 {
    width.max(inside - spill)
}

#[cfg(test)]
mod tests {
    use super::{
        begin_stretch, body_width, dialog_window, end_stretch, lowest_height, opening_size,
        resize_to, room, stretch,
    };

    /// Frames of a window that is made as wide as its content, whose content
    /// is `over` wider than the body it is given; the window's last width.
    fn settle(width: f32, over: f32, frames: usize) -> f32 {
        let (mut inside, mut spill) = (width, 0.0);
        for _ in 0..frames {
            let body = body_width(width, inside, spill);
            let content = body + over;
            spill = content - body;
            inside = content;
        }
        inside
    }

    #[test]
    fn content_wider_than_its_body_does_not_widen_the_window_frame_after_frame() {
        assert_eq!(settle(500.0, 12.0, 3), settle(500.0, 12.0, 300));
        assert_eq!(settle(500.0, 12.0, 300), 512.0);
    }

    #[test]
    fn the_body_follows_a_window_the_user_widened_and_never_gets_narrower_than_declared() {
        assert_eq!(body_width(500.0, 640.0, 0.0), 640.0);
        assert_eq!(body_width(500.0, 652.0, 12.0), 640.0);
        assert_eq!(body_width(500.0, 400.0, 0.0), 500.0);
    }

    #[test]
    fn a_window_is_never_made_shorter_than_its_content_less_what_was_stretched() {
        assert_eq!(lowest_height(420.0, 0.0), 420.0);
        assert_eq!(lowest_height(420.0, 150.0), 270.0);
        assert_eq!(lowest_height(420.0, -5.0), 420.0);
        assert_eq!(lowest_height(0.0, 0.0), 1.0);
    }

    #[test]
    fn what_a_dialog_stretches_is_added_up_and_only_while_it_is_drawn() {
        let ctx = egui::Context::default();
        stretch(&ctx, 40.0);
        begin_stretch(&ctx);
        stretch(&ctx, 30.0);
        stretch(&ctx, 20.0);
        stretch(&ctx, -10.0);
        assert_eq!(end_stretch(&ctx), 50.0);
        // Not counting any more: nothing left over for the next dialog.
        stretch(&ctx, 40.0);
        begin_stretch(&ctx);
        assert_eq!(end_stretch(&ctx), 0.0);
    }

    /// A dialog in a window `tall` points high, whose body takes 300 points
    /// of which it says `stretched` only fill the window; the height its body
    /// was given, and the least height its window may be made.
    fn in_a_window(tall: f32, stretched: f32) -> (Option<f32>, Option<f32>) {
        let ctx = egui::Context::default();
        let theme = crate::Theme::default();
        theme.apply(&ctx);
        super::set_dialogs_in_windows(&ctx, true);
        let mut open = true;
        let mut raw = egui::RawInput::default();
        raw.viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .inner_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(600.0, tall),
        ));
        for _ in 0..2 {
            ctx.run_pass(raw.clone(), |ctx| {
                dialog_window(ctx, &theme, "Tall", &mut open, 400.0, |ui| {
                    stretch(ui.ctx(), stretched);
                    ui.allocate_space(egui::vec2(100.0, 300.0));
                });
            })
            .drop_without_applying_deltas();
        }
        let least = egui::Id::unique(("dialog_vp_min_height", "Tall"));
        (room(&ctx, "Tall"), ctx.data(|d| d.get_temp::<f32>(least)))
    }

    #[test]
    fn a_dialog_knows_the_height_its_window_gives_its_body() {
        // The 16-point margin above and below the body.
        assert_eq!(in_a_window(700.0, 0.0).0, Some(668.0));
    }

    #[test]
    fn a_window_gives_way_only_by_what_its_dialog_stretched() {
        assert_eq!(in_a_window(700.0, 0.0).1, Some(332.0));
        assert_eq!(in_a_window(700.0, 120.0).1, Some(212.0));
    }

    /// The height, after `frames` frames, of a window the user dragged from
    /// its content's height to `tall` points high, at 1.25 pixels a point, around a dialog whose list fills
    /// it a frame late (as the Attribute Editor's does): content `natural`
    /// points high without the list's stretch.
    fn after_drag(tall: f32, natural: f32, frames: usize) -> f32 {
        let mut known = Some(egui::vec2(500.0, natural + 32.0));
        let (mut window, mut stretched) = (tall, 0.0_f32);
        for _ in 0..frames {
            let used = egui::vec2(500.0, natural + stretched + 32.0);
            if known != Some(used) {
                known = Some(used);
                if let Some(size) = resize_to(used, stretched) {
                    window = (size.y * 1.25).round() / 1.25;
                }
            }
            stretched = (window - 32.0 - natural).max(0.0).floor();
        }
        window
    }

    #[test]
    fn a_window_its_list_fills_stays_the_height_the_user_dragged_it_to() {
        assert_eq!(after_drag(700.3, 250.7, 2), 700.3);
        assert_eq!(after_drag(700.3, 250.7, 50), 700.3);
        // Dragged back to just above the content's height: it stays there.
        assert_eq!(after_drag(290.1, 250.7, 50), 290.1);
    }

    #[test]
    fn a_window_asks_for_the_size_it_opened_at_for_as_long_as_it_is_open() {
        let ctx = egui::Context::default();
        let (small, large) = (egui::vec2(400.0, 300.0), egui::vec2(400.0, 700.0));
        assert_eq!(opening_size(&ctx, "Open", true, small), small);
        assert_eq!(opening_size(&ctx, "Open", false, large), small);
        // Opened again: at the size it was left.
        assert_eq!(opening_size(&ctx, "Open", true, large), large);
    }
}
