//! The optional LoriCAD hierarchy kept in a named XRECORD. DWG stores its
//! typed payload inline as documented in Open Design Specification §20.4.104.

use std::collections::{BTreeMap, HashSet};

use crate::error::{DwgError, DwgErrorKind, DwgStage};
use crate::handles::DwgHandle;
use crate::limits::{check, DwgLimits};
use crate::object::ObjectStreams;

use super::{DwgGroup, GROUP_TREE_TAG};

pub(crate) struct GroupLink {
    parent: DwgHandle,
    children: Vec<DwgHandle>,
    members: Vec<DwgHandle>,
}

pub(super) fn read(
    s: &mut ObjectStreams<'_>,
    limits: &DwgLimits,
) -> Result<Option<Vec<GroupLink>>, DwgError> {
    let bits = u64::from(s.data.bl()?) * 8;
    let start = s.data.position();
    let mut data = s.data.window(start, start + bits)?;
    if data.remaining() < 32 || data.rs()? != 1 || usize::from(data.rs()?) != GROUP_TREE_TAG.len() {
        return Ok(None);
    }
    for ch in GROUP_TREE_TAG.bytes() {
        if data.rs()? != u16::from(ch) {
            return Ok(None);
        }
    }
    check(
        DwgStage::Object,
        "group tree fields",
        data.remaining() / 80,
        limits.max_collection_items,
    )?;
    let mut links: Vec<GroupLink> = Vec::new();
    while data.remaining() != 0 {
        let role = data.rs()?;
        let low = u64::from(data.rl()?);
        let high = u64::from(data.rl()?);
        let handle = DwgHandle(low | high << 32);
        match (role, links.last_mut()) {
            (340, _) => links.push(GroupLink {
                parent: handle,
                children: Vec::new(),
                members: Vec::new(),
            }),
            (341, Some(link)) => link.children.push(handle),
            (342, Some(link)) => link.members.push(handle),
            _ => return Err(data.error(DwgErrorKind::InvalidObject)),
        }
    }
    Ok(Some(links))
}

pub(super) fn restore(groups: &mut BTreeMap<DwgHandle, DwgGroup>, links: Vec<GroupLink>) {
    let edits: Vec<_> = links
        .into_iter()
        .filter(|link| {
            let Some(parent) = groups.get(&link.parent) else {
                return false;
            };
            if !link
                .children
                .iter()
                .all(|child| *child != link.parent && groups.contains_key(child))
            {
                return false;
            }
            let flat: HashSet<_> = parent.members.iter().copied().collect();
            let restored: HashSet<_> = link
                .members
                .iter()
                .copied()
                .chain(
                    link.children
                        .iter()
                        .flat_map(|child| groups[child].members.iter().copied()),
                )
                .collect();
            flat == restored
        })
        .collect();
    for edit in edits {
        if let Some(group) = groups.get_mut(&edit.parent) {
            group.members = edit.members;
            group.children = edit.children;
        }
    }
}
