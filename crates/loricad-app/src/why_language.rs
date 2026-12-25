//! The reasons the core gives for a refusal ("parameter 3 has no length"),
//! shown in the language of the interface (issue #138, step 7e).
//!
//! The core words a reason in English with the numbers and names filled in,
//! as outside callers read it. Here a reason that matches one of the
//! templates below is found again by its wording, so that it is translated
//! and filled again; any other reason is shown as it is, or translated whole
//! when it is a text of `fr.yml`.

use loricad_commands::Wording;
use loricad_ui::key;

/// The reasons that have a number or a name in them, as `key!`s of `fr.yml`.
/// A test checks that the core still words them so.
const TEMPLATES: &[&str] = &[
    key!("unknown schema version %{version}"),
    key!("parameter id %{id} is zero, repeated or not issued"),
    key!("parameter %{id} has no name, too many grips, no length or an unusable value set"),
    key!("action id %{id} is zero, repeated or not issued"),
    key!("action %{id} names a missing parameter"),
    key!("action %{id} does not suit its parameter, or has a multiplier or angle that is not usable, or an empty frame"),
    key!("action %{id} selects nothing, or its selection is unsorted or repeats"),
    key!("action %{id} selects object %{object}, which the block lacks"),
    key!("no parameter %{id}"),
    key!("no object %{id}"),
    key!("parameter %{id} has no length"),
    key!("parameter %{id} has an unusable value"),
    key!("object %{id} cannot be moved by an action"),
    key!("parameter %{id} does not exist"),
    key!("the value of parameter %{id} is not one its value set allows"),
    key!("lookup parameter %{id} %{reason}"),
    key!("visibility parameter %{id} has no states"),
    key!("visibility parameter %{id} has a state with no name or a name that repeats"),
    key!("state \"%{name}\" lists its hidden objects unsorted or repeated"),
    key!("state \"%{name}\" hides object %{object}, which the block lacks"),
    key!("Action \"%{name}\" lost %{lost} deleted object%{plural}."),
    key!("it has too many parameters or actions"),
    key!("its actions select too many objects"),
    key!("it has more than one visibility parameter"),
    key!("has no inputs or too many"),
    key!("has no rows or too many"),
    key!("has an input that is not a linear, rotation or flip parameter"),
    key!("names an input twice"),
    key!("has a row with no name, a name that repeats or is \"Custom\""),
    key!("has a row without a value for every input"),
    key!("has a row value its input's value set does not hold"),
    key!("has two rows with the same values"),
];

/// Why a block cannot go in the library or in a file
/// (`loricad_content::lcblock::HOLDS_IMAGE`, which a test compares), here so
/// that it is translated.
#[cfg(test)]
const HOLDS_IMAGE: &str = key!("A block with an image can only be used inside its drawing for now: it cannot go in the library or in a file of its own.");

/// A piece of a template: text to find, or a field to read.
enum Piece<'a> {
    Text(&'a str),
    Field(&'a str),
}

fn pieces(template: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(at) = rest.find("%{") {
        if at > 0 {
            out.push(Piece::Text(&rest[..at]));
        }
        let after = &rest[at + 2..];
        let Some(end) = after.find('}') else { break };
        out.push(Piece::Field(&after[..end]));
        rest = &after[end + 1..];
    }
    if !rest.is_empty() {
        out.push(Piece::Text(rest));
    }
    out
}

/// The values `text` gives the fields of `template`, if it is that template
/// filled in.
fn read(template: &str, text: &str) -> Option<Vec<(String, String)>> {
    let pieces = pieces(template);
    let mut values = Vec::new();
    let mut rest = text;
    let mut at = 0;
    while at < pieces.len() {
        match &pieces[at] {
            Piece::Text(literal) => {
                rest = rest.strip_prefix(literal)?;
            }
            Piece::Field(name) => {
                let value = match pieces.get(at + 1) {
                    Some(Piece::Text(next)) => {
                        let end = rest.find(next)?;
                        &rest[..end]
                    }
                    _ => rest,
                };
                if value.is_empty() && *name != "plural" {
                    return None;
                }
                values.push(((*name).to_owned(), value.to_owned()));
                rest = &rest[value.len()..];
            }
        }
        at += 1;
    }
    rest.is_empty().then_some(values)
}

/// `why` as a wording: its template filled again when it has one, else the
/// reason itself.
pub fn wording(why: &str) -> Wording {
    for template in TEMPLATES {
        if let Some(values) = read(template, why) {
            let wording = Wording::new(template, &[]);
            return values.into_iter().fold(wording, |w, (name, value)| {
                w.part(&name, Wording::plain(value))
            });
        }
    }
    Wording::plain(why)
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::{wording, HOLDS_IMAGE, TEMPLATES};

    #[test]
    fn the_refusal_of_a_block_with_an_image_is_the_one_translated() {
        assert_eq!(HOLDS_IMAGE, loricad_content::lcblock::HOLDS_IMAGE);
    }

    fn french(why: &str) -> String {
        wording(why).shown(&|text| Cow::Owned(rust_i18n::t!(text, locale = "fr").into_owned()))
    }

    #[test]
    fn a_reason_with_a_number_is_translated_and_filled_again() {
        assert_eq!(
            french("parameter 3 has no length"),
            "le paramètre 3 n'a pas de longueur"
        );
        assert_eq!(
            french("action 2 selects object 7, which the block lacks"),
            "l'action 2 sélectionne l'objet 7, que le bloc n'a pas"
        );
    }

    #[test]
    fn a_reason_nested_in_another_is_translated_too() {
        assert_eq!(
            french("lookup parameter 4 names an input twice"),
            "le paramètre de consultation 4 nomme deux fois la même entrée"
        );
    }

    #[test]
    fn a_fixed_reason_is_translated_whole() {
        assert_eq!(
            french("it has too many parameters or actions"),
            "il a trop de paramètres ou d'actions"
        );
    }

    #[test]
    fn an_unknown_reason_is_shown_as_it_is() {
        assert_eq!(french("something odd 5"), "something odd 5");
        assert_eq!(wording("something odd 5").english(), "something odd 5");
    }

    #[test]
    fn a_template_gives_back_the_reason_in_english() {
        let said = wording("state \"Open\" hides object 9, which the block lacks");
        assert_eq!(
            said.english(),
            "state \"Open\" hides object 9, which the block lacks"
        );
    }

    #[test]
    fn the_core_still_words_each_template_so() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../loricad-core/src/block");
        let mut source = String::new();
        for file in std::fs::read_dir(dir).unwrap() {
            let path = file.unwrap().path();
            if path.extension().is_some_and(|e| e == "rs") {
                source += &std::fs::read_to_string(path).unwrap();
            }
        }
        let squeeze = |text: &str| -> String {
            let mut out = String::new();
            let mut skipping = 0;
            for c in text.chars() {
                match c {
                    '{' => skipping += 1,
                    '}' if skipping > 0 => {
                        skipping -= 1;
                        if skipping == 0 {
                            out.push('~');
                        }
                    }
                    _ if skipping == 0 => out.push(c),
                    _ => {}
                }
            }
            out
        };
        // The string literals of the core, each with its fields as `~`.
        let mut literals = String::new();
        let mut rest = source.as_str();
        while let Some(open) = rest.find('"') {
            let body = &rest[open + 1..];
            let mut end = 0;
            let mut escaped = false;
            for (at, c) in body.char_indices() {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    end = at;
                    break;
                }
            }
            literals += &squeeze(&body[..end]);
            literals.push('\n');
            rest = &body[end + 1..];
        }
        let source = literals;
        for template in TEMPLATES {
            let plain = squeeze(&template.replace("%{", "{").replace('"', "\\\""));
            assert!(
                source.contains(&plain),
                "the core no longer says: {template}"
            );
        }
    }
}
