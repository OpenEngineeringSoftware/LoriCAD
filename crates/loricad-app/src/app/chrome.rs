//! The fixed chrome around the dock: title bar, ribbon, document tabs and
//! status bar.

use std::path::Path;

use eframe::egui;
use loricad_core::units::format_length;
use loricad_ui::widgets;
use loricad_ui::{document_tabs, DocumentTabEvent};
use rust_i18n::t;

use super::command_source::Source;
use super::title_bar::{menu_button, quick_access};
use super::update_notice::update_notice;
use super::LoriCADApp;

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
        // The Block Editor, layouts, HATCH and hatches bring a tab of their own.
        use crate::ribbon_def::{array_tab_kind, tab_after_hatch, with_array_tab, with_hatch_tab};
        use crate::ribbon_def::{hatch_tab, ribbon_for, tab_after_change, RibbonContext};
        let context = RibbonContext::of(&self.state);
        let hatching = self.state.hatch_tab_wanted(hatch_tab(&self.ribbon));
        // An edit of the array swaps its items and selects the new ones a
        // moment later: the tab stays through it, not dropped for a frame.
        let array_kind = match self.state.command_running() {
            true => array_tab_kind(&self.ribbon),
            false => self.state.array_tab_kind(),
        };
        let shown = &self.ribbon;
        let plugin_buttons = self.plugin_ribbon_buttons();
        let overlay_changed = self.ribbon_overlay.take_changed();
        if overlay_changed
            || context != RibbonContext::shown(shown)
            || hatching != hatch_tab(shown)
            || array_kind != array_tab_kind(shown)
            || plugin_buttons != self.ribbon_plugins
        {
            let declared = ribbon_for(context);
            let declared = match array_kind {
                Some(kind) => with_array_tab(declared, kind),
                None => declared,
            };
            let declared = match hatching {
                Some(tab) => with_hatch_tab(declared, tab),
                None => declared,
            };
            let next = crate::plugins::ribbon::contribute(
                self.ribbon_overlay.apply(declared),
                &plugin_buttons,
                &self.state.automation.plugin_hub,
            )
            .fitted();
            self.ribbon_plugins = plugin_buttons;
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
        let custom = self.custom_title_bar();
        let caption = self.window_caption();
        let show_quick = self.state.settings.show_quick_access;
        self.ribbon_state.tabs_centered = self.state.settings.ribbon_tabs_centered;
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
                let out = if custom {
                    let head = super::title_bar::custom_header(
                        ui,
                        ctx,
                        &self.theme,
                        (&self.registry, &self.state),
                        &update_view,
                        &caption,
                        show_quick,
                    );
                    (badge, quick, go_home) = (head.badge, head.quick, head.go_home);
                    #[cfg(any(target_os = "windows", target_os = "linux"))]
                    {
                        close_window = head.close;
                    }
                    self.ribbon
                        .show(ui, &self.theme, &mut self.ribbon_state, &source)
                } else {
                    self.ribbon.show_with(
                        ui,
                        &self.theme,
                        &mut self.ribbon_state,
                        &source,
                        (
                            &mut |ui| {
                                badge = Some(menu_button(ui));
                                if show_quick {
                                    quick =
                                        quick_access(ui, &self.theme, &self.registry, &self.state);
                                    // Between the icons and the tabs that follow.
                                    ui.separator();
                                }
                            },
                            &mut |ui| go_home = update_notice(ui, &self.theme, &update_view),
                        ),
                    )
                };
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
        match edit {
            Some(crate::ribbon_slots::SlotEdit::Command(id)) => self.run(id),
            Some(edit) => self.state.apply_slot_edit(edit),
            None => {}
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
        let mut plugin_command = None;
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
                        if !self.state.home {
                            self.unit_status(ui);
                        }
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
                        plugin_command = self.plugin_status_items(ui);
                    });
                });
            });
        if let Some(command) = toggled {
            self.run(command);
        }
        if let Some(command) = plugin_command {
            self.run(&format!("{}{command}", crate::plugins::ribbon::PREFIX));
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
}

/// "1 object", "12 objects" in the status bar.
fn object_count_text(count: usize) -> String {
    if count == 1 {
        t!("1 object").into_owned()
    } else {
        t!("%{count} objects", count = count).into_owned()
    }
}
