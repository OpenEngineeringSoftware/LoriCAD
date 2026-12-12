//! This drawing's definitions of a kind: those the open drawing has, each
//! with its picture, what uses it, and how it stands against the built-in
//! one and the library's of its name. One can be added to the top of My ...
//! in the drawing's unit. A name that is taken (built in, or a library one
//! with another pattern) is asked about in the status line, as an import
//! asks: add it under a new name (`NAME_2`), replace the library's (the old
//! one goes to the Trash), or leave it. A built-in name is only ever added
//! under a new name.

use eframe::egui;
use loricad_content::library::{Library, LibraryError, Stored};
use loricad_core::Document;
use loricad_ui::i18n::tr;
use loricad_ui::Theme;
use rust_i18n::t;

use super::super::actions::Action;
use super::super::import::ImportTaken;
use super::super::{Env, Window};
use super::pane::unit_name;
use super::{fill, find_built_in, Chosen, Item, ShelfAction, ShelfKind};
use crate::content_library::now;

/// Whether the library or the built-in ones have a definition of the name,
/// and whether it draws the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kin {
    New,
    BuiltIn { same: bool },
    Library { same: bool },
}

impl Kin {
    /// The built-in or library one draws the same: nothing to add.
    fn known(self) -> bool {
        matches!(
            self,
            Kin::BuiltIn { same: true } | Kin::Library { same: true }
        )
    }
}

/// What the details say of a definition of the drawing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    /// What uses it, as the kind words it (translated).
    pub uses: String,
    pub kin: Kin,
}

/// How `def` stands against the built-in definitions and the library's,
/// and the description of the one it matches.
pub fn kin_of<K: ShelfKind>(def: &K::Def, lib: Option<&Library>) -> (Kin, String) {
    let known = |other: &K::Def| {
        let same = K::same(def, other);
        let description = if same {
            other.description().to_owned()
        } else {
            String::new()
        };
        (same, description)
    };
    if let Some(b) = find_built_in::<K>(def.name()) {
        let (same, description) = known(&b);
        return (Kin::BuiltIn { same }, description);
    }
    match lib.and_then(|l| l.find_live::<K::Def>(def.name())) {
        Some(mine) => {
            let (same, description) = known(&mine);
            (Kin::Library { same }, description)
        }
        None => (Kin::New, String::new()),
    }
}

/// The drawing's definition `name` (any case).
fn drawn<K: ShelfKind>(doc: &Document, name: &str) -> Option<(K::Def, String)> {
    K::of_drawing(doc)
        .into_iter()
        .find(|(d, _)| d.name().eq_ignore_ascii_case(name))
}

/// `def` with the description of the one it matches when it has none.
fn described<K: ShelfKind>(mut def: K::Def, description: String) -> K::Def {
    if def.description().is_empty() {
        def.set_description(description);
    }
    def
}

fn to_item<K: ShelfKind>(def: K::Def, uses: String, lib: Option<&Library>) -> Item<K::Def> {
    let (kin, description) = kin_of::<K>(&def, lib);
    Item {
        chosen: Chosen::Drawing(def.name().to_owned()),
        def: described::<K>(def, description),
        favourite: false,
        drawn: Some(Drawn { uses, kin }),
    }
}

pub fn items<K: ShelfKind>(doc: &Document, lib: Option<&Library>) -> Vec<Item<K::Def>> {
    K::of_drawing(doc)
        .into_iter()
        .map(|(def, uses)| to_item::<K>(def, uses, lib))
        .collect()
}

pub(super) fn item<K: ShelfKind>(
    doc: &Document,
    lib: Option<&Library>,
    name: &str,
) -> Option<Item<K::Def>> {
    drawn::<K>(doc, name).map(|(def, uses)| to_item::<K>(def, uses, lib))
}

/// The button that adds a definition of the drawing to the library; true
/// when it was clicked.
pub(super) fn add_button<K: ShelfKind>(
    ui: &mut egui::Ui,
    item: &Item<K::Def>,
    actions: &mut Vec<Action>,
) -> bool {
    let known = item.drawn.as_ref().is_some_and(|d| d.kin.known());
    let add = ui.add_enabled(!known, egui::Button::new(t!("Add to library")));
    if add.clicked() {
        let name = item.def.name().to_owned();
        actions.push(K::act(ShelfAction::AddFromDrawing(name, None)));
    }
    add.clicked()
}

/// What came of adding one definition.
enum Added {
    Said(String),
    /// The name is taken: ask (`true` when it is a built-in one's).
    Ask(bool),
}

impl Window {
    /// The details of a definition of the drawing.
    pub(super) fn shelf_drawn_facts<K: ShelfKind>(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        item: &Item<K::Def>,
        actions: &mut Vec<Action>,
    ) {
        let Some(drawn) = &item.drawn else { return };
        let words = &K::WORDS;
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(item.def.name())
                    .size(theme.font_size_heading)
                    .color(theme.colors.text),
            );
            ui.weak(K::facts(&item.def));
        });
        if !item.def.description().is_empty() {
            ui.label(item.def.description());
        }
        let stands = match drawn.kin {
            Kin::New => t!("Not in the library.").into_owned(),
            Kin::BuiltIn { same: true } => tr(words.built_in_same).into_owned(),
            Kin::BuiltIn { same: false } => tr(words.built_in_differs).into_owned(),
            Kin::Library { same: true } => t!("In the library.").into_owned(),
            Kin::Library { same: false } => tr(words.library_differs).into_owned(),
        };
        ui.label(stands);
        ui.weak(&drawn.uses);
        ui.weak(t!(
            "Sizes in %{unit}, the drawing's unit.",
            unit = unit_name(K::metric(&item.def))
        ));
        ui.horizontal(|ui| add_button::<K>(ui, item, actions));
    }

    /// The question about the first definition waiting, in the status
    /// line; true when it is shown.
    pub(in crate::content_manager) fn shelf_waiting<K: ShelfKind>(
        &self,
        ui: &mut egui::Ui,
        actions: &mut Vec<Action>,
    ) -> bool {
        let Some((name, built_in)) = K::state_ref(self).waiting.first() else {
            return false;
        };
        let words = &K::WORDS;
        let question = if *built_in {
            words.built_in_taken
        } else {
            words.library_taken
        };
        ui.label(fill(question, &[("name", name)]));
        let mut answers = vec![ImportTaken::KeepBoth];
        if !built_in {
            answers.push(ImportTaken::Replace);
        }
        for how in answers {
            if ui.button(tr(how.label())).clicked() {
                let add = ShelfAction::AddFromDrawing(name.clone(), Some(how));
                actions.push(K::act(add));
            }
        }
        if ui.button(t!("Cancel")).clicked() {
            actions.push(K::act(ShelfAction::DropWaiting));
        }
        true
    }

    /// Adds the drawing's definition `name` to the top of My ..., saying how
    /// it went; with `how` unset a taken name waits for the user's answer.
    pub(super) fn add_shelf_from_drawing<K: ShelfKind>(
        &mut self,
        env: &Env,
        name: &str,
        how: Option<ImportTaken>,
    ) {
        let state = K::state(self);
        state.waiting.retain(|(n, _)| n != name);
        match self.add_shelf_drawn::<K>(env, name, how) {
            Added::Said(said) => self.status = said,
            Added::Ask(built_in) => {
                K::state(self).waiting.push((name.to_owned(), built_in));
                self.status.clear();
            }
        }
    }

    fn add_shelf_drawn<K: ShelfKind>(
        &mut self,
        env: &Env,
        name: &str,
        how: Option<ImportTaken>,
    ) -> Added {
        let words = &K::WORDS;
        let Some((def, _)) = drawn::<K>(env.document, name) else {
            return Added::Said(fill(words.not_in_drawing, &[("name", name)]));
        };
        if let Some(why) = K::not_storable(&def) {
            return Added::Said(format!("{name}: {why}"));
        }
        let result = env.library.with(|lib| -> Result<Added, LibraryError> {
            let (kin, description) = kin_of::<K>(&def, Some(lib));
            let how = match (kin, how) {
                (Kin::BuiltIn { same: true }, _) => {
                    return Ok(Added::Said(fill(words.nothing_to_add, &[("name", name)])));
                }
                (Kin::Library { same: true }, _) => {
                    let s = t!("\"%{name}\" is in the library already.", name = name);
                    return Ok(Added::Said(s.into()));
                }
                (Kin::BuiltIn { .. }, None) => return Ok(Added::Ask(true)),
                (Kin::Library { .. }, None) => return Ok(Added::Ask(false)),
                // A built-in name is never replaced.
                (Kin::BuiltIn { .. }, Some(_)) => ImportTaken::KeepBoth,
                (_, how) => how.unwrap_or_default(),
            };
            let def = described::<K>(def, description);
            let metric = K::metric(&def);
            let one = std::slice::from_ref(&def);
            let report = lib.add_shelved(one, "", metric, how.policy(), now())?;
            Ok(Added::Said(
                match (report.added.first(), report.skipped.first()) {
                    (Some(added), _) => fill(words.added, &[("name", added)]),
                    (None, Some((_, why))) => format!("{name}: {why}"),
                    (None, None) => String::new(),
                },
            ))
        });
        match result {
            Ok(Ok(added)) => added,
            Ok(Err(error)) | Err(error) => Added::Said(crate::content_library::error_text(&error)),
        }
    }
}
