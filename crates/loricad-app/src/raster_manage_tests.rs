use std::path::PathBuf;

use loricad_core::{Entity, RasterImageDefId};
use tempfile::TempDir;

use crate::state::AppState;

/// A PNG of this size in a new folder, and its path as typed.
fn picture(dir: &TempDir, name: &str, width: u32, height: u32) -> String {
    let path: PathBuf = dir.path().join(name);
    image::RgbaImage::from_pixel(width, height, image::Rgba([10, 20, 30, 255]))
        .save(&path)
        .unwrap();
    path.to_string_lossy().replace('\\', "/")
}

/// A drawing with two pictures of one file.
fn drawing() -> (AppState, TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let typed = picture(&dir, "plan.png", 10, 8);
    let mut state = AppState::new();
    for at in ["0,0", "20,0"] {
        state.start_command("-IMAGE", crate::image_cmd::image_attach_line);
        state.settle_command();
        for answer in [typed.as_str(), at, "1", "0"] {
            state.cmd_submit(answer);
            state.settle_command();
        }
    }
    (state, dir, typed)
}

fn pictures(state: &AppState) -> usize {
    state
        .session()
        .document()
        .objects()
        .iter()
        .filter(|o| matches!(o.entity, Entity::Image(_)))
        .count()
}

const ID: RasterImageDefId = RasterImageDefId(1);

#[test]
fn unloading_and_loading_are_one_undo_step_each() {
    let (mut state, _dir, _) = drawing();
    state.image_set_loaded(ID, false);
    assert!(!state.session().document().raster_def(ID).unwrap().loaded);
    assert_eq!(pictures(&state), 2, "the pictures stay");
    state.image_set_loaded(ID, false);
    state.undo();
    assert!(
        state.session().document().raster_def(ID).unwrap().loaded,
        "the second unload did nothing, so one undo brings it back"
    );
    state.image_reload(ID);
    assert!(state.session().document().raster_def(ID).unwrap().loaded);
    assert_eq!(state.session().document().validate(), Ok(()));
}

#[test]
fn detaching_removes_the_definition_and_every_picture_in_one_step() {
    let (mut state, _dir, _) = drawing();
    assert_eq!(state.image_detach(ID), Ok(()));
    let doc = state.session().document();
    assert!(doc.raster_defs().is_empty());
    assert_eq!(pictures(&state), 0);
    assert_eq!(doc.validate(), Ok(()));
    state.undo();
    assert_eq!(pictures(&state), 2);
    assert_eq!(state.session().document().raster_defs().len(), 1);
    assert_eq!(state.session().document().validate(), Ok(()));
}

#[test]
fn a_picture_a_block_holds_is_not_detached() {
    let (mut state, _dir, _) = drawing();
    let doc = state.session().document();
    let id = loricad_core::BlockId(doc.next_block_id());
    let title = loricad_core::BlockDef::from_objects(
        id,
        "Title",
        loricad_core::Point::new(0.0, 0.0),
        doc.objects(),
    );
    let blocks = doc.redefined_blocks(title).unwrap().blocks;
    state.perform(loricad_commands::SetBlocks::new("Block", blocks));
    let held = state.image_detach(ID).unwrap_err();
    assert_eq!(held.0, ["Title"]);
    assert_eq!(pictures(&state), 2);
    assert_eq!(state.session().document().raster_defs().len(), 1);
}

#[test]
fn a_new_path_of_the_same_size_is_taken_and_undoes() {
    let (mut state, dir, old) = drawing();
    let other = picture(&dir, "other.png", 10, 8);
    assert_eq!(state.image_set_path(ID, &other), Ok(()));
    let path = state
        .session()
        .document()
        .raster_def(ID)
        .unwrap()
        .path
        .clone();
    assert!(path.ends_with("other.png"), "{path}");
    state.undo();
    let back = state
        .session()
        .document()
        .raster_def(ID)
        .unwrap()
        .path
        .clone();
    assert!(back.ends_with("plan.png"), "{back} for {old}");
}

#[test]
fn a_new_path_of_another_size_or_not_a_picture_is_refused() {
    let (mut state, dir, _) = drawing();
    let bigger = picture(&dir, "bigger.png", 20, 8);
    let why = state.image_set_path(ID, &bigger).unwrap_err();
    assert!(why.contains("20 x 8") && why.contains("10 x 8"), "{why}");
    let text = dir.path().join("notes.png");
    std::fs::write(&text, "not a picture").unwrap();
    assert!(state
        .image_set_path(ID, &text.to_string_lossy().replace('\\', "/"))
        .is_err());
    assert!(state.image_set_path(ID, "").is_err());
    let path = state
        .session()
        .document()
        .raster_def(ID)
        .unwrap()
        .path
        .clone();
    assert!(path.ends_with("plan.png"), "{path}");
}
