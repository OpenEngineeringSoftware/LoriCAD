//! Keeping the running plugins in step with the ones switched on.

use std::time::Duration;

use eframe::egui;

use super::LoriCADApp;
use crate::plugins::{package, page::Request};

/// How often a running plugin is looked at to see whether it has ended.
const WATCH: Duration = Duration::from_secs(1);

impl LoriCADApp {
    /// Start the plugins switched on and stop the ones switched off, and
    /// notice any that ended. Cheap when nothing changed.
    pub(super) fn update_plugins(&mut self, ctx: &egui::Context) {
        self.plugin_runner.poll();
        self.plugin_runner.sync(
            &self.plugins_known,
            &self.state.settings.plugins_enabled,
            &self.automation.core,
            &self.plugin_env,
        );
        if self.state.automation.plugin_hub.take_new_panel() {
            self.state.layout_request = Some(crate::dock::LayoutRequest::Show(
                crate::dock::PanelTab::PluginPanels,
            ));
        }
        let automation = &mut self.state.automation;
        let hub = &automation.plugin_hub;
        automation.plugin_objects.update(&self.plugins_known, hub);
        self.update_plugin_tabs();
        self.update_plugin_bindings();
        self.plugin_events.update(
            &self.state,
            self.automation.core.instance_id(),
            &self.state.automation.plugin_hub,
        );
        if !self.state.settings.plugins_enabled.is_empty() {
            ctx.request_repaint_after(WATCH);
        }
    }
}

impl LoriCADApp {
    /// Put up the dock tabs plugins asked for, and take away the ones whose
    /// panel went or whose plugin is switched off. A tab the user placed or closed
    /// is not moved: it is only added when it is nowhere yet.
    fn update_plugin_tabs(&mut self) {
        use crate::dock::{self, LayoutRequest, PanelTab, PluginTab};
        let hub = std::sync::Arc::clone(&self.state.automation.plugin_hub);
        for (plugin, panel) in hub.take_new_tabs() {
            let tab = PanelTab::Plugin(PluginTab::new(&plugin, &panel));
            if !self.detached.contains(tab) {
                dock::apply(&mut self.dock, &mut self.places, LayoutRequest::Offer(tab));
            }
        }
        let mut gone: Vec<PanelTab> = hub
            .take_removed_tabs()
            .into_iter()
            .map(|(plugin, panel)| PanelTab::Plugin(PluginTab::new(&plugin, &panel)))
            .collect();
        let enabled = &self.state.settings.plugins_enabled;
        gone.extend(self.dock.iter_all_tabs().filter_map(|(_, tab)| match tab {
            PanelTab::Plugin(own) if !enabled.iter().any(|id| id == own.plugin) => Some(*tab),
            _ => None,
        }));
        for tab in gone {
            if let Some(found) = self.dock.find_tab(&tab) {
                self.dock.remove_tab(found);
            }
        }
    }

    /// Do what the Plugins page asked: install from a file or folder, remove
    /// an installed plugin, or start one again.
    pub(super) fn plugin_request(&mut self, request: Request) {
        let Some(user) = crate::plugins::user_dir() else {
            self.state
                .cmdline
                .say("There is no folder to keep plugins in.");
            return;
        };
        let line = match request {
            Request::Restart(id) => {
                self.plugin_runner.stop(&id);
                return;
            }
            // Installed by `install_picked_plugin` once it is chosen.
            Request::InstallFile => {
                self.state.ask_file(|state, pass| {
                    let filter = ("LoriCAD plugin", &["lcplugin"][..]);
                    let title = rust_i18n::t!("Install Plugin");
                    let picker = state.picker.with(pass);
                    state.command_dialogs.file_ask.plugin = picker.open_file(&title, None, filter);
                });
                return;
            }
            Request::InstallFolder => {
                self.state.ask_file(|state, pass| {
                    let title = rust_i18n::t!("Install Plugin");
                    state.command_dialogs.file_ask.plugin = state.picker.with(pass).folder(&title);
                });
                return;
            }
            Request::Remove(id) => self.remove_plugin(&id, &user),
        };
        self.plugins_known =
            crate::plugins::discover(crate::plugins::bundled_dir().as_deref(), Some(&user));
        self.plugin_icons.borrow_mut().clear();
        self.state.cmdline.say(line);
    }

    /// Install the plugin chosen from the Plugins page, if one was.
    pub(super) fn install_picked_plugin(&mut self, ctx: &eframe::egui::Context) {
        if let Some(path) = self.state.command_dialogs.file_ask.plugin.take() {
            self.plugin_files.push(path);
            self.install_plugin_files();
            ctx.request_repaint();
        }
    }

    /// Install the `.lcplugin` files opened from a file manager or dropped on the window.
    /// Installing is not switching on: the plugin runs only once the user enables it in
    /// Settings, as with the Plugins page's Install button.
    pub(super) fn install_plugin_files(&mut self) {
        if self.plugin_files.is_empty() {
            return;
        }
        let files = std::mem::take(&mut self.plugin_files);
        let Some(user) = crate::plugins::user_dir() else {
            self.state
                .cmdline
                .say("There is no folder to keep plugins in.");
            return;
        };
        for path in files {
            let line = self.install_plugin(&path, &user);
            self.state.set_message(line.clone());
            self.state.cmdline.say(line);
        }
        self.plugins_known =
            crate::plugins::discover(crate::plugins::bundled_dir().as_deref(), Some(&user));
        self.plugin_icons.borrow_mut().clear();
    }

    fn install_plugin(&mut self, path: &std::path::Path, user: &std::path::Path) -> String {
        let bundled: Vec<String> = self
            .plugins_known
            .iter()
            .filter(|p| p.source == crate::plugins::Source::Bundled)
            .map(|p| p.id.clone())
            .collect();
        match package::install(path, user, &bundled) {
            Ok(done) => {
                // Running code is the old version until it is started again.
                self.plugin_runner.stop(&done.id);
                let what = match done.replaced {
                    Some(old) => format!("Updated {} from {old} to {}.", done.name, done.version),
                    None => format!("Installed {} {}.", done.name, done.version),
                };
                format!("{what} Switch it on in Settings to use it.")
            }
            Err(why) => format!("The plugin was not installed. {why}"),
        }
    }

    fn remove_plugin(&mut self, id: &str, user: &std::path::Path) -> String {
        let Some(dir) = self
            .plugins_known
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.dir.clone())
        else {
            return "That plugin is no longer listed.".to_string();
        };
        self.plugin_runner.stop(id);
        match package::remove(&dir, user) {
            Ok(()) => {
                self.state.settings.plugins_enabled.retain(|i| i != id);
                if let Some(root) = &self.plugin_env.venv_root {
                    crate::plugins::venv::forget(root, id);
                }
                format!("Removed {id}.")
            }
            Err(why) => format!("The plugin was not removed. {why}"),
        }
    }
}

impl crate::state::AppState {
    /// Run the plugin command `name` from a button, a shortcut or Enter. It
    /// may be gone since it was last run: its plugin was switched off, removed
    /// or ended.
    pub(crate) fn run_plugin_command(&mut self, name: &str) {
        match self.automation.plugin_hub.find(name) {
            Some(command) => self.start_plugin_command(command),
            None => self.cmdline.say(rust_i18n::t!(
                "The command %{name} is not available: its plugin is not running.",
                name = name
            )),
        }
    }

    /// The user typed the name of a command a plugin registered: run it as
    /// the active command, which asks and draws through the plugin.
    pub(crate) fn start_plugin_command(&mut self, command: crate::plugins::Registered) {
        self.start_plugin_command_on(command, None);
    }

    /// The same, for the object `picked` when it was started on one. Enter then
    /// repeats the command without that object, as if its name was typed: the
    /// next one is for another object, and this one may be gone by then.
    pub(crate) fn start_plugin_command_on(
        &mut self,
        command: crate::plugins::Registered,
        picked: Option<crate::plugins::PickedObject>,
    ) {
        if self.home {
            self.cmdline.say("Open a drawing first.");
            return;
        }
        let id = format!("{}{}", crate::plugins::ribbon::PREFIX, command.name);
        let id = self.automation.plugin_hub.keep_text(&id);
        // As `note_run` does for a built-in command. A plugin's is never run
        // inside another: it takes the place of the one running.
        self.cmdline.echo_command(&command.name);
        self.cmdline.last_command = Some(id);
        self.cmdline.note_recent(id);
        self.cmdline.note_typed(&command.name);
        let name = command.name.clone();
        self.start_command(&name, move |ed| {
            crate::plugins::run_command(ed, command, picked)
        });
    }
}
