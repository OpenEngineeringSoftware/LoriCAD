//! The data fields in a block's own attribute definitions: a default that
//! holds one is worked out afresh for each insert, and a constant's value,
//! which every insert draws from the definition, is brought up to date there.

use std::collections::HashSet;
use std::sync::Arc;

use super::{
    AttributeDefinition, BlockDef, BlockId, FieldContext, FieldObjectRef, FieldStatus, FieldText,
    FieldUpdate,
};
use crate::{Document, Entity, EntityId};

impl BlockDef {
    /// This block to insert now: the fields in its attributes' defaults
    /// evaluated in `doc`. The same record when there are none.
    pub fn with_fresh_defaults(
        self: &Arc<Self>,
        doc: &Document,
        context: &FieldContext,
    ) -> Arc<BlockDef> {
        self.with_values(|d| Some(d.default_value.evaluated(doc, context)))
            .map_or_else(|| Arc::clone(self), Arc::new)
    }

    /// This block of another drawing, to be inserted in one its fields'
    /// objects are not in: those references become unresolved, so a field
    /// keeps its last value instead of reading some other object that has
    /// the same id.
    pub fn with_unresolved_fields(self: &Arc<Self>) -> Arc<BlockDef> {
        let lost = |r: &FieldObjectRef| match r {
            FieldObjectRef::Unresolved(_) => r.clone(),
            other => FieldObjectRef::Unresolved(format!("{other:?}")),
        };
        self.with_values(|d| Some(d.default_value.map_refs(&lost)))
            .map_or_else(|| Arc::clone(self), Arc::new)
    }

    /// Whether a constant attribute of it holds a data field.
    fn has_constant_field(&self) -> bool {
        self.attribute_definitions()
            .any(|(_, d)| d.flags.constant() && d.default_value.has_fields())
    }

    /// This block with the value `change` gives each definition that holds a
    /// data field; `None` when that changes nothing.
    fn with_values(
        &self,
        mut change: impl FnMut(&AttributeDefinition) -> Option<FieldText>,
    ) -> Option<BlockDef> {
        let mut out: Option<BlockDef> = None;
        for (i, e) in self.entities.iter().enumerate() {
            let Entity::AttributeDefinition(d) = &e.entity else {
                continue;
            };
            if !d.default_value.has_fields() {
                continue;
            }
            let Some(value) = change(d).filter(|v| *v != d.default_value) else {
                continue;
            };
            let mut changed = d.clone();
            changed.default_value = value;
            let block = out.get_or_insert_with(|| self.clone());
            block.entities[i].entity = Entity::AttributeDefinition(changed);
        }
        out
    }
}

/// Count what an update of `before` into `after` did, into `update`.
pub(super) fn tally(before: &FieldText, after: &FieldText, update: &mut FieldUpdate) {
    update.found += before.fields().count();
    update.failed += after
        .fields()
        .filter(|f| f.status == FieldStatus::EvaluationFailed)
        .count();
    update.changed += before
        .fields()
        .zip(after.fields())
        .filter(|(before, after)| before != after)
        .count();
}

/// The drawing's own blocks that draw a constant attribute with a field.
pub(super) fn constant_blocks(doc: &Document) -> Vec<BlockId> {
    doc.own_blocks()
        .filter(|b| b.has_constant_field())
        .map(|b| b.id)
        .collect()
}

/// `doc` with the fields of the constant attributes of `blocks` evaluated,
/// and the objects that insert a block this changed; `None` when it changes
/// none. What was looked at is counted into `update`.
pub(super) fn with_constants_updated(
    doc: &Document,
    blocks: &[BlockId],
    context: &FieldContext,
    update: &mut FieldUpdate,
) -> Option<(Document, HashSet<EntityId>)> {
    let mut out: Option<(Document, HashSet<EntityId>)> = None;
    for id in blocks {
        // One block at a time, each from the drawing the last one left: a
        // block that holds another gets a new record when that one changes.
        let now = out.as_ref().map_or(doc, |(d, _)| d);
        let changed = now.block(*id).and_then(|b| {
            b.with_values(|d| {
                d.flags.constant().then(|| {
                    let value = d.default_value.evaluated(now, context);
                    tally(&d.default_value, &value, update);
                    value
                })
            })
        });
        let Some(Ok(change)) = changed.map(|b| now.redefined_blocks(b)) else {
            continue;
        };
        let (next, moved) = out.get_or_insert_with(|| (doc.clone(), HashSet::new()));
        next.set_blocks(change.blocks);
        for (id, entity) in change.objects {
            next.replace(id, entity);
            moved.insert(id);
        }
    }
    out
}

#[cfg(test)]
#[path = "definition_fields_tests.rs"]
mod tests;
