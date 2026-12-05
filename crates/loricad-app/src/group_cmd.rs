//! Group commands work on membership records, leaving object geometry alone.

pub(crate) mod registry;

use std::collections::HashSet;

use loricad_commands::{Answer, Cancelled, Editor, Options, SetGroups};
use loricad_core::{group_key, Document, EntityId, ObjectGroup};
use loricad_ui::key;

pub fn group(ed: &mut Editor) -> Result<(), Cancelled> {
    let mut name = None;
    let mut description = String::new();
    let mut ids = ed.pickset().to_vec();
    while ids.is_empty() {
        let options = Options::new(key!("Select objects to group"))
            .keyword("Name", "N")
            .keyword("Description", "D");
        match ed.ask_selection_option(options)? {
            Answer::Value(selection) => ids = selection,
            Answer::Keyword(option) if option == "Name" => {
                name = Some(ed.get_string(key!("Enter a group name"))?);
            }
            Answer::Keyword(_) => description = description_prompt(ed)?,
            Answer::Enter => return Ok(()),
        }
    }
    create(ed, name, description, ids)
}

pub fn named_group(ed: &mut Editor) -> Result<(), Cancelled> {
    let name = ed.ask_string(key!(
        "Enter a group name or press Enter for an unnamed group"
    ))?;
    let name = match name {
        Answer::Value(name) => Some(name),
        _ => None,
    };
    let description = description_prompt(ed)?;
    let ids = ed.pickset_or_select(key!("Select objects to group"))?;
    create(ed, name, description, ids)
}

fn description_prompt(ed: &Editor) -> Result<String, Cancelled> {
    match ed.ask_string(key!("Enter a group description"))? {
        Answer::Value(value) => Ok(value),
        _ => Ok(String::new()),
    }
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && !name.starts_with('*')
        && !name
            .chars()
            .any(|c| c.is_control() || "<>/\\\":;?*|=,".contains(c))
}

fn create(
    ed: &mut Editor,
    name: Option<String>,
    description: String,
    ids: Vec<EntityId>,
) -> Result<(), Cancelled> {
    let error = ed.transaction("Group", move |tx| {
        let doc = tx.document();
        let unnamed = name.is_none();
        let name = match name {
            Some(name) if valid_name(name.trim()) && doc.group(&name).is_none() => name,
            Some(_) => {
                return Ok(Some(key!(
                    "Invalid group name or a group with that name already exists."
                )))
            }
            None => (1..)
                .map(|n| format!("*A{n}"))
                .find(|name| doc.group(name).is_none())
                .ok_or(Cancelled)?,
        };
        let children = doc.whole_groups(&ids);
        let nested: HashSet<_> = children
            .iter()
            .flat_map(|g| doc.group_entities(&g.name))
            .collect();
        let mut group = ObjectGroup::new(name, unnamed);
        group.description = description;
        group.children = children.iter().map(|g| g.name.clone()).collect();
        group.entities = ids.into_iter().filter(|id| !nested.contains(id)).collect();
        let mut groups = doc.groups().to_vec();
        groups.push(group);
        tx.perform(SetGroups::new(groups));
        Ok(None)
    })?;
    if let Some(error) = error {
        ed.say(error);
    }
    Ok(())
}

pub fn ungroup(ed: &mut Editor) -> Result<(), Cancelled> {
    let mut ids = ed.pickset().to_vec();
    if ids.is_empty() {
        match ed.ask_object(
            Options::new(key!("Select a group"))
                .keyword("Name", "N")
                .keyword("All", "ALL"),
        )? {
            Answer::Value(object) => ids.push(object.id),
            Answer::Keyword(option) if option == "All" => {
                return ed.transaction("Ungroup all", |tx| {
                    if !tx.document().groups().is_empty() {
                        tx.perform(SetGroups::new(Vec::new()));
                    }
                    Ok(())
                });
            }
            Answer::Keyword(_) => {
                let name = read_name(ed)?;
                return dissolve(ed, vec![name]);
            }
            Answer::Enter => return Ok(()),
        }
    }
    let (roots, candidates) = ed.read(move |doc| {
        let candidates = doc.groups_containing(&ids);
        let roots: Vec<_> = doc
            .outer_groups(candidates.clone())
            .iter()
            .map(|g| g.name.clone())
            .collect();
        let mut names = roots.clone();
        names.extend(
            candidates
                .into_iter()
                .map(|g| g.name.clone())
                .filter(|name| !roots.contains(name)),
        );
        (roots, names)
    })?;
    match candidates.len() {
        0 => ed.say(key!("The selection contains no group.")),
        1 => return dissolve(ed, roots),
        _ => {
            let mut index = 0;
            loop {
                ed.say(format!("Group {}", candidates[index]));
                let options = Options::new(key!("Choose the group to ungroup"))
                    .keyword("Accept", "A")
                    .keyword("Next", "N")
                    .keyword("AllSelected", "S")
                    .default("Accept".to_owned());
                match ed.get_keyword(options)?.as_str() {
                    "Next" => index = (index + 1) % candidates.len(),
                    "AllSelected" => return dissolve(ed, roots),
                    _ => return dissolve(ed, vec![candidates[index].clone()]),
                }
            }
        }
    }
    Ok(())
}

fn read_name(ed: &Editor) -> Result<String, Cancelled> {
    loop {
        let name = ed.get_string(key!("Enter a group name or ? to list groups"))?;
        if name != "?" {
            return Ok(name);
        }
        list(ed)?;
    }
}

fn list(ed: &Editor) -> Result<(), Cancelled> {
    let groups = ed.read(|doc| {
        doc.groups()
            .iter()
            .map(|g| {
                format!(
                    "{}  [{}]  {}",
                    g.name,
                    doc.group_entities(&g.name).len(),
                    g.description
                )
            })
            .collect::<Vec<_>>()
    })?;
    for row in groups {
        ed.say(row);
    }
    Ok(())
}

fn dissolve(ed: &mut Editor, names: Vec<String>) -> Result<(), Cancelled> {
    let found = ed.transaction("Ungroup", move |tx| {
        let mut groups = tx.document().groups().to_vec();
        let mut changed = false;
        for name in names {
            let key = group_key(&name);
            let Some(index) = groups.iter().position(|g| group_key(&g.name) == key) else {
                continue;
            };
            let removed = groups.remove(index);
            changed = true;
            for group in &mut groups {
                if let Some(i) = group
                    .children
                    .iter()
                    .position(|child| group_key(child) == key)
                {
                    group
                        .children
                        .splice(i..=i, removed.children.iter().cloned());
                    group.entities.extend(removed.entities.iter().copied());
                }
            }
        }
        if changed {
            tx.perform(SetGroups::new(groups));
        }
        Ok(changed)
    })?;
    if !found {
        ed.say(key!("Group not found."));
    }
    Ok(())
}

pub fn group_manager(ed: &mut Editor) -> Result<(), Cancelled> {
    list(ed)?;
    let name = read_name(ed)?;
    match ed
        .get_keyword(
            Options::new(key!("Group action"))
                .keyword("Select", "S")
                .keyword("Edit", "E")
                .keyword("Ungroup", "U")
                .default("Select".to_owned()),
        )?
        .as_str()
    {
        "Edit" => edit_named(ed, name),
        "Ungroup" => dissolve(ed, vec![name]),
        _ => {
            let ids = ed.read(move |doc| {
                doc.group_entities(&name)
                    .into_iter()
                    .filter(|&id| {
                        doc.object(id).is_some_and(|o| {
                            o.layout == doc.active_layout() && doc.is_selectable(o)
                        })
                    })
                    .collect::<Vec<_>>()
            })?;
            if ids.is_empty() {
                ed.say(key!("No selectable members in the current space."));
            } else {
                ed.select(ids);
            }
            Ok(())
        }
    }
}

pub fn group_edit(ed: &mut Editor) -> Result<(), Cancelled> {
    let names = ed.read({
        let ids = ed.pickset().to_vec();
        move |doc| names_for(doc, &ids)
    })?;
    let name = if names.len() == 1 {
        names[0].clone()
    } else {
        match ed.ask_object(Options::new(key!("Select a group to edit")).keyword("Name", "N"))? {
            Answer::Value(object) => {
                let names = ed.read(move |doc| names_for(doc, &[object.id]))?;
                let Some(first) = names.first() else {
                    ed.say(key!("The selection contains no group."));
                    return Ok(());
                };
                first.clone()
            }
            Answer::Keyword(_) => read_name(ed)?,
            Answer::Enter => return Ok(()),
        }
    };
    edit_named(ed, name)
}

fn names_for(doc: &Document, ids: &[EntityId]) -> Vec<String> {
    doc.outer_groups(doc.groups_containing(ids))
        .iter()
        .map(|g| g.name.clone())
        .collect()
}

fn edit_named(ed: &mut Editor, name: String) -> Result<(), Cancelled> {
    if !ed.read({
        let name = name.clone();
        move |doc| doc.group(&name).is_some()
    })? {
        ed.say(key!("Group not found."));
        return Ok(());
    }
    let op = ed.get_keyword(
        Options::new(key!("Edit group"))
            .keyword("Add", "A")
            .keyword("Remove", "R")
            .keyword("AddGroup", "AG")
            .keyword("RemoveGroup", "RG")
            .keyword("Rename", "N")
            .keyword("Description", "D")
            .keyword("Selectable", "S"),
    )?;
    let mut ids = Vec::new();
    let mut text = String::new();
    match op.as_str() {
        "Add" | "Remove" => {
            ed.deselect(ed.pickset().to_vec());
            ids = ed.get_selection(key!(
                "Select individual objects (turn group selection off to pick members separately)"
            ))?;
        }
        "Rename" => text = ed.get_string(key!("Enter a new group name"))?,
        "Description" => text = description_prompt(ed)?,
        "AddGroup" | "RemoveGroup" => text = read_name(ed)?,
        _ => {}
    }
    let error = ed.transaction("Edit group", move |tx| {
        let doc = tx.document();
        let key = group_key(&name);
        let mut groups = doc.groups().to_vec();
        let i = groups
            .iter()
            .position(|g| group_key(&g.name) == key)
            .ok_or(Cancelled)?;
        let group = &mut groups[i];
        match op.as_str() {
            "Add" => {
                let space = doc
                    .group_entities(&name)
                    .first()
                    .and_then(|&id| doc.object(id))
                    .map(|o| o.layout);
                if ids
                    .iter()
                    .any(|&id| doc.object(id).map(|o| o.layout) != space)
                {
                    return Ok(Some(key!("Group members must be in the same space.")));
                }
                group.entities.extend(ids);
            }
            "Remove" => group.entities.retain(|id| !ids.contains(id)),
            "Selectable" => group.selectable = !group.selectable,
            "Description" => group.description = text,
            "Rename" => {
                let renamed = group_key(&text);
                if !valid_name(text.trim()) || (renamed != key && doc.group(&text).is_some()) {
                    return Ok(Some(key!(
                        "Invalid group name or a group with that name already exists."
                    )));
                }
                group.name = text.trim().to_owned();
                group.unnamed = false;
                for group in &mut groups {
                    for child in &mut group.children {
                        if group_key(child) == key {
                            *child = text.trim().to_owned();
                        }
                    }
                }
            }
            "AddGroup" => {
                let Some(child) = doc.group(&text) else {
                    return Ok(Some(key!("Group not found.")));
                };
                if group_key(&child.name) == key
                    || doc
                        .group_descendants(&child.name)
                        .any(|g| group_key(&g.name) == key)
                {
                    return Ok(Some(key!("A group cannot contain itself or an ancestor.")));
                }
                let space = |name: &str| {
                    doc.group_entities(name)
                        .first()
                        .and_then(|&id| doc.object(id))
                        .map(|o| o.layout)
                };
                if space(&name) != space(&child.name) {
                    return Ok(Some(key!("Group members must be in the same space.")));
                }
                if !group
                    .children
                    .iter()
                    .any(|name| group_key(name) == group_key(&child.name))
                {
                    group.children.push(child.name.clone());
                }
            }
            "RemoveGroup" => group
                .children
                .retain(|child| group_key(child) != group_key(&text)),
            _ => {}
        }
        if groups != doc.groups() {
            tx.perform(SetGroups::new(groups));
        }
        Ok(None)
    })?;
    if let Some(error) = error {
        ed.say(error);
    }
    Ok(())
}
