//! Reusable, document-owned groups of drawing objects.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::{Document, EntityId, LayoutId};

mod selection_bounds;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectGroup {
    pub name: String,
    pub description: String,
    pub unnamed: bool,
    pub selectable: bool,
    pub entities: Vec<EntityId>,
    pub children: Vec<String>,
}

impl ObjectGroup {
    pub fn new(name: String, unnamed: bool) -> Self {
        Self {
            name,
            description: String::new(),
            unnamed,
            selectable: true,
            entities: Vec::new(),
            children: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct GroupTable {
    records: Vec<ObjectGroup>,
    names: HashMap<String, usize>,
    membership: HashMap<EntityId, Vec<usize>>,
    parents: Vec<Vec<usize>>,
}

pub fn group_key(name: &str) -> String {
    name.trim().to_uppercase()
}

impl GroupTable {
    fn from_records(records: Vec<ObjectGroup>) -> Self {
        let names: HashMap<_, _> = records
            .iter()
            .enumerate()
            .map(|(i, g)| (group_key(&g.name), i))
            .collect();
        let mut membership: HashMap<_, Vec<_>> = HashMap::new();
        let mut parents = vec![Vec::new(); records.len()];
        for (i, group) in records.iter().enumerate() {
            for id in &group.entities {
                membership.entry(*id).or_default().push(i);
            }
            for child in &group.children {
                if let Some(&j) = names.get(&group_key(child)) {
                    parents[j].push(i);
                }
            }
        }
        Self {
            records,
            names,
            membership,
            parents,
        }
    }

    /// Children before parents. Cyclic records remain at the end, where the
    /// caller can keep their valid entities and disregard unresolved edges.
    fn bottom_up(&self) -> Vec<usize> {
        let mut dependencies: Vec<_> = self.records.iter().map(|g| g.children.len()).collect();
        let mut ready: VecDeque<_> = (0..dependencies.len())
            .filter(|&i| dependencies[i] == 0)
            .collect();
        let mut order = Vec::with_capacity(dependencies.len());
        while let Some(i) = ready.pop_front() {
            order.push(i);
            for &parent in &self.parents[i] {
                dependencies[parent] -= 1;
                if dependencies[parent] == 0 {
                    ready.push_back(parent);
                }
            }
        }
        order.extend((0..dependencies.len()).filter(|&i| dependencies[i] != 0));
        order
    }

    fn descendants(&self, root: usize) -> impl Iterator<Item = usize> + '_ {
        let mut stack = vec![root];
        let mut visited = HashSet::new();
        std::iter::from_fn(move || {
            while let Some(i) = stack.pop() {
                if visited.insert(i) {
                    stack.extend(
                        self.records[i]
                            .children
                            .iter()
                            .rev()
                            .filter_map(|child| self.names.get(&group_key(child)).copied()),
                    );
                    return Some(i);
                }
            }
            None
        })
    }
}

impl Document {
    pub fn groups(&self) -> &[ObjectGroup] {
        &self.groups.records
    }

    pub fn group(&self, name: &str) -> Option<&ObjectGroup> {
        self.groups
            .names
            .get(&group_key(name))
            .map(|&i| &self.groups.records[i])
    }

    /// Set the drawing's groups, discarding broken references left by a
    /// foreign file or by an erase. All members of a group share one space.
    pub fn set_groups(&mut self, mut groups: Vec<ObjectGroup>) -> Vec<ObjectGroup> {
        let mut names = HashSet::new();
        groups.retain_mut(|group| {
            group.name = group.name.trim().to_owned();
            !group.name.is_empty() && names.insert(group_key(&group.name))
        });
        for group in &mut groups {
            let key = group_key(&group.name);
            let mut seen = HashSet::new();
            group.children.retain(|child| {
                let child = group_key(child);
                child != key && names.contains(&child) && seen.insert(child)
            });
            let mut seen = HashSet::new();
            group
                .entities
                .retain(|id| self.contains(*id) && seen.insert(*id));
        }
        let mut table = GroupTable::from_records(groups);
        let mut spaces: HashMap<String, Option<LayoutId>> = HashMap::new();
        for i in table.bottom_up() {
            let group = &mut table.records[i];
            let space = group
                .entities
                .first()
                .and_then(|id| self.object(*id))
                .map(|o| o.layout)
                .or_else(|| {
                    group
                        .children
                        .iter()
                        .find_map(|name| spaces.get(&group_key(name)).copied())
                });
            let Some(space) = space else {
                group.children.clear();
                continue;
            };
            group
                .entities
                .retain(|id| self.object(*id).is_some_and(|o| o.layout == space));
            group
                .children
                .retain(|name| spaces.get(&group_key(name)) == Some(&space));
            spaces.insert(group_key(&group.name), space);
        }
        table
            .records
            .retain(|g| !g.entities.is_empty() || !g.children.is_empty());
        std::mem::replace(&mut self.groups, GroupTable::from_records(table.records)).records
    }

    /// The old table for an undo that removes member objects.
    pub fn prune_groups(&mut self, erased: &[EntityId]) -> Option<Vec<ObjectGroup>> {
        erased
            .iter()
            .any(|id| self.groups.membership.contains_key(id))
            .then(|| self.set_groups(self.groups().to_vec()))
    }

    /// Members, including those reached through nested groups, in group order.
    pub fn group_entities(&self, name: &str) -> Vec<EntityId> {
        let Some(&root) = self.groups.names.get(&group_key(name)) else {
            return Vec::new();
        };
        let mut seen = HashSet::new();
        self.groups
            .descendants(root)
            .flat_map(|i| self.groups.records[i].entities.iter().copied())
            .filter(|id| self.contains(*id) && seen.insert(*id))
            .collect()
    }

    pub fn group_descendants(&self, name: &str) -> impl Iterator<Item = &ObjectGroup> {
        self.groups
            .names
            .get(&group_key(name))
            .copied()
            .into_iter()
            .flat_map(|i| self.groups.descendants(i).skip(1))
            .map(|i| &self.groups.records[i])
    }

    /// Direct and ancestor groups containing any object, including groups
    /// that have automatic selection turned off.
    pub fn groups_containing(&self, ids: &[EntityId]) -> Vec<&ObjectGroup> {
        let mut stack: Vec<_> = ids
            .iter()
            .filter_map(|id| self.groups.membership.get(id))
            .flatten()
            .copied()
            .collect();
        let mut found = HashSet::new();
        while let Some(i) = stack.pop() {
            if found.insert(i) {
                stack.extend(&self.groups.parents[i]);
            }
        }
        let mut ordered: Vec<_> = found.into_iter().collect();
        ordered.sort_unstable_by(|a, b| b.cmp(a));
        ordered
            .into_iter()
            .map(|i| &self.groups.records[i])
            .collect()
    }

    /// Outermost groups in a set, without assuming that overlapping groups
    /// have a parent-child relationship.
    pub fn outer_groups<'a>(&self, groups: Vec<&'a ObjectGroup>) -> Vec<&'a ObjectGroup> {
        let mut nested = HashSet::new();
        let mut stack: Vec<_> = groups
            .iter()
            .flat_map(|g| &g.children)
            .filter_map(|name| self.groups.names.get(&group_key(name)).copied())
            .collect();
        while let Some(i) = stack.pop() {
            if nested.insert(i) {
                stack.extend(
                    self.groups.records[i]
                        .children
                        .iter()
                        .filter_map(|name| self.groups.names.get(&group_key(name)).copied()),
                );
            }
        }
        groups
            .into_iter()
            .filter(|g| {
                self.groups
                    .names
                    .get(&group_key(&g.name))
                    .is_some_and(|i| !nested.contains(i))
            })
            .collect()
    }

    /// Outermost groups whose complete membership is being grouped again.
    pub fn whole_groups(&self, ids: &[EntityId]) -> Vec<&ObjectGroup> {
        let selected: HashSet<_> = ids.iter().copied().collect();
        let mut complete = HashSet::new();
        let mut groups = Vec::new();
        for i in self.groups.bottom_up() {
            let group = &self.groups.records[i];
            if group.entities.iter().all(|id| selected.contains(id))
                && group.children.iter().all(|name| {
                    self.groups
                        .names
                        .get(&group_key(name))
                        .is_some_and(|child| complete.contains(child))
                })
            {
                complete.insert(i);
                groups.push(group);
            }
        }
        self.outer_groups(groups)
    }

    pub fn expand_group_selection(&self, ids: Vec<EntityId>) -> Vec<EntityId> {
        if self.groups.records.is_empty() || ids.is_empty() {
            return ids;
        }
        let selectable = |id| {
            self.object(id)
                .is_some_and(|o| o.layout == self.active_layout() && self.is_selectable(o))
        };
        let mut result: Vec<_> = ids.into_iter().filter(|&id| selectable(id)).collect();
        let mut entities: HashSet<_> = result.iter().copied().collect();
        let mut checked_ancestors = HashSet::new();
        let mut expanded = HashSet::new();
        let mut pending = Vec::new();
        let mut cursor = 0;
        while cursor < result.len() {
            pending.extend(
                self.groups
                    .membership
                    .get(&result[cursor])
                    .into_iter()
                    .flatten()
                    .copied(),
            );
            cursor += 1;
            while let Some(i) = pending.pop() {
                if !checked_ancestors.insert(i) {
                    continue;
                }
                pending.extend(self.groups.parents[i].iter().copied());
                if !self.groups.records[i].selectable {
                    continue;
                }
                let mut children = vec![i];
                while let Some(j) = children.pop() {
                    if expanded.insert(j) {
                        let group = &self.groups.records[j];
                        result.extend(
                            group
                                .entities
                                .iter()
                                .copied()
                                .filter(|&id| selectable(id) && entities.insert(id)),
                        );
                        children.extend(
                            group.children.iter().filter_map(|name| {
                                self.groups.names.get(&group_key(name)).copied()
                            }),
                        );
                    }
                }
            }
        }
        result
    }

    /// Build a separate group graph for a copy. Partial groups are skipped
    /// but any completely copied child can survive on its own.
    pub fn remap_groups(
        &self,
        ids: &HashMap<EntityId, EntityId>,
        destination: &Document,
    ) -> Vec<ObjectGroup> {
        if self.groups().is_empty() {
            return Vec::new();
        }
        let mut used: HashSet<_> = destination.groups.names.keys().cloned().collect();
        let mut generated = (1..).map(|n| format!("*A{n}"));
        let mut mapped = HashMap::new();
        let mut copies = Vec::new();
        for i in self.groups.bottom_up() {
            let source = &self.groups.records[i];
            let Some(entities) = source
                .entities
                .iter()
                .map(|id| ids.get(id).copied())
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let Some(children) = source
                .children
                .iter()
                .map(|name| mapped.get(&group_key(name)).cloned())
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let mut copy = source.clone();
            if !used.insert(group_key(&copy.name)) {
                let Some(name) = generated.find(|name| used.insert(name.clone())) else {
                    break;
                };
                copy.name = name;
                copy.unnamed = true;
            }
            copy.entities = entities;
            copy.children = children;
            mapped.insert(group_key(&source.name), copy.name.clone());
            copies.push(copy);
        }
        copies
    }
}
