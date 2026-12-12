//! This drawing's patterns: those the open drawing's hatches use, worked
//! back from their lines (`HatchPattern::definition`), each with its picture.
//! One can hatch with it, its own lines, even when the library or the
//! built-in patterns have another of its name; and add it to My patterns,
//! from here or from hatches right-clicked in the drawing. A name that is
//! taken (built in, or a library pattern with other lines) is asked about,
//! as an import asks: add it under a new name (`NAME_2`), replace the
//! library's, or leave it.

use eframe::egui;
use loricad_content::library::{Library, LibraryError};
use loricad_core::hatch::{builtin, HatchFill, PatternDef};
use std::collections::BTreeSet;

use loricad_core::{Document, Entity, EntityId};
use loricad_ui::i18n::tr;
use loricad_ui::Theme;
use rust_i18n::t;

use super::super::actions::Action;
use super::super::import::ImportTaken;
use super::super::{Env, Window};
use super::pane::{hatch_with, unit_name};
use super::{Chosen, Item, PatternAction};
use crate::content_library::now;

/// Whether the library or the built-in patterns have a pattern of the name,
/// and whether it has the same lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kin {
    New,
    BuiltIn { same: bool },
    Library { same: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawn {
    /// How many hatches use the pattern.
    pub uses: usize,
    pub kin: Kin,
}

/// The patterns the hatches of `doc` use (in its spaces and its blocks), by
/// name, the first hatch's lines kept, with how many hatches use each. Solid
/// fills and user-defined patterns (plain parallel lines) are left out.
pub fn used_patterns(doc: &Document) -> Vec<(PatternDef, usize)> {
    let metric = doc.units().metric();
    let entities = doc.objects().iter().map(|o| &o.entity).chain(
        doc.blocks()
            .iter()
            .flat_map(|b| b.entities.iter().map(|e| &e.entity)),
    );
    let mut found: Vec<(PatternDef, usize)> = Vec::new();
    for entity in entities {
        let Entity::Hatch(h) = entity else { continue };
        let HatchFill::Pattern(p) = &h.fill else {
            continue;
        };
        let name = p.name.trim();
        if name.is_empty() || name.eq_ignore_ascii_case("SOLID") {
            continue;
        }
        let Some(def) = p.definition(metric) else {
            continue;
        };
        match found
            .iter_mut()
            .find(|(d, _)| d.name.eq_ignore_ascii_case(name))
        {
            Some((_, uses)) => *uses += 1,
            None => found.push((def, 1)),
        }
    }
    found.sort_by_key(|(d, _)| d.name.to_lowercase());
    found
}

/// The names of the patterns of the selected hatches, each once (user-defined
/// patterns and solid fills have none).
pub fn selected_pattern_names(doc: &Document, selected: &BTreeSet<EntityId>) -> Vec<String> {
    let metric = doc.units().metric();
    let mut names: Vec<String> = Vec::new();
    for id in selected {
        let Some(Entity::Hatch(h)) = doc.get(*id) else {
            continue;
        };
        let HatchFill::Pattern(p) = &h.fill else {
            continue;
        };
        let name = p.name.trim();
        let named = !name.is_empty() && !name.eq_ignore_ascii_case("SOLID");
        if named
            && p.definition(metric).is_some()
            && !names.iter().any(|n| n.eq_ignore_ascii_case(name))
        {
            names.push(name.to_owned());
        }
    }
    names
}

/// The pattern of the drawing named `name` (any case).
pub fn used_pattern(doc: &Document, name: &str) -> Option<PatternDef> {
    used_patterns(doc)
        .into_iter()
        .find(|(d, _)| d.name.eq_ignore_ascii_case(name))
        .map(|(d, _)| d)
}

/// How `def` stands against the built-in patterns and the library's, and
/// the description of the one it matches.
pub fn kin_of(def: &PatternDef, lib: Option<&Library>) -> (Kin, String) {
    let known = |other: &PatternDef| {
        let same = def.same_lines(other);
        let description = if same {
            other.description.clone()
        } else {
            String::new()
        };
        (same, description)
    };
    if let Some(b) = builtin().find(&def.name) {
        let (same, description) = known(b);
        return (Kin::BuiltIn { same }, description);
    }
    let mine = lib.and_then(|l| {
        l.patterns()
            .iter()
            .find(|p| p.name().eq_ignore_ascii_case(&def.name))
    });
    match mine {
        Some(p) => {
            let (same, description) = known(&p.definition);
            (Kin::Library { same }, description)
        }
        None => (Kin::New, String::new()),
    }
}

fn to_item(def: PatternDef, uses: usize, lib: Option<&Library>) -> Item {
    let (kin, description) = kin_of(&def, lib);
    Item {
        chosen: Chosen::Drawing(def.name.clone()),
        def: PatternDef { description, ..def },
        favourite: false,
        drawn: Some(Drawn { uses, kin }),
    }
}

pub fn items(doc: &Document, lib: Option<&Library>) -> Vec<Item> {
    used_patterns(doc)
        .into_iter()
        .map(|(def, uses)| to_item(def, uses, lib))
        .collect()
}

pub fn item(doc: &Document, lib: Option<&Library>, name: &str) -> Option<Item> {
    used_patterns(doc)
        .into_iter()
        .find(|(d, _)| d.name.eq_ignore_ascii_case(name))
        .map(|(def, uses)| to_item(def, uses, lib))
}

fn act(a: PatternAction) -> Action {
    Action::Pattern(a)
}

/// The right-click menu of a pattern of the drawing.
pub(super) fn menu(ui: &mut egui::Ui, item: &Item, actions: &mut Vec<Action>) {
    if ui.button(t!("Hatch with it")).clicked() {
        actions.push(act(hatch_with(item)));
        ui.close();
    }
    if ui.button(t!("Add to library")).clicked() {
        let name = item.def.name.clone();
        actions.push(act(PatternAction::AddFromDrawing(name, None)));
        ui.close();
    }
}

/// What came of adding one pattern.
enum Added {
    Said(String),
    /// The name is taken: ask (`true` when it is a built-in one's).
    Ask(bool),
}

impl Window {
    /// The details of a pattern of the drawing.
    pub(super) fn drawn_facts(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        item: &Item,
        actions: &mut Vec<Action>,
    ) {
        let Some(drawn) = item.drawn else { return };
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(&item.def.name)
                    .size(theme.font_size_heading)
                    .color(theme.colors.text),
            );
            ui.weak(t!("%{count} lines", count = item.def.lines.len()));
        });
        if !item.def.description.is_empty() {
            ui.label(&item.def.description);
        }
        let stands = match drawn.kin {
            Kin::New => t!("Not in the library."),
            Kin::BuiltIn { same: true } => t!("The built-in pattern of this name."),
            Kin::BuiltIn { same: false } => {
                t!("Its lines differ from the built-in pattern of this name.")
            }
            Kin::Library { same: true } => t!("In the library."),
            Kin::Library { same: false } => {
                t!("Its lines differ from the library's pattern of this name.")
            }
        };
        ui.label(stands);
        ui.weak(t!("Hatches using it: %{count}", count = drawn.uses));
        ui.weak(t!(
            "Sizes in %{unit}, the drawing's unit.",
            unit = unit_name(item.def.metric)
        ));
        let added = matches!(
            drawn.kin,
            Kin::BuiltIn { same: true } | Kin::Library { same: true }
        );
        ui.horizontal(|ui| {
            if ui.button(t!("Hatch with it")).clicked() {
                actions.push(act(hatch_with(item)));
            }
            let add = ui.add_enabled(!added, egui::Button::new(t!("Add to library")));
            if add.clicked() {
                let name = item.def.name.clone();
                actions.push(act(PatternAction::AddFromDrawing(name, None)));
            }
        });
    }

    /// The question about the first pattern waiting, in the status bar.
    pub(in crate::content_manager) fn pattern_taken_bar(
        &self,
        ui: &mut egui::Ui,
        actions: &mut Vec<Action>,
    ) -> bool {
        let Some((name, built_in)) = self.patterns.waiting.first() else {
            return false;
        };
        let question = if *built_in {
            t!("\"%{name}\" is a built-in pattern's name:", name = name)
        } else {
            t!("The library's \"%{name}\" has other lines:", name = name)
        };
        ui.label(question);
        let mut answers = vec![ImportTaken::KeepBoth];
        if !built_in {
            answers.push(ImportTaken::Replace);
        }
        for how in answers {
            if ui.button(tr(how.label())).clicked() {
                actions.push(act(PatternAction::AddFromDrawing(name.clone(), Some(how))));
            }
        }
        if ui.button(t!("Cancel")).clicked() {
            actions.push(act(PatternAction::DropWaiting));
        }
        true
    }

    /// Adds the drawing's patterns `names` to My patterns, saying how it
    /// went; a name that is taken waits for the user's answer.
    pub fn add_drawing_patterns(&mut self, names: &[String], env: &Env) {
        let mut said = Vec::new();
        for name in names {
            if self.patterns.waiting.iter().any(|(n, _)| n == name) {
                continue;
            }
            match self.add_drawn(env, name, None) {
                Added::Said(s) => said.push(s),
                Added::Ask(built_in) => self.patterns.waiting.push((name.clone(), built_in)),
            }
        }
        self.status = said.join(" ");
    }

    /// Answers the question about `name` with `how`.
    pub(super) fn answer_waiting(&mut self, env: &Env, name: &str, how: ImportTaken) {
        self.patterns.waiting.retain(|(n, _)| n != name);
        if let Added::Said(s) = self.add_drawn(env, name, Some(how)) {
            self.status = s;
        }
    }

    fn add_drawn(&mut self, env: &Env, name: &str, how: Option<ImportTaken>) -> Added {
        let Some(def) = used_pattern(env.document, name) else {
            return Added::Said(t!("This drawing has no pattern \"%{name}\".", name = name).into());
        };
        let result = env.library.with(|lib| -> Result<Added, LibraryError> {
            let (kin, description) = kin_of(&def, Some(lib));
            let how = match (kin, how) {
                (Kin::BuiltIn { same: true }, _) => {
                    let s = t!(
                        "\"%{name}\" is the built-in pattern: nothing to add.",
                        name = name
                    );
                    return Ok(Added::Said(s.into()));
                }
                (Kin::Library { same: true }, _) => {
                    let s = t!("\"%{name}\" is in the library already.", name = name);
                    return Ok(Added::Said(s.into()));
                }
                (Kin::BuiltIn { .. }, None) => return Ok(Added::Ask(true)),
                (Kin::Library { .. }, None) => return Ok(Added::Ask(false)),
                (_, how) => how.unwrap_or_default(),
            };
            let def = PatternDef { description, ..def };
            let report = lib.add_patterns(
                std::slice::from_ref(&def),
                "",
                def.metric,
                how.policy(),
                now(),
            )?;
            Ok(Added::Said(
                match (report.added.first(), report.skipped.first()) {
                    (Some(added), _) => {
                        t!("\"%{name}\" added to My patterns.", name = added).into_owned()
                    }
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

#[cfg(test)]
#[path = "drawing_tests.rs"]
mod tests;
