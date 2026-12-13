//! Finding the words of a text that a dictionary should be asked about.
//!
//! The segmentation is Unicode's (UAX #29), so it is the same for every
//! language: a word is a run of letters that may hold an apostrophe or an
//! inner full stop. What is not a word to a dictionary is left out: numbers
//! and words with digits, addresses and file names, all-capital words (when
//! asked), and words in a script that does not separate its words (Chinese,
//! Japanese, Thai and the like), which cannot be checked word by word.

use std::ops::Range;

use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

/// What to leave out of a check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenOptions {
    /// Words of two or more letters that are all capitals (`CAD`, `ISO`).
    pub ignore_uppercase: bool,
    /// Words that hold a digit (`M8`, `2x4`, `A1`).
    pub ignore_with_digits: bool,
}

impl Default for TokenOptions {
    fn default() -> Self {
        Self {
            ignore_uppercase: true,
            ignore_with_digits: true,
        }
    }
}

/// A word found, with where it is in the text it was found in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    /// Bytes of the text.
    pub range: Range<usize>,
    /// The word as written.
    pub text: String,
}

impl Word {
    /// The form to give a dictionary: composed (NFC), with the typographic
    /// apostrophe written as `'` (dictionaries list `don't`, not `don’t`).
    pub fn lookup_form(&self) -> String {
        lookup_form(&self.text)
    }
}

/// See [`Word::lookup_form`].
pub fn lookup_form(text: &str) -> String {
    text.nfc()
        .map(|c| {
            if c == '\u{2019}' || c == '\u{2018}' {
                '\''
            } else {
                c
            }
        })
        .collect()
}

/// The words of `text` a dictionary should be asked about.
pub fn words(text: &str, options: TokenOptions) -> Vec<Word> {
    let mut out = Vec::new();
    let addresses = address_chunks(text);
    for (start, piece) in text.split_word_bound_indices() {
        if addresses.iter().any(|r| r.contains(&start)) {
            continue;
        }
        if !piece.chars().any(char::is_alphabetic) {
            continue;
        }
        // A trailing or leading apostrophe or full stop is punctuation
        // (`'quoted'`, `end.`), not part of the word.
        let trimmed = piece.trim_matches(|c: char| !c.is_alphanumeric());
        if trimmed.is_empty() {
            continue;
        }
        let lead = piece.len()
            - piece
                .trim_start_matches(|c: char| !c.is_alphanumeric())
                .len();
        let range = start + lead..start + lead + trimmed.len();
        if skipped(trimmed, options) {
            continue;
        }
        out.push(Word {
            range,
            text: trimmed.to_owned(),
        });
    }
    out
}

/// The stretches between spaces that are addresses, paths or identifiers
/// (`john@example.com`, `C:\\dwg\\a.dxf`, `https://x.org`, `wall_type`), which
/// the segmentation would cut into words.
fn address_chunks(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')))
    {
        match (start, c.is_whitespace()) {
            (None, false) => start = Some(i),
            (Some(s), true) => {
                let chunk = &text[s..i];
                if chunk.contains(['@', '/', '\\', '_'])
                    || chunk.to_ascii_lowercase().starts_with("www.")
                {
                    out.push(s..i);
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

fn skipped(word: &str, options: TokenOptions) -> bool {
    // An inner full stop, `@`, `/` or `_` makes it an address, a file name
    // or an abbreviation, none of which a dictionary lists.
    if word.contains(['.', '@', '/', '_', '\\']) {
        return true;
    }
    if options.ignore_with_digits && word.chars().any(|c| c.is_numeric()) {
        return true;
    }
    if word.chars().any(is_unspaced_script) {
        return true;
    }
    if options.ignore_uppercase {
        let letters = word.chars().filter(|c| c.is_alphabetic()).count();
        if letters >= 2
            && word
                .chars()
                .filter(|c| c.is_alphabetic())
                .all(char::is_uppercase)
        {
            return true;
        }
    }
    false
}

/// Whether `c` is in a script whose words are not separated by spaces, so a
/// word-by-word dictionary check does not apply.
pub fn is_unspaced_script(c: char) -> bool {
    matches!(c as u32,
        0x0E00..=0x0EFF      // Thai, Lao
        | 0x1000..=0x109F    // Myanmar
        | 0x1780..=0x17FF    // Khmer
        | 0x2E80..=0x2FDF    // CJK radicals
        | 0x3040..=0x30FF    // Hiragana, Katakana
        | 0x3100..=0x312F    // Bopomofo
        | 0x3400..=0x4DBF    // CJK extension A
        | 0x4E00..=0x9FFF    // CJK unified
        | 0xF900..=0xFAFF    // CJK compatibility
        | 0x20000..=0x2FA1F  // CJK extensions
    )
}

/// Whether `text` holds letters this check skips for want of word breaks,
/// so a report can say part of a text was not checked.
pub fn has_unchecked_script(text: &str) -> bool {
    text.chars().any(is_unspaced_script)
}
