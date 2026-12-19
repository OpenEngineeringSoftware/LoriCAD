// A Windows release build is a windowed program: without this, double-clicking it
// opens a console window beside it, and closing that window ends the app. A debug
// build keeps its console. (`loricad-mcp` stays a console program: it talks over
// standard input and output.) Panics are recorded in `crash.log` instead; see
// `crash_log`.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

// The translations in `locales/`, shared by the whole program (see `language`).
// A text with no translation is shown in English, as written in the code.
rust_i18n::i18n!("../../locales");

mod alias_settings;
mod align_cmd;
mod answer_typed;
mod app;
mod assistant;
mod attr_rows;
#[cfg(test)]
mod attribute_flow_tests;
mod attribute_form;
mod attribute_memory;
#[cfg(test)]
mod attribute_numbering_tests;
mod attribute_rows;
#[cfg(test)]
mod attribute_test_util;
#[cfg(test)]
mod attribute_values_tests;
mod automation;
mod autosave;
mod block_commands;
mod block_editor;
mod block_editor_ribbon;
mod block_export;
mod block_name_row;
mod block_pick;
mod block_rename;
mod block_replace;
mod block_save_as;
mod blocks_palette;
mod build_info;
mod cancel_settle;
mod canvas_style;
mod ccs_cmd;
#[cfg(test)]
mod ccs_orient_tests;
mod circle_arc_commands;
mod clipboard;
mod cmd;
mod cmd_aliases;
mod cmdline;
mod colour_row;
mod colour_ui;
mod command_language;
mod command_record;
use cmd::{
    arc_cmd, array_carry, array_cmd, array_edit, array_grip, array_make, array_path, array_replace,
    array_source, attdef_cmd, attribute_dialog_cmd, attribute_edit, attribute_prompt,
    attribute_sync_cmd, block_cmd, block_dialog_cmd, boundary_cmd, break_cmd, circle,
    corner_memory, corners, dim_override_cmd, dimension_angular_cmd, dimension_centre_cmd,
    dimension_chain_cmd, dimension_cmd, dimension_edit_cmd, dimension_jogged_cmd,
    dimension_ordinate_cmd, dimension_space_cmd, divide_cmd, donut_cmd, draw, dynamic_block_cmd,
    dynamic_block_prompts, dynamic_lookup_cmd, dynamic_parameter_cmd, dynamic_visibility_cmd,
    edges, edges_options, edges_sweep, ellipse_cmd, explode, field_cmd, field_dialog_cmd,
    field_prompt, group_cmd, hatch_areas, hatch_cmd, hatch_edit, image_clip_cmd, join,
    layer_isolate, layer_state_cmd, layer_switch, layout_cmd, leader_cmd, lengthen,
    library_add_cmd, library_insert_cmd, line_modes, match_props, measure_cmd, mleader_align_cmd,
    mleader_cmd, mleader_edit_cmd, modify, mtext, offset, overkill_cmd, overkill_line, pedit_cmd,
    pedit_curve, pedit_join, pedit_vertex, plot_line, plot_line_said, point_cmd, polygon_cmd,
    polyline_arc, polyline_cmd, purge_cmd, purge_line, rect_variants, rectangle, scale_rotate,
    single_line_text_cmd, spell_cmd, spell_scope, spline_cmd, stretch, table_cmd, table_edit_cmd,
    table_merge_cmd, table_shape_cmd, text_edit_cmd, viewport_frames, vpclip_cmd, xbind_cmd,
    xclip_cmd, xline_cmd, xref_apply,
};
mod array_commands;
mod array_grip_menu;
mod array_tab;
mod array_tab_actions;
mod array_tab_ui;
mod commands;
mod content_library;
mod content_manager;
mod coordinates;
mod crash_log;
mod defaults;
mod detached;
#[cfg(test)]
mod dialog_language_tests;
mod dialogs;
mod dim_style_draft;
mod dim_style_library;
mod dim_style_table;
mod dim_vars;
mod dim_vars_extra;
mod dimension_commands;
mod dock;
mod draw_order;
mod drawing_access;
mod dynamic_input;
mod dynamic_rows;
mod dynamic_settings;
mod erase;
mod field_context;
mod field_picker;
mod field_refresh;
mod field_text_edit;
mod file_io;
mod file_open;
mod file_save;
mod file_types;
mod files;
mod find_replace;
mod find_replace_edit;
mod frame_readout;
mod grips;
mod hatch_choices;
mod hatch_gallery;
mod hatch_memory;
mod hatch_pattern_row;
#[cfg(test)]
mod hatch_pattern_tests;
mod hatch_tab;
mod hatch_tab_ui;
mod hatch_thumbs;
mod home;
mod home_scan;
mod icon_library;
mod image_adjust_cmd;
mod image_clean_cmd;
mod image_cmd;
mod image_display_cmd;
mod image_trace_cmd;
mod image_transparency_cmd;
mod insert_cmd;
mod interact;
mod io;
mod isolate;
mod language;
mod large_file;
mod layer_cells;
mod layer_cmd;
mod layer_column_resize;
mod layer_columns;
mod layer_menu;
mod layer_naming;
mod layer_selection;
mod layer_state_ops;
mod layers;
mod layers_ui;
mod layout_reorder;
mod layout_tabs;
mod layouts;
mod lcblock_doc;
#[cfg(test)]
mod library_cmd_tests;
mod linetype_library;
mod linetype_line;
mod linetype_ui;
mod linetype_vars;
mod locations;
mod mark_colours;
mod measure_geom_cmd;
mod message_language;
mod mleader_commands;
mod mleader_style_library;
mod mleader_style_table;
mod modify_vars;
mod mtext_editor;
mod nav_gizmo;
mod no_console;
mod object_answer;
mod object_styles;
mod once_input;
mod option_language;
mod overkill_memory;
mod paper_colour;
mod pedit_memory;
mod performance_settings;
mod picker;
mod plot_controls;
mod plot_job;
mod plot_pick;
mod plot_run;
mod plot_state;
mod plot_target;
mod plot_zoom;
mod plugins;
mod point_vars;
mod pointer_state;
mod power_select;
mod preview_textures;
mod previews;
mod primitive_commands;
mod print_backend;
mod profile;
mod prompt_language;
mod prompt_reply;
mod properties;
mod properties_ui;
mod property_edit;
mod purge_delete;
mod purge_memory;
mod quick_calc;
mod quit_state;
mod raster_cache;
mod raster_features;
mod raster_manage;
mod recent;
mod recovery;
mod rect_memory;
mod reveal;
mod ribbon_def;
mod ribbon_overlay;
mod ribbon_property_lists;
mod ribbon_slots;
mod schema_move;
mod schema_pick;
mod schema_rows;
mod schema_value_set;
mod selected_objects;
mod selection;
mod selection_vars;
mod session;
mod settings;
mod settings_files_ui;
mod settings_tracking;
mod settings_ui;
mod sidecar;
mod snap_once;
mod snap_vars;
mod spell_dictionaries;
mod spell_memory;
mod spell_settings_ui;
mod spline_memory;
mod state;
mod state_selection;
mod step_language;
mod style_rows;
mod system_fonts;
mod sysvar_line;
mod sysvars;
mod table_commands;
mod table_style_library;
mod table_style_ops;
mod template_state;
mod templates;
mod text;
mod text_commands;
mod text_memory;
mod text_style_draft;
mod text_style_library;
mod theme_preview;
mod theme_settings;
mod trim_memory;
mod units_pick;
mod units_state;
mod units_vars;
mod updates;
mod view_freeze;
mod view_twist_cmd;
#[cfg(test)]
mod viewport_follow_tests;
mod vpclip_commands;
mod wblock_cmd;
mod whats_new;
mod why_language;
mod window_memory;
mod xref_cmd;
mod xref_defaults;
mod xref_load;
mod xref_open;
mod xref_source;
mod zoom_cmd;

use eframe::egui;

/// The window and taskbar icon, drawn from the badge SVG.
fn app_icon() -> Option<egui::IconData> {
    const SIDE: u32 = 256;
    let svg = include_bytes!("../../../assets/badge_logo.svg");
    let rgba = loricad_ui::icon_set::rgba(svg, SIDE).ok()?;
    Some(egui::IconData {
        rgba,
        width: SIDE,
        height: SIDE,
    })
}

/// How many samples per pixel the window asks for, best first. Filled glyph
/// meshes have no feathered edge of their own, so 4 smooths them; but some
/// graphics setups offer no such configuration (software rendering on a recent
/// Mesa, a few virtual machines and remote desktops), and without a fallback
/// the program would not open at all. 0 draws the same picture with harder
/// edges.
const MULTISAMPLES: [u16; 2] = [4, 0];

/// Builds the application once the window and its OpenGL context exist.
fn app_creator() -> eframe::AppCreator<'static> {
    Box::new(|cc| {
        let mut settings = settings::Settings::load(cc.storage);
        // On a Wayland desktop the setting is the XWayland choice, which is
        // kept outside the storage (`session.rs`).
        if session::wayland_desktop() {
            settings.popout_windows = session::wants_xwayland();
        }
        language::apply(settings.language.as_deref());
        let defaults = std::sync::Arc::new(defaults::CommandDefaults::load(cc.storage));
        let theme = loricad_ui::Theme::with_palette(settings.palette);
        theme.apply(&cc.egui_ctx);
        cc.egui_ctx.set_zoom_factor(settings.zoom_factor());
        // The interface scale is set in Options, not by egui's own
        // Ctrl+Plus and Ctrl+Minus.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let (dock, places) = dock::load(cc.storage);
        let dock = (dock, places, detached::Detached::load(cc.storage));
        let recent = recent::RecentFiles::load(cc.storage);
        let updates = updates::Updates::new(updates::Updates::load(cc.storage));
        // Drawings named on the command line (or handed over by a file
        // association) open at start.
        let open: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
        Ok(Box::new(app::LoriCADApp::new(
            theme, settings, defaults, dock, recent, updates, open,
        )))
    })
}

/// Whether `error` is the graphics system having no configuration like the one
/// asked for, which a plainer request may still get.
fn is_no_matching_config(error: &eframe::Error) -> bool {
    matches!(error, eframe::Error::NoGlutinConfigs(..))
}

/// Start the event loop on X11 (XWayland) rather than Wayland when `x11`
/// (`session::choose`).
#[cfg(target_os = "linux")]
fn on_x11(x11: bool) -> Option<eframe::EventLoopBuilderHook> {
    use winit::platform::x11::EventLoopBuilderExtX11;
    x11.then(|| -> eframe::EventLoopBuilderHook {
        Box::new(|builder| {
            builder.with_x11();
        })
    })
}

#[cfg(not(target_os = "linux"))]
fn on_x11(_x11: bool) -> Option<eframe::EventLoopBuilderHook> {
    None
}

fn main() -> eframe::Result {
    profile::seed_beta_from_release();
    crash_log::install();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(profile::name())
        .with_app_id(profile::app_id())
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([800.0, 400.0]);
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        viewport = viewport.with_decorations(false);
    }
    viewport = window_memory::WindowMemory::load().apply(viewport);
    if let Some(icon) = app_icon() {
        viewport = viewport.with_icon(icon);
    }
    let x11 = session::choose();
    let mut result = Ok(());
    for samples in MULTISAMPLES {
        let options = eframe::NativeOptions {
            viewport: viewport.clone(),
            // window_memory keeps the restore size that eframe loses when maximised.
            persist_window: false,
            multisampling: samples,
            event_loop_builder: on_x11(x11),
            ..Default::default()
        };
        result = eframe::run_native(profile::name(), options, app_creator());
        if !result.as_ref().is_err_and(is_no_matching_config) {
            break;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::MULTISAMPLES;

    #[test]
    fn the_window_asks_for_smooth_edges_first_and_can_settle_for_none() {
        assert_eq!(MULTISAMPLES.first(), Some(&4));
        assert_eq!(
            MULTISAMPLES.last(),
            Some(&0),
            "without a plain last choice the program would not open on a graphics setup that has no multisampled configuration"
        );
    }
}
