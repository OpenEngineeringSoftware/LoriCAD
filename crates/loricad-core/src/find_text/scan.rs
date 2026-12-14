//! Finding a search string in the text of a drawing, and replacing it.

use std::ops::Range;

use super::blocks::block_items;
use super::matcher::Query;
use crate::layout::LayoutId;
use crate::spell::{correct, gather, Item, Place, Plain, Scope, Slot, TextForm};
use crate::{BlockId, BlockObjectId, Document};

/// Which kinds of text a search reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kinds {
    /// `TEXT` and `MTEXT`.
    pub text: bool,
    /// Dimension text typed over the measurement, and multileader text.
    pub dimension: bool,
    /// Table cells.
    pub table: bool,
    /// Block attribute values.
    pub attribute: bool,
}

impl Default for Kinds {
    fn default() -> Self {
        Self {
            text: true,
            dimension: true,
            table: true,
            attribute: true,
        }
    }
}

impl Kinds {
    pub fn allows(&self, slot: Slot) -> bool {
        match slot {
            Slot::Text | Slot::MText => self.text,
            Slot::DimText | Slot::MLeader => self.dimension,
            Slot::Cell(_) => self.table,
            Slot::Attribute(_) => self.attribute,
        }
    }
}

/// Which text a search reads, besides the scope.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reach {
    pub kinds: Kinds,
    /// Read text on layers that are off or frozen too.
    pub hidden: bool,
    /// Read the text inside the drawing's block definitions.
    pub blocks: bool,
    /// Read the text inside external references (it cannot be replaced).
    pub xrefs: bool,
}

/// Which piece of text a hit is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// An object of the drawing.
    Object(Place),
    /// An object inside a block definition.
    Block {
        block: BlockId,
        name: String,
        /// The reference it belongs to, when it is in one.
        xref: Option<BlockId>,
        object: BlockObjectId,
        slot: Slot,
    },
}

impl Target {
    pub fn slot(&self) -> Slot {
        match self {
            Target::Object(place) => place.slot,
            Target::Block { slot, .. } => *slot,
        }
    }
}

/// One place the search string is found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub target: Target,
    /// Where it is among the pieces of text read (a hit's position in a
    /// list, kept to carry on from it after an edit).
    pub order: usize,
    /// The bytes of the slot's contents it covers, format codes included.
    pub range: Range<usize>,
    /// What was found, as written.
    pub found: String,
    /// A few words before it and after it.
    pub before: String,
    pub after: String,
    pub layout: Option<LayoutId>,
}

/// How much of the words round a hit is kept.
const CONTEXT: usize = 24;

fn plain_of(contents: &str, form: TextForm) -> Plain {
    match form {
        TextForm::Plain => Plain::identity(contents),
        TextForm::Formatted => Plain::formatted(contents),
    }
}

/// The text to read: what `scope` holds, as `reach` allows.
pub fn items(doc: &Document, scope: Scope<'_>, reach: Reach) -> Vec<Item> {
    gather(doc, scope)
        .into_iter()
        .filter(|item| reach.kinds.allows(item.place.slot))
        .filter(|item| reach.hidden || doc.object(item.place.id).is_some_and(|o| doc.is_visible(o)))
        .collect()
}

/// Every place `query` is found in the text `scope` holds, in drawing order.
pub fn find_all(doc: &Document, scope: Scope<'_>, reach: Reach, query: &Query) -> Vec<Hit> {
    let mut out = Vec::new();
    let objects = items(doc, scope, reach);
    let first = objects.len();
    for (order, item) in objects.iter().enumerate() {
        let layout = doc.object(item.place.id).and_then(|o| o.layout);
        let plain = plain_of(&item.contents, item.form);
        for found in query.find_all(&plain.text) {
            let Some(range) = plain.source_of(found.clone()) else {
                continue;
            };
            out.push(Hit {
                target: Target::Object(item.place),
                order,
                range,
                found: plain.text[found.clone()].to_owned(),
                before: tail(&plain.text[..found.start], CONTEXT),
                after: head(&plain.text[found.end..], CONTEXT),
                layout,
            });
        }
    }
    // Block definitions belong to the whole drawing, not to a space or a
    // set of objects.
    let inside = if scope == Scope::Drawing {
        block_items(doc, reach)
    } else {
        Vec::new()
    };
    for (n, item) in inside.iter().enumerate() {
        let plain = plain_of(&item.contents, item.form);
        for found in query.find_all(&plain.text) {
            let Some(range) = plain.source_of(found.clone()) else {
                continue;
            };
            out.push(Hit {
                target: Target::Block {
                    block: item.block,
                    name: item.name.clone(),
                    xref: item.xref,
                    object: item.object,
                    slot: item.slot,
                },
                order: first + n,
                range,
                found: plain.text[found.clone()].to_owned(),
                before: tail(&plain.text[..found.start], CONTEXT),
                after: head(&plain.text[found.end..], CONTEXT),
                layout: None,
            });
        }
    }
    out
}

/// What replacing everything in one piece of text did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replaced {
    pub contents: String,
    pub done: usize,
    /// Matches the text would not take (one cut by a formatting group).
    pub refused: usize,
}

/// `contents` with every match of `query` replaced by `with`.
pub fn replace_all(contents: &str, form: TextForm, query: &Query, with: &str) -> Replaced {
    let plain = plain_of(contents, form);
    let mut out = Replaced {
        contents: contents.to_owned(),
        done: 0,
        refused: 0,
    };
    // From the end, so the ranges of the matches still to do stay true.
    let found = query.find_all(&plain.text);
    for found in found.into_iter().rev() {
        let Some(range) = plain.source_of(found) else {
            out.refused += 1;
            continue;
        };
        match correct(&out.contents, form, range, with) {
            Ok(done) => {
                out.contents = done;
                out.done += 1;
            }
            Err(_) => out.refused += 1,
        }
    }
    out
}

fn head(text: &str, count: usize) -> String {
    let line = text.split('\n').next().unwrap_or("");
    line.chars().take(count).collect()
}

fn tail(text: &str, count: usize) -> String {
    let line = text.rsplit('\n').next().unwrap_or("");
    let n = line.chars().count();
    line.chars().skip(n.saturating_sub(count)).collect()
}
