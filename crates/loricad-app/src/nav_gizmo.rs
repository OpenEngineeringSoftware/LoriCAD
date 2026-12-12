//! The navigation gizmo in the top right corner of the drawing: a home button
//! (PLAN, Current), a ring of eight sectors that turn the view to the four
//! directions and the four between, and an arrow outside the ring showing where
//! the drawing's up lies, which can be dragged round to turn the view freely.
//! The geometry is `loricad_canvas::nav_gizmo`; this paints it and acts on
//! the pointer. It changes the view only, so a running command carries on.
//!
//! On a layout's sheet, where nothing turns, the same corner shows a sheet of
//! paper instead, so the user sees at once that work goes on in paper space.
//! In a locked viewport the gizmo is shown greyed, with a padlock for its home
//! button, and answers nothing but its tooltip.

use eframe::egui::{self, Color32, Id, Mesh, Pos2, Sense, Shape, Stroke};
use loricad_canvas::nav_gizmo::{sector_of_twist, sector_twist, Gizmo, Part, RADIUS, SECTORS};
use loricad_canvas::{Space, View};
use loricad_core::Document;
use loricad_ui::{icon_set, icons, Theme};
use rust_i18n::t;

use crate::state::AppState;

/// Gap between the gizmo and the canvas edge.
const MARGIN: f32 = 10.0;
/// What the arrow's drag is held to with Shift, in degrees.
const SHIFT_STEP: f64 = 15.0;
/// The gap left between two sectors, in degrees.
const GAP: f64 = 5.0;
/// The size of the house on the home button.
const HOME_ICON: f32 = 18.0;
/// The size of the spirit level on the level button.
const LEVEL_ICON: f32 = 14.0;
/// The radius of the paper space disc, in screen points.
const PAPER_RADIUS: f32 = 30.0;
/// How opaque a locked viewport's greyed gizmo is.
const LOCKED_OPACITY: f32 = 0.55;

/// Show the gizmo in the active drawing's canvas, if the setting is on and
/// its space can turn, or the paper space sign on a layout's sheet (whatever
/// the setting: it tells where work goes on, it is not a tool). Returns
/// `canvas` less the strip either takes along its right edge, for what else is
/// drawn in the top right corner.
pub fn show_in(
    ctx: &egui::Context,
    state: &mut AppState,
    canvas: egui::Rect,
    theme: &Theme,
) -> egui::Rect {
    let strip = canvas.with_max_x(canvas.right() - 2.0 * (RADIUS + MARGIN));
    let doc = &mut state.docs[state.active];
    if matches!(doc.view.space(), Space::Paper(_)) {
        show_paper(ctx, canvas, theme);
        return strip;
    }
    if !state.settings.show_nav_gizmo {
        return canvas;
    }
    let busy = state.command_running();
    let doc = &mut state.docs[state.active];
    if !turns(doc.session.document(), doc.view.space()) {
        show_locked(ctx, canvas, theme, doc.view.twist());
        return strip;
    }
    let home = home_twist(doc.session.document());
    let level = show(ctx, canvas, theme, &mut doc.view, home, busy);
    if level {
        state.start_level_view();
    }
    strip
}

/// The paper space sign where the gizmo stands: a disc holding a sheet with
/// its corner folded. It only tells; the pointer goes through to the sheet
/// except for its tooltip.
fn show_paper(ctx: &egui::Context, canvas: egui::Rect, theme: &Theme) {
    let centre = Gizmo::in_corner(canvas, MARGIN).centre;
    let disc = egui::Rect::from_center_size(centre, egui::Vec2::splat(2.0 * PAPER_RADIUS));
    egui::Area::new(Id::unique("paper_space_sign"))
        .order(egui::Order::Middle)
        .fixed_pos(disc.min)
        .constrain(false)
        .show(ctx, |ui| {
            let (_, response) = ui.allocate_exact_size(disc.size(), Sense::hover());
            response.on_hover_text(t!(
                "Paper space: double-click inside a viewport to work in it"
            ));
            let colors = &theme.colors;
            let painter = ui.painter();
            let outline = Stroke::new(1.0_f32, colors.border);
            painter.circle(
                centre,
                PAPER_RADIUS,
                colors.panel_raised.gamma_multiply(0.8),
                outline,
            );
            let line = Stroke::new(1.5_f32, colors.text);
            let (left, right) = (centre.x - 10.0, centre.x + 10.0);
            let (top, bottom) = (centre.y - 13.0, centre.y + 13.0);
            let fold = 7.0;
            let sheet = vec![
                Pos2::new(left, top),
                Pos2::new(right - fold, top),
                Pos2::new(right, top + fold),
                Pos2::new(right, bottom),
                Pos2::new(left, bottom),
            ];
            painter.add(Shape::convex_polygon(sheet, colors.panel_bg, line));
            painter.add(Shape::line(
                vec![
                    Pos2::new(right - fold, top),
                    Pos2::new(right - fold, top + fold),
                    Pos2::new(right, top + fold),
                ],
                line,
            ));
        });
}

/// The twist the home button asks for: the one that lays the X axis of the
/// coordinate system in force level, as PLAN's default (Current) does. Zero
/// for the world system.
fn home_twist(document: &Document) -> f64 {
    -document.ccs().angle
}

/// Whether the space being worked in can turn: not a layout's sheet, nor a
/// locked viewport.
pub fn turns(document: &Document, space: Space) -> bool {
    match space {
        Space::Model => true,
        Space::Paper(_) => false,
        Space::Viewport(layout, viewport) => document
            .viewport_on(layout, viewport)
            .is_some_and(|v| !v.locked),
    }
}

/// A dragged angle held to `step` degrees.
fn held_to(twist: f64, step: f64) -> f64 {
    let step = step.to_radians();
    (twist / step).round() * step
}

/// The shade of a sector or the home button.
fn fill(theme: &Theme, hovered: bool, current: bool) -> Color32 {
    let colors = &theme.colors;
    if hovered {
        colors.hover
    } else if current {
        colors.border_strong
    } else {
        colors.panel_raised.gamma_multiply(0.8)
    }
}

/// Paint the gizmo, and turn the view as the pointer asks. `canvas` is the
/// drawing's rectangle.
/// `home` is the twist the home button turns the view to (see `home_twist`).
/// The level button cannot start while a command runs (it asks for points).
/// Returns whether the level button was pressed.
pub fn show(
    ctx: &egui::Context,
    canvas: egui::Rect,
    theme: &Theme,
    view: &mut View,
    home: f64,
    busy: bool,
) -> bool {
    let mut level = false;
    let gizmo = Gizmo::in_corner(canvas, MARGIN);
    let id = Id::unique("nav_gizmo");
    let twist = view.twist();
    egui::Area::new(id)
        .order(egui::Order::Middle)
        .fixed_pos(gizmo.centre - egui::Vec2::splat(RADIUS))
        .constrain(false)
        .show(ctx, |ui| {
            let (_, response) = ui.allocate_exact_size(Gizmo::size(), Sense::click_and_drag());
            // Whether the arrow was pressed, kept from the press to the release.
            let mut grabbed: bool = ui.data(|d| d.get_temp(id)).unwrap_or(false);
            if response.drag_started() {
                let pressed = ui.input(|i| i.pointer.press_origin());
                grabbed = pressed.and_then(|p| gizmo.part_at(p, twist)) == Some(Part::Arrow);
                if grabbed {
                    view.begin_gizmo_drag();
                }
            }
            if grabbed && response.dragged() {
                if let Some(at) = ui.input(|i| i.pointer.latest_pos()) {
                    let mut turn = gizmo.twist_at(at);
                    if ui.input(|i| i.modifiers.shift) {
                        turn = held_to(turn, SHIFT_STEP);
                    }
                    view.gizmo_drag_to(turn);
                }
            }
            if response.drag_stopped() {
                grabbed = false;
                view.end_gizmo_drag();
            }
            ui.data_mut(|d| d.insert_temp(id, grabbed));
            if response.clicked() {
                let at = ui.input(|i| i.pointer.interact_pos());
                match at.and_then(|p| gizmo.part_at(p, twist)) {
                    Some(Part::Home) => view.request_plan(home),
                    Some(Part::Sector(k)) => view.request_twist(sector_twist(k)),
                    Some(Part::Level) => level = !busy,
                    _ => {}
                }
            }
            // What is under the pointer; the arrow while it is dragged.
            let hot = if grabbed {
                Some(Part::Arrow)
            } else {
                response.hover_pos().and_then(|p| gizmo.part_at(p, twist))
            };
            // A level button that cannot be used does not answer the pointer.
            let hot = hot.filter(|p| !(busy && *p == Part::Level));
            if response.hovered() && over_home(&response, &gizmo, ui) {
                response
                    .clone()
                    .on_hover_text(t!("Plan view of the current coordinate system"));
            }
            if response.hovered() && over_level(&response, &gizmo, ui) {
                let tip = if busy {
                    t!("Finish the running command to level the view")
                } else {
                    t!("Level the view on two points")
                };
                response.clone().on_hover_text(tip);
            }
            match hot {
                Some(Part::Arrow) if grabbed => {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing)
                }
                Some(Part::Arrow) => ui.ctx().set_cursor_icon(egui::CursorIcon::Grab),
                Some(_) => ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand),
                None => {}
            }
            paint(ui, theme, &gizmo, twist, hot, (busy, false));
        });
    level
}

/// The gizmo of a locked viewport: greyed, a padlock on its home button, and
/// only a tooltip under the pointer.
fn show_locked(ctx: &egui::Context, canvas: egui::Rect, theme: &Theme, twist: f64) {
    let gizmo = Gizmo::in_corner(canvas, MARGIN);
    egui::Area::new(Id::unique("nav_gizmo_locked"))
        .order(egui::Order::Middle)
        .fixed_pos(gizmo.centre - egui::Vec2::splat(RADIUS))
        .constrain(false)
        .show(ctx, |ui| {
            let (_, response) = ui.allocate_exact_size(Gizmo::size(), Sense::hover());
            response.on_hover_text(t!("Viewport locked: the view cannot turn"));
            paint(ui, theme, &gizmo, twist, None, (true, true));
        });
}

/// Whether the pointer is over the home button.
fn over_home(response: &egui::Response, gizmo: &Gizmo, ui: &egui::Ui) -> bool {
    let at = response
        .hover_pos()
        .or_else(|| ui.input(|i| i.pointer.latest_pos()));
    at.is_some_and(|p| (p - gizmo.centre).length() <= gizmo.home_radius())
}

/// Whether the pointer is over the level button.
fn over_level(response: &egui::Response, gizmo: &Gizmo, ui: &egui::Ui) -> bool {
    let at = response
        .hover_pos()
        .or_else(|| ui.input(|i| i.pointer.latest_pos()));
    at.is_some_and(|p| (p - gizmo.level_centre()).length() <= gizmo.level_radius())
}

/// Draw the sectors, the home button and the arrow. `busy` dims the level
/// button; `locked` greys the whole gizmo and puts a padlock on the home button.
fn paint(
    ui: &egui::Ui,
    theme: &Theme,
    gizmo: &Gizmo,
    twist: f64,
    hot: Option<Part>,
    (busy, locked): (bool, bool),
) {
    let mut painter = ui.painter().clone();
    if locked {
        painter.set_opacity(LOCKED_OPACITY);
    }
    let painter = &painter;
    let colors = &theme.colors;
    let (home_icon, home_colour) = if locked {
        (icons::LAYOUT_VPLOCK, colors.text_weak)
    } else {
        (icons::NAV_GIZMO_HOME, colors.text)
    };
    let outline = Stroke::new(1.0_f32, colors.border);
    let current = sector_of_twist(twist);
    for sector in 0..SECTORS {
        let color = fill(
            theme,
            hot == Some(Part::Sector(sector)),
            current == Some(sector),
        );
        let points = gizmo.sector_outline(sector, GAP);
        painter.add(strip(&points, color));
        painter.add(Shape::closed_line(points, outline));
    }
    let home = fill(theme, hot == Some(Part::Home), false);
    painter.circle(gizmo.centre, gizmo.home_radius(), home, outline);
    icon_set::paint(
        painter,
        gizmo.centre,
        egui::Align2::CENTER_CENTER,
        home_icon,
        HOME_ICON,
        home_colour,
    );
    let level = fill(theme, hot == Some(Part::Level), false);
    painter.circle(gizmo.level_centre(), gizmo.level_radius(), level, outline);
    icon_set::paint(
        painter,
        gizmo.level_centre(),
        egui::Align2::CENTER_CENTER,
        icons::NAV_GIZMO_LEVEL,
        LEVEL_ICON,
        if busy {
            colors.text_disabled
        } else {
            colors.text
        },
    );
    let arrow = if locked {
        colors.text_disabled
    } else if hot == Some(Part::Arrow) {
        colors.text
    } else {
        colors.text_weak
    };
    painter.add(Shape::convex_polygon(
        gizmo.arrow_corners(twist).to_vec(),
        arrow,
        Stroke::NONE,
    ));
}

/// A sector outline (the outer arc, then the inner one back) filled as a strip
/// of quads: a ring's sector is not convex, which a polygon fill needs.
fn strip(points: &[Pos2], color: Color32) -> Shape {
    let mut mesh = Mesh::default();
    let n = points.len() / 2;
    for p in points {
        mesh.colored_vertex(*p, color);
    }
    for i in 0..n.saturating_sub(1) {
        let (o0, o1) = (i as u32, i as u32 + 1);
        let (i0, i1) = ((2 * n - 1 - i) as u32, (2 * n - 2 - i) as u32);
        mesh.add_triangle(o0, o1, i1);
        mesh.add_triangle(o0, i1, i0);
    }
    Shape::mesh(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_turn_goes_to_the_nearest_step() {
        let held = held_to(20.0_f64.to_radians(), SHIFT_STEP);
        assert!((held - 15.0_f64.to_radians()).abs() < 1e-12);
    }

    #[test]
    fn home_lays_the_current_coordinate_system_level() {
        use loricad_core::{Ccs, CcsSpace, Point};
        let mut doc = Document::default();
        assert_eq!(home_twist(&doc), 0.0);
        let angle = 0.5;
        doc.set_ccs_of(
            CcsSpace::Model,
            Ccs {
                origin: Point::new(1.0, 2.0),
                angle,
            },
        );
        assert!((home_twist(&doc) + angle).abs() < 1e-12);
    }

    #[test]
    fn the_model_tab_turns() {
        assert!(turns(&Document::default(), Space::Model));
    }

    #[test]
    fn a_strip_covers_every_quad_of_the_sector() {
        let gizmo = Gizmo {
            centre: egui::pos2(50.0, 50.0),
        };
        let points = gizmo.sector_outline(0, GAP);
        let Shape::Mesh(mesh) = strip(&points, Color32::WHITE) else {
            panic!("a strip is a mesh");
        };
        assert_eq!(mesh.vertices.len(), points.len());
        assert_eq!(mesh.indices.len(), 6 * (points.len() / 2 - 1));
        assert!(mesh.is_valid());
    }
}
