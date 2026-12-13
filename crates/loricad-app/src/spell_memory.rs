//! What the spelling check remembers between uses: the language, what to
//! leave out, and the words the user added to their own dictionary (one list
//! for each language). Saved with the user's settings.

use std::collections::{BTreeMap, BTreeSet};

use loricad_core::spell::{Language, TokenOptions};
use serde::{Deserialize, Serialize};

const KEY: &str = "spell_memory";
/// Most words kept for one language, and the longest word kept, so the saved
/// settings cannot grow without limit.
const MAX_WORDS: usize = 20_000;
const MAX_WORD_CHARS: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    /// The code of the language checked; `None` is the first dictionary.
    pub language: Option<String>,
    /// Leave out words of capitals (`CAD`) and words with digits (`M8`).
    pub ignore_uppercase: bool,
    pub ignore_with_digits: bool,
    /// Underline misspelt words in the text editor as they are typed.
    pub as_you_type: bool,
    /// Added words by language code, in lower case.
    pub words: BTreeMap<String, BTreeSet<String>>,
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            language: None,
            ignore_uppercase: true,
            ignore_with_digits: true,
            as_you_type: true,
            words: BTreeMap::new(),
        }
    }
}

impl Memory {
    pub fn token_options(&self) -> TokenOptions {
        TokenOptions {
            ignore_uppercase: self.ignore_uppercase,
            ignore_with_digits: self.ignore_with_digits,
        }
    }

    /// The language chosen, if its code is valid.
    pub fn chosen(&self) -> Option<Language> {
        self.language.as_deref().and_then(Language::parse)
    }

    /// The language to check in: the drawing's own (`drawing`, a code or
    /// empty) when a dictionary serves it, else the user's choice, else the
    /// first dictionary.
    pub fn language_in_use(
        &self,
        drawing: &str,
        dictionaries: &loricad_files::spell::Dictionaries,
    ) -> Option<Language> {
        use loricad_core::spell::Speller;
        Language::parse(drawing)
            .filter(|l| dictionaries.check(l, "a").is_some())
            .or_else(|| self.chosen())
            .or_else(|| dictionaries.languages().into_iter().next())
    }

    /// Whether `word` is in the user's own list for `language`, ignoring case.
    pub fn knows(&self, language: &Language, word: &str) -> bool {
        self.words
            .get(language.code())
            .is_some_and(|set| set.contains(&word.to_lowercase()))
    }

    /// Add `word` to the list of `language`. False when it is empty, too long
    /// or the list is full.
    pub fn add(&mut self, language: &Language, word: &str) -> bool {
        let word = word.trim().to_lowercase();
        if word.is_empty() || word.chars().count() > MAX_WORD_CHARS {
            return false;
        }
        let set = self.words.entry(language.code().to_owned()).or_default();
        if set.len() >= MAX_WORDS && !set.contains(&word) {
            return false;
        }
        set.insert(word);
        true
    }
}

/// The saved memory, or the default for anything missing or damaged.
pub fn load(storage: Option<&dyn eframe::Storage>) -> Memory {
    let Some(text) = storage.and_then(|s| s.get_string(KEY)) else {
        return Memory::default();
    };
    let mut memory: Memory = serde_json::from_str(&text).unwrap_or_default();
    // A damaged file must not carry more than a list may hold.
    memory
        .words
        .retain(|code, _| Language::parse(code).is_some());
    for set in memory.words.values_mut() {
        let keep: BTreeSet<String> = set
            .iter()
            .filter(|w| !w.is_empty() && w.chars().count() <= MAX_WORD_CHARS)
            .take(MAX_WORDS)
            .cloned()
            .collect();
        *set = keep;
    }
    memory
}

pub fn save(memory: &Memory, storage: &mut dyn eframe::Storage) {
    if let Ok(text) = serde_json::to_string(memory) {
        storage.set_string(KEY, text);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use eframe::Storage;

    use super::*;

    #[derive(Default)]
    struct Saved(HashMap<String, String>);

    impl eframe::Storage for Saved {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }

    fn lang(code: &str) -> Language {
        Language::parse(code).unwrap()
    }

    #[test]
    fn added_words_are_per_language_and_ignore_case() {
        let mut m = Memory::default();
        assert!(m.add(&lang("en-GB"), "Kitemark"));
        assert!(m.knows(&lang("en-GB"), "KITEMARK"));
        assert!(!m.knows(&lang("en-US"), "kitemark"));
    }

    #[test]
    fn a_word_that_cannot_be_kept_is_refused() {
        let mut m = Memory::default();
        assert!(!m.add(&lang("en"), "  "));
        assert!(!m.add(&lang("en"), &"x".repeat(65)));
        assert!(m.words.is_empty());
    }

    #[test]
    fn it_round_trips_and_survives_damage() {
        let mut m = Memory {
            language: Some("fr-FR".into()),
            ignore_uppercase: false,
            ..Memory::default()
        };
        m.add(&lang("fr-FR"), "chaudronnerie");
        let mut store = Saved::default();
        save(&m, &mut store);
        assert_eq!(load(Some(&store)), m);
        assert_eq!(m.chosen(), Some(lang("fr-FR")));

        store.set_string(KEY, "{not json".into());
        assert_eq!(load(Some(&store)), Memory::default());
        store.set_string(KEY, r#"{"words":{"??":["a"],"en":["ok",""]}}"#.into());
        let loaded = load(Some(&store));
        assert_eq!(loaded.words.len(), 1);
        assert!(loaded.knows(&lang("en"), "ok"));
        assert_eq!(load(None), Memory::default());
    }
}
