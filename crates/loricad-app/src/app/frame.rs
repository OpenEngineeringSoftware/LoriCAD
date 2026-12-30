//! Frame updates and profile persistence.

use eframe::egui;

use super::LoriCADApp;
use crate::dock;

impl eframe::App for LoriCADApp {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        self.capture_dynamic_keys(ctx, input);
    }

    fn ui(&mut self, root: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = &root.ctx().clone();
        let in_windows = crate::session::pops_out(self.state.settings.popout_windows);
        self.state.command_dialogs.file_ask.set_waits(in_windows);
        self.apply_layout_request(ctx);
        if !self.io_waker_set {
            // A finished file job wakes the window to collect it.
            let ctx = ctx.clone();
            self.state.io.set_waker(move || ctx.request_repaint());
            self.io_waker_set = true;
        }
        self.poll_io();
        self.watch_graphics(frame);
        self.state.report_picker_problem();
        self.tick_updates(ctx);
        self.state.pump_command();
        self.state.report_clipboard();
        self.state.feed_hatch_steps();
        self.update_automation(ctx);
        self.update_plugins(ctx);
        self.state.poll_reviews();
        self.state.sync_mtext_editor();
        self.state.sync_xref_load();
        self.state.sync_xref_open();
        self.handle_files_and_exit(ctx);
        self.file_menu_shortcut(ctx);
        self.route_typing_to_command_line(ctx);
        self.handle_shortcuts(ctx);
        self.ribbon(root);
        self.document_tabs(root);
        self.status_bar(root);
        self.panels(root);
        self.snap_menu(ctx);
        self.array_grip_menu(ctx);
        self.context_menu(ctx);
        self.tool_windows(ctx);
        if self.alias_editor_window(ctx) {
            if let Some(storage) = frame.storage_mut() {
                self.state.settings.save(storage);
                storage.flush();
            }
        }
        self.ribbon_editor_window(ctx);
        self.confirm_dialog(ctx);
        if self.state.quit.confirm.is_none() {
            if self.state.read_only_open().is_some() {
                self.read_only_open_dialog(ctx);
            } else {
                self.large_open_dialog(ctx);
            }
        }
        self.export_over_dialog(ctx);
        self.missing_xrefs_dialog(ctx);
        self.block_close_dialog(ctx);
        self.block_save_as_dialog(ctx);
        self.consent_dialog(ctx);
        self.state.run_file_ask(ctx);
        self.install_picked_plugin(ctx);
        self.autosave_when_due(ctx);
        self.update_window_title(ctx);
        crate::window_memory::observe(ctx);
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        self.apply_title_bar(ctx);
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        if self.custom_title_bar() && !ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            super::detached_frame::resize_zones(ctx, egui::Id::unique("main_window"));
        }
        // Cancel appears once file work has taken a while; get a frame then.
        if self.state.io_busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        // A command between prompts is busy for a moment: look again soon.
        // One waiting for the user needs no frames until the user acts.
        if self.state.command_working() {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.save_profile(storage);
    }
}

impl LoriCADApp {
    fn save_profile(&mut self, storage: &mut dyn eframe::Storage) {
        self.state.settings.save(storage);
        self.updates.save(storage);
        self.state.defaults().save(storage);
        dock::save(&self.dock, &self.places, storage);
        self.detached.save(storage);
        self.state.recent.save(storage);
        crate::window_memory::save(storage);
    }

    /// Act on what the graphics device reported (`graphics_failure.rs`): an
    /// error is said once, while the tiles take over; a lost device keeps
    /// the drawings with changes for recovery, offers a restart and ends the
    /// run, leaving the recovery folder for the next start.
    fn watch_graphics(&mut self, frame: &mut eframe::Frame) {
        let Some(health) = crate::graphics::health() else {
            return;
        };
        if health.lost() {
            if let Some(error) = health.take_error() {
                crate::graphics_failure::log(&error);
            }
            let kept = self.state.keep_for_recovery_now();
            if let Some(storage) = frame.storage_mut() {
                self.save_profile(storage);
                storage.flush();
            }
            let message = crate::graphics_failure::lost_message(&kept);
            if crate::graphics_failure::ask_restart(&message) {
                let _ = crate::graphics_failure::restart();
            }
            // Without running destructors, so the recovery folder stays.
            std::process::exit(1);
        }
        if let Some(error) = health.take_error() {
            self.state.report_gpu_error(&error);
        }
    }
}
