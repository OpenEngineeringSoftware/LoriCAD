//! The mode buttons at the right of the status bar, drawn as icons in
//! AutoCAD's order, with the object snap menu behind a right-click, and the
//! drafting settings behind a right-click on the other drafting aids and
//! behind the gear at the far right.

use eframe::egui;
use loricad_ui::i18n::tr;
use loricad_ui::icon_set::{self, Icon};
use loricad_ui::icons;
use loricad_ui::key;
use rust_i18n::t;

use super::LoriCADApp;

const ICON_SIZE: f32 = 17.0;
const ROW_HEIGHT: f32 = 22.0;

/// What a right-click on a toggle opens.
#[derive(Clone, Copy, PartialEq)]
enum Menu {
    None,
    /// The drafting settings.
    Settings,
    ObjectSnap,
}

/// Status bar buttons, left to right: icon, command id, tooltip, menu.
const MODE_TOGGLES: &[(char, &str, &str, Menu)] = &[
    (
        icons::STATUS_GRID_DISPLAY,
        "view.grid",
        key!("Grid display (F7)"),
        Menu::Settings,
    ),
    (
        icons::STATUS_GRID_SNAP,
        "view.snap_grid",
        key!("Snap to grid"),
        Menu::Settings,
    ),
    (
        icons::STATUS_LINEWEIGHT,
        "view.lineweights",
        key!("Show lineweights"),
        Menu::None,
    ),
    (
        icons::STATUS_SCALE_ZONES,
        "view.scale_zones",
        key!("Scale zones: what the layouts' viewports show, in the Model tab"),
        Menu::None,
    ),
    (
        icons::STATUS_ORTHO,
        "view.ortho",
        key!("Ortho mode (F8)"),
        Menu::Settings,
    ),
    (
        icons::STATUS_POLAR,
        "view.polar",
        key!("Polar tracking (F10)"),
        Menu::Settings,
    ),
    (
        icons::STATUS_OSNAP,
        "view.snap",
        key!("Object snap (F3); right-click for the modes"),
        Menu::ObjectSnap,
    ),
    (
        icons::STATUS_OTRACK,
        "view.otrack",
        key!("Object snap tracking (F11)"),
        Menu::Settings,
    ),
    (
        icons::STATUS_DYNAMIC_INPUT,
        "view.dynamic_input",
        key!("Dynamic Input (F12)"),
        Menu::Settings,
    ),
];

/// The running object snaps in the object snap menu, in AutoCAD's order.
const SNAP_MENU: &[(char, &str, &str)] = &[
    (icons::OSNAP_END, key!("Endpoint"), "view.snap_endpoint"),
    (icons::OSNAP_MID, key!("Midpoint"), "view.snap_midpoint"),
    (icons::OSNAP_CENTRE, key!("Center"), "view.snap_center"),
    (
        icons::OSNAP_GEO_CENTRE,
        key!("Geometric Center"),
        "view.snap_geometric_center",
    ),
    (icons::OSNAP_NODE, key!("Node"), "view.snap_node"),
    (
        icons::OSNAP_QUADRANT,
        key!("Quadrant"),
        "view.snap_quadrant",
    ),
    (
        icons::OSNAP_INTERSECTION,
        key!("Intersection"),
        "view.snap_intersection",
    ),
    (
        icons::OSNAP_EXTENSION,
        key!("Extension"),
        "view.snap_extension",
    ),
    (
        icons::OSNAP_INSERTION,
        key!("Insertion"),
        "view.snap_insertion",
    ),
    (
        icons::OSNAP_PERPENDICULAR,
        key!("Perpendicular"),
        "view.snap_perpendicular",
    ),
    (icons::OSNAP_TANGENT, key!("Tangent"), "view.snap_tangent"),
    (icons::OSNAP_NEAREST, key!("Nearest"), "view.snap_nearest"),
    (
        icons::OSNAP_APPARENT_INTERSECTION,
        key!("Apparent Intersection"),
        "view.snap_apparent_intersection",
    ),
    (
        icons::OSNAP_PARALLEL,
        key!("Parallel"),
        "view.snap_parallel",
    ),
];

/// One menu row: a tick when on, the snap's icon and its name. Returns
/// whether it was clicked.
fn snap_row(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    icon: char,
    label: &str,
    checked: bool,
) -> bool {
    let c = &theme.colors;
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), ROW_HEIGHT),
        egui::Sense::click(),
    );
    if response.hovered() {
        ui.painter().rect_filled(rect, 2.0, c.hover);
    }
    if checked {
        let m = rect.left_center() + egui::vec2(10.0, 0.0);
        let stroke = egui::Stroke::new(1.6_f32, c.text);
        ui.painter().line_segment(
            [m + egui::vec2(-3.5, 0.5), m + egui::vec2(-1.0, 3.5)],
            stroke,
        );
        ui.painter().line_segment(
            [m + egui::vec2(-1.0, 3.5), m + egui::vec2(4.0, -3.5)],
            stroke,
        );
    }
    icon_set::paint(
        ui.painter(),
        rect.left_center() + egui::vec2(24.0, 0.0),
        egui::Align2::LEFT_CENTER,
        icon,
        16.0,
        c.text,
    );
    ui.painter().text(
        rect.left_center() + egui::vec2(48.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(theme.font_size_body),
        c.text,
    );
    response.clicked()
}

impl LoriCADApp {
    /// Mode buttons, lit when on (like AutoCAD's status bar); dimmed while
    /// the command is disabled. Returns the command clicked. The layout adds
    /// right to left, so the table is walked in reverse.
    pub(super) fn mode_toggles(&mut self, ui: &mut egui::Ui) -> Option<&'static str> {
        let mut clicked = None;
        ui.spacing_mut().item_spacing.x = 2.0;
        self.settings_button(ui);
        for &(icon, command, tip, menu) in MODE_TOGGLES.iter().rev() {
            let colors = &self.theme.colors;
            let on = self.registry.is_checked(command, &self.state);
            let color = if !self.registry.is_enabled(command, &self.state) {
                colors.text_disabled
            } else if on {
                colors.text
            } else {
                colors.text_weak
            };
            // Lit in neutral grey, not the theme's accent, which is green.
            let lit = ui.painter().add(egui::Shape::Noop);
            let tip = if menu == Menu::Settings {
                format!("{}\n{}", tr(tip), t!("Right-click: drafting settings"))
            } else {
                tr(tip).to_string()
            };
            let response = ui
                .add(
                    Icon::new(icon, ICON_SIZE)
                        .clickable()
                        .color(color)
                        .padding(4.0),
                )
                .on_hover_text(tip)
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if on || response.hovered() {
                let fill = if on { colors.pressed } else { colors.hover };
                ui.painter().set(
                    lit,
                    egui::epaint::RectShape::filled(response.rect, 3.0, fill),
                );
            }
            if response.clicked() {
                clicked = Some(command);
            }
            match menu {
                Menu::ObjectSnap => self.snap_mode_menu(ui, &response, &mut clicked),
                Menu::Settings if response.secondary_clicked() => self.open_drafting_settings(),
                _ => {}
            }
        }
        clicked
    }

    /// The object snap modes, opened by a right-click on the button and
    /// shown above it, as the status bar is at the bottom of the window.
    fn snap_mode_menu(
        &mut self,
        ui: &egui::Ui,
        anchor: &egui::Response,
        clicked: &mut Option<&'static str>,
    ) {
        let id = egui::Id::unique("snap_mode_menu");
        let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        if anchor.secondary_clicked() {
            open = !open;
        }
        if open {
            let mut done = false;
            let area = egui::Area::new(id.with("area"))
                .order(egui::Order::Foreground)
                .pivot(egui::Align2::RIGHT_BOTTOM)
                .fixed_pos(anchor.rect.right_top() - egui::vec2(0.0, 4.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(self.theme.colors.panel_raised)
                        .inner_margin(egui::Margin::same(2))
                        .show(ui, |ui| {
                            ui.set_width(220.0);
                            ui.spacing_mut().item_spacing.y = 0.0;
                            for &(icon, label, mode) in SNAP_MENU {
                                let on = self.registry.is_checked(mode, &self.state);
                                if snap_row(ui, &self.theme, icon, &tr(label), on) {
                                    *clicked = Some(mode);
                                    done = true;
                                }
                            }
                            ui.separator();
                            if ui.button(t!("Object Snap Settings...")).clicked() {
                                self.open_drafting_settings();
                                done = true;
                            }
                        });
                });
            let outside = ui.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer.interact_pos().is_some_and(|p| {
                        !area.response.rect.contains(p) && !anchor.rect.contains(p)
                    })
            });
            if done || outside || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                open = false;
            }
        }
        ui.data_mut(|d| d.insert_temp(id, open));
    }

    /// The gear at the far right: opens the drafting settings.
    fn settings_button(&mut self, ui: &mut egui::Ui) {
        let colors = &self.theme.colors;
        let (color, hover) = (colors.text_weak, colors.hover);
        let lit = ui.painter().add(egui::Shape::Noop);
        let response = ui
            .add(
                Icon::new(icons::STATUS_SETTINGS, ICON_SIZE)
                    .clickable()
                    .color(color)
                    .padding(4.0),
            )
            .on_hover_text(t!("Drafting settings"))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.hovered() {
            ui.painter().set(
                lit,
                egui::epaint::RectShape::filled(response.rect, 3.0, hover),
            );
        }
        if response.clicked() {
            self.open_drafting_settings();
        }
    }

    /// The Settings dialog, on its Drafting tab.
    fn open_drafting_settings(&mut self) {
        self.settings_tab = crate::settings_ui::DRAFTING_TAB;
        self.state.command_dialogs.settings_open = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;

    #[test]
    fn each_mode_button_switches_its_mode_on_and_off() {
        let registry = crate::commands::build_registry();
        let mut state = AppState::new();
        for &(_, command, tip, _) in MODE_TOGGLES {
            let before = registry.is_checked(command, &state);
            registry.execute(command, &mut state).unwrap();
            assert_ne!(registry.is_checked(command, &state), before, "{tip}");
            registry.execute(command, &mut state).unwrap();
            assert_eq!(registry.is_checked(command, &state), before, "{tip}");
        }
    }

    #[test]
    fn dynamic_input_has_its_own_button() {
        assert!(MODE_TOGGLES.iter().any(
            |&(_, command, _, menu)| command == "view.dynamic_input" && menu == Menu::Settings
        ));
    }
}
