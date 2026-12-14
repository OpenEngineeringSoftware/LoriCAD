//! A dialog's content must not be laid out wider than the width the dialog
//! declares: a dialog in its own window grows to fit what spills, and a body
//! that follows the window used to make it creep to the right on every frame.
//! The rows at fault were text fields sized by a guess at the width of the
//! button beside them (`ui.available_width() - 88.0`), which fell short
//! whenever a label was longer or the font different.
//!
//! Two guards, in the style of `dialog_chrome.rs`: no such guess in a file
//! that draws a dialog, and every such file has a spill test.

use std::fs;
use std::path::{Path, PathBuf};

/// The files that draw a dialog with `loricad_ui::widgets::dialog`, each with
/// a test that opens the dialog (every tab or page of it) and checks that its
/// content keeps to its width: `app/dynamic_tests/dialog_spill*` (the
/// dialogs the app draws) or a test in the file itself.
const COVERED: &[&str] = &[
    "crates/loricad-app/src/app/alias_editor.rs",
    "crates/loricad-app/src/app/attribute_definition_dialog.rs",
    "crates/loricad-app/src/app/attribute_editor_dialog.rs",
    "crates/loricad-app/src/app/attribute_values_dialog.rs",
    "crates/loricad-app/src/app/block_dialog.rs",
    "crates/loricad-app/src/app/block_save_as_dialog.rs",
    "crates/loricad-app/src/app/consent_dialog.rs",
    "crates/loricad-app/src/app/dim_manager.rs",
    "crates/loricad-app/src/app/dim_style_dialog.rs",
    "crates/loricad-app/src/app/file_dialogs.rs",
    "crates/loricad-app/src/app/image_adjust_dialog.rs",
    "crates/loricad-app/src/app/image_attach_dialog.rs",
    "crates/loricad-app/src/app/image_manager.rs",
    "crates/loricad-app/src/app/find_dialog.rs",
    "crates/loricad-app/src/app/spell_dialog.rs",
    "crates/loricad-app/src/app/table_insert_dialog.rs",
    "crates/loricad-app/src/app/table_style_manager.rs",
    "crates/loricad-app/src/app/layer_state_manager.rs",
    "crates/loricad-app/src/app/linetype_dialog.rs",
    "crates/loricad-app/src/app/linetype_dialog/load.rs",
    "crates/loricad-app/src/app/mleader_manager.rs",
    "crates/loricad-app/src/app/mleader_style_dialog.rs",
    "crates/loricad-app/src/app/overkill_dialog.rs",
    "crates/loricad-app/src/app/page_setup_dialog.rs",
    "crates/loricad-app/src/app/plugin_form.rs",
    "crates/loricad-app/src/app/plugin_windows.rs",
    "crates/loricad-app/src/app/plot_dialog.rs",
    "crates/loricad-app/src/app/power_select_dialog.rs",
    "crates/loricad-app/src/app/properties_dialog.rs",
    "crates/loricad-app/src/app/purge_dialog.rs",
    "crates/loricad-app/src/app/ribbon_editor.rs",
    "crates/loricad-app/src/app/settings_dialog.rs",
    "crates/loricad-app/src/app/text_style_dialog.rs",
    "crates/loricad-app/src/app/units_dialog.rs",
    "crates/loricad-app/src/app/xref_attach_dialog.rs",
    "crates/loricad-app/src/colour_ui/select_color.rs",
    "crates/loricad-app/src/field_picker.rs",
    "crates/loricad-app/src/mtext_editor/paragraph_dialog.rs",
];

/// Files that draw a dialog and may still size something from the room left
/// less a number, each with the reason. None: use `widgets::field_row`.
const GUESS_ALLOWED: &[&str] = &[];

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

/// Each `.rs` file under the app's `src`, as (path from the repository root
/// with `/`, text).
fn app_files() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    sources(&root.join("crates/loricad-app/src"), &mut files);
    assert!(files.len() > 50, "found the source tree");
    files
        .into_iter()
        .filter_map(|path| {
            let text = fs::read_to_string(&path).ok()?;
            let relative = path
                .strip_prefix(&root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let relative = relative.replace("../../", "");
            Some((relative, text))
        })
        .collect()
}

/// Whether the word `dialog` is imported from the widgets
/// (`use loricad_ui::widgets::{dialog, ..}`).
fn imports_dialog(text: &str) -> bool {
    text.split(';')
        .filter(|statement| statement.contains("use ") && statement.contains("widgets"))
        .any(|statement| {
            statement
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .any(|word| word == "dialog")
        })
        && text.contains("dialog(")
}

fn draws_a_dialog(text: &str) -> bool {
    text.contains("widgets::dialog(") || imports_dialog(text)
}

/// Whether the text has `available_width()` less a number written out.
fn guesses_a_width(text: &str) -> Option<usize> {
    for (number, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        let mut rest = line;
        while let Some(at) = rest.find("available_width()") {
            rest = &rest[at + "available_width()".len()..];
            let after = rest.trim_start();
            if let Some(minus) = after.strip_prefix('-') {
                if minus.trim_start().starts_with(|c: char| c.is_ascii_digit()) {
                    return Some(number + 1);
                }
            }
        }
    }
    None
}

#[test]
fn no_dialog_sizes_a_row_by_a_guess_at_its_neighbours() {
    let mut offenders = Vec::new();
    for (path, text) in app_files() {
        if !draws_a_dialog(&text) || GUESS_ALLOWED.contains(&path.as_str()) {
            continue;
        }
        if let Some(line) = guesses_a_width(&text) {
            offenders.push(format!("{path}:{line}"));
        }
    }
    assert!(
        offenders.is_empty(),
        "these dialogs size a widget by `available_width()` less a number, a guess at the \
         width of what is beside it that spills when a label is longer (and widens the \
         dialog): lay the row out with `loricad_ui::widgets::field_row` (the buttons first, \
         the field takes the rest), or from the width the neighbours really take.\n{}",
        offenders.join("\n")
    );
}

#[test]
fn every_file_that_draws_a_dialog_has_a_spill_test() {
    let files = app_files();
    let mut missing = Vec::new();
    for (path, text) in &files {
        if draws_a_dialog(text) && !COVERED.contains(&path.as_str()) {
            missing.push(path.clone());
        }
    }
    assert!(
        missing.is_empty(),
        "these files draw a dialog with no spill test: add one to \
         `crates/loricad-app/src/app/dynamic_tests/dialog_spill/` (open the dialog, every tab \
         of it, and check `keeps_to_its_width`), then list the file in `COVERED` in \
         tests/dialog_spill_cover.rs.\n{}",
        missing.join("\n")
    );
    let stale: Vec<&&str> = COVERED
        .iter()
        .filter(|covered| {
            !files
                .iter()
                .any(|(path, text)| path == **covered && draws_a_dialog(text))
        })
        .collect();
    assert!(
        stale.is_empty(),
        "these files in `COVERED` no longer draw a dialog: take them off the list.\n{stale:?}"
    );
}
