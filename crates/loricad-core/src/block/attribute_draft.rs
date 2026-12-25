//! What the Attribute Definition and Attribute Editor dialogs edit:
//! plain drafts of the values, checked and turned into the real thing in one
//! place, so the dialogs only draw.

use crate::block::attribute::{
    normalized_tag, tag_problem, AttributeDefinition, AttributeDefinitionId, AttributeFlags,
    AttributeReference, AttributeText, TextHorizontal, TextVertical,
};
use crate::block::{
    contents_of, field_edit, plain_runs, AttributeLines, DataField, FieldRun, FieldText, Insert,
};

pub use super::attribute_text_options::TextOptions;
use crate::{Attributes, Point, TextStyleId};

/// How text hangs on its point, from the dialog's list (the entries this
/// build can draw: aligned and fit text are not among them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Justification {
    Left,
    Center,
    Right,
    TopLeft,
    TopCenter,
    TopRight,
    MiddleLeft,
    MiddleCenter,
    MiddleRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl Justification {
    pub const ALL: [Justification; 12] = [
        Self::Left,
        Self::Center,
        Self::Right,
        Self::TopLeft,
        Self::TopCenter,
        Self::TopRight,
        Self::MiddleLeft,
        Self::MiddleCenter,
        Self::MiddleRight,
        Self::BottomLeft,
        Self::BottomCenter,
        Self::BottomRight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Left => key!("Left"),
            Self::Center => key!("Center"),
            Self::Right => key!("Right"),
            Self::TopLeft => key!("Top Left"),
            Self::TopCenter => key!("Top Center"),
            Self::TopRight => key!("Top Right"),
            Self::MiddleLeft => key!("Middle Left"),
            Self::MiddleCenter => key!("Middle Center"),
            Self::MiddleRight => key!("Middle Right"),
            Self::BottomLeft => key!("Bottom Left"),
            Self::BottomCenter => key!("Bottom Center"),
            Self::BottomRight => key!("Bottom Right"),
        }
    }

    pub fn parts(self) -> (TextHorizontal, TextVertical) {
        use TextHorizontal::{Center, Left, Right};
        use TextVertical::{Baseline, Bottom, Middle, Top};
        match self {
            Self::Left => (Left, Baseline),
            Self::Center => (Center, Baseline),
            Self::Right => (Right, Baseline),
            Self::TopLeft => (Left, Top),
            Self::TopCenter => (Center, Top),
            Self::TopRight => (Right, Top),
            Self::MiddleLeft => (Left, Middle),
            Self::MiddleCenter => (Center, Middle),
            Self::MiddleRight => (Right, Middle),
            Self::BottomLeft => (Left, Bottom),
            Self::BottomCenter => (Center, Bottom),
            Self::BottomRight => (Right, Bottom),
        }
    }

    pub fn from_parts(h: TextHorizontal, v: TextVertical) -> Self {
        Self::ALL
            .into_iter()
            .find(|j| j.parts() == (h, v))
            .unwrap_or(Self::Left)
    }
}

/// The Attribute Definition dialog.
#[derive(Clone, Debug, PartialEq)]
pub struct DefinitionDraft {
    pub invisible: bool,
    pub constant: bool,
    pub verify: bool,
    pub preset: bool,
    pub lock_position: bool,
    /// Multiple lines: the default may hold line breaks and the text wraps
    /// at `boundary_width`.
    pub multiline: bool,
    pub tag: String,
    pub prompt: String,
    /// Text and data fields as they are typed; a line break is a new line
    /// of a multiline attribute.
    pub default_value: FieldText,
    /// Where the caret was in the default, in characters as it reads, for a
    /// field to go in there; the end when it is not known.
    pub caret: Option<usize>,
    pub justification: Justification,
    pub style: TextStyleId,
    pub height: f64,
    /// Degrees counter-clockwise.
    pub rotation: f64,
    /// Where a multiline attribute wraps; 0 for no wrapping.
    pub boundary_width: f64,
    /// Whether the insertion point is picked on the screen afterwards.
    pub on_screen: bool,
    pub x: f64,
    pub y: f64,
}

impl DefinitionDraft {
    /// The dialog as it opens: the modes and text height last used.
    pub fn new(
        flags: AttributeFlags,
        lock_position: bool,
        height: f64,
        style: TextStyleId,
    ) -> Self {
        Self {
            invisible: flags.invisible(),
            constant: flags.constant(),
            verify: flags.verify(),
            preset: flags.preset(),
            lock_position,
            multiline: false,
            tag: String::new(),
            prompt: String::new(),
            default_value: FieldText::default(),
            caret: None,
            justification: Justification::Left,
            style,
            height,
            rotation: 0.0,
            boundary_width: 0.0,
            on_screen: true,
            x: 0.0,
            y: 0.0,
        }
    }

    /// Put the data field `field` (evaluated, so it shows its value) in the
    /// default, where the caret was.
    pub fn set_field(&mut self, field: DataField) {
        let runs = field_edit::runs_of(&self.default_value);
        let caret = self.caret.take();
        let at = caret.unwrap_or_else(|| field_edit::shown(&runs).chars().count());
        self.default_value = field_edit::text_of(&field_edit::with_field(&runs, at, field));
    }

    /// The modes, as stored. A constant attribute is never asked for, so it
    /// is neither verified nor preset.
    pub fn flags(&self) -> AttributeFlags {
        AttributeFlags(0)
            .with(AttributeFlags::INVISIBLE, self.invisible)
            .with(AttributeFlags::CONSTANT, self.constant)
            .with(AttributeFlags::VERIFY, self.verify && !self.constant)
            .with(AttributeFlags::PRESET, self.preset && !self.constant)
    }

    /// Why the dialog cannot be accepted, if it cannot.
    pub fn problem(&self) -> Option<String> {
        if let Some(why) = tag_problem(self.tag.trim()) {
            return Some(why.to_owned());
        }
        if !(self.height.is_finite() && self.height > 0.0) {
            return Some(key!("The text height must be above zero.").to_owned());
        }
        if !self.rotation.is_finite() {
            return Some(key!("The rotation is not a number.").to_owned());
        }
        if self.multiline && !(self.boundary_width.is_finite() && self.boundary_width >= 0.0) {
            return Some(key!("The boundary width must be zero or above.").to_owned());
        }
        if !(self.on_screen || (self.x.is_finite() && self.y.is_finite())) {
            return Some(key!("The insertion point is not a number.").to_owned());
        }
        None
    }

    /// The point typed in, when it is not picked.
    pub fn typed_point(&self) -> Point {
        Point::new(self.x, self.y)
    }

    /// The definition this describes, with the tag in upper case.
    pub fn definition(&self, id: AttributeDefinitionId, at: Point) -> AttributeDefinition {
        let (horizontal, vertical) = self.justification.parts();
        let mut text = AttributeText::new(at, self.height, self.style);
        text.rotation = crate::arc::normalize(self.rotation.to_radians());
        text.horizontal = horizontal;
        text.vertical = vertical;
        let default_value = if self.multiline {
            text.lines = Some(AttributeLines {
                width: self.boundary_width,
            });
            contents_of(&field_edit::runs_of(&self.default_value))
        } else {
            self.default_value.clone()
        };
        AttributeDefinition {
            id,
            tag: normalized_tag(self.tag.trim()),
            prompt: if self.constant {
                String::new()
            } else {
                self.prompt.clone()
            },
            default_value,
            flags: self.flags(),
            lock_position: self.lock_position,
            field_length: 0,
            numbered: false,
            text,
        }
    }
}

/// One row of the attribute list, with the settings of the other tabs.
#[derive(Clone, Debug, PartialEq)]
pub struct EditorRow {
    pub tag: String,
    pub prompt: String,
    /// The value as it is edited: text and data fields, each field one
    /// unit that text may be typed before or after. A multiline value is
    /// edited as it reads, a line break for each new line.
    pub runs: Vec<FieldRun>,
    /// Whether no definition of the block stands behind it.
    pub orphan: bool,
    pub text: TextOptions,
    pub look: Attributes,
}

/// The Attribute Editor.
#[derive(Clone, Debug, PartialEq)]
pub struct EditorDraft {
    pub block: String,
    pub rows: Vec<EditorRow>,
    original: Vec<EditorRow>,
    pub selected: usize,
    /// The tab: 0 Attribute, 1 Text Options, 2 Properties.
    pub tab: usize,
    /// Where the caret was in the selected value, in characters as it
    /// reads, for a field to go in there; the end when it is not known.
    pub caret: Option<usize>,
}

impl EditorRow {
    /// The value as it reads, each field by its value.
    pub fn text(&self) -> String {
        field_edit::shown(&self.runs)
    }

    /// Make the value the plain `text`.
    pub fn set_text(&mut self, text: &str) {
        self.runs = field_edit::runs_of(&FieldText::Literal(text.to_owned()));
    }

    /// Whether the value holds a data field.
    pub fn has_field(&self) -> bool {
        self.runs.iter().any(|r| matches!(r, FieldRun::Field(_)))
    }
}

impl EditorDraft {
    /// The editor on `insert`, whose own properties are `own`.
    pub fn new(insert: &Insert, own: &Attributes) -> Self {
        let rows: Vec<EditorRow> = insert
            .attributes
            .iter()
            .map(|r| {
                let definition = r
                    .source
                    .and_then(|id| insert.block.attribute_definition(id))
                    .and_then(|e| match &e.entity {
                        crate::Entity::AttributeDefinition(d) => Some(d),
                        _ => None,
                    });
                EditorRow {
                    tag: r.tag.clone(),
                    prompt: definition.map_or_else(|| r.tag.clone(), |d| d.prompt.clone()),
                    runs: match r.text.lines {
                        Some(_) => plain_runs(&r.value),
                        None => field_edit::runs_of(&r.value),
                    },
                    orphan: definition.is_none(),
                    text: TextOptions::of(&r.text),
                    look: insert.attribute_attributes(r, own),
                }
            })
            .collect();
        Self {
            block: insert.block.name.clone(),
            original: rows.clone(),
            rows,
            selected: 0,
            tab: 0,
            caret: None,
        }
    }

    /// Put the data field `field` (evaluated, so it shows its value) in the
    /// attribute selected, where its caret was.
    pub fn set_field(&mut self, field: DataField) {
        let caret = self.caret.take();
        if let Some(row) = self.rows.get_mut(self.selected) {
            let at = caret.unwrap_or_else(|| row.text().chars().count());
            row.runs = field_edit::with_field(&row.runs, at, field);
        }
    }

    /// Whether anything was changed since it opened (Apply is for this).
    pub fn is_changed(&self) -> bool {
        self.rows != self.original
    }

    /// Why the editor cannot be accepted, if it cannot.
    pub fn problem(&self) -> Option<String> {
        self.rows.iter().find_map(|row| {
            let t = &row.text;
            let bad = !(t.height.is_finite() && t.height > 0.0)
                || !(t.width_factor.is_finite() && t.width_factor > 0.0)
                || !(t.rotation.is_finite() && t.oblique.is_finite())
                || t.boundary_width
                    .is_some_and(|w| !(w.is_finite() && w >= 0.0));
            bad.then(|| format!("The text settings of {} are not valid.", row.tag))
        })
    }

    /// `insert` with the changes made to the rows, or `None` when nothing
    /// was changed. Only a row that was changed is touched. A look equal to
    /// what the attribute would follow anyway is stored as "follows".
    pub fn apply(&self, insert: &Insert, own: &Attributes) -> Option<Insert> {
        if !self.is_changed() || self.rows.len() != insert.attributes.len() {
            return None;
        }
        let mut out = insert.clone();
        for (i, (row, before)) in self.rows.iter().zip(&self.original).enumerate() {
            if row == before {
                continue;
            }
            let mut r: AttributeReference = insert.attributes[i].clone();
            if row.runs != before.runs {
                r.value = match before.text.boundary_width {
                    Some(_) => contents_of(&row.runs),
                    None => field_edit::text_of(&row.runs),
                };
            }
            if row.text != before.text {
                row.text.write(&mut r.text);
            }
            if row.look != before.look {
                r.attrs = Some(row.look.clone());
                let follows = AttributeReference {
                    attrs: None,
                    ..r.clone()
                };
                if insert.attribute_attributes(&follows, own) == row.look {
                    r.attrs = None;
                }
            }
            out.attributes[i] = r;
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::block::{BlockDef, BlockEntity};
    use crate::{Attr, Color, Entity, LayerId};

    fn definition(id: u64, tag: &str, prompt: &str) -> BlockEntity {
        let d = DefinitionDraft {
            tag: tag.into(),
            prompt: prompt.into(),
            default_value: "dflt".into(),
            ..DefinitionDraft::new(AttributeFlags(0), false, 2.0, TextStyleId::STANDARD)
        }
        .definition(AttributeDefinitionId(id), Point::new(0.0, 1.0));
        BlockEntity {
            id: crate::BlockObjectId(id),
            entity: Entity::AttributeDefinition(Box::new(d)),
            attrs: Attributes::on_layer(LayerId::DEFAULT),
        }
    }

    fn insert() -> Insert {
        let block = Arc::new(BlockDef {
            unit: Default::default(),
            id: crate::BlockId(1),
            name: "Door".into(),
            base: Point::default(),
            description: String::new(),
            entities: vec![definition(1, "A", "A?"), definition(2, "B", "B?")],
            dynamic: None,
        });
        let mut i = Insert::new(block.clone(), Point::new(5.0, 5.0));
        i.attributes = block.new_references(|d| d.default_value.clone());
        i
    }

    #[test]
    fn a_definition_needs_a_tag_and_a_height_and_a_constant_is_neither_verified_nor_preset() {
        let mut d = DefinitionDraft::new(AttributeFlags(0), true, 1.0, TextStyleId::STANDARD);
        assert!(d.problem().is_some(), "no tag");
        d.tag = "two words".into();
        assert!(d.problem().is_some());
        d.tag = "part_no".into();
        assert_eq!(d.problem(), None);
        d.height = 0.0;
        assert!(d.problem().is_some());
        d.height = 2.5;
        d.verify = true;
        d.preset = true;
        d.constant = true;
        d.prompt = "ignored".into();
        let def = d.definition(AttributeDefinitionId(4), Point::new(1.0, 2.0));
        assert_eq!(def.tag, "PART_NO");
        assert_eq!(def.flags.0, AttributeFlags::CONSTANT);
        assert_eq!(def.prompt, "", "a constant has no prompt");
        assert!(def.lock_position);
    }

    #[test]
    fn a_field_goes_into_the_default_where_the_caret_was() {
        use crate::block::FieldValue;
        let field = DataField::new("AcVar", "x", Some(FieldValue::Text("now".into())));
        let mut d = DefinitionDraft::new(AttributeFlags(0), false, 1.0, TextStyleId::STANDARD);
        d.tag = "A".into();
        d.default_value = "on {}\nend".into();
        d.caret = Some(3);
        d.set_field(field.clone());
        assert_eq!(d.default_value.display(), "on now{}\nend");
        assert_eq!(d.caret, None);
        d.multiline = true;
        let def = d.definition(AttributeDefinitionId(1), Point::default());
        assert!(def.default_value.has_fields());
        assert_eq!(
            field_edit::shown(&plain_runs(&def.default_value)),
            "on now{}\nend",
            "the text is escaped, the field is not"
        );
        // With no caret known, at the end.
        d.default_value = "on ".into();
        d.set_field(field);
        assert_eq!(d.default_value.display(), "on now");
    }

    #[test]
    fn justification_maps_both_ways() {
        for j in Justification::ALL {
            let (h, v) = j.parts();
            assert_eq!(Justification::from_parts(h, v), j, "{}", j.label());
        }
        let mut d = DefinitionDraft::new(AttributeFlags(0), false, 1.0, TextStyleId::STANDARD);
        d.tag = "A".into();
        d.justification = Justification::MiddleCenter;
        d.rotation = 90.0;
        let def = d.definition(AttributeDefinitionId(1), Point::default());
        assert_eq!(
            (def.text.horizontal, def.text.vertical),
            (TextHorizontal::Center, TextVertical::Middle)
        );
        assert!((def.text.rotation - std::f64::consts::PI / 2.0).abs() < 1e-12);
    }

    #[test]
    fn the_editor_lists_the_attributes_with_their_prompts_and_changes_nothing_until_edited() {
        let i = insert();
        let own = Attributes::on_layer(LayerId::DEFAULT);
        let draft = EditorDraft::new(&i, &own);
        assert_eq!(draft.block, "Door");
        let tags: Vec<_> = draft.rows.iter().map(|r| (&*r.tag, &*r.prompt)).collect();
        assert_eq!(tags, [("A", "A?"), ("B", "B?")]);
        assert!(!draft.is_changed());
        assert_eq!(draft.apply(&i, &own), None);
    }

    #[test]
    fn editing_a_value_changes_that_attribute_only() {
        let i = insert();
        let own = Attributes::on_layer(LayerId::DEFAULT);
        let mut draft = EditorDraft::new(&i, &own);
        draft.rows[1].set_text("new");
        assert!(draft.is_changed());
        let out = draft.apply(&i, &own).unwrap();
        assert_eq!(out.attributes[0], i.attributes[0]);
        assert_eq!(out.attributes[1].value.display(), "new");
        assert_eq!(out.attributes[1].text, i.attributes[1].text);
    }

    #[test]
    fn text_options_and_properties_are_written_and_a_look_that_follows_is_not_stored() {
        let i = insert();
        let own = Attributes::on_layer(LayerId::DEFAULT);
        let mut draft = EditorDraft::new(&i, &own);
        let row = &mut draft.rows[0];
        row.text.height = 5.0;
        row.text.justification = Justification::BottomRight;
        row.text.backwards = true;
        row.text.rotation = 45.0;
        row.look.color = Attr::Set(Color::Rgb(9, 9, 9));
        let out = draft.apply(&i, &own).unwrap();
        let r = &out.attributes[0];
        assert_eq!(r.text.height, 5.0);
        assert_eq!(r.text.generation_flags & 2, 2);
        assert_eq!(
            (r.text.horizontal, r.text.vertical),
            (TextHorizontal::Right, TextVertical::Bottom)
        );
        assert!(r.attrs.is_some());
        // Setting the look back to what it follows stores nothing.
        let mut back = EditorDraft::new(&out, &own);
        back.rows[0].look = Attributes::on_layer(LayerId::DEFAULT);
        let out = back.apply(&out, &own).unwrap();
        assert_eq!(out.attributes[0].attrs, None);
    }

    #[test]
    fn a_data_field_stays_a_field_and_text_typed_around_it_is_kept() {
        use crate::block::{field_edit, DataField, FieldRun, FieldValue};
        let mut i = insert();
        let field = DataField::new("AcVar", "x", Some(FieldValue::Text("shown".into())));
        i.attributes[0].value = FieldText::Runs(vec![FieldRun::Field(field)]);
        let own = Attributes::on_layer(LayerId::DEFAULT);
        let mut draft = EditorDraft::new(&i, &own);
        assert!(draft.rows[0].has_field());
        assert_eq!(draft.rows[0].text(), "shown");
        draft.rows[0].text.height = 3.0;
        let out = draft.apply(&i, &own).unwrap();
        assert_eq!(out.attributes[0].value, i.attributes[0].value);
        assert_eq!(out.attributes[0].text.height, 3.0);
        // Typed before and after it, as in the list's value cell.
        let runs = field_edit::edited(&draft.rows[0].runs, "Ref shown", 4);
        let runs = field_edit::edited(&runs, "Ref shown!", 10);
        draft.rows[0].runs = runs;
        let out = draft.apply(&i, &own).unwrap();
        assert!(out.attributes[0].value.has_fields(), "the field stays");
        assert_eq!(out.attributes[0].value.display(), "Ref shown!");
    }

    #[test]
    fn a_zero_height_or_width_is_a_problem() {
        let i = insert();
        let own = Attributes::on_layer(LayerId::DEFAULT);
        let mut draft = EditorDraft::new(&i, &own);
        assert_eq!(draft.problem(), None);
        draft.rows[0].text.width_factor = 0.0;
        assert!(draft.problem().unwrap().contains('A'));
    }
}

#[cfg(test)]
mod field_row_tests {
    use super::*;
    use crate::block::{BlockDef, BlockEntity, FieldValue};
    use crate::{Entity, LayerId};
    use std::sync::Arc;

    fn two_attributes() -> Insert {
        let def = |id: u64, tag: &str| BlockEntity {
            id: crate::BlockObjectId(1),
            entity: Entity::AttributeDefinition(Box::new(
                DefinitionDraft {
                    tag: tag.into(),
                    prompt: tag.into(),
                    default_value: "d".into(),
                    ..DefinitionDraft::new(AttributeFlags(0), false, 2.0, TextStyleId::STANDARD)
                }
                .definition(AttributeDefinitionId(id), Point::new(0.0, 1.0)),
            )),
            attrs: Attributes::on_layer(LayerId::DEFAULT),
        };
        let block = Arc::new(BlockDef {
            unit: Default::default(),
            id: crate::BlockId(1),
            name: "Door".into(),
            base: Point::default(),
            description: String::new(),
            entities: vec![def(1, "A"), def(2, "B")],
            dynamic: None,
        });
        let mut i = Insert::new(block.clone(), Point::new(5.0, 5.0));
        i.attributes = block.new_references(|d| d.default_value.clone());
        i
    }

    #[test]
    fn a_field_chosen_for_a_row_goes_after_its_text_and_nothing_else_changes() {
        let insert = two_attributes();
        let own = Attributes::on_layer(LayerId::DEFAULT);
        let mut draft = EditorDraft::new(&insert, &own);
        draft.selected = 1;
        draft.set_field(DataField::new(
            "AcVar",
            r"\AcVar Title",
            Some(FieldValue::Text("Plot 7".into())),
        ));
        assert!(draft.is_changed());
        assert_eq!(draft.rows[1].text(), "dPlot 7");
        let out = draft.apply(&insert, &own).expect("a change");
        assert_eq!(out.attributes[1].value.display(), "dPlot 7");
        assert!(out.attributes[1].value.has_fields());
        assert_eq!(
            out.attributes[0], insert.attributes[0],
            "the other is untouched"
        );
    }

    #[test]
    fn a_field_goes_where_the_caret_was_and_at_the_end_when_it_is_not_known() {
        let mut insert = two_attributes();
        insert.attributes[0].value = FieldText::Runs(vec![FieldRun::Field(DataField::new(
            "AcVar",
            "x",
            Some(FieldValue::Text("old".into())),
        ))]);
        let own = Attributes::on_layer(LayerId::DEFAULT);
        let mut draft = EditorDraft::new(&insert, &own);
        assert!(draft.rows[0].has_field());
        let new = DataField::new("AcVar", "y", Some(FieldValue::Text("new".into())));
        draft.caret = Some(0);
        draft.set_field(new.clone());
        let out = draft.apply(&insert, &own).unwrap();
        assert_eq!(out.attributes[0].value.display(), "newold");
        assert_eq!(draft.caret, None, "the caret is used once");
        draft.set_field(new);
        assert_eq!(draft.rows[0].text(), "newoldnew");
    }
}
