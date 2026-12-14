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
        ..Reach::default()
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

fn with_blocks() -> Document {
    use crate::xref::{XrefDef, XrefKind, XrefPathType, XrefReport};
    use crate::{Attributes, BlockDef, BlockEntity, BlockId, BlockObjectId, LayerId};
    use std::sync::Arc;

    let text = |id: u64, words: &str| {
        BlockEntity::new(
            BlockObjectId(id),
            Entity::Text(Box::new(SingleLineText::new(
                Point::default(),
                2.5,
                words,
                TextStyleId(0),
            ))),
            Attributes::on_layer(LayerId::DEFAULT),
        )
    };
    let def = |id: u64, name: &str, words: &str| {
        Arc::new(BlockDef {
            unit: Default::default(),
            id: BlockId(id),
            name: name.into(),
            base: Point::default(),
            description: String::new(),
            entities: vec![text(1, words)],
            dynamic: None,
        })
    };
    let mut doc = sample();
    doc.push_block(def(1, "DOOR", "door swing"));
    doc.push_block(def(2, "*D1", "door hidden anonymous"));
    let root = def(3, "BASE", "xref door");
    doc.push_block(root.clone());
    doc.set_xrefs(vec![XrefDef {
        block: BlockId(3),
        path: "base.dwg".to_owned(),
        path_type: XrefPathType::Relative,
        kind: XrefKind::Attach,
        unloaded: false,
        stamp: None,
        layers: Vec::new(),
        blocks: vec![def(4, "LOCAL", "local door")],
        clip: None,
        report: XrefReport::default(),
    }]);
    doc
}

#[test]
fn block_text_is_read_only_when_asked_for() {
    let doc = with_blocks();
    let query = q("door", Options::default());
    let plain = find_all(&doc, Scope::Drawing, Reach::default(), &query);
    assert_eq!(plain.len(), 4);
    let blocks = Reach {
        blocks: true,
        ..Reach::default()
    };
    let hits = find_all(&doc, Scope::Drawing, blocks, &query);
    assert_eq!(hits.len(), 5);
    assert!(matches!(&hits[4].target, Target::Block { name, xref: None, .. } if name == "DOOR"));
    let both = Reach {
        blocks: true,
        xrefs: true,
        ..Reach::default()
    };
    let hits = find_all(&doc, Scope::Drawing, both, &query);
    // The anonymous block is never read; the two reference blocks are.
    assert_eq!(hits.len(), 7);
    assert!(
        hits.iter()
            .filter(|h| matches!(h.target, Target::Block { xref: Some(_), .. }))
            .count()
            == 2
    );
    // A space or a set of objects does not reach into definitions.
    assert_eq!(find_all(&doc, Scope::Space(None), both, &query).len(), 4);
}

#[test]
fn a_block_definition_is_rebuilt_with_the_new_text() {
    use crate::{BlockId, BlockObjectId};
    let doc = with_blocks();
    let def = doc.block(BlockId(1)).unwrap();
    let new = with_block_text(
        def,
        &[(
            BlockObjectId(1),
            crate::spell::Slot::Text,
            "gate swing".to_owned(),
        )],
    )
    .unwrap();
    let text = block_entity(&new, BlockObjectId(1)).unwrap();
    assert!(matches!(text, Entity::Text(t) if t.contents == "gate swing"));
    assert!(with_block_text(
        def,
        &[(BlockObjectId(9), crate::spell::Slot::Text, String::new())]
    )
    .is_none());
}
