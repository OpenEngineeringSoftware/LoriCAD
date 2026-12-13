//! The places a drawing keeps words, and how to read and change one.

use crate::block::FieldText;
use crate::dimension::DimText;
use crate::mleader::MLeaderContent;
use crate::{Entity, EntityId};

/// One piece of text inside an object. An object may have several (a table's
/// cells, a block reference's attributes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Slot {
    /// A `TEXT` object's line.
    Text,
    /// An `MTEXT` object's contents.
    MText,
    /// A dimension's typed text (not its measurement).
    DimText,
    /// A multileader's text.
    MLeader,
    /// A table cell, by position in its row-by-row list.
    Cell(usize),
    /// An attribute value of a block reference, by position.
    Attribute(usize),
}

/// How the text of a slot is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextForm {
    /// Format codes: `\P` breaks, `{\Lunderlined}` groups, escapes.
    Formatted,
    /// Exactly what is shown.
    Plain,
}

/// Where a piece of text is: an object and a slot in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Place {
    pub id: EntityId,
    pub slot: Slot,
}

/// Every slot of an entity that holds words, with what it holds.
pub fn slots_of(entity: &Entity) -> Vec<(Slot, TextForm, &str)> {
    let mut out = Vec::new();
    match entity {
        Entity::Text(t) => out.push((Slot::Text, TextForm::Plain, t.contents.as_str())),
        Entity::MText(m) => out.push((Slot::MText, TextForm::Formatted, m.contents.as_str())),
        Entity::Dimension(d) => {
            if let DimText::Custom(text) = &d.text {
                out.push((Slot::DimText, TextForm::Formatted, text.as_str()));
            }
        }
        Entity::MLeader(m) => {
            if let MLeaderContent::MText(content) = &m.content {
                out.push((
                    Slot::MLeader,
                    TextForm::Formatted,
                    content.text.contents.as_str(),
                ));
            }
        }
        Entity::Table(t) => {
            for (i, cell) in t.cells.iter().enumerate() {
                out.push((Slot::Cell(i), TextForm::Plain, cell.as_str()));
            }
        }
        Entity::Insert(ins) => {
            for (i, a) in ins.attributes.iter().enumerate() {
                // A value built from fields is left alone: its words are
                // not all typed.
                if let FieldText::Literal(text) = &a.value {
                    out.push((Slot::Attribute(i), TextForm::Plain, text.as_str()));
                }
            }
        }
        _ => {}
    }
    out
}

/// The entity with the text of `slot` replaced by `contents`, or `None` when
/// the entity has no such slot.
pub fn with_slot_text(entity: &Entity, slot: Slot, contents: String) -> Option<Entity> {
    let mut out = entity.clone();
    match (&mut out, slot) {
        (Entity::Text(t), Slot::Text) => t.contents = contents,
        (Entity::MText(m), Slot::MText) => m.contents = contents,
        (Entity::Dimension(d), Slot::DimText) => match &mut d.text {
            DimText::Custom(text) => *text = contents,
            _ => return None,
        },
        (Entity::MLeader(m), Slot::MLeader) => match &mut m.content {
            MLeaderContent::MText(content) => content.text.contents = contents,
            MLeaderContent::None => return None,
        },
        (Entity::Table(t), Slot::Cell(i)) => *t.cells.get_mut(i)? = contents,
        (Entity::Insert(ins), Slot::Attribute(i)) => match &mut ins.attributes.get_mut(i)?.value {
            FieldText::Literal(text) => *text = contents,
            FieldText::Runs(_) => return None,
        },
        _ => return None,
    }
    Some(out)
}
