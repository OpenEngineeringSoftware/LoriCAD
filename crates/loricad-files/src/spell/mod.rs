//! The spelling dictionaries: Hunspell `.aff`/`.dic` pairs read by
//! `spellbook`, behind [`loricad_core::spell::Speller`].
//!
//! English (en-US and en-GB), French, German, Spanish and Italian are built in. Any other language is a pair of
//! files in a folder (`fr_FR.aff` and `fr_FR.dic`, as Hunspell and LibreOffice
//! name them): [`Dictionaries::scan_folder`] adds them, and a file of the same
//! language replaces the built-in one. A dictionary is parsed the first time
//! its language is asked about, not at start-up.

use std::path::Path;
use std::sync::OnceLock;

use loricad_core::spell::{rank_suggestions, Language, Speller};
use spellbook::Dictionary;

mod install;
pub use install::{install, InstallError};

#[cfg(test)]
mod tests;

/// Most bytes read from one dictionary file; the largest in common use
/// (Finnish, Hungarian) are a few megabytes.
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// Where a dictionary's text comes from.
enum Source {
    Built {
        aff: &'static str,
        dic: &'static str,
    },
    Files {
        aff: String,
        dic: String,
    },
}

struct Entry {
    language: Language,
    name: String,
    source: Source,
    /// Parsed on first use; `None` inside means the files are not a usable
    /// dictionary.
    parsed: OnceLock<Option<Dictionary>>,
}

impl Entry {
    fn dictionary(&self) -> Option<&Dictionary> {
        self.parsed
            .get_or_init(|| {
                let (aff, dic) = match &self.source {
                    Source::Built { aff, dic } => (*aff, *dic),
                    Source::Files { aff, dic } => (aff.as_str(), dic.as_str()),
                };
                Dictionary::new(aff, dic).ok()
            })
            .as_ref()
    }
}

/// What the language list shows for a dictionary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DictionaryInfo {
    pub language: Language,
    pub name: String,
    pub built_in: bool,
}

/// A file that was looked at and not used, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanNote {
    pub file: String,
    pub reason: String,
}

/// The dictionaries available, built-in and from a folder.
pub struct Dictionaries {
    entries: Vec<Entry>,
}

impl Default for Dictionaries {
    fn default() -> Self {
        Self::built_in()
    }
}

impl Dictionaries {
    /// The languages that come with the program, English first (en-US first,
    /// so a plain `en` finds it).
    pub fn built_in() -> Self {
        let table: [(&str, &str, &'static str, &'static str); 6] = [
            (
                "en-US",
                "English (United States)",
                include_str!("../../assets/dictionaries/en-US/index.aff"),
                include_str!("../../assets/dictionaries/en-US/index.dic"),
            ),
            (
                "en-GB",
                "English (United Kingdom)",
                include_str!("../../assets/dictionaries/en-GB/index.aff"),
                include_str!("../../assets/dictionaries/en-GB/index.dic"),
            ),
            (
                "fr",
                "Français",
                include_str!("../../assets/dictionaries/fr/index.aff"),
                include_str!("../../assets/dictionaries/fr/index.dic"),
            ),
            (
                "de",
                "Deutsch",
                include_str!("../../assets/dictionaries/de/index.aff"),
                include_str!("../../assets/dictionaries/de/index.dic"),
            ),
            (
                "es",
                "Español",
                include_str!("../../assets/dictionaries/es/index.aff"),
                include_str!("../../assets/dictionaries/es/index.dic"),
            ),
            (
                "it",
                "Italiano",
                include_str!("../../assets/dictionaries/it/index.aff"),
                include_str!("../../assets/dictionaries/it/index.dic"),
            ),
        ];
        let entries = table
            .into_iter()
            .filter_map(|(code, name, aff, dic)| {
                Some(Entry {
                    language: Language::parse(code)?,
                    name: name.to_owned(),
                    source: Source::Built { aff, dic },
                    parsed: OnceLock::new(),
                })
            })
            .collect();
        Self { entries }
    }

    /// Drop every dictionary whose base language is not `primary`. For tests
    /// that want a small, known set.
    #[cfg(test)]
    pub(crate) fn keep_primary(&mut self, primary: &str) {
        self.entries.retain(|e| e.language.primary() == primary);
    }

    /// Every dictionary, in the order to offer them.
    pub fn infos(&self) -> Vec<DictionaryInfo> {
        self.entries
            .iter()
            .map(|e| DictionaryInfo {
                language: e.language.clone(),
                name: e.name.clone(),
                built_in: matches!(e.source, Source::Built { .. }),
            })
            .collect()
    }

    /// Add the dictionaries in `folder` (`<code>.aff` with `<code>.dic`).
    /// A pair whose language is already held replaces it. What could not be
    /// used is reported, and the rest still load: a damaged file never stops
    /// the others. Files are only read, never changed.
    pub fn scan_folder(&mut self, folder: &Path) -> Vec<ScanNote> {
        let mut notes = Vec::new();
        let Ok(read) = std::fs::read_dir(folder) else {
            return notes;
        };
        let mut affixes: Vec<_> = read
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("aff")))
            .collect();
        affixes.sort();
        for aff_path in affixes {
            let file = aff_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let mut note = |reason: &str| {
                notes.push(ScanNote {
                    file: file.clone(),
                    reason: reason.to_owned(),
                })
            };
            let stem = aff_path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let Some(language) = Language::parse(&stem) else {
                note("the file name is not a language code such as fr_FR");
                continue;
            };
            let Some(aff) = read_text(&aff_path) else {
                note("not readable as UTF-8 text (other encodings are not read yet)");
                continue;
            };
            let Some(dic) = read_text(&aff_path.with_extension("dic")) else {
                note("the matching .dic file is missing or not UTF-8 text");
                continue;
            };
            if Dictionary::new(&aff, &dic).is_err() {
                note("not a Hunspell dictionary this version can read");
                continue;
            }
            let entry = Entry {
                name: language.code().to_owned(),
                language: language.clone(),
                source: Source::Files { aff, dic },
                parsed: OnceLock::new(),
            };
            match self.entries.iter().position(|e| e.language == language) {
                Some(i) => self.entries[i] = entry,
                None => self.entries.push(entry),
            }
        }
        notes
    }

    /// The dictionary for `language`: the exact one, then its fallbacks
    /// (`de-AT` finds `de`), then any dictionary of the same base language
    /// (`en` finds en-US, the first).
    fn find(&self, language: &Language) -> Option<&Dictionary> {
        for code in language.fallbacks() {
            if let Some(e) = self.entries.iter().find(|e| e.language == code) {
                return e.dictionary();
            }
        }
        self.entries
            .iter()
            .find(|e| e.language.primary() == language.primary())?
            .dictionary()
    }
}

/// A file as text, or `None` when it is missing, too big, or not UTF-8.
fn read_text(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > MAX_FILE_BYTES {
        return None;
    }
    String::from_utf8(std::fs::read(path).ok()?).ok()
}

impl Speller for Dictionaries {
    fn languages(&self) -> Vec<Language> {
        self.entries.iter().map(|e| e.language.clone()).collect()
    }

    fn check(&self, language: &Language, word: &str) -> Option<bool> {
        self.find(language).map(|d| d.check(word))
    }

    fn suggest(&self, language: &Language, word: &str, limit: usize) -> Vec<String> {
        let Some(dict) = self.find(language) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        dict.suggest(word, &mut out);
        let mut out = rank_suggestions(word, out, &|w| dict.check(w));
        out.truncate(limit);
        out
    }
}
