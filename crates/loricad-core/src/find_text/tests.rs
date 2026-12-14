use super::*;
use crate::spell::{Scope, TextForm};
use crate::{Document, Entity, MText, Point, SingleLineText, Table, TextStyleId};

fn q(text: &str, options: Options) -> Query {
    Query::new(text, options).unwrap()
}

fn found(text: &str, query: &Query) -> Vec<String> {
    query
        .find_all(text)
        .into_iter()
        .map(|r| text[r].to_owned())
        .collect()
}

#[test]
fn plain_search_ignores_case_unless_asked() {
    let text = "AutoCAD autocad AUTOCAD";
    assert_eq!(found(text, &q("autocad", Options::default())).len(), 3);
    let exact = Options {
        match_case: true,
        ..Options::default()
    };
    assert_eq!(found(text, &q("autocad", exact)), ["autocad"]);
}

#[test]
fn whole_words_do_not_touch_letters_or_digits() {
    let whole = Options {
        whole_words: true,
        ..Options::default()
    };
    assert_eq!(found("cat concat cat2 cat.", &q("cat", whole)).len(), 2);
    assert_eq!(found("cat concat", &q("cat", Options::default())).len(), 2);
}

#[test]
fn wildcards_stand_for_runs_digits_and_letters() {
    let w = Options {
        wildcards: true,
        ..Options::default()
    };
    assert_eq!(found("room 12, room 7", &q("room #*,", w)), ["room 12,"]);
    assert_eq!(
        found("room 12, room 7", &q("room #", w)),
        ["room 1", "room 7"]
    );
    assert_eq!(found("A1 B22 C", &q("@#", w)), ["A1", "B2"]);
    assert_eq!(found("A1 B22 C", &q("@##", w)), ["B22"]);
    assert_eq!(found("cart cat", &q("ca?t", w)), ["cart"]);
    assert_eq!(found("1+1", &q("\\+", w)), ["+"]);
    // Without the option the same characters are just characters.
    assert!(found("room 12", &q("room #", Options::default())).is_empty());
}

#[test]
fn a_star_takes_as_little_as_it_can_and_whole_words_lengthen_it() {
    let w = Options {
        wildcards: true,
        whole_words: true,
        ..Options::default()
    };
    assert_eq!(found("ab abc", &q("a*", w)), ["ab", "abc"]);
    let lazy = Options {
        wildcards: true,
        ..Options::default()
    };
    assert_eq!(found("axbxb", &q("a*b", lazy)), ["axb"]);
}

#[test]
fn nothing_to_look_for_is_no_query() {
    assert!(Query::new("", Options::default()).is_none());
    let w = Options {
        wildcards: true,
        ..Options::default()
    };
    assert!(Query::new("**", w).is_none());
}

#[test]
fn matches_are_never_empty_and_do_not_overlap() {
    assert_eq!(found("aaaa", &q("aa", Options::default())).len(), 2);
}

#[test]
fn unicode_case_and_offsets() {
    let text = "Größe und GRÖSSE ÄPFEL";
    let r = q("äpfel", Options::default()).find_all(text);
    assert_eq!(&text[r[0].clone()], "ÄPFEL");
}

fn sample() -> Document {
    let style = TextStyleId(0);
    let mut doc = Document::default();
    doc.add(Entity::Text(Box::new(SingleLineText::new(
        Point::new(0.0, 0.0),
        2.5,
        "Door wall",
        style,
    ))));
    doc.add(Entity::MText(Box::new(MText::new(
        Point::new(0.0, 5.0),
        2.5,
        "the {\\C1;door} is\\Pdoor",
        style,
    ))));
    let mut table = Table::new(Point::new(0.0, 20.0), 1, 2, 5.0, 20.0, 2.5, style);
    table.cells[1] = "Back door".to_owned();
    doc.add(Entity::Table(Box::new(table)));
    doc
}

#[test]
fn every_kind_of_text_is_read_in_drawing_order() {
    let doc = sample();
    let query = q("door", Options::default());
    let hits = find_all(&doc, Scope::Drawing, Reach::default(), &query);
    assert_eq!(hits.len(), 4);
    assert_eq!(hits[0].before, "");
    assert_eq!(hits[0].after, " wall");
    // The word split by a colour group is still found by what is seen.
    assert_eq!(hits[1].found, "door");
    assert_eq!(hits[3].before, "Back ");
}

#[test]
fn kinds_limit_what_is_read() {
    let doc = sample();
    let query = q("door", Options::default());
    let reach = Reach {
        kinds: Kinds {
            table: false,
            ..Kinds::default()
        },
        hidden: false,
    };
    assert_eq!(find_all(&doc, Scope::Drawing, reach, &query).len(), 3);
}

#[test]
fn replacing_keeps_format_codes_and_works_back_to_front() {
    let query = q("door", Options::default());
    let done = replace_all(
        "the {\\C1;door} is\\Pdoor",
        TextForm::Formatted,
        &query,
        "gate",
    );
    assert_eq!(done.contents, "the {\\C1;gate} is\\Pgate");
    assert_eq!((done.done, done.refused), (2, 0));
    let longer = replace_all("a door, a door", TextForm::Plain, &query, "big door");
    assert_eq!(longer.contents, "a big door, a big door");
}

#[test]
fn replacing_with_text_that_holds_the_search_does_not_loop() {
    let query = q("a", Options::default());
    let done = replace_all("banana", TextForm::Plain, &query, "aa");
    assert_eq!(done.contents, "baanaanaa");
    assert_eq!(done.done, 3);
}
