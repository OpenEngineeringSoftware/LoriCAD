use std::path::PathBuf;

use loricad_core::{ImageEntity, Point, RasterImageDef, RasterImageDefId, RasterResolutionUnits};
use tempfile::TempDir;

use super::super::{system, Paste};
use super::*;
use crate::state::AppState;

fn line() -> Entity {
    Entity::Line {
        start: Point::new(0.0, 0.0),
        end: Point::new(50.0, 50.0),
    }
}

/// A drawing saved in `sheets`, showing `images/logo.png` by a relative path,
/// with a line over it.
fn drawing() -> (TempDir, AppState) {
    let dir = tempfile::tempdir().unwrap();
    let mut state = AppState::new();
    state.docs[0].path = Some(dir.path().join("sheets").join("a.lcad"));
    let def = RasterImageDef {
        id: RasterImageDefId(1),
        name: "logo".to_owned(),
        path: "../images/logo.png".to_owned(),
        size_px: (10, 20),
        pixel_size: (1.0, 1.0),
        loaded: true,
        resolution_units: RasterResolutionUnits::None,
    };
    state.perform(loricad_commands::SetRasterDefinitions::new(vec![def], 2));
    let (at, u, v) = (
        Point::new(0.0, 0.0),
        Point::new(1.0, 0.0),
        Point::new(0.0, 1.0),
    );
    let image = ImageEntity::new(RasterImageDefId(1), at, u, v, (10, 20)).unwrap();
    state.add_entity(Entity::Image(Box::new(image)));
    state.add_entity(line());
    (dir, state)
}

fn document(state: &AppState) -> &Document {
    state.session().document()
}

fn copy_all(state: &mut AppState) {
    state.select_all();
    let ids: Vec<_> = state.selection().iter().copied().collect();
    assert!(state.copy_to_clipboard(&ids, None));
}

fn paths(state: &AppState) -> Vec<String> {
    (document(state).raster_defs().iter())
        .map(|d| d.path.replace('\\', "/"))
        .collect()
}

fn pictures(state: &AppState) -> usize {
    document(state).raster_use_counts().values().sum()
}

#[test]
fn a_picture_pasted_in_its_own_drawing_shares_its_definition_and_stays_behind() {
    let (_dir, mut state) = drawing();
    copy_all(&mut state);
    state.paste_clipboard(Paste::At);
    state.settle_command();
    state.answer_point(Point::new(100.0, 0.0));
    state.settle_command();
    assert_eq!((pictures(&state), paths(&state).len()), (2, 1));
    assert!(document(&state).pictures_over_lines(None).is_empty());
    assert_eq!(document(&state).validate(), Ok(()));
    state.undo();
    assert_eq!((pictures(&state), document(&state).len()), (1, 2));
}

#[test]
fn a_picture_alone_is_pasted_behind_the_lines() {
    let (_dir, mut state) = drawing();
    let picture = document(&state).objects()[0].id;
    assert!(state.copy_to_clipboard(&[picture], None));
    state.paste_clipboard(Paste::Original);
    assert_eq!(pictures(&state), 2);
    assert!(document(&state).pictures_over_lines(None).is_empty());
    state.undo();
    assert_eq!(pictures(&state), 1);
}

#[test]
fn in_another_drawing_the_path_is_written_for_its_folder() {
    let (dir, mut state) = drawing();
    copy_all(&mut state);
    // As another window reads it: from the system clipboard.
    let text = system::read().unwrap();
    let mut other = AppState::new();
    system::write(&text);
    other.paste_clipboard(Paste::Original);
    let full: PathBuf = dir.path().join("images").join("logo.png");
    assert_eq!(
        paths(&other),
        [full.to_string_lossy().replace('\\', "/")],
        "a drawing never saved has no folder to start from"
    );

    let mut saved = AppState::new();
    saved.docs[0].path = Some(dir.path().join("sent").join("b.lcad"));
    system::write(&text);
    saved.paste_clipboard(Paste::Original);
    assert_eq!(paths(&saved), ["../images/logo.png"]);
    assert_eq!(pictures(&saved), 1);
    assert_eq!(document(&saved).validate(), Ok(()));
}

#[test]
fn pasted_as_a_block_the_picture_goes_into_it_and_explodes_behind_the_lines() {
    let (_dir, mut state) = drawing();
    copy_all(&mut state);
    state.paste_clipboard(Paste::Block);
    state.settle_command();
    state.answer_point(Point::new(100.0, 0.0));
    state.settle_command();
    assert_eq!((pictures(&state), paths(&state).len()), (2, 1));
    assert_eq!(document(&state).blocks()[0].entities.len(), 2);
    assert_eq!(document(&state).validate(), Ok(()));

    let reference = document(&state).objects().last().unwrap().id;
    state.click_select(Some(reference), false);
    state.start_command("Explode", crate::explode::explode_objects);
    state.settle_command();
    assert_eq!((pictures(&state), document(&state).len()), (3, 4));
    assert!(document(&state).pictures_over_lines(None).is_empty());
    let first = &document(&state).objects()[0];
    assert!(matches!(first.entity, Entity::Image(_)), "behind the line");
}

#[test]
fn a_block_with_a_picture_takes_it_to_another_drawing() {
    let (dir, mut state) = drawing();
    copy_all(&mut state);
    state.paste_clipboard(Paste::Block);
    state.settle_command();
    state.answer_point(Point::new(100.0, 0.0));
    state.settle_command();
    let reference = document(&state).objects().last().unwrap().id;
    assert!(state.copy_to_clipboard(&[reference], None));
    let mut other = AppState::new();
    other.docs[0].path = Some(dir.path().join("sent").join("b.lcad"));
    other.paste_clipboard(Paste::Original);
    assert_eq!(paths(&other), ["../images/logo.png"]);
    assert_eq!((pictures(&other), document(&other).len()), (1, 1));
    assert_eq!(document(&other).validate(), Ok(()));
}
