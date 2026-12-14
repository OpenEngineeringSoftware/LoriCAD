//! Application shell: title bar, ribbon, document tabs, properties panel,
//! canvas and status bar. Everything the user can do goes through the command
//! registry (see `commands.rs`); this file only draws UI and dispatches.

pub(crate) mod alias_editor;
mod attribute_definition_dialog;
mod attribute_editor_dialog;
mod attribute_editor_table;
mod attribute_values_dialog;
mod automation_update;
mod badge;
mod block_dialog;
mod block_save_as_dialog;
mod blocks_panel;
mod chrome;
mod command_line;
mod command_line_strip;
mod command_source;
mod consent_dialog;
mod context_menu;
mod ctrl_watch;
mod detached_drag;
mod detached_frame;
mod detached_windows;
mod dim_manager;
mod dim_preview;
mod dim_style_dialog;
mod dim_style_tabs;
mod double_click;
mod drawing_tab;
mod dynamic_boxes;
mod dynamic_input;
mod dynamic_overlay;
#[cfg(test)]
mod dynamic_tests;
mod field_dialog;
mod file_dialogs;
mod file_menu;
mod find_dialog;
mod frame;
mod history_keys;
mod home_page;
pub(crate) mod image_adjust_dialog;
pub(crate) mod image_attach_dialog;
pub(crate) mod image_manager;
mod image_preview;
pub(crate) mod layer_state_manager;
mod linetype_dialog;
mod mleader_manager;
mod mleader_style_dialog;
mod mleader_style_tabs;
mod overkill_dialog;
mod page_setup_dialog;
mod panels;
mod plot_dialog;
mod plot_start;
mod plugin_bindings;
mod plugin_form;
mod plugin_panels;
mod plugin_ribbon;
mod plugin_status;
mod plugin_windows;
mod plugins_update;
mod power_select_dialog;
mod properties_dialog;
pub(crate) mod purge_dialog;
pub(crate) mod ribbon_editor;
mod screen_pointer;
mod settings_dialog;
mod shortcuts;
mod snap_menu;
pub(crate) mod spell_dialog;
mod status_toggles;
pub(crate) mod table_insert_dialog;
mod table_style_cells;
pub(crate) mod table_style_manager;
mod text_style_dialog;
mod text_style_preview;
mod title_bar;
mod unit_status;
mod units_compass;
mod units_dialog;
mod update_notice;
#[cfg(any(target_os = "windows", target_os = "linux"))]
mod window_drag;
mod xref_attach_dialog;

use eframe::egui;
use egui_dock::DockState;
use loricad_commands::Registry;
use loricad_ui::icons;
use loricad_ui::ribbon::{Ribbon, RibbonState};
use loricad_ui::shortcuts::{modifier_count, parse_shortcut};
use loricad_ui::Theme;

use crate::dock::{self, PanelTab};
use crate::locations::Location;
use crate::recent::RecentFiles;
use crate::settings::Settings;
use crate::state::AppState;
use crate::{commands, ribbon_def};

/// Quick access toolbar: icon, command id.
const QUICK_ACCESS: &[(char, &str)] = &[
    (icons::FILE_NEW, "file.new"),
    (icons::FILE_OPEN, "file.open"),
    (icons::FILE_SAVE, "file.save"),
    (icons::FILE_PLOT, "file.plot"),
    (icons::EDIT_UNDO, "edit.undo"),
    (icons::EDIT_REDO, "edit.redo"),
];

pub struct LoriCADApp {
    theme: Theme,
    /// Working copy edited by the Settings dialog while it is open.
    settings_draft: Option<Settings>,
    /// The Spelling page's working copy, kept while the dialog is open.
    spell_draft: Option<crate::spell_memory::Memory>,
    settings_tab: usize,
    /// The plugins found at start and each time the Settings dialog opens.
    plugins_known: Vec<crate::plugins::Plugin>,
    /// `.lcplugin` files named on the command line or dropped, waiting to be installed.
    plugin_files: Vec<std::path::PathBuf>,
    /// Set when the dialog closes, so the next opening looks again.
    plugins_rescan: bool,
    plugin_runner: crate::plugins::Runner,
    plugin_env: crate::plugins::Env,
    /// The plugin commands the ribbon's Plugins tab was built for.
    ribbon_plugins: Vec<crate::plugins::ribbon::Declared>,
    /// The user's changes to the ribbon (`ribbon.toml`), read at start-up.
    ribbon_overlay: crate::ribbon_overlay::Live,
    /// The plugin aliases and keys last handed to the hub, with the user's aliases they were checked against.
    plugin_bindings: (
        Vec<crate::plugins::Wanted>,
        crate::alias_settings::AliasEdits,
    ),
    /// The plugin form being filled in: its serial and the items as edited.
    plugin_form: Option<(u64, Vec<loricad_api::plugin_ops::PanelItem>)>,
    /// Tells the plugins that subscribed what changed on screen.
    plugin_events: crate::plugins::events::Watcher,
    plugin_icons: std::cell::RefCell<crate::plugins::icons::Icons>,
    /// Working copy edited by the Linetype Manager while it is open.
    linetype_draft: Option<linetype_dialog::Draft>,
    /// Working copy edited by the Text Style dialog while it is open.
    text_style_draft: Option<crate::text_style_draft::Draft>,
    /// Text typed into New Text Style while it is open.
    text_style_new: Option<String>,
    /// Working copy edited by the Dimension Style dialog while it is open.
    dim_style_draft: Option<crate::dim_style_draft::Draft>,
    /// What the Dimension Style Manager remembers while it is open.
    dim_manager: Option<dim_manager::Ui>,
    mleader_windows: mleader_manager::Windows,
    registry: Registry<AppState>,
    /// Parsed shortcuts, most modifiers first so `Ctrl+Shift+Z` wins over `Ctrl+Z`.
    shortcuts: Vec<(egui::KeyboardShortcut, &'static str)>,
    state: AppState,
    ribbon: Ribbon,
    ribbon_state: RibbonState,
    /// The tab that was showing when the Hatch Creation tab opened.
    tab_before_hatch: Option<&'static str>,
    dock: DockState<PanelTab>,
    /// Where each panel was last docked, for showing a hidden one again.
    places: dock::Places,
    /// Panels in windows of their own, and where those windows opened.
    detached: crate::detached::Detached,
    /// The window title last sent, so it is only set when it changes.
    window_title: String,
    /// Whether the window has the system title bar now (it starts without).
    window_decorated: bool,
    /// When recovery copies were last written.
    last_autosave: std::time::Instant,
    /// Whether the file worker has been told how to wake the window.
    io_waker_set: bool,
    f12_pressed_at: Option<f64>,
    dynamic_suppressed: bool,
    /// Ctrl is down, and nothing else has been pressed since it went down.
    ctrl_alone: bool,
    ctrl_down: bool,
    dynamic_keys: Vec<egui::Event>,
    /// The automation core (always there) and the MCP socket in front of it.
    automation: automation_update::Automation,
    /// `LORICAD_AUTOMATION=1` turned the endpoint on for this run only (nothing
    /// is saved), for scripts and tests.
    automation_forced: bool,
    /// What Home knows of the recent files, and the pictures it shows for them.
    home_scan: crate::home_scan::HomeScan,
    home_previews: crate::preview_textures::PreviewTextures,
    templates: home_page::TemplateList,
    /// The File menu behind the badge button is open.
    file_menu_open: bool,
    /// Whether a newer version exists, once the user has allowed asking.
    updates: crate::updates::Updates,
}

/// Rename belongs to the focused row, even when another manager is open.
pub(crate) fn manager_rename_key(ui: &egui::Ui, focused: bool) -> bool {
    focused
        && ui.is_enabled()
        && ui.input_mut(|input| {
            input.modifiers.is_none() && input.consume_key(egui::Modifiers::NONE, egui::Key::F2)
        })
}

impl LoriCADApp {
    pub fn new(
        theme: Theme,
        settings: Settings,
        defaults: std::sync::Arc<crate::defaults::CommandDefaults>,
        (dock, places, detached): (DockState<PanelTab>, dock::Places, crate::detached::Detached),
        recent: RecentFiles,
        updates: crate::updates::Updates,
        open: Vec<std::path::PathBuf>,
    ) -> Self {
        crate::system_fonts::start_scan();
        let registry = commands::build_registry();
        let mut state = AppState::new();
        state.set_defaults(defaults);
        // Read fresh each launch, so redrawn icons show without a rebuild.
        crate::icon_library::load(&mut state.cmdline);
        let ribbon_overlay = crate::ribbon_overlay::Live::load_saying(&mut state.cmdline);
        state.recent = recent;
        state.use_folders_of(&settings);
        let recovery = Location::Recovery.resolve(&settings);
        state.set_settings(settings);
        let home_previews = crate::preview_textures::PreviewTextures::start(&mut state.previews);
        let (plugin_files, open): (Vec<_>, Vec<_>) = open
            .into_iter()
            .partition(|p| crate::plugins::package::is_package(p));
        if open.is_empty() {
            state.start_on_home();
        }
        state.open_paths(&open);
        // A crashed run's autosave copies are offered back on the Home page.
        if let Some(root) = recovery {
            state.start_recovery(&root);
        }
        let mut shortcuts: Vec<_> = registry
            .iter()
            .filter_map(|c| Some((parse_shortcut(c.shortcut?)?, c.id)))
            .collect();
        shortcuts.sort_by_key(|(s, _)| std::cmp::Reverse(modifier_count(s)));
        Self {
            updates,
            home_previews,
            templates: Default::default(),
            file_menu_open: false,
            theme,
            settings_draft: None,
            spell_draft: None,
            settings_tab: 0,
            plugins_known: crate::plugins::discover(
                crate::plugins::bundled_dir().as_deref(),
                crate::plugins::user_dir().as_deref(),
            ),
            plugin_files,
            plugins_rescan: false,
            plugin_runner: crate::plugins::Runner::new(std::sync::Arc::clone(
                &state.automation.plugin_hub,
            )),
            plugin_env: crate::plugins::Env::detect(),
            ribbon_plugins: Vec::new(),
            plugin_bindings: Default::default(),
            plugin_form: None,
            plugin_events: Default::default(),
            plugin_icons: Default::default(),
            linetype_draft: None,
            text_style_draft: None,
            text_style_new: None,
            dim_style_draft: None,
            dim_manager: None,
            mleader_windows: Default::default(),
            registry,
            shortcuts,
            state,
            ribbon: ribbon_overlay.apply(ribbon_def::default_ribbon()),
            ribbon_overlay,
            ribbon_state: RibbonState::default(),
            tab_before_hatch: None,
            dock,
            places,
            detached,
            window_title: String::new(),
            window_decorated: false,
            last_autosave: std::time::Instant::now(),
            io_waker_set: false,
            f12_pressed_at: None,
            dynamic_suppressed: false,
            ctrl_alone: false,
            ctrl_down: false,
            dynamic_keys: Vec::new(),
            automation: automation_update::Automation::new(),
            automation_forced: std::env::var_os("LORICAD_AUTOMATION").is_some_and(|v| v == "1"),
            home_scan: Default::default(),
        }
    }

    /// Run a command by id, reporting commands that have no implementation yet.
    fn run(&mut self, id: &str) {
        use loricad_commands::ExecuteError;
        if let Some(name) = id.strip_prefix(crate::plugins::ribbon::PREFIX) {
            // A plugin's button does what typing its name does.
            if let Some(command) = self.state.automation.plugin_hub.find(name) {
                self.state.start_plugin_command(command);
            }
            return;
        }
        let transparent = self.state.command_running();
        match self.registry.execute(id, &mut self.state) {
            Ok(()) => {
                if let Some(command) = self.registry.get(id).filter(|c| c.id != "edit.cancel") {
                    self.state
                        .cmdline
                        .note_run(command.id, command.label, transparent);
                }
            }
            Err(ExecuteError::Disabled(_)) => {}
            Err(ExecuteError::Unknown(id)) => {
                self.state.say_not_built(&id);
            }
        }
    }

    /// Typing anywhere (with no text field focused) goes to the command
    /// line, as in AutoCAD. So does a bare Enter: it answers the current
    /// prompt (finishes Copy, accepts a default) or repeats the last command.
    fn route_typing_to_command_line(&mut self, ctx: &egui::Context) {
        // Keys pressed in a window of a detached panel that it did not use.
        let forwarded = self.detached.take_forwarded();
        ctx.input_mut(|i| i.events.extend(forwarded));
        // First, because dynamic input handles the frame and returns early.
        self.watch_keys(ctx);
        if self.route_dynamic_input(ctx) || self.browse_command_history(ctx) {
            return;
        }
        if self.state.home
            || self.state.mtext_editing()
            || self.state.modal_open()
            || ctx.egui_wants_keyboard_input()
            // Enter just after a layer was named: the Layers panel takes it.
            || crate::layer_naming::enter_makes_next(ctx)
        {
            return;
        }
        let command_line_active =
            self.panel_open(PanelTab::CommandLine) && !self.state.cmdline.input.is_empty();
        // egui drops focus from the command line on Escape, so the shortcuts
        // would take it as a cancel; typed text is cleared first instead.
        if command_line_active
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.state.cmdline.input.clear();
            self.state.cmdline.focus = true;
            ctx.request_repaint();
            return;
        }
        // A canvas click may take widget focus without ending the command-line
        // entry. The next keyboard event returns ownership to the existing
        // entry, including navigation and submission keys that carry no text.
        if command_line_active
            && ctx.input(|i| {
                i.events
                    .iter()
                    .any(|event| matches!(event, egui::Event::Key { pressed: true, .. }))
            })
        {
            self.state.cmdline.focus = true;
            return;
        }
        // Space acts like Enter, except where text is being asked for.
        let wants_text = self
            .state
            .dynamic_ask()
            .is_some_and(|ask| ask.wants == loricad_commands::Wants::Text);
        let enter = ctx.input(|i| {
            i.key_pressed(egui::Key::Enter) || (!wants_text && i.key_pressed(egui::Key::Space))
        });
        if enter {
            if let Some(id) = self.state.cmd_submit("") {
                self.run(id);
            }
        }
        if !self.panel_open(PanelTab::CommandLine) {
            return;
        }
        let typed = ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::Text(t) if !t.trim().is_empty()))
        });
        if typed {
            self.state.cmdline.focus = true;
        }
    }

    /// Drawings dropped on the window open; closing the window (or the Exit
    /// command) first asks about unsaved changes.
    fn handle_files_and_exit(&mut self, ctx: &egui::Context) {
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        let (plugins, dropped): (Vec<_>, Vec<_>) = dropped
            .into_iter()
            .partition(|p| crate::plugins::package::is_package(p));
        self.plugin_files.extend(plugins);
        if !dropped.is_empty() {
            self.state.open_paths(&dropped);
        }
        self.install_plugin_files();
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && !self.state.quit.exit_ok {
            self.state.try_exit();
        }
        if std::mem::take(&mut self.state.quit.exit_requested) {
            self.state.try_exit();
        }
        // The window goes once every question is answered and no file is
        // still being written; until then a close request is held back.
        if self.state.can_quit() {
            if !closing {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        } else if closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.state.quit.exit_ok && self.state.io_busy() {
                self.state.say_closing_later();
            }
        }
    }

    /// Write recovery copies every few minutes (see Settings > Files). The
    /// app only runs a frame when something happens, so ask for one now and
    /// then to keep the clock ticking while the user is idle.
    fn autosave_when_due(&mut self, ctx: &egui::Context) {
        let minutes = self.state.settings.autosave_minutes;
        if minutes == 0 {
            return;
        }
        let interval = std::time::Duration::from_secs(u64::from(minutes) * 60);
        if self.last_autosave.elapsed() >= interval {
            self.state.autosave();
            self.last_autosave = std::time::Instant::now();
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(30));
    }
}
