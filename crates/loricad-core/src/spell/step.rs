//! One stop of a spelling check, as the dialog shows it, and what the user
//! answers.

use super::language::Language;

/// Characters of text shown on each side of the word.
const CONTEXT_CHARS: usize = 40;

/// A word to decide about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpellStep {
    /// The word as written.
    pub word: String,
    /// The text before and after it, cut to a few words each side, on one line.
    pub before: String,
    pub after: String,
    pub suggestions: Vec<String>,
    /// The language being checked, and every one that can be chosen, with the
    /// name to show.
    pub language: Language,
    pub languages: Vec<(Language, String)>,
    /// How many pieces of text have been looked at, of how many.
    pub done: usize,
    pub total: usize,
}

/// What the user chose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpellChoice {
    /// Replace this one word.
    Change(String),
    /// Replace this word wherever it is found from now on.
    ChangeAll(String),
    Ignore,
    /// Skip this word for the rest of the check.
    IgnoreAll,
    /// Keep it in the custom word list of the language.
    Add,
    /// Check against another dictionary from here.
    Language(Language),
    /// Close the dialog; the changes made so far are kept.
    Stop,
}

/// The words around `range` of `text`, on one line and cut to a few words,
/// as `(before, after)`.
pub fn context_of(text: &str, range: std::ops::Range<usize>) -> (String, String) {
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let before = text.get(..range.start).unwrap_or("");
    let after = text.get(range.end..).unwrap_or("");
    let mut before = flat(before);
    let mut after = flat(after);
    // `split_whitespace` drops the space that sat next to the word; put it
    // back where there was one.
    if text
        .get(..range.start)
        .is_some_and(|s| s.ends_with(char::is_whitespace))
        && !before.is_empty()
    {
        before.push(' ');
    }
    if text
        .get(range.end..)
        .is_some_and(|s| s.starts_with(char::is_whitespace))
        && !after.is_empty()
    {
        after.insert(0, ' ');
    }
    (tail(&before, CONTEXT_CHARS), head(&after, CONTEXT_CHARS))
}

fn tail(s: &str, n: usize) -> String {
    let count = s.chars().count();
    if count <= n {
        return s.to_owned();
    }
    let cut: String = s.chars().skip(count - n).collect();
    format!("\u{2026}{cut}")
}

fn head(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_owned();
    }
    let cut: String = s.chars().take(n).collect();
    format!("{cut}\u{2026}")
}
