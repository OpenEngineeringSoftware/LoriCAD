//! What a dictionary answers. The engine behind it (Hunspell files read by a
//! library) is not in this crate: anything that can say whether a word is
//! right in a language, and what else it might be, is a [`Speller`].

use super::language::Language;

/// A set of dictionaries. Every call names the language, so one speller can
/// hold several and the caller never assumes English.
pub trait Speller {
    /// The languages it can check, in the order to offer them.
    fn languages(&self) -> Vec<Language>;

    /// Whether `word` (in [`lookup_form`](super::lookup_form)) is spelled
    /// right in `language`. `None` when it has no dictionary for it, so a
    /// missing dictionary is never read as "everything is wrong".
    fn check(&self, language: &Language, word: &str) -> Option<bool>;

    /// Up to `limit` replacements for `word`, best first; empty when there
    /// are none or the language is not held.
    fn suggest(&self, language: &Language, word: &str, limit: usize) -> Vec<String>;
}
