//! The unit an import puts the blocks in.

use super::super::actions::Action;
use super::super::tests::{apply, frame};
use super::{picking, save_drawing};
use crate::library_cmd_tests::{app_with_library, drawing_with_box};

#[test]
fn a_unit_chosen_on_import_is_given_to_the_blocks_and_those_they_nest() {
    use super::import::ImportMode;
    use loricad_core::InsertUnits;
    let dir = tempfile::tempdir().expect("temp dir");
    let lib_dir = dir.path().join("lib");
    let mut maker = drawing_with_box(&lib_dir, 5.0);
    maker.add_entity(loricad_core::Entity::Rectangle {
        min: loricad_core::Point::new(0.0, 0.0),
        max: loricad_core::Point::new(3.0, 3.0),
    });
    let file = save_drawing(&maker, dir.path(), "plant.lcad");
    let mut state = app_with_library(&lib_dir);
    let cm = InsertUnits::from_code(5).expect("cm");
    let metres = InsertUnits::from_code(6).expect("m");
    picking(&mut state, Some(file.clone()));
    let mut win = std::mem::take(&mut state.command_dialogs.content);
    let draft = win.import.as_mut().expect("offered");
    assert!(draft.file_unit().is_some(), "the box has one unit");
    draft.unit = Some(cm);
    assert!(frame(&mut win, &state).is_empty(), "the window draws");
    apply(&mut win, &state, vec![Action::RunImport]);
    assert!(win.import.is_none(), "{}", win.status);
    state.command_dialogs.content = win;
    picking(&mut state, Some(file));
    let mut win = std::mem::take(&mut state.command_dialogs.content);
    let draft = win.import.as_mut().expect("offered");
    draft.mode = ImportMode::Whole;
    draft.unit = Some(metres);
    apply(&mut win, &state, vec![Action::RunImport]);
    assert!(win.import.is_none(), "{}", win.status);
    let units = state
        .defaults()
        .library
        .with(|l| {
            let mut found: Vec<(String, InsertUnits)> = l
                .blocks()
                .iter()
                .map(|b| (b.name.clone(), b.unit))
                .collect();
            let plant = l.blocks().iter().find(|b| b.name == "plant").map(|b| b.id);
            let (doc, _) = l.source(plant.expect("imported")).expect("its drawing");
            found.extend(
                doc.blocks()
                    .iter()
                    .map(|b| (format!("in {}", b.name), b.unit)),
            );
            found.sort_by(|a, b| a.0.cmp(&b.0));
            found
        })
        .expect("opens");
    assert_eq!(
        units,
        [
            ("Box".to_owned(), cm),
            ("in Box".to_owned(), metres),
            ("in plant".to_owned(), metres),
            ("plant".to_owned(), metres),
        ]
    );
}
