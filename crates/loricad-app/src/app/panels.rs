//! The dock area and the panels inside it: drawing view and properties.

use eframe::egui;
use loricad_canvas::{CanvasStyle, Click, GridSettings, RegionSelect};
use loricad_commands::Registry;
use loricad_ui::Theme;

use super::command_line_strip::StripRows;
use super::detached_windows;
use super::LoriCADApp;
use crate::canvas_style;
use crate::dock::{self, PanelTab};
use crate::state::AppState;

mod layout_bar;
mod sidebar;
mod xref_panel;

impl LoriCADApp {
    /// The dock area: the drawing view and the side panels as tabs.
    pub(super) fn panels(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        if self.state.home {
            dock::set_sidebar_rect(ctx, egui::Rect::NOTHING);
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(self.theme.colors.window_bg))
                .show(root, |ui| self.home_page(ui));
            return;
        }
        self.panel_sidebar(root);
        // As a strip the command line keeps two lines of history above its
        // input row, and collapses to that row alone.
        let strip = dock::command_line_strip(&self.dock);
        let rows = StripRows::measure(ctx, &self.theme, strip);
        let (least, collapsed) = match strip {
            Some(_) => (rows.height(2), rows.height(0)),
            None => (dock::COMMAND_LINE_MIN_HEIGHT, dock::COLLAPSED_HEIGHT),
        };
        let collapsing = self.state.cmdline.saved_split.is_some();
        let in_windows = crate::session::pops_out(self.state.settings.popout_windows);
        let (space, settings) = (self.state.space(), &self.state.settings);
        let mut viewer = PanelViewer {
            theme: &self.theme,
            style: canvas_style::canvas_style(&self.theme.colors, space, settings),
            grid: GridSettings {
                visible: self.state.settings.show_grid,
                spacing: self.state.settings.grid_spacing,
            },
            snap_modes: self.state.settings.snap,
            registry: &self.registry,
            run: None,
            automation: &mut self.automation,
            state: &mut self.state,
            cursor: None,
            click: None,
            double_click: None,
            region: None,
            prompted: None,
            picked: None,
            path: None,
            pick_shift: false,
            grips: Vec::new(),
            schema_handle: None,
            viewport_grip: None,
            prompt_enter: false,
            snap_menu: None,
            context_menu: None,
            refused: false,
            placed_snap: None,
            dynamic_suppressed: self.dynamic_suppressed,
            command_line_strip: strip.map(|side| (side, rows)),
            drawing_alone: dock::drawing_alone(&self.dock),
            left_panels: dock::edge_tabs(&self.dock, dock::DockEdge::Left)
                .map(|(_, panel)| panel)
                .collect(),
        };
        let held = match collapsing || dock::command_line_collapsed(&self.dock, collapsed) {
            true => collapsed,
            false => least,
        };
        let style = dock::style(&self.theme, &ctx.global_style(), held);
        let shares = dock::split_shares(&self.dock);
        // Before the dock is shown, where a panel may be closed by its tab.
        self.places.note(&self.dock, Some(ctx));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(self.theme.colors.window_bg))
            .show(root, |ui| {
                dock::show_area(ui, &mut self.dock, style, &self.theme, &mut viewer);
            });
        let (fill, on) = (self.theme.colors.window_bg, in_windows);
        let (dock, places) = (&mut self.dock, &mut self.places);
        detached_windows::run(
            ctx,
            fill,
            on,
            (dock, places),
            &mut self.detached,
            &mut viewer,
        );
        let PanelViewer {
            cursor,
            click,
            double_click,
            region,
            prompted,
            picked,
            path,
            pick_shift,
            grips,
            schema_handle,
            viewport_grip,
            prompt_enter,
            snap_menu,
            context_menu,
            refused,
            placed_snap,
            run,
            ..
        } = viewer;
        dock::keep_minimum_sizes(&mut self.dock, &shares, least);
        dock::tuck_command_line(&mut self.dock);
        if let Some(collapse) = self.state.cmdline.resize.take() {
            let mut saved = self.state.cmdline.saved_split;
            dock::resize_command_line(&mut self.dock, collapse, &mut saved, collapsed);
            self.state.cmdline.saved_split = saved;
        }
        if let Some(at) = prompted.filter(|_| !self.state.defer_one_shot(placed_snap)) {
            let has_draft = {
                let input = &self.state.docs[self.state.active].dynamic_input;
                !input.draft.is_empty()
                    || !input.locks.is_empty()
                    || input.locked_coordinate.is_some()
            };
            if has_draft
                && self
                    .state
                    .waiting()
                    .is_some_and(|ask| ask.wants != loricad_commands::Wants::Object)
            {
                self.state.docs[self.state.active].dynamic_input.cursor = Some(at);
                self.state.commit_dynamic_input();
            } else {
                // One answer per click: once a point is taken, the next
                // prompt may want an object, and must not get this click too.
                let wants_object =
                    self.state.waiting().map(|a| a.wants) == Some(loricad_commands::Wants::Object);
                if wants_object {
                    self.state.answer_object(at, picked, pick_shift);
                } else {
                    self.state.answer_point(at);
                }
                self.state.answer_field_pick(picked);
            }
        }
        if let Some(points) = path {
            self.state.answer_path(points, pick_shift);
        }
        if refused {
            self.state.refuse_one_shot();
        }
        if let Some(at) = snap_menu {
            self.state.pointer.snap_menu = Some((at.x, at.y));
        }
        // While a command runs, a right-click on the drawing is Enter at every
        // prompt, "Select objects" included, as in AutoCAD; otherwise a menu.
        let running = self.state.command_running();
        if let Some(at) = context_menu.filter(|_| !running) {
            self.state.pointer.context_menu = Some((at.x, at.y));
        }
        if prompt_enter || (running && context_menu.is_some()) {
            let input = &self.state.docs[self.state.active].dynamic_input;
            if !input.draft.is_empty()
                || !input.locks.is_empty()
                || input.locked_coordinate.is_some()
            {
                self.state.commit_dynamic_input();
            } else {
                self.state.answer_enter();
            }
        }
        if !grips.is_empty() {
            self.state.start_grip_edit(grips);
        }
        if let Some((item, handle)) = schema_handle {
            self.state.start_schema_move(item, handle);
        }
        if let Some(grip) = viewport_grip {
            self.state.start_viewport_grip(grip);
        }
        if let Some(found) = region {
            self.state.apply_region(found);
        }
        if let Some(id) = run {
            self.run(id);
        }
        if let Some(click) = click {
            self.state.click_schema(click.item);
            self.state.click_select(click.entity, click.remove);
        }
        if let Some(id) = double_click {
            self.edit_double_clicked(id);
        }
        if cursor != self.state.pointer.cursor {
            // The status bar is drawn before the canvas, so show the new
            // position on the next frame.
            ctx.request_repaint();
        }
        self.state.pointer.cursor = cursor;
    }
}

/// Draws each dock tab and collects what the drawing view reports.
pub(super) struct PanelViewer<'a> {
    pub(super) theme: &'a Theme,
    pub(super) state: &'a mut AppState,
    pub(super) style: CanvasStyle,
    pub(super) grid: GridSettings,
    pub(super) snap_modes: loricad_canvas::SnapModes,
    pub(super) cursor: Option<loricad_core::Point>,
    pub(super) click: Option<Click>,
    pub(super) double_click: Option<loricad_core::EntityId>,
    pub(super) region: Option<RegionSelect>,
    pub(super) prompted: Option<loricad_core::Point>,
    pub(super) picked: Option<loricad_core::EntityId>,
    pub(super) path: Option<Vec<loricad_core::Point>>,
    pub(super) pick_shift: bool,
    pub(super) grips: Vec<loricad_canvas::GripHit>,
    pub(super) schema_handle: Option<loricad_canvas::SchemaHandle>,
    pub(super) viewport_grip: Option<loricad_canvas::ViewportGrip>,
    pub(super) prompt_enter: bool,
    pub(super) snap_menu: Option<egui::Pos2>,
    pub(super) context_menu: Option<egui::Pos2>,
    pub(super) refused: bool,
    pub(super) placed_snap: Option<loricad_canvas::SnapPoint>,
    pub(super) dynamic_suppressed: bool,
    /// The command line is drawn without its tab bar, behind a grip.
    pub(super) command_line_strip: Option<(dock::Strip, StripRows)>,
    /// The drawing view is drawn over its tab bar (see `drawing_tab`).
    pub(super) drawing_alone: bool,
    left_panels: Vec<PanelTab>,
    pub(super) registry: &'a Registry<AppState>,
    pub(super) run: Option<&'static str>,
    pub(super) automation: &'a mut super::automation_update::Automation,
}

impl egui_dock::TabViewer for PanelViewer<'_> {
    type Tab = PanelTab;

    fn id(&mut self, tab: &mut PanelTab) -> egui::Id {
        egui::Id::unique(*tab)
    }

    fn title(&mut self, tab: &mut PanelTab) -> egui::WidgetText {
        if let PanelTab::Plugin(plugin) = tab {
            return self.plugin_tab_title(*plugin).into();
        }
        loricad_ui::i18n::tr(tab.title()).into()
    }

    fn closeable(&mut self, tab: &mut PanelTab) -> bool {
        tab.closeable()
    }

    fn allowed_in_windows(&self, tab: &mut PanelTab) -> bool {
        tab.closeable()
    }

    fn scroll_bars(&self, tab: &PanelTab) -> [bool; 2] {
        [
            false,
            matches!(
                tab,
                PanelTab::Properties | PanelTab::PluginPanels | PanelTab::Plugin(_)
            ),
        ]
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut PanelTab) {
        if ui.ctx().viewport_id() == egui::ViewportId::ROOT && self.left_panels.contains(tab) {
            let title = self.title(tab);
            let (bar, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), dock::TAB_BAR_HEIGHT),
                egui::Sense::hover(),
            );
            ui.painter()
                .rect_filled(bar, 0.0, self.theme.colors.panel_raised);
            let (handle, close) = bar.split_left_right_at_x(bar.right() - 26.0);
            let drag = ui.interact(
                handle,
                dock::sidebar_drag_id(*tab),
                egui::Sense::click_and_drag(),
            );
            drag.on_hover_cursor(egui::CursorIcon::Grab);
            ui.painter()
                .with_clip_rect(ui.clip_rect().intersect(handle))
                .text(
                    handle.left_center() + egui::vec2(7.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    title.text(),
                    egui::FontId::proportional(self.theme.font_size_body),
                    self.theme.colors.text,
                );
            if ui
                .place(close, egui::Button::new("×").frame_when_inactive(false))
                .on_hover_text(rust_i18n::t!("Close"))
                .clicked()
            {
                self.state.layout_request = Some(dock::LayoutRequest::Toggle(*tab));
                ui.ctx().request_repaint();
            }
        }
        match tab {
            PanelTab::Canvas => self.drawing(ui),
            PanelTab::Properties => self.properties(ui),
            PanelTab::Layers => self.layers(ui),
            PanelTab::Blocks => self.blocks(ui),
            PanelTab::Xrefs => self.xrefs(ui),
            PanelTab::CommandLine => self.command_line(ui),
            PanelTab::Assistant => self.assistant(ui),
            PanelTab::PluginPanels => self.plugin_panels(ui),
            PanelTab::Plugin(plugin) => self.plugin_tab(ui, *plugin),
        }
    }
}

impl PanelViewer<'_> {
    pub(super) fn canvas(&mut self, ui: &mut egui::Ui) {
        self.prepare_dynamic_canvas(ui.ctx());
        self.state.docs[self.state.active].keep_space_valid();
        // A command line docked under the drawing shows them below itself.
        if !matches!(self.command_line_strip, Some((dock::Strip::Below, _))) {
            self.layout_tabs(ui);
        }
        // After the layout tabs, which may have changed the space this frame.
        let (space, settings) = (self.state.space(), &self.state.settings);
        self.style = canvas_style::canvas_style(&self.theme.colors, space, settings);
        let crosshair = self.state.settings.crosshair();
        let editing = self.state.mtext_editing() && self.state.run_doc == self.state.active;
        let sizes = self.state.settings.pointer_sizes();
        let zoom_speed = self.state.settings.zoom_speed;
        let perf = self.state.settings.performance.clone();
        // `TK` holds each point to an axis from the one before.
        let ortho = match self.state.pointer.once.tracking_chain() {
            true => loricad_canvas::Ortho {
                enabled: true,
                strict: true,
            },
            false => self.state.settings.ortho,
        };
        // The raster pictures, read off this thread (see `raster_cache.rs`).
        let state = &mut *self.state;
        state.feed_rasters(ui.ctx());
        let doc = &mut self.state.docs[self.state.active];
        doc.view.set_wheel_through_exclusions(editing);
        doc.view
            .set_hidden_entity(doc.mtext_editor.as_ref().and_then(|e| e.replaces));
        doc.view
            .set_hidden_cell(doc.mtext_editor.as_ref().and_then(|e| e.cell));
        let picking = doc.mtext_editor.as_ref().is_some_and(|e| e.field_pick);
        if editing && !picking {
            // The editor owns the pointer over the drawing, except while the
            // user picks an object for a field.
            doc.view
                .set_input_exclusions(vec![ui.available_rect_before_wrap()]);
        }
        doc.view.set_pointer_sizes(sizes);
        let settings = &self.state.settings;
        doc.view
            .set_selection_options(self.state.settings.selection);
        doc.view
            .set_show_group_frames(settings.select_groups && settings.show_group_frames);
        // The kept picture of the plain entities (see `layer_cache`).
        doc.view.set_document_token(Some(doc.session.draw_token()));
        // Shared so a picture is made off this thread; weak, so edits copy nothing.
        let shared = doc.session.shared_document();
        doc.view
            .set_shared_document(std::sync::Arc::downgrade(&shared));
        doc.view.set_cache_config(perf.cache_config());
        doc.view.set_crosshair(crosshair);
        doc.view.set_zoom_speed(zoom_speed);
        doc.view
            .set_show_lineweights(self.state.settings.show_lineweights);
        doc.view.set_ortho(ortho);
        doc.view.set_tracking(self.state.settings.tracking.clone());
        doc.view
            .set_temp_tracking_points(self.state.pointer.once.temps().to_vec());
        doc.view
            .set_snap_override(self.state.pointer.once.over().cloned());
        let started = crate::frame_readout::Readout::start(perf.show_frame_time);
        let output = doc.view.show(
            ui,
            &self.style,
            &self.grid,
            doc.session.document(),
            &doc.selection,
            &self.snap_modes,
        );
        let drawn = doc.view.take_used_images();
        self.state.rasters.mark_used(doc.uid, drawn);
        let mut finished = None;
        if let (true, Some(canvas)) = (editing, output.rect) {
            if let Some(editor) = doc.mtext_editor.as_mut() {
                finished = crate::mtext_editor::show(
                    ui,
                    canvas,
                    &doc.view.camera,
                    &self.style,
                    self.theme,
                    editor,
                    doc.session.document().text_styles(),
                );
            }
        }
        self.state.frame_readout.finish(started);
        let canvas = output
            .rect
            .map(|c| crate::nav_gizmo::show_in(ui.ctx(), self.state, c, self.theme));
        if let (true, Some(canvas)) = (perf.show_frame_time, canvas) {
            let doc = &self.state.docs[self.state.active];
            let objects = doc.session.document().objects().len();
            let stats = doc.view.cache_stats();
            self.state
                .frame_readout
                .draw(ui, canvas, self.theme, stats, objects);
        }
        let doc = &mut self.state.docs[self.state.active];
        doc.dynamic_input.canvas = output.rect;
        doc.dynamic_input.cursor = output.preview_cursor.or(doc.dynamic_input.cursor);
        self.cursor = output.cursor;
        self.state.pointer.snap_now = output.snapped;
        self.click = output.click;
        self.double_click = output.double_click;
        self.region = output.select;
        self.prompted = output.prompted;
        self.picked = output.picked;
        self.path = output.path;
        self.pick_shift = output.pick_shift;
        self.grips = output.grips;
        self.schema_handle = output.schema_handle;
        self.viewport_grip = output.viewport_grip;
        self.prompt_enter = output.prompt_enter;
        self.snap_menu = output.snap_menu;
        self.context_menu = output.context_menu;
        self.refused = output.refused;
        self.placed_snap = output.placed_snap;
        let (viewport_edit, enter, leave) = (
            output.viewport_edit,
            output.enter_viewport,
            output.leave_viewport,
        );
        if let Some(outcome) = finished {
            self.state.finish_mtext_editor(outcome);
        }
        self.dynamic_overlay(ui);
        if let Some(viewport) = viewport_edit {
            self.state.apply_viewport_edit(viewport);
        }
        if let Some(id) = enter {
            self.state.enter_viewport(id);
        }
        if leave {
            self.state.leave_viewport();
        }
    }

    fn layers(&mut self, ui: &mut egui::Ui) {
        let doc = &self.state.docs[self.state.active];
        let (document, token) = (doc.session.document(), doc.session.draw_token());
        let target = self.state.freeze_target();
        if let Some(edit) = crate::layers_ui::show(ui, self.theme, document, token, target) {
            crate::layer_naming::apply(self.state, ui.ctx(), edit);
        }
    }

    fn properties(&mut self, ui: &mut egui::Ui) {
        if let Some(edit) = crate::properties_ui::show(ui, self.theme, self.state) {
            self.state.apply_property_edit(edit);
        }
        self.block_pick(ui.ctx());
    }
}
