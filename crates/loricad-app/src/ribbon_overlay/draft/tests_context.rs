use super::*;
use crate::ribbon_def::{
    catalogue, declared_all, ribbon_for, with_hatch_tab, HatchTab, RibbonContext,
};

fn full() -> Draft {
    Draft::new(&Overlay::default(), &declared_all())
}

fn at(draft: &Draft, name: &str) -> usize {
    draft.tabs.iter().position(|t| t.name == name).expect("tab")
}

/// The ribbon of `context` (hatching or not) the draft's file makes.
fn made_for(draft: &Draft, context: RibbonContext, hatching: bool) -> Vec<(String, Vec<String>)> {
    let (text, problems) = draft.text(&catalogue());
    assert!(problems.is_empty(), "{problems:?}");
    let (overlay, more) = Overlay::parse(&text, &catalogue());
    assert!(more.is_empty(), "{more:?}");
    let declared = ribbon_for(context);
    let declared = if hatching {
        with_hatch_tab(declared, HatchTab::Creation)
    } else {
        declared
    };
    let ribbon = overlay.apply(declared);
    ribbon
        .tabs
        .iter()
        .map(|t| {
            let ids = t.panels.iter().flat_map(|p| p.columns.iter());
            let ids = ids.flat_map(|c| {
                format!("{c:?}")
                    .split('"')
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            });
            (t.title.to_owned(), ids.collect())
        })
        .collect()
}

#[test]
fn the_contextual_tabs_come_last_and_a_new_draft_is_the_built_in_ribbon() {
    let draft = full();
    let names: Vec<&str> = draft.tabs.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        &names[6..],
        [
            "Layout",
            "Block Editor",
            "Edit Reference",
            "Array",
            "Hatch Creation",
            "Hatch Editor"
        ]
    );
    assert!(draft.is_default());
    assert!(!draft.is_changed());
}

#[test]
fn a_contextual_tab_cannot_be_deleted_copied_or_moved() {
    let mut draft = full();
    let layout = at(&draft, "Layout");
    assert_eq!(draft.delete(Node::Tab(layout)), None);
    assert!(draft.duplicate(Node::Tab(layout)).is_err());
    assert!(draft.move_to(Node::Tab(layout), Node::Tab(0)).is_err());
    assert!(draft.move_to(Node::Tab(0), Node::Tab(layout)).is_err());
    assert!(draft.move_to_slot(Node::Tab(layout), Node::Tab(0)).is_err());
    let end = Node::Tab(draft.tabs.len());
    assert_eq!(draft.move_to_slot(Node::Tab(0), end), Ok(Node::Tab(5)));
    assert_eq!(draft.tabs[6].name, "Layout");
}

#[test]
fn a_new_tab_goes_before_the_contextual_ones() {
    let mut draft = full();
    let node = draft.add_tab().unwrap();
    assert_eq!(node, Node::Tab(6));
    assert_eq!(draft.tabs[7].name, "Layout");
    assert!(draft.order().is_empty());
}

#[test]
fn hatch_creation_loses_a_button_and_only_while_hatching() {
    let mut draft = full();
    let t = at(&draft, "Hatch Creation");
    let node = locate_in(&draft, t, "hatch.set_origin");
    draft.delete(node);
    let hatching = made_for(&draft, RibbonContext::Normal, true);
    let tab = hatching
        .iter()
        .find(|(n, _)| n == "Hatch Creation")
        .unwrap();
    assert!(!tab.1.iter().any(|s| s == "hatch.set_origin"));
    assert!(tab.1.iter().any(|s| s == "hatch.finish"));
    let plain = made_for(&draft, RibbonContext::Normal, false);
    assert!(!plain.iter().any(|(n, _)| n == "Hatch Creation"));
    assert_eq!(plain.len(), 6);
}

#[test]
fn a_changed_block_editor_tab_shows_only_in_the_block_editor() {
    let mut draft = full();
    let t = at(&draft, "Block Editor");
    let panel = draft.tabs[t].panel.len();
    assert!(panel > 1);
    draft.delete(Node::Panel(t, 0));
    assert!(draft.is_changed());
    let editing = made_for(&draft, RibbonContext::BlockEditor, false);
    let tab = editing.iter().find(|(n, _)| n == "Block Editor").unwrap();
    assert!(!tab.1.is_empty());
    let normal = made_for(&draft, RibbonContext::Normal, false);
    assert_eq!(normal.len(), 6);
    assert!(draft.to_file().tab.iter().any(|t| t.name == "Block Editor"));
}

fn locate_in(draft: &Draft, t: usize, command: &str) -> Node {
    let found = (0..draft.tabs[t].panel.len()).find_map(|p| {
        let columns = &draft.tabs[t].panel[p].column;
        (0..columns.len()).find_map(|c| match &columns[c] {
            ColumnSpec::Large { item } if item.command() == command => Some(Node::Column(t, p, c)),
            _ => None,
        })
    });
    found.expect("the button")
}
