//! Changing one thing of an attribute definition that is already drawn: its
//! texts, its modes, or whether it holds several lines. The rules are those
//! of the Attribute Definition dialog. References already inserted are not
//! touched: ATTSYNC brings them up to date.

use super::attribute::{normalized_tag, tag_problem, AttributeDefinition, AttributeFlags};
use super::attribute_lines::{contents_of, plain_runs, prompt_value, typed_value, AttributeLines};
use super::field::FieldRun;
use super::field_edit;

/// A yes-or-no property of a definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DefinitionMode {
    Invisible,
    Constant,
    Verify,
    Preset,
    LockPosition,
    Multiline,
}

impl DefinitionMode {
    pub const ALL: [DefinitionMode; 6] = [
        Self::Invisible,
        Self::Constant,
        Self::Verify,
        Self::Preset,
        Self::LockPosition,
        Self::Multiline,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Invisible => key!("Invisible"),
            Self::Constant => key!("Constant"),
            Self::Verify => key!("Verify"),
            Self::Preset => key!("Preset"),
            Self::LockPosition => key!("Lock position"),
            Self::Multiline => key!("Multiple lines"),
        }
    }

    /// Whether it says how the value is asked for, which a constant never is.
    pub fn is_about_asking(self) -> bool {
        matches!(self, Self::Verify | Self::Preset)
    }
}

/// One change to a definition.
#[derive(Clone, Debug, PartialEq)]
pub enum DefinitionEdit {
    Tag(String),
    Prompt(String),
    /// As typed on one line, `\P` for each new line of a multiline one.
    Default(String),
    Mode(DefinitionMode, bool),
    /// Where a multiline one wraps; 0 for no wrapping.
    Width(f64),
}

impl DefinitionEdit {
    /// Why no definition can take this, if none can.
    pub fn problem(&self) -> Option<&'static str> {
        match self {
            Self::Tag(tag) => tag_problem(&normalized_tag(tag.trim())),
            Self::Width(width) if !(width.is_finite() && *width >= 0.0) => {
                Some(key!("The boundary width must be zero or above."))
            }
            _ => None,
        }
    }
}

impl AttributeDefinition {
    pub fn mode(&self, mode: DefinitionMode) -> bool {
        match mode {
            DefinitionMode::Invisible => self.flags.invisible(),
            DefinitionMode::Constant => self.flags.constant(),
            DefinitionMode::Verify => self.flags.verify(),
            DefinitionMode::Preset => self.flags.preset(),
            DefinitionMode::LockPosition => self.lock_position,
            DefinitionMode::Multiline => self.text.lines.is_some(),
        }
    }

    /// The default on one line, `\P` for each new line of a multiline one.
    pub fn shown_default(&self) -> String {
        prompt_value(&self.default_value, self.text.lines.is_some())
    }

    /// This definition with `edit` made, or `None` when that changes nothing
    /// or does not apply to it (the prompt of a constant, a default that
    /// holds a data field, the width of a single line).
    pub fn edited(&self, edit: &DefinitionEdit) -> Option<AttributeDefinition> {
        if edit.problem().is_some() {
            return None;
        }
        let mut out = self.clone();
        match edit {
            DefinitionEdit::Tag(tag) => out.tag = normalized_tag(tag.trim()),
            DefinitionEdit::Prompt(_) if self.flags.constant() => return None,
            DefinitionEdit::Prompt(prompt) => out.prompt = prompt.clone(),
            // One that reads the same keeps its formatting.
            DefinitionEdit::Default(typed)
                if self.default_value.has_fields() || self.shown_default() == *typed =>
            {
                return None
            }
            DefinitionEdit::Default(typed) => {
                out.default_value = typed_value(typed, self.text.lines.is_some());
            }
            DefinitionEdit::Mode(mode, on) => out.set_mode(*mode, *on),
            DefinitionEdit::Width(width) => out.text.lines.as_mut()?.width = *width,
        }
        (out != *self && out.validate().is_ok()).then_some(out)
    }

    fn set_mode(&mut self, mode: DefinitionMode, on: bool) {
        let bit = match mode {
            DefinitionMode::LockPosition => {
                self.lock_position = on;
                return;
            }
            DefinitionMode::Multiline => return self.set_multiline(on),
            // A constant is never asked for.
            _ if mode.is_about_asking() && self.flags.constant() => return,
            DefinitionMode::Constant => {
                if on {
                    self.prompt.clear();
                    self.flags = self
                        .flags
                        .with(AttributeFlags::VERIFY | AttributeFlags::PRESET, false);
                }
                AttributeFlags::CONSTANT
            }
            DefinitionMode::Invisible => AttributeFlags::INVISIBLE,
            DefinitionMode::Verify => AttributeFlags::VERIFY,
            DefinitionMode::Preset => AttributeFlags::PRESET,
        };
        self.flags = self.flags.with(bit, on);
    }

    /// Several lines, not wrapped until a width is given, or one: line breaks
    /// become spaces and formatting is dropped. Data fields stay fields.
    fn set_multiline(&mut self, on: bool) {
        if on == self.text.lines.is_some() {
            return;
        }
        if on {
            self.text.lines = Some(AttributeLines::default());
            self.default_value = contents_of(&field_edit::runs_of(&self.default_value));
        } else {
            self.text.lines = None;
            let runs: Vec<FieldRun> = plain_runs(&self.default_value)
                .into_iter()
                .map(|run| match run {
                    FieldRun::Literal(s) => FieldRun::Literal(s.replace('\n', " ")),
                    field => field,
                })
                .collect();
            self.default_value = field_edit::text_of(&runs);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::attribute_draft::DefinitionDraft;
    use crate::block::{AttributeDefinitionId, DataField, FieldText, FieldValue};
    use crate::{Point, TextStyleId};

    fn definition() -> AttributeDefinition {
        DefinitionDraft {
            tag: "PART".into(),
            prompt: "Which part?".into(),
            default_value: "none".into(),
            ..DefinitionDraft::new(AttributeFlags(0), false, 2.5, TextStyleId::STANDARD)
        }
        .definition(AttributeDefinitionId(1), Point::default())
    }

    fn mode(d: &AttributeDefinition, mode: DefinitionMode, on: bool) -> AttributeDefinition {
        d.edited(&DefinitionEdit::Mode(mode, on)).expect("a change")
    }

    fn field() -> FieldRun {
        let value = Some(FieldValue::Text("now".into()));
        FieldRun::Field(DataField::new("AcVar", "x", value))
    }

    #[test]
    fn a_tag_is_stored_in_upper_case_and_a_bad_one_is_refused() {
        let d = definition();
        let out = d.edited(&DefinitionEdit::Tag(" room_no ".into())).unwrap();
        assert_eq!(out.tag, "ROOM_NO");
        assert_eq!(d.edited(&DefinitionEdit::Tag("part".into())), None);
        for bad in ["", "two words", "no!"] {
            let edit = DefinitionEdit::Tag(bad.into());
            assert!(edit.problem().is_some(), "{bad:?}");
            assert_eq!(d.edited(&edit), None);
        }
    }

    #[test]
    fn constant_clears_the_prompt_and_what_is_about_asking() {
        let d = mode(&definition(), DefinitionMode::Verify, true);
        let mut d = mode(&d, DefinitionMode::Preset, true);
        // A bit this build does not know.
        d.flags.0 |= 0x40;
        let constant = mode(&d, DefinitionMode::Constant, true);
        assert_eq!(constant.flags.0, 0x40 | AttributeFlags::CONSTANT);
        assert_eq!(constant.prompt, "");
        for edit in [
            DefinitionEdit::Prompt("again?".into()),
            DefinitionEdit::Mode(DefinitionMode::Verify, true),
            DefinitionEdit::Mode(DefinitionMode::Preset, true),
        ] {
            assert_eq!(constant.edited(&edit), None, "{edit:?}");
        }
        let asked = mode(&constant, DefinitionMode::Constant, false);
        assert!(asked
            .edited(&DefinitionEdit::Prompt("again?".into()))
            .is_some());
    }

    #[test]
    fn every_mode_goes_on_and_off_again() {
        for m in DefinitionMode::ALL {
            let on = mode(&definition(), m, true);
            assert!(on.mode(m), "{m:?}");
            assert_eq!(on.edited(&DefinitionEdit::Mode(m, true)), None);
            assert!(!mode(&on, m, false).mode(m), "{m:?}");
        }
    }

    #[test]
    fn several_lines_escape_the_text_and_do_not_wrap() {
        let mut d = definition();
        d.default_value = "a {b} \\c".into();
        let lines = mode(&d, DefinitionMode::Multiline, true);
        assert_eq!(lines.text.lines, Some(AttributeLines { width: 0.0 }));
        assert_eq!(lines.shown_default(), "a {b} \\c");
        assert_eq!(mode(&lines, DefinitionMode::Multiline, false), d);
    }

    #[test]
    fn one_line_has_spaces_for_line_breaks_and_no_formatting() {
        let mut d = mode(&definition(), DefinitionMode::Multiline, true);
        d.default_value = FieldText::Runs(vec![
            FieldRun::Literal("{\\fArial|b1;One}\\Ptwo ".into()),
            field(),
        ]);
        let line = mode(&d, DefinitionMode::Multiline, false);
        assert_eq!(line.default_value.display(), "One two now");
        assert!(line.default_value.has_fields(), "the field stays");
    }

    #[test]
    fn a_default_is_typed_with_backslash_p_and_keeps_its_formatting_when_unchanged() {
        let mut d = mode(&definition(), DefinitionMode::Multiline, true);
        d.default_value = "{\\fArial|b1;One}\\Ptwo".into();
        assert_eq!(d.shown_default(), "One\\Ptwo");
        assert_eq!(d.edited(&DefinitionEdit::Default("One\\Ptwo".into())), None);
        let out = d
            .edited(&DefinitionEdit::Default("1\\P{2}".into()))
            .unwrap();
        assert_eq!(out.default_value.display(), "1\\P\\{2\\}");
        d.default_value = FieldText::Runs(vec![field()]);
        assert_eq!(d.edited(&DefinitionEdit::Default("x".into())), None);
    }

    #[test]
    fn only_several_lines_have_a_width_and_it_is_not_negative() {
        let d = definition();
        assert_eq!(d.edited(&DefinitionEdit::Width(5.0)), None);
        let lines = mode(&d, DefinitionMode::Multiline, true);
        let out = lines.edited(&DefinitionEdit::Width(5.0)).unwrap();
        assert_eq!(out.text.lines, Some(AttributeLines { width: 5.0 }));
        for bad in [-1.0, f64::NAN] {
            assert!(DefinitionEdit::Width(bad).problem().is_some());
            assert_eq!(lines.edited(&DefinitionEdit::Width(bad)), None);
        }
    }
}
