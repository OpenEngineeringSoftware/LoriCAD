//! Spell checking with a stand-in dictionary: a few words each of English,
//! German (accents, a compound) and Turkish, so nothing here is English-only.

use std::collections::{HashMap, HashSet};

use super::*;
use crate::{Document, Entity, MText, Point, SingleLineText, Table, TextStyleId};

struct Fake(HashMap<Language, HashSet<&'static str>>);

impl Fake {
    fn new() -> Fake {
        let mut m = HashMap::new();
        let mut put = |code: &str, words: &[&'static str]| {
            m.insert(
                Language::parse(code).unwrap(),
                words.iter().copied().collect::<HashSet<_>>(),
            );
        };
        put(
            "en",
            &["door", "the", "is", "don't", "hello", "world", "wall"],
        );
        put("de", &["tür", "größe", "fensterbank", "die", "ist"]);
        put("tr", &["kapı", "ışık"]);
        Fake(m)
    }
}

impl Speller for Fake {
    fn languages(&self) -> Vec<Language> {
        let mut v: Vec<_> = self.0.keys().cloned().collect();
        v.sort();
        v
    }
    fn check(&self, language: &Language, word: &str) -> Option<bool> {
        let set = language
            .fallbacks()
            .into_iter()
            .find_map(|l| self.0.get(&l))?;
        Some(set.contains(word.to_lowercase().as_str()))
    }
    fn suggest(&self, _: &Language, word: &str, _: usize) -> Vec<String> {
        vec![word.to_owned()]
    }
}

fn lang(code: &str) -> Language {
    Language::parse(code).unwrap()
}

fn place(slot: Slot) -> Place {
    Place {
        id: crate::EntityId(1),
        slot,
    }
}

fn find(contents: &str, form: TextForm, code: &str) -> Vec<Misspelling> {
    misspellings(
        place(Slot::MText),
        contents,
        form,
        &lang(code),
        &Fake::new(),
        TokenOptions::default(),
        &|_| false,
    )
    .unwrap()
}

fn texts(found: &[Misspelling]) -> Vec<&str> {
    found.iter().map(|m| m.word.text.as_str()).collect()
}

#[test]
fn language_codes_are_made_canonical() {
    assert_eq!(Language::parse("EN_gb").unwrap().code(), "en-GB");
    assert_eq!(Language::parse("zh-hant-tw").unwrap().code(), "zh-Hant-TW");
    assert_eq!(lang("de-AT").primary(), "de");
    assert!(Language::parse("").is_none());
    assert!(Language::parse("e").is_none());
    assert!(Language::parse("en-").is_none());
    assert!(Language::parse("12-34").is_none());
    assert!(Language::parse("en GB").is_none());
}

#[test]
fn a_regional_language_falls_back_to_its_base() {
    let codes: Vec<String> = lang("de-AT-1996")
        .fallbacks()
        .iter()
        .map(|l| l.code().to_owned())
        .collect();
    assert_eq!(codes, ["de-AT-1996", "de-AT", "de"]);
    // The stand-in holds only `de`, and is asked for `de-AT`.
    assert_eq!(Fake::new().check(&lang("de-AT"), "tür"), Some(true));
    assert_eq!(Fake::new().check(&lang("fr"), "porte"), None);
}

#[test]
fn words_skip_numbers_addresses_acronyms_and_quotes() {
    let found: Vec<_> = words(
        "Door M8 2x4 CAD www.example.com a@b.c 'wall' end.",
        TokenOptions::default(),
    )
    .into_iter()
    .map(|w| w.text)
    .collect();
    assert_eq!(found, ["Door", "wall", "end"]);
    let all: Vec<_> = words(
        "CAD M8",
        TokenOptions {
            ignore_uppercase: false,
            ignore_with_digits: false,
        },
    )
    .into_iter()
    .map(|w| w.text)
    .collect();
    assert_eq!(all, ["CAD", "M8"]);
}

#[test]
fn an_apostrophe_stays_inside_a_word_and_the_lookup_form_is_plain() {
    let w = words("don\u{2019}t", TokenOptions::default());
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].lookup_form(), "don't");
}

#[test]
fn accents_are_looked_up_composed() {
    // `u` and a combining diaeresis, as some keyboards and files give it.
    let decomposed = "tu\u{308}r";
    let w = words(decomposed, TokenOptions::default());
    assert_eq!(w[0].lookup_form(), "tür");
    assert!(find(decomposed, TextForm::Plain, "de").is_empty());
}

#[test]
fn scripts_without_word_breaks_are_skipped_not_flagged() {
    assert!(words("ドア 门", TokenOptions::default()).is_empty());
    assert!(has_unchecked_script("door 门"));
    assert!(!has_unchecked_script("door"));
}

#[test]
fn the_language_decides_what_is_wrong() {
    assert_eq!(
        texts(&find("die Tür ist Dor", TextForm::Plain, "de")),
        ["Dor"]
    );
    assert_eq!(
        texts(&find("die Tür", TextForm::Plain, "en")),
        ["die", "Tür"]
    );
    assert!(find("kapı ışık", TextForm::Plain, "tr").is_empty());
}

#[test]
fn a_missing_dictionary_is_an_error_not_a_pile_of_mistakes() {
    let got = misspellings(
        place(Slot::Text),
        "porte",
        TextForm::Plain,
        &lang("fr"),
        &Fake::new(),
        TokenOptions::default(),
        &|_| false,
    );
    assert_eq!(got, Err(NoDictionary(lang("fr"))));
}

#[test]
fn ignored_words_are_not_asked_about() {
    let got = misspellings(
        place(Slot::Text),
        "Foo door",
        TextForm::Plain,
        &lang("en"),
        &Fake::new(),
        TokenOptions::default(),
        &|w| w == "Foo",
    )
    .unwrap();
    assert!(got.is_empty());
}

#[test]
fn formatting_between_words_does_not_split_or_hide_them() {
    // A colour change in the middle of a word is still one word.
    let contents = "The \\C1;Do{\\C2;or} is Wal\\Pdoor";
    let found = find(contents, TextForm::Formatted, "en");
    assert_eq!(texts(&found), ["Wal"]);
    let w = &found[0].word;
    assert_eq!(&contents[w.range.clone()], "Wal");
}

#[test]
fn a_word_split_across_formatting_is_found_and_mended_whole() {
    let contents = "{\\C1;Hel}{\\C2;lx} world";
    let found = find(contents, TextForm::Formatted, "en");
    assert_eq!(texts(&found), ["Hellx"]);
    let range = found[0].word.range.clone();
    // Replacing across the join keeps the groups balanced.
    let fixed = correct(contents, TextForm::Formatted, range, "Hello").unwrap();
    assert!(find(&fixed, TextForm::Formatted, "en").is_empty());
    assert_eq!(fixed.matches('{').count(), fixed.matches('}').count());
}

#[test]
fn a_correction_keeps_the_format_codes_around_it() {
    let contents = "\\fArial|b1;Dor is {\\C1;the} wall";
    let found = find(contents, TextForm::Formatted, "en");
    assert_eq!(texts(&found), ["Dor"]);
    let fixed = correct(
        contents,
        TextForm::Formatted,
        found[0].word.range.clone(),
        "Door",
    )
    .unwrap();
    assert_eq!(fixed, "\\fArial|b1;Door is {\\C1;the} wall");
}

#[test]
fn escaped_characters_count_as_their_letter() {
    let found = find("Dor\\{ x", TextForm::Formatted, "en");
    assert_eq!(texts(&found), ["Dor", "x"]);
}

#[test]
fn a_plain_correction_replaces_only_the_word() {
    let found = find("Dor and wall", TextForm::Plain, "en");
    let fixed = correct(
        "Dor and wall",
        TextForm::Plain,
        found[0].word.range.clone(),
        "Door",
    );
    assert_eq!(fixed.unwrap(), "Door and wall");
    assert!(correct("abc", TextForm::Plain, 2..9, "x").is_err());
}

fn sample() -> (Document, Vec<crate::EntityId>) {
    let style = TextStyleId(0);
    let mut doc = Document::default();
    let text = doc.add(Entity::Text(Box::new(SingleLineText::new(
        Point::new(0.0, 0.0),
        2.5,
        "Dor",
        style,
    ))));
    let mtext = doc.add(Entity::MText(Box::new(MText::new(
        Point::new(0.0, 5.0),
        2.5,
        "the wal\\Pdoor",
        style,
    ))));
    let mut table = Table::new(Point::new(0.0, 20.0), 1, 2, 5.0, 20.0, 2.5, style);
    table.cells[1] = "Hello wrld".to_owned();
    let table = doc.add(Entity::Table(Box::new(table)));
    let line = doc.add(Entity::Line {
        start: Point::new(0.0, 0.0),
        end: Point::new(1.0, 1.0),
    });
    (doc, vec![text, mtext, table, line])
}

#[test]
fn the_gatherer_finds_each_slot_in_drawing_order() {
    let (doc, ids) = sample();
    let items = gather(&doc, Scope::Drawing);
    let places: Vec<_> = items.iter().map(|i| (i.place.id, i.place.slot)).collect();
    assert_eq!(
        places,
        [
            (ids[0], Slot::Text),
            (ids[1], Slot::MText),
            (ids[2], Slot::Cell(1))
        ]
    );
    // A selection reads only what it holds.
    let picked = gather(&doc, Scope::Objects(&[ids[2], ids[3]]));
    assert_eq!(picked.len(), 1);
    assert_eq!(picked[0].form, TextForm::Plain);
}

#[test]
fn a_correction_is_written_back_into_its_slot() {
    let (doc, ids) = sample();
    let item = gather(&doc, Scope::Objects(&[ids[2]])).remove(0);
    let found = misspellings(
        item.place,
        &item.contents,
        item.form,
        &lang("en"),
        &Fake::new(),
        TokenOptions::default(),
        &|_| false,
    )
    .unwrap();
    assert_eq!(texts(&found), ["wrld"]);
    let fixed = correct(
        &item.contents,
        item.form,
        found[0].word.range.clone(),
        "world",
    )
    .unwrap();
    let entity = doc.get(ids[2]).unwrap();
    let new = with_slot_text(entity, item.place.slot, fixed).unwrap();
    let Entity::Table(t) = new else { panic!() };
    assert_eq!(t.cells[1], "Hello world");
    // A slot the entity does not have changes nothing.
    assert!(with_slot_text(entity, Slot::MText, String::new()).is_none());
}

#[test]
fn the_context_is_one_line_and_cut_to_a_few_words() {
    let (before, after) = context_of("the door\nand a wal here", 15..18);
    assert_eq!(before, "the door and a ");
    assert_eq!(after, " here");
    let long = format!("{} wal {}", "a ".repeat(40), "b ".repeat(40));
    let at = long.find("wal").unwrap();
    let (before, after) = context_of(&long, at..at + 3);
    assert!(before.starts_with('\u{2026}') && before.ends_with(' '));
    assert!(after.ends_with('\u{2026}'));
    assert!(before.chars().count() <= 42 && after.chars().count() <= 42);
}
