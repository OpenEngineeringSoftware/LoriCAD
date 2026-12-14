//! Spell checking the words of a drawing: the pure part.
//!
//! Which words a text holds, where in a drawing text lives, how to put a
//! correction back without disturbing format codes, and what a dictionary
//! must answer ([`Speller`]). Nothing here reads a dictionary file or knows a
//! language: every call names a [`Language`], and the engine that reads
//! Hunspell dictionaries is outside this crate. Only text in the drawing is
//! checked, never the interface.

mod find;
mod gather;
mod language;
mod rank;
mod slot;
mod speller;
mod step;
mod tokenise;

#[cfg(test)]
mod tests;

pub(crate) use find::Plain;
pub use find::{correct, misspellings, Misspelling, NoDictionary};
pub use gather::{gather, Item, Scope};
pub use language::Language;
pub use rank::rank_suggestions;
pub use slot::{slots_of, with_slot_text, Place, Slot, TextForm};
pub use speller::Speller;
pub use step::{context_of, SpellChoice, SpellStep};
pub use tokenise::{
    has_unchecked_script, is_unspaced_script, lookup_form, words, TokenOptions, Word,
};
