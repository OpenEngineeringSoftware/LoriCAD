//! Resolve GROUP dictionary entries once their entities have been read.

use std::collections::{HashMap, HashSet};

use loricad_core::{EntityId, ObjectGroup};

use super::{decode, Importer, Record};

fn entries(record: &Record) -> impl Iterator<Item = (&str, String)> {
    record
        .groups
        .windows(2)
        .filter(|pair| pair[0].code == 3 && matches!(pair[1].code, 350 | 360))
        .map(|pair| (pair[0].value.as_str(), pair[1].value.to_uppercase()))
}

impl Importer {
    pub(super) fn read_groups(&mut self, records: &[Record]) {
        let objects: HashMap<_, _> = records
            .iter()
            .filter(|record| matches!(record.name.as_str(), "DICTIONARY" | "GROUP" | "XRECORD"))
            .filter_map(|record| Some((record.text(5)?.to_uppercase(), record)))
            .collect();
        let Some(root) = records.iter().find(|record| {
            record.name == "DICTIONARY" && entries(record).any(|(name, _)| name == "ACAD_GROUP")
        }) else {
            return;
        };
        let Some(dictionary) = entries(root)
            .find(|(name, _)| *name == "ACAD_GROUP")
            .and_then(|(_, handle)| objects.get(&handle))
        else {
            return;
        };
        let mut groups = Vec::new();
        let mut indices = HashMap::new();
        let mut direct_links = Vec::new();
        for (name, handle) in entries(dictionary) {
            let Some(record) = objects.get(&handle).filter(|record| record.name == "GROUP") else {
                continue;
            };
            let mut group = ObjectGroup::new(decode(name), record.int(70).unwrap_or(0) != 0);
            group.description = decode(record.text(300).unwrap_or_default());
            group.selectable = record.int(71).unwrap_or(1) != 0;
            let mut links = Vec::new();
            for field in record.groups.iter().filter(|field| field.code == 340) {
                let handle = field.value.to_uppercase();
                if let Some(&id) = self.handles.get(&handle) {
                    group.entities.push(id);
                } else if objects
                    .get(&handle)
                    .is_some_and(|target| target.name == "GROUP")
                {
                    links.push(handle);
                }
            }
            indices.insert(handle, groups.len());
            groups.push(group);
            direct_links.push(links);
        }
        let tree = entries(root)
            .find(|(name, _)| *name == crate::dxf::GROUP_TREE_KEY)
            .and_then(|(_, handle)| objects.get(&handle))
            .filter(|record| {
                record.name == "XRECORD" && record.text(1) == Some(crate::dxf::GROUP_TREE_TAG)
            });
        if let Some(tree) = tree {
            restore_tree(tree, &self.handles, &indices, &mut groups);
        }
        for (i, links) in direct_links.into_iter().enumerate() {
            let mut names: Vec<_> = links
                .iter()
                .filter_map(|handle| indices.get(handle))
                .map(|&j| groups[j].name.clone())
                .collect();
            groups[i].children.append(&mut names);
        }
        self.document.set_groups(groups);
    }
}

fn restore_tree(
    tree: &Record,
    entities: &HashMap<String, EntityId>,
    groups: &HashMap<String, usize>,
    result: &mut [ObjectGroup],
) {
    let mut fields = tree.groups.iter().peekable();
    let mut edits = Vec::new();
    while let Some(field) = fields.next() {
        if field.code != 340 {
            continue;
        }
        let parent = groups.get(&field.value.to_uppercase()).copied();
        let mut children = Vec::new();
        let mut direct = Vec::new();
        while let Some(field) = fields.next_if(|field| field.code != 340) {
            let handle = field.value.to_uppercase();
            match field.code {
                341 => children.push(groups.get(&handle).copied()),
                342 => direct.extend(entities.get(&handle).copied()),
                _ => {}
            }
        }
        let Some(i) = parent else { continue };
        let Some(children) = children.into_iter().collect::<Option<Vec<_>>>() else {
            continue;
        };
        let original: HashSet<_> = result[i].entities.iter().copied().collect();
        let restored: HashSet<_> = direct
            .iter()
            .copied()
            .chain(
                children
                    .iter()
                    .flat_map(|&j| result[j].entities.iter().copied()),
            )
            .collect();
        // A foreign editor may have changed the standard membership without
        // rewriting LoriCAD's private record. Prefer the current membership.
        if original == restored {
            let names: Vec<_> = children.iter().map(|&j| result[j].name.clone()).collect();
            edits.push((i, direct, names));
        }
    }
    for (i, direct, children) in edits {
        result[i].entities = direct;
        result[i].children = children;
    }
}
