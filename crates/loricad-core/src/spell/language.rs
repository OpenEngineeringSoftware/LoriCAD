//! The language a text is spelled in: a BCP 47 code such as `en-GB`.

use std::fmt;

/// Longest code accepted (BCP 47 allows 35 characters in practice).
const MAX_LEN: usize = 35;

/// A spelling language, kept in the canonical case (`en`, `en-GB`,
/// `zh-Hant-TW`). It names a dictionary; it says nothing about the interface
/// language, which is a separate setting.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Language(String);

impl Language {
    /// Read a code, accepting `_` for `-` and any case. `None` for anything
    /// that is not letters and digits in groups of one to eight.
    pub fn parse(code: &str) -> Option<Language> {
        let code = code.trim();
        if code.is_empty() || code.len() > MAX_LEN {
            return None;
        }
        let mut parts = Vec::new();
        for (i, part) in code.split(['-', '_']).enumerate() {
            if part.is_empty() || part.len() > 8 || !part.chars().all(|c| c.is_ascii_alphanumeric())
            {
                return None;
            }
            // The first part is the language and must be letters.
            if i == 0 && !(part.len() >= 2 && part.chars().all(|c| c.is_ascii_alphabetic())) {
                return None;
            }
            parts.push(canonical_case(i, part));
        }
        Some(Language(parts.join("-")))
    }

    pub fn code(&self) -> &str {
        &self.0
    }

    /// The code of the language alone (`en` for `en-GB`).
    pub fn primary(&self) -> &str {
        self.0.split('-').next().unwrap_or(&self.0)
    }

    /// The codes a dictionary for this language may be found under, most
    /// specific first: `de-AT-1996`, `de-AT`, `de`.
    pub fn fallbacks(&self) -> Vec<Language> {
        let mut out = Vec::new();
        let mut code = self.0.as_str();
        loop {
            out.push(Language(code.to_owned()));
            match code.rfind('-') {
                Some(i) => code = &code[..i],
                None => break,
            }
        }
        out
    }

    /// Whether Turkish-style case rules apply: `I` lowercases to a dotless
    /// `ı` and `i` capitalises to a dotted `İ`. Also Azeri.
    pub fn is_dotted_i(&self) -> bool {
        matches!(self.primary(), "tr" | "az")
    }
}

/// Language lower case, a four-letter script in title case, a two-letter
/// region (or three digits) in upper case, other groups in lower case.
fn canonical_case(index: usize, part: &str) -> String {
    if index == 0 {
        return part.to_ascii_lowercase();
    }
    let letters = part.chars().all(|c| c.is_ascii_alphabetic());
    match part.len() {
        4 if letters => {
            let mut chars = part.chars();
            let first = chars.next().map(|c| c.to_ascii_uppercase());
            first
                .into_iter()
                .chain(chars.map(|c| c.to_ascii_lowercase()))
                .collect()
        }
        2 if letters => part.to_ascii_uppercase(),
        _ => part.to_ascii_lowercase(),
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
