use std::path::PathBuf;

use loricad_content::library::NameTaken;
use loricad_core::linetype::stock;
use loricad_core::{LinetypeTable, StrokeElement};

use super::*;
use crate::picker::{Script, ScriptedPicker};

fn draft() -> Draft {
    Draft {
        table: LinetypeTable::default(),
        scale: 1.0,
        selected: None,
        load: None,
    }
}

const FILE: &str = "*FENCE,A fence\nA,2,-1\n\
                    *DASHED,Dashed, imperial\nA,.5,-.25\n\
                    *GAS_LINE,Gas\nA,.5,-.2,[\"GAS\",STANDARD,S=.1],-.25\n\
                    *BAD,No good\nA,x,-1\n";

/// A `.lin` file in the temporary folder, and the state with a scripted
/// picker that will pick it.
fn state_picking(name: &str, bytes: &[u8]) -> (AppState, Script, PathBuf) {
    let path = std::env::temp_dir().join(format!("loricad-{name}-{}.lin", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    let script = Script::default();
    script.will_open_file(Some(path.clone()));
    let mut state = AppState::new();
    state.picker = Box::new(ScriptedPicker(script.clone()));
    (state, script, path)
}

fn tick_all(load: &mut LoadState) {
    load.ticked.fill(true);
}

#[test]
fn the_stock_library_is_offered_unticked() {
    let load = LoadState::stock(true);
    assert_eq!(load.offers.len(), stock::LIBRARY.len());
    assert!(load.ticked.iter().all(|t| !t));
    assert_eq!(load.source, "Stock library");
}

#[test]
fn a_file_offers_what_it_holds_and_says_what_it_could_not_read() {
    let load = LoadState::from_file("mine.lin", FILE.as_bytes());
    let names: Vec<_> = load.offers.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["FENCE", "DASHED", "GAS_LINE"]);
    assert_eq!(load.source, "mine.lin");
    assert_eq!(load.unreadable.len(), 1);
    assert!(
        load.unreadable[0].starts_with("BAD (line 7)"),
        "{:?}",
        load.unreadable
    );
    assert_eq!(load.dashes_only, 1);
}

#[test]
fn choosing_a_file_asks_for_a_lin_file_and_offers_it() {
    let (mut state, script, path) = state_picking("choose", FILE.as_bytes());
    let mut draft = draft();
    choose_lin_file(&mut state, &mut draft, crate::picker::Cleared::for_test());
    let _ = std::fs::remove_file(&path);
    assert_eq!(
        script.file_dialogs(),
        [(
            "Select Linetype File".to_owned(),
            "Linetype files".to_owned()
        )]
    );
    let load = draft.load.expect("the file's definitions are on offer");
    assert_eq!(load.offers.len(), 3);
    assert!(load.source.starts_with("loricad-choose-"));
}

#[test]
fn cancelling_the_file_dialog_keeps_what_was_offered() {
    let script = Script::default();
    script.will_open_file(None);
    let mut state = AppState::new();
    state.picker = Box::new(ScriptedPicker(script));
    let mut draft = draft();
    draft.load = Some(LoadState::stock(true));
    choose_lin_file(&mut state, &mut draft, crate::picker::Cleared::for_test());
    assert_eq!(draft.load.unwrap().source, "Stock library");
}

#[test]
fn a_file_that_cannot_be_read_says_so_and_changes_nothing() {
    let script = Script::default();
    script.will_open_file(Some(std::env::temp_dir().join("loricad-no-such-file.lin")));
    let mut state = AppState::new();
    state.picker = Box::new(ScriptedPicker(script));
    let mut draft = draft();
    draft.load = Some(LoadState::stock(true));
    choose_lin_file(&mut state, &mut draft, crate::picker::Cleared::for_test());
    assert!(state
        .message
        .starts_with("Could not read loricad-no-such-file.lin"));
    assert_eq!(draft.load.unwrap().source, "Stock library");
}

#[test]
fn a_file_that_is_not_utf8_still_loads() {
    let mut bytes = b"*JIS_09_29,2SASEN29 ____".to_vec();
    bytes.extend_from_slice(&[0x81, 0x40]);
    bytes.extend_from_slice(b"__\r\nA,12,-3\r\n");
    let (mut state, _, path) = state_picking("sjis", &bytes);
    let mut draft = draft();
    choose_lin_file(&mut state, &mut draft, crate::picker::Cleared::for_test());
    let _ = std::fs::remove_file(&path);
    assert_eq!(draft.load.unwrap().offers[0].name, "JIS_09_29");
}

#[test]
fn only_ticked_definitions_load_and_a_same_name_is_replaced_in_place() {
    let mut draft = draft();
    let dashed = draft.table.named("DASHED").unwrap().id;
    let mut load = LoadState::from_file("mine.lin", FILE.as_bytes());
    load.ticked = vec![true, true, false];
    let before = draft.table.records().len();
    let line = load.apply(&mut draft);
    assert_eq!(line, "Loaded 1 linetype, replaced 1");
    assert_eq!(draft.table.records().len(), before + 1);
    assert!(draft.table.named("FENCE").is_some());
    assert!(draft.table.named("GAS_LINE").is_none(), "left unticked");
    let record = draft.table.get(dashed).unwrap();
    assert_eq!(
        record.elements,
        vec![StrokeElement::Dash(0.5), StrokeElement::Gap(0.25)]
    );
    assert_eq!(record.description, "Dashed, imperial");
}

#[test]
fn loading_nothing_says_so_and_loading_again_changes_nothing() {
    let mut draft = draft();
    let line = LoadState::from_file("mine.lin", FILE.as_bytes()).apply(&mut draft);
    assert_eq!(line, "Loaded 0 linetypes");
    let mut load = LoadState::from_file("mine.lin", FILE.as_bytes());
    tick_all(&mut load);
    load.apply(&mut draft);
    let after_first = draft.table.clone();
    let mut again = LoadState::from_file("mine.lin", FILE.as_bytes());
    tick_all(&mut again);
    assert_eq!(again.apply(&mut draft), "Loaded 0 linetypes");
    assert_eq!(draft.table, after_first);
}

fn shelved(name: &str, folder: &str, lin: &str, metric: bool) -> Shelved<LinetypeDef> {
    Shelved {
        id: 0,
        definition: LinetypeDef::parse(
            &format!(
                "*{name},{name} line
{lin}
"
            ),
            metric,
        )
        .unwrap(),
        folder: folder.to_owned(),
        deleted: 0,
    }
}

#[test]
fn the_stock_library_follows_the_drawings_measurement() {
    let metric = LoadState::stock(true);
    let imperial = LoadState::stock(false);
    for (mm, inch) in metric.offers.iter().zip(&imperial.offers) {
        assert_eq!(mm.elements.len(), inch.elements.len(), "{}", mm.name);
        for (a, b) in mm.elements.iter().zip(&inch.elements) {
            let same = match (*a, *b) {
                (StrokeElement::Dash(a), StrokeElement::Dash(b))
                | (StrokeElement::Gap(a), StrokeElement::Gap(b)) => (a / 25.4 - b).abs() < 1e-9,
                (StrokeElement::Dot, StrokeElement::Dot) => true,
                _ => false,
            };
            assert!(same, "{}: {a:?} against {b:?}", mm.name);
        }
    }
}

#[test]
fn my_library_is_offered_folder_by_folder_and_sized_for_the_drawing() {
    let live = vec![
        shelved("ZED", "Pipes", "A,1,-1", true),
        shelved("FENCE", "", "A,.5,-.25", false),
        shelved("ALPHA", "Pipes", "A,2,-1", true),
    ];
    let load = LoadState::library(live, true);
    assert_eq!(load.source, "My library");
    let rows: Vec<_> = load
        .offers
        .iter()
        .map(|o| (o.name.as_str(), o.folder.as_deref()))
        .collect();
    assert_eq!(
        rows,
        [
            ("FENCE", Some("")),
            ("ALPHA", Some("Pipes")),
            ("ZED", Some("Pipes"))
        ]
    );
    // FENCE was imported in inches: a metric drawing gets millimetres.
    assert_eq!(
        load.offers[0].elements,
        vec![StrokeElement::Dash(12.7), StrokeElement::Gap(6.35)]
    );
    assert!(load.ticked.iter().all(|t| !t));
}

#[test]
fn ticked_stock_and_library_linetypes_go_into_recent_but_a_files_do_not() {
    let mut library = LoadState::library(vec![shelved("FENCE", "", "A,1,-1", true)], true);
    tick_all(&mut library);
    assert_eq!(library.recent(), ["FENCE"]);
    let mut stock = LoadState::stock(true);
    stock.ticked[1] = true;
    assert_eq!(stock.recent(), [stock.offers[1].name.clone()]);
    let mut file = LoadState::from_file("mine.lin", FILE.as_bytes());
    tick_all(&mut file);
    assert!(file.recent().is_empty());
}

#[test]
fn a_library_linetype_the_drawing_has_with_another_pattern_waits_for_its_tick() {
    let mut draft = draft();
    let before = draft.table.named("DASHED").unwrap().elements.clone();
    let load = LoadState::library(vec![shelved("DASHED", "", "A,3,-3", true)], true);
    assert_eq!(load.apply(&mut draft), "Loaded 0 linetypes");
    assert_eq!(draft.table.named("DASHED").unwrap().elements, before);
}

#[test]
fn the_app_reads_the_librarys_linetypes_and_marks_them_recent() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut state = crate::library_cmd_tests::app_with_library(dir.path());
    let fence = shelved("FENCE", "", "A,1,-1", true).definition;
    let library = &state.defaults().library;
    library
        .with(|l| l.add_shelved(&[fence], "", true, NameTaken::KeepBoth, 0))
        .unwrap()
        .unwrap();
    let live = state.library_linetypes();
    assert_eq!(live.len(), 1);
    state.touch_recent_linetype("FENCE");
    let recents = state
        .defaults()
        .library
        .with(|l| l.recents_of::<LinetypeDef>().to_vec())
        .unwrap();
    assert_eq!(recents, ["fence"]);
}
