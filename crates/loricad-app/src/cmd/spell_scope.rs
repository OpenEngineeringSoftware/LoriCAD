//! What `SPELL` reads: which objects the user wants checked, and the text in
//! them; and the small case rule for suggestions.

use loricad_commands::{Cancelled, Editor, Options};
use loricad_core::spell::{gather, Item, Scope};
use loricad_core::EntityId;
use loricad_ui::key;

/// Which text to check, as asked.
pub(crate) enum Choice {
    Drawing,
    Space,
    Objects(Vec<EntityId>),
}

/// The objects to check: a selection already made, else what the user says.
pub(crate) fn scope_asked(ed: &mut Editor) -> Result<Choice, Cancelled> {
    if !ed.pickset().is_empty() {
        return Ok(Choice::Objects(ed.pickset().to_vec()));
    }
    let options = Options::<String>::new(key!("Check which text"))
        .keyword("Entire drawing", "E")
        .keyword("Current space", "C")
        .keyword("Objects", "O")
        .default("Entire drawing".to_owned());
    Ok(match ed.ask_keyword(options)?.as_deref() {
        Some("Current space") => Choice::Space,
        Some("Objects") => Choice::Objects(ed.get_selection(key!("Select objects"))?),
        _ => Choice::Drawing,
    })
}

pub(crate) fn items_of(ed: &Editor, choice: Choice) -> Result<Vec<Item>, Cancelled> {
    ed.read(move |doc| match &choice {
        Choice::Drawing => gather(doc, Scope::Drawing),
        Choice::Space => gather(doc, Scope::Space(doc.active_layout())),
        Choice::Objects(ids) => gather(doc, Scope::Objects(ids)),
    })
}

/// `suggestion` written with the capitals of `word`: a capitalised word gets a
/// capitalised suggestion, one in capitals a suggestion in capitals.
pub(crate) fn match_case(word: &str, suggestion: &str) -> String {
    let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
    let lower = suggestion.chars().all(|c| !c.is_uppercase());
    if !lower || letters.is_empty() {
        return suggestion.to_owned();
    }
    if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        return suggestion.to_uppercase();
    }
    if letters[0].is_uppercase() {
        let mut chars = suggestion.chars();
        return chars
            .next()
            .map(|c| c.to_uppercase().chain(chars).collect())
            .unwrap_or_default();
    }
    suggestion.to_owned()
}
