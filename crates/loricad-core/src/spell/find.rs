//! Checking one piece of text, and putting a correction back into it.

use std::ops::Range;

use super::language::Language;
use super::slot::{Place, TextForm};
use super::speller::Speller;
use super::tokenise::{words, TokenOptions, Word};
use crate::text::{self, EditRefusal, NodeKind, TextLimits};

/// A word a dictionary does not know, and where it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Misspelling {
    pub place: Place,
    /// `range` is in bytes of the slot's contents (format codes included for
    /// formatted text), so it can be given straight to [`correct`].
    pub word: Word,
}

/// The language has no dictionary here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoDictionary(pub Language);

/// The plain text of some contents, and where each part of it came from.
pub(crate) struct Plain {
    pub(crate) text: String,
    parts: Vec<Part>,
}

struct Part {
    plain: Range<usize>,
    source: Range<usize>,
    /// Plain and source are the same bytes, so an offset inside maps one to one.
    exact: bool,
}

impl Plain {
    pub(crate) fn identity(contents: &str) -> Plain {
        Plain {
            text: contents.to_owned(),
            parts: vec![Part {
                plain: 0..contents.len(),
                source: 0..contents.len(),
                exact: true,
            }],
        }
    }

    /// The words are what a reader sees; the formatting between them is
    /// invisible, so a word split by a colour change is still one word.
    /// Stacks, fields and controls we do not read break a word.
    pub(crate) fn formatted(contents: &str) -> Plain {
        let mut out = Plain {
            text: String::new(),
            parts: Vec::new(),
        };
        let Ok(parsed) = text::parse_with(contents, TextLimits::default()) else {
            return out;
        };
        for node in &parsed.nodes {
            let Some(source) = contents.get(node.source.clone()) else {
                continue;
            };
            match &node.kind {
                NodeKind::Text => out.push(source, node.source.clone(), true),
                NodeKind::EscapedChar => {
                    let ch: String = source.chars().skip(1).take(1).collect();
                    out.push(&ch, node.source.clone(), false);
                }
                NodeKind::Unicode(c) => out.push(&c.to_string(), node.source.clone(), false),
                NodeKind::Push | NodeKind::Pop | NodeKind::Format(_) | NodeKind::Paragraph(_) => {}
                NodeKind::NonBreakingSpace => out.separator(' '),
                _ => out.separator('\n'),
            }
        }
        out
    }

    fn push(&mut self, text: &str, source: Range<usize>, exact: bool) {
        let start = self.text.len();
        self.text.push_str(text);
        self.parts.push(Part {
            plain: start..self.text.len(),
            source,
            exact,
        });
    }

    fn separator(&mut self, c: char) {
        self.text.push(c);
    }

    /// The bytes of the contents a word of the plain text covers.
    pub(crate) fn source_of(&self, range: Range<usize>) -> Option<Range<usize>> {
        let first = self.parts.iter().find(|p| p.plain.contains(&range.start))?;
        let last_byte = range.end.checked_sub(1)?;
        let last = self.parts.iter().find(|p| p.plain.contains(&last_byte))?;
        let start = if first.exact {
            first.source.start + (range.start - first.plain.start)
        } else {
            first.source.start
        };
        let end = if last.exact {
            last.source.start + (range.end - last.plain.start)
        } else {
            last.source.end
        };
        Some(start..end)
    }
}

/// The words of `contents` that `speller` does not know in `language`.
/// `ignored` is asked first, with the word as written, for words the user
/// has said to skip (Ignore All and the custom list).
pub fn misspellings(
    place: Place,
    contents: &str,
    form: TextForm,
    language: &Language,
    speller: &dyn Speller,
    options: TokenOptions,
    ignored: &dyn Fn(&str) -> bool,
) -> Result<Vec<Misspelling>, NoDictionary> {
    let plain = match form {
        TextForm::Plain => Plain::identity(contents),
        TextForm::Formatted => Plain::formatted(contents),
    };
    let mut out = Vec::new();
    for word in words(&plain.text, options) {
        if ignored(&word.text) {
            continue;
        }
        match speller.check(language, &word.lookup_form()) {
            None => return Err(NoDictionary(language.clone())),
            Some(true) => {}
            Some(false) => {
                let Some(range) = plain.source_of(word.range.clone()) else {
                    continue;
                };
                out.push(Misspelling {
                    place,
                    word: Word {
                        range,
                        text: word.text,
                    },
                });
            }
        }
    }
    Ok(out)
}

/// `contents` with `range` replaced by `replacement` (plain words). Formatted
/// text goes through the text editor, which refuses what would damage a
/// control or split a `{ }` group, so a fix never breaks the formatting.
pub fn correct(
    contents: &str,
    form: TextForm,
    range: Range<usize>,
    replacement: &str,
) -> Result<String, EditRefusal> {
    match form {
        TextForm::Formatted => text::replace_text(contents, range, replacement).map(|e| e.contents),
        TextForm::Plain => {
            if contents.get(range.clone()).is_none() {
                return Err(EditRefusal::BadRange);
            }
            let mut out = String::with_capacity(contents.len() + replacement.len());
            out.push_str(&contents[..range.start]);
            out.push_str(replacement);
            out.push_str(&contents[range.end..]);
            Ok(out)
        }
    }
}
