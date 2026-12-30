//! Pages of the Settings dialog. Each edits a draft [`Settings`]; nothing
//! takes effect until the dialog commits it (OK / Apply).

use eframe::egui;
use loricad_ui::{widgets, Theme};

use crate::locations::Location;
use crate::picker::Cleared;
use crate::settings::{
    Settings, CROSSHAIR_SIZE_RANGE, GRID_SPACING_RANGE, GRIP_LIMIT_RANGE, GRIP_SIZE_RANGE,
    PICK_SIZE_RANGE, SNAP_APERTURE_RANGE, ZOOM_SPEED_RANGE,
};
use rust_i18n::t;

/// A folder the user asked to pick on the page; the dialog shows the picker
/// once the page has been drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderRequest {
    /// Add a folder assistants may use.
    Approve(Cleared),
    Choose(Location, Cleared),
}

/// The page titles, in the interface language.
/// The Drafting page, which the snap menus open.
pub const DRAFTING_TAB: usize = 2;
/// The Plugins page, whose pending changes the dialog's footer says.
pub const PLUGINS_TAB: usize = 6;
/// The Spelling page, after Updates.
pub const SPELLING_TAB: usize = 8;

pub fn tabs() -> [std::borrow::Cow<'static, str>; 9] {
    use rust_i18n::t;
    [
        t!("Display"),
        t!("Appearance"),
        t!("Drafting"),
        t!("Files"),
        t!("Performance"),
        t!("Automation"),
        t!("Plugins"),
        t!("Updates"),
        t!("Spelling"),
    ]
}

/// What the pages besides the plain settings draw from, and what they ask for.
pub struct Extras<'a, 'p> {
    pub connections: &'a mut [crate::automation::ConnectionRow],
    pub plugins: &'a crate::plugins::page::View<'a>,
    pub request: &'a mut Option<FolderRequest>,
    pub spell: &'a mut crate::spell_settings_ui::Page<'p>,
}

pub fn page(
    ui: &mut egui::Ui,
    theme: &Theme,
    index: usize,
    draft: &mut Settings,
    x: Extras<'_, '_>,
) {
    let Extras {
        connections,
        plugins,
        request,
        spell,
    } = x;
    match index {
        0 => display(ui, theme, draft),
        1 => crate::theme_settings::page(ui, theme, draft),
        DRAFTING_TAB => drafting(ui, theme, draft),
        3 => crate::settings_files_ui::files(ui, theme, draft, request),
        4 => crate::performance_settings::page(ui, theme, draft),
        5 => crate::automation::settings_page(ui, theme, draft, connections, request),
        PLUGINS_TAB => crate::plugins::page::page(ui, theme, draft, plugins),
        SPELLING_TAB => crate::spell_settings_ui::page(ui, theme, spell),
        _ => updates(ui, theme, draft),
    }
}

/// Whether the program may ask GitHub about newer versions: the same choice
/// as the Updates card on Home. Nothing is sent until the box is ticked.
fn updates(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    widgets::group_box(ui, theme, &t!("Updates"), |ui| {
        if crate::updates::handled_by_the_store() {
            ui.label(
                egui::RichText::new(
                    t!("This copy of LoriCAD comes from Flathub, which updates it. It never checks for new versions itself."),
                )
                .color(theme.colors.text_weak),
            );
            return;
        }
        let mut on = draft.update_checks == Some(true);
        if ui
            .checkbox(&mut on, t!("Check for new versions automatically"))
            .changed()
        {
            draft.update_checks = Some(on);
        }
        let note = match draft.update_checks {
            None => t!("Not decided yet: nothing is sent until you tick this."),
            Some(true) => t!("Once a day LoriCAD asks GitHub which versions have been released."),
            Some(false) => t!("LoriCAD never contacts GitHub on its own."),
        };
        ui.label(egui::RichText::new(note).color(theme.colors.text_weak));
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(
                t!("The request carries LoriCAD's version number and, as any web request does, your internet address. No drawings or personal details are sent, and nothing is downloaded or installed: a newer version is only announced, and its release page opens when you click."),
            )
            .color(theme.colors.text_weak),
        );
    });
}

fn display(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    ui.columns(2, |cols| {
        display_left(&mut cols[0], theme, draft);
        display_right(&mut cols[1], theme, draft);
    });
}

fn display_left(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    crosshair(ui, theme, draft);
    ui.add_space(6.0);
    sizes(ui, theme, draft);
}

fn display_right(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    widgets::group_box(ui, theme, &t!("Navigation"), |ui| {
        let (min, max) = ZOOM_SPEED_RANGE;
        ui.horizontal(|ui| {
            ui.label(t!("Mouse wheel zoom speed"));
            ui.add(egui::Slider::new(&mut draft.zoom_speed, min..=max).suffix(" %"));
        });
        ui.checkbox(&mut draft.show_nav_gizmo, t!("Show the navigation gizmo"));
    });
    ui.add_space(6.0);
    selection(ui, theme, draft);
    ui.add_space(6.0);
    widgets::group_box(ui, theme, &t!("Windows"), |ui| {
        // On a Wayland desktop the checkbox is the XWayland choice
        // (`session.rs`), which takes effect at the next start.
        let wayland = crate::session::wayland_desktop();
        let can = !wayland || crate::session::has_xwayland();
        let label = t!("Dialogs and panels pop out as windows");
        ui.add_enabled(can, egui::Checkbox::new(&mut draft.popout_windows, label))
            .on_hover_text(t!("Dialogs and floating panels open as their own windows, which can be moved to another monitor. Off keeps them inside the main window."));
        ui.checkbox(
            &mut draft.ribbon_tabs_centered,
            t!("Centre the ribbon tabs"),
        );
        ui.checkbox(
            &mut draft.show_quick_access,
            t!("Show the quick access toolbar"),
        );
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        ui.checkbox(&mut draft.system_title_bar, t!("Use the system title bar"))
            .on_hover_text(t!("Keep the title bar of the operating system. Off shows the program's own header, which holds the menu, quick access and window buttons."));
        if !can {
            ui.label(t!("Not available on Wayland: a window of its own would fall behind the main window. They stay inside it."));
        } else if wayland {
            ui.label(t!(
                "On Wayland, windows of their own run through XWayland, from the next start."
            ));
        }
    });
    ui.add_space(6.0);
    crate::language::settings_group(ui, theme, draft);
}

fn drafting(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    ui.columns(2, |cols| {
        drafting_left(&mut cols[0], theme, draft);
        drafting_right(&mut cols[1], theme, draft);
    });
}

fn drafting_left(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    dynamic_input(ui, theme, draft);
    ui.add_space(6.0);
    widgets::group_box(ui, theme, &t!("Grid"), |ui| {
        ui.horizontal(|ui| {
            ui.label(t!("Grid spacing"));
            widgets::number_field(ui, theme, &mut draft.grid_spacing, "mm", 0.5);
        });
        let (min, max) = GRID_SPACING_RANGE;
        ui.label(
            egui::RichText::new(t!("Between %{min} and %{max} mm.", min = min, max = max))
                .size(theme.font_size_small)
                .color(theme.colors.text_weak),
        );
    });
    ui.add_space(6.0);
    ortho(ui, theme, draft);
    ui.add_space(6.0);
    crate::layout_options::group(ui, theme, draft);
}

fn drafting_right(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    crate::settings_tracking::tracking_group(ui, theme, draft);
    ui.add_space(6.0);
    widgets::group_box(ui, theme, &t!("AutoSnap"), |ui| {
        ui.checkbox(&mut draft.snap.marker, t!("Marker"));
        ui.checkbox(&mut draft.snap.tooltip, t!("Tooltip"));
        ui.checkbox(&mut draft.snap.magnet, t!("Magnet"));
        ui.checkbox(&mut draft.snap.aperture_box, t!("Display aperture box"));
        ui.label(
            egui::RichText::new(t!(
                "Press Tab to cycle between snap points under the cursor."
            ))
            .size(theme.font_size_small)
            .color(theme.colors.text_weak),
        );
    });
}

fn ortho(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    widgets::group_box(ui, theme, &t!("Ortho"), |ui| {
        ui.radio_value(
            &mut draft.ortho.strict,
            false,
            t!("Standard: an object snap overrides ortho"),
        );
        ui.radio_value(
            &mut draft.ortho.strict,
            true,
            t!("Strict: an object snap is used, then held to the axis"),
        );
        ui.label(
            egui::RichText::new(t!("Hold Shift to turn ortho the other way while you pick."))
                .size(theme.font_size_small)
                .color(theme.colors.text_weak),
        );
    });
}

fn selection(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    use loricad_canvas::PickMode;

    let label = |mode| match mode {
        PickMode::TwoClicks => t!("Two clicks"),
        PickMode::Drag => t!("Press and drag"),
        PickMode::Both => t!("Two clicks or drag"),
    };
    widgets::group_box(ui, theme, &t!("Selection"), |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(t!("Selection mode (PICKMODE)"));
            egui::ComboBox::from_id_salt("pick_mode")
                .selected_text(label(draft.selection.mode))
                .show_ui(ui, |ui| {
                    for mode in [PickMode::TwoClicks, PickMode::Drag, PickMode::Both] {
                        ui.selectable_value(&mut draft.selection.mode, mode, label(mode));
                    }
                });
        });
        if draft.selection.mode == PickMode::Drag {
            ui.label(t!("Clicking empty space clears the selection."));
        }
        ui.checkbox(&mut draft.selection.lasso, t!("Lasso selection"))
            .on_hover_text(t!(
                "Drag to draw a lasso. Two clicks always draw a rectangle."
            ));
    });
}

fn crosshair(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    widgets::group_box(ui, theme, &t!("Crosshair"), |ui| {
        let (min, max) = CROSSHAIR_SIZE_RANGE;
        ui.horizontal(|ui| {
            ui.label(t!("Size"));
            ui.add(egui::Slider::new(&mut draft.crosshair_size, min..=max).suffix(" %"));
        });
    });
}

/// Pick, snap and grip target sizes.
fn sizes(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    widgets::group_box(ui, theme, &t!("Sizes"), |ui| {
        for (label, value, (min, max)) in [
            (t!("Pick box radius"), &mut draft.pick_size, PICK_SIZE_RANGE),
            (
                t!("Snap aperture"),
                &mut draft.snap_aperture,
                SNAP_APERTURE_RANGE,
            ),
            (t!("Grip size"), &mut draft.grip_size, GRIP_SIZE_RANGE),
        ] {
            ui.horizontal(|ui| {
                ui.label(label);
                ui.add(egui::Slider::new(value, min..=max).suffix(" px"));
            });
        }
        let (min, max) = GRIP_LIMIT_RANGE;
        ui.horizontal(|ui| {
            ui.label(t!("Show grips for up to"));
            ui.add(
                egui::Slider::new(&mut draft.grip_limit, min..=max)
                    .suffix(format!(" {}", t!("objects"))),
            )
            .on_hover_text(t!(
                "No grips appear when more objects are selected; 0 for no limit (GRIPOBJLIMIT)"
            ));
        });
    });
}

fn dynamic_input(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    widgets::group_box(ui, theme, &t!("Dynamic Input"), |ui| {
        let dynamic = &mut draft.dynamic_input;
        let sign = if dynamic.enabled() { 1 } else { -1 };
        let mut pointer = dynamic.dynmode.abs() & 1 != 0;
        let mut dimensions = dynamic.dynmode.abs() & 2 != 0;
        ui.checkbox(&mut pointer, t!("Pointer input"));
        ui.checkbox(&mut dimensions, t!("Dimension input"));
        dynamic.dynmode = sign * (i32::from(pointer) | (i32::from(dimensions) << 1));
        ui.checkbox(
            &mut dynamic.dynamic_prompts,
            t!("Show command prompting near crosshairs"),
        );
    });
}
