use loricad_content::lcblock::BlockFile;
use loricad_content::library::CaptureRequest;

use super::*;
use crate::library_cmd_tests::drawing_with_box;
use crate::picker::Cleared;
use crate::picker::{Script, ScriptedPicker};

fn with_picker(state: &mut AppState) -> Script {
    let script = Script::default();
    state.picker = Box::new(ScriptedPicker(script.clone()));
    script
}

#[test]
fn a_drawing_block_is_exported_to_a_block_file_and_the_drawing_is_unchanged() {
    let dir = tempfile::tempdir().expect("dir");
    let mut state = drawing_with_box(&dir.path().join("lib"), 2.0);
    let script = with_picker(&mut state);
    let path = dir.path().join("Crate.lcblock");
    script.will_save_to(Some(path.clone()));
    let revision = state.session().revision();
    let said = state.export_block(Exported::Drawing("Box".into()), Cleared::for_test());
    assert_eq!(
        said.as_deref(),
        Some("Block \"Box\" exported to Crate.lcblock.")
    );
    let file = BlockFile::load(&path).expect("the file");
    assert_eq!(file.name(), "Box");
    assert_eq!(file.definition().expect("def").entities.len(), 1);
    assert_eq!(script.suggested(), ["Box.lcblock"]);
    assert_eq!(script.filters(), ["LoriCAD block | AutoCAD DXF"]);
    assert_eq!(state.session().revision(), revision);
}

#[test]
fn a_dxf_name_writes_a_dxf_and_a_bare_name_gets_lcblock() {
    let dir = tempfile::tempdir().expect("dir");
    let mut state = drawing_with_box(&dir.path().join("lib"), 2.0);
    let script = with_picker(&mut state);
    script.will_save_to(Some(dir.path().join("Box.DXF")));
    script.will_save_to(Some(dir.path().join("Bare")));
    state.export_block(Exported::Drawing("Box".into()), Cleared::for_test());
    state.export_block(Exported::Drawing("Box".into()), Cleared::for_test());
    let dxf = std::fs::read(dir.path().join("Box.DXF")).expect("the DXF");
    assert!(String::from_utf8_lossy(&dxf).contains("BLOCK"));
    assert!(dir.path().join("Bare.lcblock").exists());
}

#[test]
fn a_library_block_is_exported_and_cancelling_writes_nothing() {
    let dir = tempfile::tempdir().expect("dir");
    let mut state = drawing_with_box(&dir.path().join("lib"), 2.0);
    let document = state.session().document().clone();
    let library = &state.defaults().library;
    let id = library
        .with(|lib| {
            let block = document.block_named("Box").expect("Box").id;
            lib.capture(&document, block, &CaptureRequest::default(), 0)
        })
        .expect("library")
        .expect("added")
        .id;
    let script = with_picker(&mut state);
    assert_eq!(
        state.export_block(Exported::Library(id), Cleared::for_test()),
        None
    );
    let path = dir.path().join("FromLib.lcblock");
    script.will_save_to(Some(path.clone()));
    state.export_block(Exported::Library(id), Cleared::for_test());
    assert_eq!(BlockFile::load(&path).expect("the file").name(), "Box");
}

#[test]
fn a_missing_block_or_a_wrong_extension_is_said() {
    let dir = tempfile::tempdir().expect("dir");
    let mut state = drawing_with_box(&dir.path().join("lib"), 2.0);
    let script = with_picker(&mut state);
    let said = state.export_block(Exported::Drawing("Nope".into()), Cleared::for_test());
    assert_eq!(said.as_deref(), Some("Block \"Nope\" not found."));
    script.will_save_to(Some(dir.path().join("Box.txt")));
    let said = state.export_block(Exported::Drawing("Box".into()), Cleared::for_test());
    assert!(said.is_some_and(|s| s.contains(".lcblock")));
    assert!(!dir.path().join("Box.txt").exists());
}
