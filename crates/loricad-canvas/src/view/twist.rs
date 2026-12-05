//! Turning the view: Ctrl+middle-drag turns the drawing on the screen about
//! the middle of the canvas (of the viewport, in a layout), following the
//! pointer round it; Shift as well holds the turn to 15 degree steps; Esc
//! during the drag (or one of the navigation gizmo's arrow) puts the view back. Commands turn it with
//! [`View::request_twist`]. A layout's sheet never turns.

use egui::{Key, Modifiers, PointerButton, Pos2, Response, Ui};

use super::{Request, View};

/// The steps Shift holds the turn to.
const STEP: f64 = std::f64::consts::PI / 12.0;

/// A Ctrl+middle-drag under way.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct TwistDrag {
    /// The twist when the drag began, which Esc goes back to.
    from: f64,
    /// The pointer's angle round the pivot when the drag began.
    grab: f64,
    /// Esc was pressed: the rest of the drag does nothing.
    dropped: bool,
}

/// The drags that turn the view, while they are under way.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Drags {
    /// A Ctrl+middle-drag.
    middle: Option<TwistDrag>,
    /// The navigation gizmo's arrow.
    gizmo: Option<TwistDrag>,
}

/// The angle of `p` round `pivot`, counter-clockwise on the screen.
fn angle_round(pivot: Pos2, p: Pos2) -> f64 {
    f64::from(pivot.y - p.y).atan2(f64::from(p.x - pivot.x))
}

/// `twist` held to the nearest step when `steps`.
fn stepped(twist: f64, steps: bool) -> f64 {
    if steps {
        (twist / STEP).round() * STEP
    } else {
        twist
    }
}

impl View {
    /// Turn the drawing on the screen to `twist` (radians counter-clockwise)
    /// on the next frame: the Model tab's view, or the view of the viewport
    /// being worked through (not a locked one). A layout's sheet does not turn.
    pub fn request_twist(&mut self, twist: f64) {
        if twist.is_finite() {
            self.request(Request::Twist(twist, false));
        }
    }

    /// Like [`request_twist`](Self::request_twist), for a turn that goes on over
    /// many frames (the navigation gizmo's arrow being dragged): it is not a
    /// step of its own for ZOOM Previous, which takes the pauses between the
    /// frames as the steps, as it does for Ctrl+middle-drag.
    pub fn request_twist_live(&mut self, twist: f64) {
        if twist.is_finite() {
            self.request = Some(Request::Twist(twist, false));
        }
    }

    /// [`request_twist`](Self::request_twist), then show the extents (PLAN).
    pub fn request_plan(&mut self, twist: f64) {
        if twist.is_finite() {
            self.request(Request::Twist(twist, true));
        }
    }

    /// Whether a Ctrl+middle-drag is turning the view.
    pub fn is_twisting(&self) -> bool {
        self.twist_drags.middle.is_some_and(|d| !d.dropped)
    }

    /// The twist a Ctrl+middle-drag about `pivot` asks for this frame, if
    /// one is under way; none when the middle button is not dragging, or
    /// the drag pans.
    pub(super) fn twist_by_drag(
        &mut self,
        ui: &Ui,
        response: &Response,
        pivot: Pos2,
    ) -> Option<f64> {
        if !response.dragged_by(PointerButton::Middle) {
            self.twist_drags.middle = None;
            return None;
        }
        let (ctrl, shift, at) =
            ui.input(|i| (i.modifiers.ctrl, i.modifiers.shift, i.pointer.latest_pos()));
        let at = at?;
        if response.drag_started_by(PointerButton::Middle) && ctrl {
            self.twist_drags.middle = Some(TwistDrag {
                from: self.camera.twist,
                grab: angle_round(pivot, ui.input(|i| i.pointer.press_origin()).unwrap_or(at)),
                dropped: false,
            });
        }
        let drag = self.twist_drags.middle?;
        if drag.dropped {
            // Held still: neither turning nor panning until the button is let go.
            return Some(drag.from);
        }
        Some(stepped(
            drag.from + angle_round(pivot, at) - drag.grab,
            shift,
        ))
    }

    /// The navigation gizmo's arrow was pressed: remember the twist Esc goes
    /// back to. The first frame of a drag is a step of its own for ZOOM Previous.
    pub fn begin_gizmo_drag(&mut self) {
        let from = self.camera.twist;
        self.twist_drags.gizmo = Some(TwistDrag {
            from,
            ..TwistDrag::default()
        });
        self.request(Request::Twist(from, false));
    }

    /// The arrow is dragged to `twist`; nothing once Esc has put the view back.
    pub fn gizmo_drag_to(&mut self, twist: f64) {
        if self.twist_drags.gizmo.is_some_and(|d| !d.dropped) {
            self.request_twist_live(twist);
        }
    }

    /// The arrow was let go.
    pub fn end_gizmo_drag(&mut self) {
        self.twist_drags.gizmo = None;
    }

    /// Esc during a Ctrl+middle-drag or a drag of the gizmo's arrow: the view
    /// goes back to where it was, and the key goes no further (it does not
    /// cancel a running command).
    pub(super) fn take_twist_keys(&mut self, ctx: &egui::Context) {
        let under_way = |d: &Option<TwistDrag>| d.is_some_and(|d| !d.dropped);
        if !(under_way(&self.twist_drags.middle) || under_way(&self.twist_drags.gizmo))
            || !ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            return;
        }
        let mut back = None;
        for drag in [&mut self.twist_drags.middle, &mut self.twist_drags.gizmo]
            .into_iter()
            .flatten()
            .filter(|d| !d.dropped)
        {
            drag.dropped = true;
            back = Some(drag.from);
        }
        if let Some(from) = back {
            self.request(Request::Twist(from, false));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_run_counter_clockwise_on_the_screen() {
        let pivot = Pos2::new(100.0, 100.0);
        assert!(angle_round(pivot, Pos2::new(200.0, 100.0)).abs() < 1e-9);
        let up = angle_round(pivot, Pos2::new(100.0, 0.0));
        assert!(
            (up - std::f64::consts::FRAC_PI_2).abs() < 1e-9,
            "screen y runs down"
        );
    }

    fn escape(ctx: &egui::Context) {
        let key = egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        ctx.begin_pass(egui::RawInput {
            events: vec![key],
            ..Default::default()
        });
    }

    #[test]
    fn esc_puts_the_view_back_while_the_gizmos_arrow_is_dragged() {
        let ctx = egui::Context::default();
        let mut view = View::default();
        view.camera.twist = 0.5;
        view.begin_gizmo_drag();
        view.gizmo_drag_to(1.2);
        assert!(matches!(view.request, Some(Request::Twist(t, _)) if t == 1.2));
        escape(&ctx);
        view.take_twist_keys(&ctx);
        ctx.end_pass().drop_without_applying_deltas();
        assert!(matches!(view.request, Some(Request::Twist(t, false)) if t == 0.5));
        // The rest of the drag does nothing.
        view.request = None;
        view.gizmo_drag_to(2.0);
        assert!(view.request.is_none());
        view.end_gizmo_drag();
    }

    #[test]
    fn esc_without_a_drag_is_left_alone() {
        let ctx = egui::Context::default();
        let mut view = View::default();
        escape(&ctx);
        view.take_twist_keys(&ctx);
        assert!(ctx.input(|i| i.key_pressed(Key::Escape)), "not consumed");
        ctx.end_pass().drop_without_applying_deltas();
        assert!(view.request.is_none());
    }

    #[test]
    fn shift_holds_the_turn_to_fifteen_degree_steps() {
        let t = stepped(20.0_f64.to_radians(), true);
        assert!((t - 15.0_f64.to_radians()).abs() < 1e-12);
        assert_eq!(stepped(0.3, false), 0.3);
    }
}
