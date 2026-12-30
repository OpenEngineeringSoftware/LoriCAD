//! A boundary inside `loricad-app`: the command logic (files that take an
//! `Editor`) must not reach into the UI. `crate_rules.rs` polices crate edges
//! only, so this test polices the top level of `loricad-app/src`.
//!
//! Every source file in `src` and `src/cmd` that mentions `Editor` is in exactly one list:
//!
//! - `EDITOR_ONLY` may not mention `egui`, `eframe`, `AppState`,
//!   `crate::state`, `crate::app` or `crate::dialogs` outside comments and the
//!   inline test module;
//! - `MIXED` still does. It may only shrink: when a file is cleaned, move it to
//!   `EDITOR_ONLY` (the test tells you).
//!
//! `EDITOR_ONLY` files live in `src/cmd/`; the rest stay in `src/`. A new file
//! that takes an `Editor` has to be put in one of them, so it is decided on
//! purpose. Moving `src/cmd/` into its own crate starts from this list.

use std::fs;
use std::path::Path;

const EDITOR_ONLY: &[&str] = &[
    "arc_cmd.rs",
    "array_cmd.rs",
    "array_edit.rs",
    "array_grip.rs",
    "array_make.rs",
    "array_path.rs",
    "array_replace.rs",
    "array_source.rs",
    "attdef_cmd.rs",
    "attribute_dialog_cmd.rs",
    "attribute_edit.rs",
    "attribute_prompt.rs",
    "attribute_sync_cmd.rs",
    "block_cmd.rs",
    "block_dialog_cmd.rs",
    "boundary_cmd.rs",
    "break_cmd.rs",
    "circle.rs",
    "corner_memory.rs",
    "corners.rs",
    "dim_override_cmd.rs",
    "dimension_angular_cmd.rs",
    "dimension_centre_cmd.rs",
    "dimension_chain_cmd.rs",
    "dimension_cmd.rs",
    "dimension_edit_cmd.rs",
    "dimension_jogged_cmd.rs",
    "dimension_ordinate_cmd.rs",
    "dimension_space_cmd.rs",
    "divide_cmd.rs",
    "donut_cmd.rs",
    "draw.rs",
    "dynamic_block_cmd.rs",
    "dynamic_block_prompts.rs",
    "dynamic_lookup_cmd.rs",
    "dynamic_parameter_cmd.rs",
    "dynamic_visibility_cmd.rs",
    "edges.rs",
    "edges_options.rs",
    "edges_sweep.rs",
    "ellipse_cmd.rs",
    "explode.rs",
    "field_cmd.rs",
    "field_dialog_cmd.rs",
    "field_prompt.rs",
    "group_cmd.rs",
    "hatch_areas.rs",
    "hatch_cmd.rs",
    "hatch_edit.rs",
    "hatch_editor_cmd.rs",
    "hatch_fill_cmd.rs",
    "image_clip_cmd.rs",
    "join.rs",
    "layer_state_cmd.rs",
    "layer_isolate.rs",
    "layer_switch.rs",
    "layout_cmd.rs",
    "leader_cmd.rs",
    "lengthen.rs",
    "library_add_cmd.rs",
    "library_insert_cmd.rs",
    "line_modes.rs",
    "list_cmd.rs",
    "match_props.rs",
    "measure_cmd.rs",
    "mleader_cmd.rs",
    "mleader_align_cmd.rs",
    "mleader_edit_cmd.rs",
    "modify.rs",
    "mtext.rs",
    "offset.rs",
    "overkill_cmd.rs",
    "overkill_line.rs",
    "pedit_cmd.rs",
    "pedit_curve.rs",
    "pedit_join.rs",
    "pedit_vertex.rs",
    "plot_line.rs",
    "plot_line_said.rs",
    "plot_line_scale.rs",
    "plot_line_styles.rs",
    "point_cmd.rs",
    "polygon_cmd.rs",
    "table_cmd.rs",
    "table_edit_cmd.rs",
    "table_merge_cmd.rs",
    "table_shape_cmd.rs",
    "polyline_arc.rs",
    "polyline_cmd.rs",
    "purge_cmd.rs",
    "purge_line.rs",
    "rect_variants.rs",
    "rectangle.rs",
    "scale_rotate.rs",
    "single_line_text_cmd.rs",
    "space_unit.rs",
    "spell_cmd.rs",
    "spell_scope.rs",
    "spline_cmd.rs",
    "stretch.rs",
    "text_edit_cmd.rs",
    "viewport_frames.rs",
    "xbind_cmd.rs",
    "vpclip_cmd.rs",
    "vpscale_cmd.rs",
    "xclip_cmd.rs",
    "xline_cmd.rs",
    "xref_apply.rs",
    "zone_scale_cmd.rs",
    "zone_size.rs",
];

const MIXED: &[&str] = &[
    "align_cmd.rs",
    "block_editor.rs",
    "block_rename.rs",
    "ccs_cmd.rs",
    "clipboard.rs",
    "commands.rs",
    "defaults.rs",
    "dialogs.rs",
    "draw_order.rs",
    "drawing_access.rs",
    "erase.rs",
    "grips.rs",
    "image_adjust_cmd.rs",
    "image_clean_cmd.rs",
    "image_cmd.rs",
    "image_display_cmd.rs",
    "image_trace_cmd.rs",
    "image_transparency_cmd.rs",
    "insert_cmd.rs",
    "interact.rs",
    "isolate.rs",
    "layer_cmd.rs",
    "layouts.rs",
    "linetype_line.rs",
    "measure_geom_cmd.rs",
    "plot_pick.rs",
    "ribbon_def.rs",
    "schema_move.rs",
    "selection.rs",
    "units_pick.rs",
    "view_twist_cmd.rs",
    "wblock_cmd.rs",
    "xref_cmd.rs",
    "xref_defaults.rs",
    "zoom_cmd.rs",
];

const STATE_TOKENS: &[&str] = &["AppState", "crate::state", "crate::app", "crate::dialogs"];

fn has_word(text: &str, word: &str) -> bool {
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(is_ident) && !after.is_some_and(is_ident)
    })
}

/// The production text of a file with comment lines removed.
fn code(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    let end = text.find("#[cfg(test)]\nmod tests").unwrap_or(text.len());
    text[..end]
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn reaches_into_the_ui(code: &str) -> bool {
    has_word(code, "egui")
        || has_word(code, "eframe")
        || STATE_TOKENS.iter().any(|t| code.contains(t))
}

#[test]
fn command_files_do_not_reach_into_the_ui() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut names = Vec::new();
    let mut in_cmd = Vec::new();
    for (dir, is_cmd) in [(src.clone(), false), (src.join("cmd"), true)] {
        for entry in fs::read_dir(&dir).expect("src folder").flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".rs") && !name.ends_with("tests.rs") && name != "mod.rs" {
                if is_cmd {
                    in_cmd.push(name.clone());
                }
                names.push(name);
            }
        }
    }
    names.sort();
    assert!(names.len() > 100, "found the source tree");

    let mut problems = Vec::new();
    for name in &names {
        let dir = if in_cmd.contains(name) {
            src.join("cmd")
        } else {
            src.clone()
        };
        let Ok(text) = fs::read_to_string(dir.join(name)) else {
            continue;
        };
        let code = code(&text);
        if !has_word(&code, "Editor") {
            continue;
        }
        let only = EDITOR_ONLY.contains(&name.as_str());
        let mixed = MIXED.contains(&name.as_str());
        let dirty = reaches_into_the_ui(&code);
        match (only, mixed) {
            (false, false) => problems.push(format!(
                "{name}: takes an Editor but is in neither list: add it to EDITOR_ONLY \
                 (no egui, AppState or UI modules) or, if it must, MIXED"
            )),
            (true, true) => problems.push(format!("{name}: is in both lists")),
            (true, false) if dirty => problems.push(format!(
                "{name}: is EDITOR_ONLY but mentions egui, eframe, AppState or a UI module: \
                 keep the Editor function free of them (put the `commands()` or the dialog in another file)"
            )),
            (false, true) if !dirty => problems.push(format!(
                "{name}: no longer reaches into the UI: move it from MIXED to EDITOR_ONLY"
            )),
            _ => {}
        }
        if only != in_cmd.contains(name) {
            problems.push(format!(
                "{name}: EDITOR_ONLY files live in src/cmd/ and no others do"
            ));
        }
    }
    for name in EDITOR_ONLY.iter().chain(MIXED) {
        if !names.iter().any(|n| n == name) {
            problems.push(format!("{name}: listed but missing (renamed or removed?)"));
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}
