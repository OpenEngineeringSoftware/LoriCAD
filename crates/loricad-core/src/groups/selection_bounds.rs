//! Bounds for complete group selections in the space being edited.

use std::collections::BTreeSet;

use super::group_key;
use crate::{Bounds, Document, EntityId};

impl Document {
    /// One frame per outermost selectable group whose pickable members are
    /// all selected. Unbounded objects do not contribute to finite extents.
    pub fn selected_group_bounds(&self, selection: &BTreeSet<EntityId>) -> Vec<Bounds> {
        let table = &self.groups;
        if table.records.is_empty() || !selection.iter().any(|id| table.membership.contains_key(id))
        {
            return Vec::new();
        }

        let space = self.active_layout();
        // An incomplete group has no entry. A complete group without finite
        // bounds can still contribute to its parent's completeness.
        let mut complete = vec![None; table.records.len()];
        let mut framed = Vec::new();
        for i in table.bottom_up() {
            let group = &table.records[i];
            let mut bounds: Option<Bounds> = None;
            let mut include = |other: Bounds| {
                bounds = Some(bounds.map_or(other, |current| current.union(other)));
            };
            let entities_selected = group
                .entities
                .iter()
                .filter_map(|id| self.object(*id))
                .filter(|object| object.layout == space && self.is_selectable(object))
                .all(|object| {
                    if !selection.contains(&object.id) {
                        return false;
                    }
                    let other = object.bounds();
                    if other.is_finite() {
                        include(other);
                    }
                    true
                });
            if !entities_selected {
                continue;
            }

            let children_selected = group.children.iter().all(|name| {
                match table
                    .names
                    .get(&group_key(name))
                    .and_then(|&child| complete[child])
                {
                    Some(Some(other)) => include(other),
                    Some(None) => {}
                    None => return false,
                }
                true
            });
            if children_selected {
                complete[i] = Some(bounds);
                if group.selectable && bounds.is_some() {
                    framed.push(group);
                }
            }
        }

        self.outer_groups(framed)
            .into_iter()
            .filter_map(|group| complete[*table.names.get(&group_key(&group.name))?].flatten())
            .collect()
    }
}
