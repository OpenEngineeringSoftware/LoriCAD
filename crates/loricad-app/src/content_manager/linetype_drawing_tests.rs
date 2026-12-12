//! This drawing's linetypes (issue #324): which are listed and how they
//! stand, and adding them to the library (a taken name asks).

use loricad_content::library::NameTaken;
use loricad_core::linetype::LinetypeDef;
use loricad_core::{Attr, Entity, Point};

use super::super::import::ImportTaken;
use super::super::shelf::{drawing_items, Chosen, Kin, ShelfAction, ShelfPlace};
use super::super::tests::{apply, frame};
use super::super::{Linetypes, Place, View, Window};
use super::{definition, not_storable, of_drawing, same};
use crate::content_manager::actions::Action;
use crate::library_cmd_tests::app_with_library;
use crate::state::AppState;

/// In inches, as `acad.lin` writes: MINE is 0.5 dash, 0.25 gap.
const LIBRARY: &str = "*MINE,Mine\nA,.5,-.25\n\n*ODD,Odd\nA,.5,-.25\n";

fn act(a: ShelfAction) -> Vec<Action> {
    vec![Action::Linetype(a)]
}

fn lin(text: &str) -> LinetypeDef {
    LinetypeDef::parse(text, true).expect("one entry")
}

/// A library holding MINE and ODD (in inches), and a drawing with MINE
/// (the same, in millimetres), ODD (longer dashes), NEW, and a CENTER of
/// its own; one line is set to ODD.
fn drawing(dir: &std::path::Path) -> AppState {
    let mut state = app_with_library(dir);
    let defs: Vec<LinetypeDef> = loricad_core::linetype::lin::parse(LIBRARY)
        .entries
        .iter()
        .map(|e| LinetypeDef::from_entry(e, false))
        .collect();
    state
        .defaults()
        .library
        .with(|lib| lib.add_shelved(&defs, "", false, NameTaken::Cancel, 0))
        .unwrap()
        .unwrap();
    let document = state.session().document();
    let metric = document.units().metric();
    let mut table = document.linetypes().clone();
    for text in [
        "*MINE\nA,12.7,-6.35\n",
        "*ODD\nA,20,-5\n",
        "*NEW,Mine too\nA,3,-3,0,-3\n",
    ] {
        let def = lin(text);
        let elements = def.for_drawing(metric);
        table
            .load_definition(&def.name, &def.description, elements)
            .expect("loaded");
    }
    let odd_center = lin("*CENTER\nA,50,-5,5,-5\n").for_drawing(metric);
    table
        .load_definition("CENTER", "", odd_center)
        .expect("replaced");
    let odd = table.named("ODD").expect("there").id;
    state.set_linetypes(table, 1.0);
    state.add_entity(Entity::Line {
        start: Point::new(0.0, 0.0),
        end: Point::new(10.0, 0.0),
    });
    state.select_all();
    state.set_attrs(&crate::layers::AttrEdit::Linetype(Attr::Set(odd)), None);
    state
}

fn library_names(state: &AppState) -> Vec<String> {
    let mut names: Vec<String> = state
        .defaults()
        .library
        .with(|lib| {
            lib.live::<LinetypeDef>()
                .iter()
                .map(|p| p.definition.name.clone())
                .collect()
        })
        .unwrap();
    names.sort();
    names
}

fn library_def(state: &AppState, name: &str) -> LinetypeDef {
    let library = &state.defaults().library;
    library
        .with(|l| l.find_live::<LinetypeDef>(name))
        .unwrap()
        .expect("in the library")
}

#[test]
fn this_drawing_lists_its_linetypes_and_how_they_stand() {
    let dir = tempfile::tempdir().expect("temp dir");
    let state = drawing(dir.path());
    let document = state.session().document();
    let found = state
        .defaults()
        .library
        .with(|lib| drawing_items::<Linetypes>(document, Some(lib)))
        .unwrap();
    let listed: Vec<(String, Kin)> = found
        .iter()
        .map(|i| (i.def.name.clone(), i.drawn.as_ref().expect("drawn").kin))
        .collect();
    let built_in = Kin::BuiltIn { same: true };
    assert_eq!(
        listed,
        [
            ("CENTER".to_owned(), Kin::BuiltIn { same: false }),
            ("DASHDOT".to_owned(), built_in),
            ("DASHED".to_owned(), built_in),
            ("DOT".to_owned(), built_in),
            ("HIDDEN".to_owned(), built_in),
            ("MINE".to_owned(), Kin::Library { same: true }),
            ("NEW".to_owned(), Kin::New),
            ("ODD".to_owned(), Kin::Library { same: false }),
            ("PHANTOM".to_owned(), built_in),
        ]
    );
    // The library's description comes with the one that matches it, and
    // the drawing's unit is the definition's.
    let mine = &found[5];
    assert_eq!(mine.def.description, "Mine");
    assert_eq!(mine.def.metric, document.units().metric());
    let odd = of_drawing(document)
        .into_iter()
        .find(|(d, _)| d.name == "ODD")
        .expect("listed");
    assert!(odd.1.contains(": 1."), "{}", odd.1);

    let mut win = Window::default();
    win.open_on(Place::Linetypes(ShelfPlace::Drawing));
    for view in [View::Grid, View::List] {
        win.view = view;
        let chosen = Chosen::Drawing("ODD".into());
        apply(&mut win, &state, act(ShelfAction::Choose(Some(chosen))));
        frame(&mut win, &state);
    }
}

#[test]
fn units_do_not_make_a_pattern_differ() {
    let inches = LinetypeDef::parse("*A\nA,.5,-.25,0,-.25\n", false).unwrap();
    let mm = lin("*A\nA,12.7,-6.35,0,-6.35\n");
    assert!(same(&inches, &mm));
    assert!(!same(&inches, &lin("*A\nA,12.7,-6.35\n")));
    assert!(!same(&mm, &lin("*A\nA,12.7,-6.4,0,-6.35\n")));
}

#[test]
fn a_pattern_a_lin_file_cannot_hold_is_not_for_the_library() {
    use loricad_core::StrokeElement::{Dash, Gap};
    let record = |elements| loricad_core::Linetype {
        id: loricad_core::LinetypeId(20),
        name: "ODD".into(),
        description: String::new(),
        elements,
        flags: 0,
    };
    let gap_first = definition(&record(vec![Gap(1.0), Dash(2.0)]), true);
    assert!(not_storable(&gap_first).is_some());
    let one = definition(&record(vec![Dash(2.0)]), true);
    assert!(not_storable(&one).is_some());
    let fine = definition(&record(vec![Dash(2.0), Gap(1.0)]), true);
    assert_eq!(not_storable(&fine), None);
    assert_eq!(LinetypeDef::parse(&fine.to_lin(), true), Some(fine));
}

#[test]
fn a_linetype_of_the_drawing_is_added_and_a_taken_name_asks() {
    let dir = tempfile::tempdir().expect("temp dir");
    let state = drawing(dir.path());
    let metric = state.session().document().units().metric();
    let mut win = Window::default();
    win.open_on(Place::Linetypes(ShelfPlace::Drawing));
    let add = |name: &str, how| act(ShelfAction::AddFromDrawing(name.into(), how));

    apply(&mut win, &state, add("NEW", None));
    assert_eq!(library_names(&state), ["MINE", "NEW", "ODD"]);
    assert!(win.status.contains("NEW"), "{}", win.status);
    let new = library_def(&state, "NEW");
    assert_eq!(new.metric, metric, "in the drawing's unit");
    assert_eq!(new.description, "Mine too");

    // The same pattern as the built-in or the library's: nothing to add.
    for name in ["DASHED", "MINE"] {
        apply(&mut win, &state, add(name, None));
        assert!(win.linetypes.waiting.is_empty());
        assert!(win.status.contains(name), "{}", win.status);
    }
    assert_eq!(library_names(&state), ["MINE", "NEW", "ODD"]);

    // The library's ODD has another pattern: the user is asked.
    apply(&mut win, &state, add("ODD", None));
    assert_eq!(win.linetypes.waiting, [("ODD".to_owned(), false)]);
    frame(&mut win, &state);
    apply(&mut win, &state, add("ODD", Some(ImportTaken::KeepBoth)));
    assert!(win.linetypes.waiting.is_empty());
    assert_eq!(library_names(&state), ["MINE", "NEW", "ODD", "ODD_2"]);
    let ours = lin("*ODD\nA,20,-5\n");
    assert!(same(&library_def(&state, "ODD_2"), &ours));

    // Replacing: the library's ODD now has the drawing's pattern, and the
    // old one is in the Trash.
    apply(&mut win, &state, add("ODD", None));
    apply(&mut win, &state, add("ODD", Some(ImportTaken::Replace)));
    assert!(same(&library_def(&state, "ODD"), &ours));
    let trashed = state
        .defaults()
        .library
        .with(|lib| lib.trash_of::<LinetypeDef>().len())
        .unwrap();
    assert_eq!(trashed, 1);
}

#[test]
fn a_built_in_name_with_another_pattern_is_kept_under_a_new_name() {
    let dir = tempfile::tempdir().expect("temp dir");
    let state = drawing(dir.path());
    let mut win = Window::default();
    win.open_on(Place::Linetypes(ShelfPlace::Drawing));
    let add = |how| act(ShelfAction::AddFromDrawing("CENTER".into(), how));
    apply(&mut win, &state, add(None));
    assert_eq!(win.linetypes.waiting, [("CENTER".to_owned(), true)]);
    frame(&mut win, &state);
    apply(&mut win, &state, act(ShelfAction::DropWaiting));
    assert!(win.linetypes.waiting.is_empty());
    assert_eq!(library_names(&state), ["MINE", "ODD"]);
    apply(&mut win, &state, add(None));
    // A built-in name is never replaced, whatever is asked.
    apply(&mut win, &state, add(Some(ImportTaken::Replace)));
    assert_eq!(library_names(&state), ["CENTER_2", "MINE", "ODD"]);
}

#[test]
fn a_double_click_in_this_drawing_says_it_is_there_already() {
    let dir = tempfile::tempdir().expect("temp dir");
    let state = drawing(dir.path());
    let mut win = Window::default();
    win.open_on(Place::Linetypes(ShelfPlace::Drawing));
    let asked = apply(&mut win, &state, act(ShelfAction::InDrawing("NEW".into())));
    assert!(asked.is_empty());
    assert!(win.status.contains("NEW"), "{}", win.status);
}
