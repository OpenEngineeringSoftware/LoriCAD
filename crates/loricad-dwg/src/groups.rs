//! The DWG GROUP objects (Open Design Specification §20.4.72) and their
//! names, which come from the ACAD_GROUP dictionary (§20.4.44).

use std::collections::BTreeMap;

use crate::database::Visit;
use crate::error::{DwgError, DwgStage};
use crate::header::DwgHeader;
use crate::pass::Pass;
use crate::types::{FixedType, ObjectKind};

mod tree;
pub(crate) use tree::GroupLink;

pub const GROUP_TREE_KEY: &str = "LORICAD_GROUP_TREE";
pub const GROUP_TREE_TAG: &str = "LoriCAD groups 1";
use crate::handles::DwgHandle;
use crate::limits::{check, DwgLimits};
use crate::object::ObjectStreams;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DwgGroup {
    pub handle: DwgHandle,
    pub name: String,
    pub description: String,
    pub unnamed: bool,
    pub selectable: bool,
    pub members: Vec<DwgHandle>,
    pub children: Vec<DwgHandle>,
}

pub(crate) fn read(
    s: &mut ObjectStreams<'_>,
    base: DwgHandle,
    limits: &DwgLimits,
) -> Result<DwgGroup, DwgError> {
    // From R2007 an empty description may leave no string stream at all.
    let description = if s.version().has_string_stream() && s.strings.remaining() == 0 {
        String::new()
    } else {
        s.text(limits.max_string_code_units)?
    };
    let unnamed = s.data.bs()? != 0;
    let selectable = s.data.bs()? != 0;
    let count = s.data.bl()?;
    check(
        DwgStage::Object,
        "group members",
        u64::from(count),
        limits.max_collection_items,
    )?;
    let mut members = Vec::new();
    for _ in 0..count {
        if let Some(handle) = s.handles.handle(limits.max_handle_bytes)?.resolve(base)? {
            members.push(handle);
        }
    }
    Ok(DwgGroup {
        handle: base,
        name: String::new(),
        description,
        unnamed,
        selectable,
        members,
        children: Vec::new(),
    })
}

pub(crate) fn dictionary(
    s: &mut ObjectStreams<'_>,
    base: DwgHandle,
    limits: &DwgLimits,
) -> Result<BTreeMap<DwgHandle, String>, DwgError> {
    let count = s.data.bl()?;
    check(
        DwgStage::Object,
        "group dictionary entries",
        u64::from(count),
        limits.max_collection_items,
    )?;
    s.data.bs()?; // cloning flags
    s.data.rc()?; // hard owner
    let mut entries = BTreeMap::new();
    for _ in 0..count {
        let name = s.text(limits.max_string_code_units)?;
        if let Some(handle) = s.handles.handle(limits.max_handle_bytes)?.resolve(base)? {
            entries.insert(handle, name);
        }
    }
    Ok(entries)
}

pub(crate) fn finish(mut pass: Pass) -> Vec<DwgGroup> {
    if let Some(links) = pass
        .group_tree_handle
        .and_then(|handle| pass.group_trees.remove(&handle))
    {
        tree::restore(&mut pass.groups, links);
    }
    let names = pass.group_names;
    pass.groups
        .into_iter()
        .map(|(handle, mut group)| {
            if let Some(name) = names.get(&handle).filter(|n| !n.trim().is_empty()) {
                group.name.clone_from(name);
            } else {
                group.name = format!("*A{:X}", handle.0);
                group.unnamed = true;
            }
            group
        })
        .collect()
}

pub(crate) fn visit(
    v: &mut Visit<'_, '_>,
    limits: &DwgLimits,
    header: &DwgHeader,
    pass: &mut Pass,
) -> bool {
    let kind = match &v.kind {
        ObjectKind::Fixed(kind) => *kind,
        ObjectKind::Class { dxf_name, .. } if dxf_name == "GROUP" => FixedType::Group,
        ObjectKind::Class { dxf_name, .. } if dxf_name == "XRECORD" => FixedType::Xrecord,
        _ => return false,
    };
    match kind {
        FixedType::Dictionary if Some(v.handle) == header.group_dictionary => {
            if let Ok(names) = dictionary(v.streams, v.handle, limits) {
                pass.group_names = names;
            }
        }
        FixedType::Dictionary if Some(v.handle) == header.named_objects => {
            if let Ok(entries) = dictionary(v.streams, v.handle, limits) {
                pass.group_tree_handle = entries
                    .into_iter()
                    .find(|(_, name)| name == GROUP_TREE_KEY)
                    .map(|(handle, _)| handle);
            }
        }
        FixedType::Group => {
            if let Ok(group) = read(v.streams, v.handle, limits) {
                pass.groups.insert(v.handle, group);
            }
        }
        FixedType::Xrecord
            if header.named_objects.is_some()
                && v.refs.as_ref().and_then(|refs| refs.owner) == header.named_objects =>
        {
            match tree::read(v.streams, limits) {
                Ok(Some(links)) => {
                    pass.group_trees.insert(v.handle, links);
                }
                _ => return false,
            }
        }
        _ => return false,
    }
    true
}
