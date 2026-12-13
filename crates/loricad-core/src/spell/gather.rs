//! Collecting the text of a drawing to check, in a stable order.

use super::slot::{slots_of, Place, TextForm};
use crate::layout::LayoutId;
use crate::{Document, EntityId};

/// Which objects to read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope<'a> {
    /// Every space: model space and each layout.
    Drawing,
    /// One space (`None` is model space).
    Space(Option<LayoutId>),
    /// These objects, in the order given.
    Objects(&'a [EntityId]),
}

/// A piece of text to check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub place: Place,
    pub form: TextForm,
    pub contents: String,
}

/// The text slots of the objects in `scope`, in drawing order, leaving out
/// any that hold nothing but spaces. Objects of block definitions are not
/// read, only the attribute values of block references.
pub fn gather(doc: &Document, scope: Scope<'_>) -> Vec<Item> {
    let mut out = Vec::new();
    let mut add = |id: EntityId, entity: &crate::Entity| {
        for (slot, form, contents) in slots_of(entity) {
            if contents.trim().is_empty() {
                continue;
            }
            out.push(Item {
                place: Place { id, slot },
                form,
                contents: contents.to_owned(),
            });
        }
    };
    match scope {
        Scope::Drawing => doc.objects().iter().for_each(|o| add(o.id, &o.entity)),
        Scope::Space(space) => doc
            .objects()
            .iter()
            .filter(|o| o.layout == space)
            .for_each(|o| add(o.id, &o.entity)),
        Scope::Objects(ids) => ids
            .iter()
            .filter_map(|id| doc.object(*id))
            .for_each(|o| add(o.id, &o.entity)),
    }
    out
}
