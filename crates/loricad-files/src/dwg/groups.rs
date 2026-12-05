//! Translate DWG handles into document object ids after model-space import.

use std::collections::HashMap;

use loricad_core::{Document, EntityId, ObjectGroup};
use loricad_dwg::{DwgGroup, DwgHandle};

pub(super) struct MemberMap(HashMap<DwgHandle, Option<EntityId>>);

impl MemberMap {
    pub fn new(groups: &[DwgGroup]) -> Self {
        Self(
            groups
                .iter()
                .flat_map(|group| group.members.iter().map(|&handle| (handle, None)))
                .collect(),
        )
    }

    pub fn insert(&mut self, handle: DwgHandle, id: EntityId) {
        if let Some(member) = self.0.get_mut(&handle) {
            *member = Some(id);
        }
    }
}

pub(super) fn install(doc: &mut Document, groups: &[DwgGroup], members: &MemberMap) {
    let names: HashMap<_, _> = groups
        .iter()
        .map(|group| (group.handle, &group.name))
        .collect();
    let groups = groups
        .iter()
        .map(|source| {
            let mut group = ObjectGroup::new(source.name.clone(), source.unnamed);
            group.description.clone_from(&source.description);
            group.selectable = source.selectable;
            group.children.extend(
                source
                    .children
                    .iter()
                    .filter_map(|handle| names.get(handle))
                    .map(|name| (*name).clone()),
            );
            for handle in &source.members {
                if let Some(&Some(id)) = members.0.get(handle) {
                    group.entities.push(id);
                } else if let Some(name) = names.get(handle) {
                    group.children.push((*name).clone());
                }
            }
            group
        })
        .collect();
    doc.set_groups(groups);
}
