//! Importing a folder: each file one block, its subfolders folders of the
//! library.

use super::super::actions::Action;
use super::super::tests::{apply, frame, names};
use super::save_drawing;
use crate::library_cmd_tests::{app_with_library, drawing_with_box};
use crate::state::AppState;

/// A folder `Parts` holding `plate.lcad`, `Screws/bolt.lcad`, a drawing
/// with nothing in it and a file that is not a drawing.
fn parts_folder(dir: &std::path::Path, lib_dir: &std::path::Path) -> std::path::PathBuf {
    let root = dir.join("Parts");
    std::fs::create_dir_all(root.join("Screws")).expect("folders");
    let mut maker = drawing_with_box(lib_dir, 5.0);
    maker.add_entity(loricad_core::Entity::Rectangle {
        min: loricad_core::Point::new(0.0, 0.0),
        max: loricad_core::Point::new(3.0, 3.0),
    });
    save_drawing(&maker, &root, "plate.lcad");
    save_drawing(&maker, &root.join("Screws"), "bolt.lcad");
    save_drawing(&app_with_library(lib_dir), &root, "empty.lcad");
    std::fs::write(root.join("broken.dxf"), "not a drawing").expect("writes");
    std::fs::write(root.join("notes.txt"), "not offered").expect("writes");
    root
}

/// Picks `root` in the Import menu's "A folder..." and waits for the reading.
fn picking_folder(state: &mut AppState, root: std::path::PathBuf) -> super::Window {
    use crate::picker::{Script, ScriptedPicker};
    let script = Script::default();
    state.picker = Box::new(ScriptedPicker(script.clone()));
    script.will_pick_folder(Some(root));
    state.pick_folder_to_import(None);
    let mut win = std::mem::take(&mut state.command_dialogs.content);
    let draft = win.import.as_mut().expect("offered");
    draft.folder.as_mut().expect("a folder").finish_reading();
    win
}

fn folder_of(state: &AppState, name: &str) -> String {
    state
        .defaults()
        .library
        .with(|l| l.blocks().into_iter().find(|b| b.name == name))
        .expect("opens")
        .map(|b| b.folder)
        .unwrap_or_default()
}

#[test]
fn each_file_of_a_folder_becomes_a_block_and_its_subfolders_library_folders() {
    let dir = tempfile::tempdir().expect("temp dir");
    let lib_dir = dir.path().join("lib");
    let root = parts_folder(dir.path(), &lib_dir);
    let mut state = app_with_library(&lib_dir);
    let mut win = picking_folder(&mut state, root);
    let draft = win.import.as_ref().expect("offered");
    assert_eq!(draft.blocks_folder, "Parts", "named after the folder");
    let read = draft.folder.as_ref().expect("a folder");
    let paths: Vec<&str> = read.items.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(
        paths,
        ["plate.lcad", "Screws/bolt.lcad"],
        "its own files first"
    );
    let refused: Vec<&str> = read.refused.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(refused, ["broken.dxf", "empty.lcad"]);
    assert!(read.refused[1].1.contains("nothing in model space"));
    assert_eq!(draft.notes().len(), 2, "each file not imported is said");
    assert!(frame(&mut win, &state).is_empty(), "the window draws");

    apply(&mut win, &state, vec![Action::RunImport]);
    assert!(win.import.is_none(), "{}", win.status);
    assert!(
        win.status.contains("Imported 2 blocks into Parts"),
        "{}",
        win.status
    );
    let mut got = names(&state);
    got.sort();
    assert_eq!(
        got,
        ["bolt", "plate"],
        "the blocks they nest come inside them"
    );
    assert_eq!(folder_of(&state, "plate"), "Parts");
    assert_eq!(folder_of(&state, "bolt"), "Parts/Screws");
}

#[test]
fn without_subfolders_only_the_folders_own_files_are_imported() {
    let dir = tempfile::tempdir().expect("temp dir");
    let lib_dir = dir.path().join("lib");
    let root = parts_folder(dir.path(), &lib_dir);
    let mut state = app_with_library(&lib_dir);
    let mut win = picking_folder(&mut state, root);
    let draft = win.import.as_mut().expect("offered");
    draft.folder.as_mut().expect("a folder").subfolders = false;
    draft.blocks_folder = String::new();
    apply(&mut win, &state, vec![Action::RunImport]);
    assert!(win.import.is_none(), "{}", win.status);
    assert_eq!(names(&state), ["plate"]);
    assert_eq!(folder_of(&state, "plate"), "");
}

#[test]
fn a_name_taken_is_left_out_and_said_or_kept_under_a_new_name() {
    use super::super::import::ImportTaken;
    let dir = tempfile::tempdir().expect("temp dir");
    let lib_dir = dir.path().join("lib");
    let root = parts_folder(dir.path(), &lib_dir);
    let mut state = app_with_library(&lib_dir);
    let mut win = picking_folder(&mut state, root.clone());
    apply(&mut win, &state, vec![Action::RunImport]);

    // The same folder again: nothing new, and the window stays to choose.
    let mut win = picking_folder(&mut state, root.clone());
    apply(&mut win, &state, vec![Action::RunImport]);
    assert!(win.import.is_some(), "nothing was imported");
    assert!(win.status.contains("Not imported"), "{}", win.status);
    win.import.as_mut().expect("kept").taken = ImportTaken::KeepBoth;
    apply(&mut win, &state, vec![Action::RunImport]);
    let mut got = names(&state);
    got.sort();
    assert_eq!(got, ["bolt", "bolt_2", "plate", "plate_2"]);
}

#[test]
fn with_nothing_ticked_nothing_is_imported_and_the_window_stays() {
    let dir = tempfile::tempdir().expect("temp dir");
    let lib_dir = dir.path().join("lib");
    let root = parts_folder(dir.path(), &lib_dir);
    let mut state = app_with_library(&lib_dir);
    let mut win = picking_folder(&mut state, root);
    let read = win.import.as_mut().and_then(|d| d.folder.as_mut());
    read.expect("a folder")
        .items
        .iter_mut()
        .for_each(|i| i.on = false);
    apply(&mut win, &state, vec![Action::RunImport]);
    assert!(win.import.is_some() && names(&state).is_empty());
}
