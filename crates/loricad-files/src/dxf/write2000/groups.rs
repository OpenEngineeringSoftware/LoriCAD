//! The standard ACAD_GROUP dictionary plus the optional LoriCAD hierarchy.

use std::collections::HashMap;

use loricad_core::{group_key, Document, EntityId};

use super::{hex, Handles, Ids};
use crate::dxf::write::Out;

#[derive(Default)]
pub(super) struct GroupHandles {
    pub entities: HashMap<EntityId, u32>,
    pub entries: Vec<(String, u32)>,
    pub tree: Option<u32>,
    members: Vec<Vec<EntityId>>,
    reactors: HashMap<EntityId, Vec<u32>>,
}

impl GroupHandles {
    pub fn new(doc: &Document, ids: &Ids, h: &mut Handles) -> Self {
        let mut result = Self::default();
        if doc.groups().iter().any(|g| !g.children.is_empty()) {
            result.tree = Some(h.next());
        }
        for group in doc.groups() {
            let handle = h.next();
            result.entries.push((group.name.clone(), handle));
            let members = doc.group_entities(&group.name);
            for &id in &members {
                result.reactors.entry(id).or_default().push(handle);
                result.entities.entry(id).or_insert_with(|| {
                    ids.annotations
                        .get(&id)
                        .copied()
                        .or_else(|| ids.clip_handles(id).map(|clip| clip.insert))
                        .unwrap_or_else(|| h.next())
                });
            }
            result.members.push(members);
        }
        result
    }

    pub fn reactors(&self, out: &mut Out, id: EntityId) {
        if let Some(reactors) = self.reactors.get(&id) {
            out.pair(102, "{ACAD_REACTORS");
            for &handle in reactors {
                out.pair(330, hex(handle));
            }
            out.pair(102, "}");
        }
    }

    pub fn write(&self, out: &mut Out, doc: &Document, dictionary: u32, root: u32) {
        for ((group, (_, handle)), members) in
            doc.groups().iter().zip(&self.entries).zip(&self.members)
        {
            out.pair(0, "GROUP");
            out.pair(5, hex(*handle));
            out.pair(102, "{ACAD_REACTORS");
            out.pair(330, hex(dictionary));
            out.pair(102, "}");
            out.pair(330, hex(dictionary));
            out.pair(100, "AcDbGroup");
            out.pair(300, group.description.replace(['\r', '\n'], " "));
            out.pair(70, u8::from(group.unnamed));
            out.pair(71, u8::from(group.selectable));
            for id in members {
                out.pair(340, hex(self.entities[id]));
            }
        }
        let Some(tree) = self.tree else { return };
        let handles: HashMap<_, _> = self
            .entries
            .iter()
            .map(|(name, handle)| (group_key(name), *handle))
            .collect();
        out.pair(0, "XRECORD");
        out.pair(5, hex(tree));
        out.pair(330, hex(root));
        out.pair(100, "AcDbXrecord");
        out.pair(280, 1);
        out.pair(1, crate::dxf::GROUP_TREE_TAG);
        for (group, (_, handle)) in doc.groups().iter().zip(&self.entries) {
            if !group.children.is_empty() {
                out.pair(340, hex(*handle));
                for child in &group.children {
                    out.pair(341, hex(handles[&group_key(child)]));
                }
                for id in &group.entities {
                    out.pair(342, hex(self.entities[id]));
                }
            }
        }
    }
}
