//! The fixed chrome around the dock: title bar, ribbon, document tabs and
//! status bar.

use std::path::Path;

use eframe::egui;
use loricad_core::units::format_length;
use loricad_ui::widgets;
use loricad_ui::{document_tabs, DocumentTabEvent};
use rust_i18n::t;

use super::command_source::Source;
use super::update_notice::update_notice;
use super::{LoriCADApp, QUICK_ACCESS};
use crate::state::AppState;

const READOUT_WIDTH: f32 = 165.0;

/// The state of the drawing and the space edited, for a kept count.
type CountKey = ((u64, u64), Option<loricad_core::LayoutId>);

impl LoriCADApp {
    /// How many objects the space being edited holds, counted once for each
    /// state of the drawing: counting walks every object, which the status bar
    /// cannot afford in each frame of a big drawing.
    fn object_count(&self, ctx: &egui::Context) -> usize {
        let doc = &self.state.docs[self.state.active];
        let key = (
            doc.session.draw_token(),
            doc.session.document().active_layout(),
        );
        let id = egui::Id::unique("status_object_count");
        let kept: Option<(CountKey, usize)> = ctx.data(|d| d.get_temp(id));
        if let Some((_, count)) = kept.filter(|(k, _)| *k == key) {
            return count;
        }
        let count = doc.session.document().len_here();
        ctx.data_mut(|d| d.insert_temp(id, (key, count)));
        count
    }

    /// The tab strip, which also holds the app menu button and the quick
    /// access toolbar before the tabs and the title notice at its right end,
    /// then the ribbon under it.
    pub(super) fn ribbon(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        // The Block Editor, layouts and HATCH bring a tab of their own.
        use crate::ribbon_def::{has_hatch_tab, ribbon_for, tab_after_change, RibbonContext};
        use crate::ribbon_def::{tab_after_hatch, with_hatch_tab};
        let context = RibbonContext::of(&self.state);
        let hatching = self.state.hatching();
        let shown = &self.ribbon;
        let plugin_commands = crate::plugins::ribbon::commands(&self.state.automation.plugin_hub);
        let plugin_keys: Vec<_> = plugin_commands.iter().map(|c| (c.id, c.label)).collect();
        if context != RibbonContext::shown(shown)
            || hatching != has_hatch_tab(shown)
            || plugin_keys != self.ribbon_plugins
        {
            self.ribbon_plugins = plugin_keys;
            let next = crate::plugins::ribbon::with_tab(ribbon_for(context), &plugin_commands);
            let next = if hatching { with_hatch_tab(next) } else { next };
            let active = self.ribbon_state.active_tab;
            let otherwise = tab_after_change(active, &self.ribbon, &next, context);
            let before = &mut self.tab_before_hatch;
            self.ribbon_state.active_tab =
                tab_after_hatch(active, otherwise, &self.ribbon, &next, before);
            self.ribbon_state.open_panel = None;
            self.ribbon_state.open_collapsed = None;
            self.ribbon = next;
        }
        let mut clicked = None;
        let mut edit = None;
        let mut quick = None;
        let mut badge = None;
        let mut go_home = false;
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        let mut close_window = false;
        let update_view = self.updates.view(
            self.state.settings.update_checks,
            crate::updates::now_secs(),
        );
        egui::Panel::top("ribbon")
            .frame(egui::Frame::NONE)
            .show(root, |ui| {
                let source = Source {
                    registry: &self.registry,
                    state: &self.state,
                    dock: &self.dock,
                    detached: &self.detached,
                };
                ui.spacing_mut().item_spacing.y = 0.0;
                let (header, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 28.0),
                    egui::Sense::hover(),
                );
                ui.painter()
                    .rect_filled(header, 0.0, self.theme.colors.tab_strip());
                let content = header.shrink2(egui::vec2(8.0, 0.0));
                let mut left = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("header_left")
                        .max_rect(content)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                left.set_min_height(header.height());
                badge = Some(menu_button(&mut left));
                quick = quick_access(&mut left, &self.theme, &self.registry, &self.state);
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
                {
                    close_window = window_buttons(&mut right);
                }
                if matches!(
                    update_view,
                    crate::updates::View::Unasked | crate::updates::View::Available { .. }
                ) {
                    go_home = update_notice(&mut right, &self.theme, &update_view);
                }
                let gap_left = left.min_rect().right() + 6.0;
                let gap_right = right.min_rect().left() - 6.0;
                if gap_right > gap_left {
                    let gap = egui::Rect::from_x_y_ranges(gap_left..=gap_right, content.y_range());
                    let room = (header.center().x - gap_left).min(gap_right - header.center().x);
                    let title_rect = if room > 0.0 {
                        egui::Rect::from_center_size(
                            header.center(),
                            egui::vec2(2.0 * room, header.height()),
                        )
                    } else {
                        gap
                    };
                    ui.place(
                        title_rect,
                        egui::Label::new(self.window_caption())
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
                        } else if drag.drag_started_by(egui::PointerButton::Primary) {
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                    }
                }
                let out = self
                    .ribbon
                    .show(ui, &self.theme, &mut self.ribbon_state, &source);
                clicked = out.clicked;
                let slots = &out.slots;
                let inline = crate::ribbon_slots::show(ui, &self.theme, &self.state, slots, None);
                let (slots, layer) = (&out.flyout_slots, out.flyout_layer);
                let flown = crate::ribbon_slots::show(ui, &self.theme, &self.state, slots, layer);
                edit = flown.or(inline);
            });
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        if close_window {
            self.state.quit.exit_requested = true;
            ctx.request_repaint();
        }
        if let Some(edit) = edit {
            self.state.apply_slot_edit(edit);
        }
        if let Some(id) = clicked.or(quick) {
            self.run(id);
        }
        if let Some((rect, pressed)) = badge {
            if pressed {
                self.toggle_file_menu(ctx);
            }
            self.file_menu(ctx, rect);
        }
        if go_home {
            self.state.show_home();
        }
    }

    pub(super) fn document_tabs(&mut self, root: &mut egui::Ui) {
        let mut event = None;
        egui::Panel::top("document_tabs")
            .frame(
                egui::Frame::new()
                    .fill(self.theme.colors.tab_strip())
                    .inner_margin(egui::Margin {
                        left: 8,
                        right: 8,
                        top: 4,
                        bottom: 0,
                    }),
            )
            .show(root, |ui| {
                let titles: Vec<String> = self
                    .state
                    .docs
                    .iter()
                    .filter(|d| !d.placeholder)
                    .map(|d| d.tab_title())
                    .collect();
                let selected = (!self.state.home).then_some(self.state.active);
                event = document_tabs(ui, &self.theme, &titles, selected);
            });
        match event {
            Some(DocumentTabEvent::Home) => self.state.show_home(),
            Some(DocumentTabEvent::Select(i)) => self.state.show_document(i),
            Some(DocumentTabEvent::New) => self.run("file.new"),
            Some(DocumentTabEvent::Close(i)) => self.state.request_close(i),
            None => {}
        }
    }

    pub(super) fn status_bar(&mut self, root: &mut egui::Ui) {
        let mut toggled = None;
        egui::Panel::bottom("status_bar")
            .frame(
                egui::Frame::new()
                    .fill(self.theme.colors.window_bg)
                    .inner_margin(egui::Margin::symmetric(8, 3)),
            )
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    let opening = self.state.opens.opening.first();
                    self.status_message(ui, opening.map(|path| path.as_path()));
                    if let Some(path) = opening {
                        let stage = self
                            .state
                            .io
                            .open_progress
                            .get(path)
                            .and_then(|progress| progress.lock().ok().and_then(|stage| *stage));
                        self.open_status_progress(ui, stage);
                    }
                    if self.state.file_work_stalled()
                        && widgets::secondary_button(ui, &self.theme, &t!("Cancel")).clicked()
                    {
                        self.state.cancel_file_work();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.coordinate_readout(ui);
                        ui.separator();
                        toggled = self.mode_toggles(ui);
                        ui.separator();
                        if !self.state.home {
                            let count = self.object_count(ui.ctx());
                            ui.label(
                                egui::RichText::new(object_count_text(count))
                                    .color(self.theme.colors.text_weak),
                            );
                        }
                    });
                });
            });
        if let Some(command) = toggled {
            self.run(command);
        }
    }

    /// What the running command asks for, otherwise the last feedback.
    fn status_message(&self, ui: &mut egui::Ui, opening: Option<&Path>) {
        let command_status = self.state.command_status();
        let ready = t!("Ready");
        let said = crate::message_language::shown_message(&self.state);
        let opening_label = opening.map(|path| {
            t!(
                "Opening %{name}...",
                name = crate::files::display_name(path)
            )
        });
        let message = if let Some(label) = &opening_label {
            label.as_ref()
        } else if let Some(status) = &command_status {
            status.as_str()
        } else if self.state.message.is_empty() {
            ready.as_ref()
        } else {
            said.as_str()
        };
        // Leave room for the readout and toggles on the right; a long message
        // is cut short rather than running into them.
        let room = ui.available_width() - READOUT_WIDTH - 360.0;
        let room = if opening.is_some() {
            (room - 140.0).max(80.0)
        } else {
            room.max(120.0)
        };
        ui.scope(|ui| {
            ui.set_max_width(room);
            ui.add(
                egui::Label::new(egui::RichText::new(message).color(self.theme.colors.text_weak))
                    .truncate(),
            );
        });
    }

    fn open_status_progress(&self, ui: &mut egui::Ui, stage: Option<loricad_files::LoadProgress>) {
        use loricad_files::LoadProgress;
        let colors = &self.theme.colors;
        if let Some(LoadProgress::Reading { bytes, total }) =
            stage.filter(|stage| matches!(stage, LoadProgress::Reading { total, .. } if *total > 0))
        {
            let fraction = (bytes.min(total) as f32) / (total as f32);
            ui.add(
                egui::ProgressBar::new(fraction)
                    .desired_width(130.0)
                    .fill(colors.accent)
                    .show_percentage(),
            )
            .on_hover_text(t!("Reading drawing"));
            return;
        }
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(130.0, ui.spacing().interact_size.y),
            egui::Sense::hover(),
        );
        let track = rect.shrink2(egui::vec2(0.0, 4.0));
        let width = track.width() * 0.28;
        let phase = ui.input(|input| (input.time * 1.8).fract()) as f32;
        let left = track.left() + (track.width() - width) * phase;
        let fill = egui::Rect::from_min_size(
            egui::pos2(left, track.top()),
            egui::vec2(width, track.height()),
        );
        ui.painter().rect_filled(track, 3.0, colors.border);
        ui.painter().rect_filled(fill, 3.0, colors.accent);
        response.on_hover_text(t!("Loading drawing"));
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    }

    /// Fixed width so the toggles to its left do not jump as the readout
    /// changes length.
    fn coordinate_readout(&self, ui: &mut egui::Ui) {
        ui.allocate_ui_with_layout(
            egui::vec2(READOUT_WIDTH, ui.spacing().interact_size.y),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.set_min_width(READOUT_WIDTH);
                // In the coordinate system in force, as AutoCAD shows it.
                let text = match self.state.pointer.cursor {
                    Some(p) => {
                        let reading = self.state.reading();
                        let (units, p) = (reading.units, reading.ccs.from_world(p));
                        format!(
                            "X: {}   Y: {}",
                            format_length(&units, p.x),
                            format_length(&units, p.y)
                        )
                    }
                    None => "X: ----   Y: ----".to_owned(),
                };
                ui.label(egui::RichText::new(text).color(self.theme.colors.text_weak));
            },
        );
    }

    fn window_caption(&self) -> String {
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

/// "1 object", "12 objects" in the status bar.
/// The app's badge, which opens the file menu: where it is, and whether
/// it was pressed.
fn menu_button(ui: &mut egui::Ui) -> (egui::Rect, bool) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
    if response.hovered() {
        let hover = ui.visuals().widgets.hovered.weak_bg_fill;
        ui.painter().rect_filled(rect, 4.0, hover);
    }
    super::badge::paint(ui.painter(), rect.shrink(3.0), ui.visuals().dark_mode);
    ui.separator();
    (rect, response.clicked())
}

/// The quick access toolbar; the command of the icon clicked.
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

fn quick_access(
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

fn object_count_text(count: usize) -> String {
    if count == 1 {
        t!("1 object").into_owned()
    } else {
        t!("%{count} objects", count = count).into_owned()
    }
}
