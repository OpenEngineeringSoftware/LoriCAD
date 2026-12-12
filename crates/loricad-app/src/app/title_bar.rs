//! The window's title: the title bar of our own (a header with the menu
//! badge, quick access, the drawing's name and the window buttons) or the
//! system's, as the setting `system_title_bar` says.

use std::path::Path;

use eframe::egui;
use loricad_ui::widgets;
use rust_i18n::t;

use super::update_notice::update_notice;
use super::{LoriCADApp, QUICK_ACCESS};
use crate::state::AppState;

impl LoriCADApp {
    /// Whether the header of our own (with the window buttons) replaces the
    /// system title bar: Windows and Linux, unless the user chose the system's.
    pub(super) fn custom_title_bar(&self) -> bool {
        cfg!(any(target_os = "windows", target_os = "linux"))
            && !self.state.settings.system_title_bar
    }

    /// Switch the window between the system title bar and none, as the setting
    /// says (it starts without one).
    pub(super) fn apply_title_bar(&mut self, ctx: &egui::Context) {
        let decorated = !self.custom_title_bar();
        if decorated != self.window_decorated {
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(decorated));
            self.window_decorated = decorated;
        }
    }

    pub(super) fn window_caption(&self) -> String {
        let app = crate::profile::name();
        let version = crate::build_info::display();
        let drawing = if self.state.home {
            t!("Home").into_owned()
        } else {
            let doc = &self.state.docs[self.state.active];
            doc.source_path().and_then(Path::file_name).map_or_else(
                || doc.tab_title(),
                |name| {
                    let dirty = if doc.is_modified() { "*" } else { "" };
                    format!("{}{dirty}", name.to_string_lossy())
                },
            )
        };
        format!("{app} {version}  —  {drawing}")
    }

    pub(super) fn update_window_title(&mut self, ctx: &egui::Context) {
        let title = self.window_caption();
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }
}

/// What the header of our own asked for.
pub(super) struct Header {
    pub badge: Option<(egui::Rect, bool)>,
    pub quick: Option<&'static str>,
    pub go_home: bool,
    /// The close button was pressed.
    pub close: bool,
}

/// The header that replaces the system title bar: the badge and quick access
/// on the left, the update notice and window buttons on the right, the
/// drawing's name between them (which moves the window).
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux")),
    allow(unused_variables)
)]
pub(super) fn custom_header(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    theme: &loricad_ui::Theme,
    (registry, state): (&loricad_commands::Registry<AppState>, &AppState),
    update_view: &crate::updates::View,
    caption: &str,
    show_quick: bool,
) -> Header {
    let mut quick = None;
    let mut go_home = false;
    ui.spacing_mut().item_spacing.y = 0.0;
    let (header, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(header, 0.0, theme.colors.tab_strip());
    let content = header.shrink2(egui::vec2(8.0, 0.0));
    let mut left = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("header_left")
            .max_rect(content)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    left.set_min_height(header.height());
    let badge = Some(menu_button(&mut left));
    if show_quick {
        quick = quick_access(&mut left, theme, registry, state);
    }
    let mut right_area = content;
    right_area.min.x = (right_area.max.x - 265.0).max(left.min_rect().right());
    let mut right = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("header_right")
            .max_rect(right_area)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    right.set_min_height(header.height());
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    let close = window_buttons(&mut right);
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let close = false;
    if matches!(
        update_view,
        crate::updates::View::Unasked | crate::updates::View::Available { .. }
    ) {
        go_home = update_notice(&mut right, theme, update_view);
    }
    let gap_left = left.min_rect().right() + 6.0;
    let gap_right = right.min_rect().left() - 6.0;
    if gap_right > gap_left {
        let gap = egui::Rect::from_x_y_ranges(gap_left..=gap_right, content.y_range());
        let room = (header.center().x - gap_left).min(gap_right - header.center().x);
        let title_rect = if room > 0.0 {
            egui::Rect::from_center_size(header.center(), egui::vec2(2.0 * room, header.height()))
        } else {
            gap
        };
        ui.place(
            title_rect,
            egui::Label::new(caption.to_owned())
                .truncate()
                .halign(egui::Align::Center),
        );
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            let drag = ui.interact(
                gap,
                ui.scope_id().with("window_drag"),
                egui::Sense::click_and_drag(),
            );
            if drag.double_clicked() {
                let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
            } else {
                super::window_drag::carry(ctx, &drag);
            }
        }
    }
    Header {
        badge,
        quick,
        go_home,
        close,
    }
}

/// The app's badge, which opens the file menu: where it is, and whether
/// it was pressed.
pub(super) fn menu_button(ui: &mut egui::Ui) -> (egui::Rect, bool) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
    if response.hovered() {
        let hover = ui.visuals().widgets.hovered.weak_bg_fill;
        ui.painter().rect_filled(rect, 4.0, hover);
    }
    super::badge::paint(ui.painter(), rect.shrink(3.0), ui.visuals().dark_mode);
    ui.separator();
    (rect, response.clicked())
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn window_buttons(ui: &mut egui::Ui) -> bool {
    use egui::ViewportCommand;

    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    // Draw caption controls from a 24-unit grid so their outlines do not depend on font glyphs.
    let mut button = |paths: &[&[[f32; 2]]], tooltip: &str| {
        let response = ui
            .add_sized(
                [34.0, 23.0],
                egui::Button::new("").frame_when_inactive(false),
            )
            .on_hover_text(tooltip);
        let ink = ui.style().interact(&response).fg_stroke.color;
        let center = response.rect.center();
        for path in paths {
            let points = path
                .iter()
                .map(|[x, y]| center + egui::vec2((x - 12.0) * 0.625, (y - 12.0) * 0.625))
                .collect();
            ui.painter()
                .add(egui::Shape::line(points, egui::Stroke::new(1.0, ink)));
        }
        response.clicked()
    };
    let close = button(
        &[&[[5.0, 5.0], [19.0, 19.0]], &[[19.0, 5.0], [5.0, 19.0]]],
        &t!("Close"),
    );
    let toggle = if maximized {
        button(
            &[
                &[
                    [5.0, 8.0],
                    [16.0, 8.0],
                    [16.0, 19.0],
                    [5.0, 19.0],
                    [5.0, 8.0],
                ],
                &[[8.0, 5.0], [19.0, 5.0], [19.0, 16.0], [16.0, 16.0]],
            ],
            &t!("Restore"),
        )
    } else {
        button(
            &[&[
                [5.0, 5.0],
                [19.0, 5.0],
                [19.0, 19.0],
                [5.0, 19.0],
                [5.0, 5.0],
            ]],
            &t!("Maximize"),
        )
    };
    let minimize = button(&[&[[5.0, 12.0], [19.0, 12.0]]], &t!("Minimize"));
    if toggle {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }
    if minimize {
        ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
    }
    close
}

/// The quick access toolbar; the command of the icon clicked.
pub(super) fn quick_access(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    registry: &loricad_commands::Registry<AppState>,
    state: &AppState,
) -> Option<&'static str> {
    let mut clicked = None;
    for (icon, id) in QUICK_ACCESS {
        let enabled = registry.is_enabled(id, state);
        let tip = match registry.get(id) {
            Some(c) => match c.shortcut {
                Some(s) => format!("{} ({s})", c.label),
                None => c.label.to_owned(),
            },
            None => (*id).to_owned(),
        };
        let response = ui
            .add_enabled_ui(enabled, |ui| widgets::icon_button(ui, theme, *icon, &tip))
            .inner;
        if response.clicked() {
            clicked = Some(*id);
        }
    }
    clicked
}
