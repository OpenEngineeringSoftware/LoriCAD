use loricad_core::spell::{
    misspellings, Language, NoDictionary, Place, Slot, Speller, TextForm, TokenOptions,
};
use loricad_core::EntityId;

use super::Dictionaries;

/// The built-in English only, so the tests below can add other languages.
fn english() -> Dictionaries {
    let mut d = Dictionaries::built_in();
    d.keep_primary("en");
    d
}

fn lang(code: &str) -> Language {
    Language::parse(code).unwrap()
}

/// A tiny French dictionary made by hand (not the real one), with an
/// elision rule and a UTF-8 accent, to show a folder dictionary is used.
fn write_french(dir: &std::path::Path, stem: &str) {
    std::fs::write(
        dir.join(format!("{stem}.aff")),
        "SET UTF-8\nPFX L Y 1\nPFX L 0 l' .\n",
    )
    .unwrap();
    std::fs::write(
        dir.join(format!("{stem}.dic")),
        "3\nété/L\nporte/L\nfenêtre\n",
    )
    .unwrap();
}

#[test]
fn english_is_built_in_and_en_finds_en_us() {
    let d = english();
    let codes: Vec<_> = d.languages().iter().map(|l| l.code().to_owned()).collect();
    assert_eq!(codes, ["en-US", "en-GB"]);
    assert_eq!(d.check(&lang("en"), "door"), Some(true));
    assert_eq!(d.check(&lang("en"), "dor"), Some(false));
    assert_eq!(d.check(&lang("en-US"), "don't"), Some(true));
}

#[test]
fn the_two_englishes_differ() {
    let d = english();
    assert_eq!(d.check(&lang("en-GB"), "colour"), Some(true));
    assert_eq!(d.check(&lang("en-US"), "colour"), Some(false));
    assert_eq!(d.check(&lang("en-US"), "color"), Some(true));
}

#[test]
fn suggestions_come_best_first_and_are_limited() {
    let d = english();
    let got = d.suggest(&lang("en-US"), "wondow", 3);
    assert!(got.len() <= 3);
    assert_eq!(got.first().map(String::as_str), Some("window"));
    assert!(d.suggest(&lang("fr"), "porte", 3).is_empty());
}

#[test]
fn a_language_with_no_dictionary_is_not_held() {
    let d = english();
    assert_eq!(d.check(&lang("fr"), "porte"), None);
}

#[test]
fn a_folder_adds_a_language_without_changing_english() {
    let dir = tempfile::tempdir().unwrap();
    write_french(dir.path(), "fr_FR");
    let mut d = english();
    assert!(d.scan_folder(dir.path()).is_empty());
    assert_eq!(d.languages().len(), 3);
    assert_eq!(d.check(&lang("fr"), "fenêtre"), Some(true));
    assert_eq!(d.check(&lang("fr-CA"), "fenêtre"), Some(true));
    assert_eq!(d.check(&lang("fr"), "fenetre"), Some(false));
    assert_eq!(d.check(&lang("fr"), "l'été"), Some(true));
    assert_eq!(d.check(&lang("en"), "door"), Some(true));
    let info = d.infos();
    assert!(info
        .iter()
        .any(|i| i.language == lang("fr-FR") && !i.built_in));
}

#[test]
fn a_folder_file_replaces_the_built_in_language() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("en_US.aff"), "SET UTF-8\n").unwrap();
    std::fs::write(dir.path().join("en_US.dic"), "1\nwidget\n").unwrap();
    let mut d = english();
    assert!(d.scan_folder(dir.path()).is_empty());
    assert_eq!(d.languages().len(), 2);
    assert_eq!(d.check(&lang("en-US"), "widget"), Some(true));
    assert_eq!(d.check(&lang("en-US"), "door"), Some(false));
    assert_eq!(d.check(&lang("en-GB"), "door"), Some(true));
}

#[test]
fn bad_files_are_reported_and_the_rest_still_load() {
    let dir = tempfile::tempdir().unwrap();
    write_french(dir.path(), "fr_FR");
    // No .dic, not a language code, and not UTF-8 text.
    std::fs::write(dir.path().join("de_DE.aff"), "SET UTF-8\n").unwrap();
    std::fs::write(dir.path().join("readme words.aff"), "SET UTF-8\n").unwrap();
    std::fs::write(dir.path().join("es_ES.aff"), [0xE9u8, 0xE8]).unwrap();
    std::fs::write(dir.path().join("es_ES.dic"), "0\n").unwrap();
    let mut d = english();
    let notes = d.scan_folder(dir.path());
    let mut files: Vec<_> = notes.iter().map(|n| n.file.as_str()).collect();
    files.sort();
    assert_eq!(files, ["de_DE.aff", "es_ES.aff", "readme words.aff"]);
    assert_eq!(d.check(&lang("fr"), "porte"), Some(true));
    assert_eq!(d.check(&lang("de"), "tür"), None);
}

#[test]
fn a_missing_folder_adds_nothing() {
    let mut d = english();
    assert!(d
        .scan_folder(std::path::Path::new("no/such/folder"))
        .is_empty());
    assert_eq!(d.languages().len(), 2);
}

fn check_text(d: &Dictionaries, code: &str, text: &str) -> Result<Vec<String>, NoDictionary> {
    let place = Place {
        id: EntityId(1),
        slot: Slot::MText,
    };
    misspellings(
        place,
        text,
        TextForm::Formatted,
        &lang(code),
        d,
        TokenOptions::default(),
        &|_| false,
    )
    .map(|found| found.into_iter().map(|m| m.word.text).collect())
}

#[test]
fn drawing_text_is_checked_end_to_end() {
    let d = english();
    let got = check_text(
        &d,
        "en-US",
        "\\fArial|b1;The windw is {\\C1;open}. Door M8 CAD",
    )
    .unwrap();
    assert_eq!(got, ["windw"]);
    // A typographic apostrophe is the same word.
    assert!(check_text(&d, "en-US", "don\u{2019}t").unwrap().is_empty());
    assert_eq!(check_text(&d, "fr", "porte"), Err(NoDictionary(lang("fr"))));
}

#[test]
fn a_folder_language_is_checked_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    write_french(dir.path(), "fr_FR");
    let mut d = english();
    d.scan_folder(dir.path());
    let got = check_text(&d, "fr-FR", "la porte et la fenetre de l\u{2019}été").unwrap();
    assert_eq!(got, ["la", "et", "la", "fenetre", "de"]);
}

#[test]
fn each_built_in_language_knows_a_common_word_and_flags_a_slip() {
    let d = Dictionaries::built_in();
    let cases = [
        ("fr", "fenêtre", "fenetrre"),
        ("de", "Fenster", "Fensterr"),
        ("es", "ventana", "ventanna"),
        ("it", "finestra", "finestrra"),
        ("en-GB", "colour", "colur"),
    ];
    for (code, good, bad) in cases {
        assert_eq!(d.check(&lang(code), good), Some(true), "{code} {good}");
        assert_eq!(d.check(&lang(code), bad), Some(false), "{code} {bad}");
        assert!(!d.suggest(&lang(code), bad, 5).is_empty(), "{code} {bad}");
    }
    assert_eq!(d.check(&lang("fr-CA"), "fenêtre"), Some(true));
    assert_eq!(d.check(&lang("de-AT"), "Fenster"), Some(true));
}

/// The first suggestion for common slips, with the real dictionaries.
#[test]
fn the_first_suggestion_for_a_common_slip_is_the_word_meant() {
    let d = Dictionaries::built_in();
    let cases = [
        ("en-US", "Dor", "Door"),
        ("en-US", "opn", "open"),
        ("en-US", "wal", "wall"),
        ("en-US", "windw", "window"),
        ("en-US", "teh", "the"),
        ("en-US", "recieve", "receive"),
        ("en-US", "dimention", "dimension"),
        ("en-US", "layr", "layer"),
        ("en-US", "drwaing", "drawing"),
        ("en-GB", "colur", "colour"),
        ("fr", "fenetre", "fenêtre"),
        ("fr", "porete", "porte"),
        ("de", "Fensterr", "Fenster"),
        ("es", "ventanna", "ventana"),
        ("es", "puerat", "puerta"),
        ("it", "finestrra", "finestra"),
    ];
    for (code, typed, meant) in cases {
        let got = d.suggest(&lang(code), typed, 5);
        assert_eq!(
            got.first().map(String::as_str),
            Some(meant),
            "{code} {typed}: {got:?}"
        );
    }
}
