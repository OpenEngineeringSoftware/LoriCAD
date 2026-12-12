//! Linetypes in the Content Manager (issue #324): the stock ones (Built-in)
//! and the user's, imported from `.lin` files, shown through the shared
//! `shelf` code, and the drawing's own (This drawing), which can be added
//! to the library. A double-click loads the linetype into the drawing (the app
//! asks before replacing one of the same name with another pattern); it
//! does not make it current.
//!
//! A linetype with text or shape elements is kept whole in the library but
//! drawn with its dashes only, as the drawing's linetypes are.

use eframe::egui;
use loricad_core::linetype::{lin, LinetypeDef};
use loricad_core::Document;
use loricad_ui::{icons, key};
use rust_i18n::t;

use super::actions::Action;
use super::linetype_drawing;
use super::shelf::{ShelfAction, ShelfKind, ShelfPlace, ShelfState, Words};
use super::{Place, Request, Window};
use crate::linetype_ui::paint_sample;

/// The linetypes' kind.
pub struct Linetypes;

impl ShelfKind for Linetypes {
    type Def = LinetypeDef;
    const REAL_SIZE: bool = false;
    const WORDS: Words = Words {
        heading: key!("Linetypes"),
        mine: key!("My linetypes"),
        built_in: key!("Built-in linetypes"),
        favourites: key!("Favourite linetypes"),
        recent: key!("Linetypes loaded recently"),
        trash: key!("Linetypes in the Trash"),
        empty_mine: key!("Nothing here yet. Add linetypes from a .lin file with Import."),
        empty_favourites: key!("No favourites yet: pick a linetype and choose Favourite."),
        empty_recent: key!("No linetype loaded yet: the linetypes you load come here."),
        delete_folder: key!("Delete (linetypes go to the Trash)"),
        details_hint: key!(
            "Choose a linetype to see its details. Double-click a linetype to load it into the drawing."
        ),
        use_it: key!("Load into the drawing"),
        search: key!("Search linetypes"),
        import_tip: key!("Add linetypes from a .lin file"),
        import_title: key!("Import linetypes"),
        import_from: key!("Import linetypes from %{file}"),
        none_in_file: key!("%{file} has no linetypes."),
        no_match: key!("No linetype matches the search."),
        point_at: key!("Point at a linetype to read its description."),
        tick: key!("Tick the linetypes to import."),
        imported: key!("Imported %{count} linetypes into %{into}."),
        moved_to_mine: key!("Moved to My linetypes."),
        drawing: key!("Linetypes of this drawing"),
        empty_drawing: key!("This drawing has no linetype but Continuous."),
        built_in_same: key!("The built-in linetype of this name."),
        built_in_differs: key!("Its pattern differs from the built-in linetype of this name."),
        library_differs: key!("Its pattern differs from the library's linetype of this name."),
        built_in_taken: key!("\"%{name}\" is a built-in linetype's name:"),
        library_taken: key!("The library's \"%{name}\" has another pattern:"),
        nothing_to_add: key!("\"%{name}\" is the built-in linetype: nothing to add."),
        added: key!("\"%{name}\" added to My linetypes."),
        not_in_drawing: key!("This drawing has no linetype \"%{name}\"."),
        icon: icons::FORMAT_LINETYPE,
        id: "cm_linetypes",
    };

    fn built_in() -> Vec<LinetypeDef> {
        LinetypeDef::stock()
    }

    fn read_file(text: &str) -> Vec<LinetypeDef> {
        // The unit is the import window's to say; metric until then.
        let file = lin::parse(text);
        file.entries
            .iter()
            .map(|e| LinetypeDef::from_entry(e, true))
            .collect()
    }

    fn metric(def: &LinetypeDef) -> bool {
        def.metric
    }

    fn paint(
        painter: &egui::Painter,
        rect: egui::Rect,
        def: &LinetypeDef,
        color: egui::Color32,
        _true_size: bool,
    ) {
        paint_sample(painter, rect, &def.elements, color);
    }

    fn facts(def: &LinetypeDef) -> String {
        if def.complex {
            t!("dashes only: its text or shapes are not drawn yet").into_owned()
        } else {
            t!("%{count} elements", count = def.elements.len()).into_owned()
        }
    }

    fn wrap(place: ShelfPlace) -> Place {
        Place::Linetypes(place)
    }

    fn unwrap(place: &Place) -> Option<&ShelfPlace> {
        match place {
            Place::Linetypes(p) => Some(p),
            _ => None,
        }
    }

    fn act(action: ShelfAction) -> Action {
        Action::Linetype(action)
    }

    fn state(window: &mut Window) -> &mut ShelfState<LinetypeDef> {
        &mut window.linetypes
    }

    fn state_ref(window: &Window) -> &ShelfState<LinetypeDef> {
        &window.linetypes
    }

    fn use_it(name: String, replace: bool) -> Request {
        Request::LoadLinetype(name, replace)
    }

    fn pick_file() -> Request {
        Request::PickLinetypeFile
    }

    fn of_drawing(doc: &Document) -> Vec<(LinetypeDef, String)> {
        linetype_drawing::of_drawing(doc)
    }

    fn same(a: &LinetypeDef, b: &LinetypeDef) -> bool {
        linetype_drawing::same(a, b)
    }

    fn not_storable(def: &LinetypeDef) -> Option<String> {
        linetype_drawing::not_storable(def)
    }
}

/// The app's answer to [`Request::LoadLinetype`].
#[derive(Debug, PartialEq, Eq)]
pub enum Loaded {
    /// Done, or not possible: what to say.
    Said(String),
    /// The drawing has this name with another pattern: ask before replacing.
    Differs(String),
}

impl Window {
    /// Takes the app's answer to [`Request::LoadLinetype`]: says it, or
    /// asks whether to replace the drawing's linetype.
    pub fn linetype_loaded(&mut self, answer: Loaded) {
        match answer {
            Loaded::Said(said) => self.status = said,
            Loaded::Differs(name) => self.linetypes.offer = Some(name),
        }
    }
}

#[cfg(test)]
#[path = "linetype_tests.rs"]
mod tests;
