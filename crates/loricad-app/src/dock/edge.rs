//! Classify docked palettes relative to the canvas and move them to an edge.

use egui_dock::{DockState, Node, NodeIndex, SurfaceIndex, TabPath, Tree};

use super::{PanelTab, CANVAS_SPLIT, PROPERTIES_SPLIT};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DockEdge {
    Left,
    Right,
}

pub fn edge_tabs(
    dock: &DockState<PanelTab>,
    edge: DockEdge,
) -> impl Iterator<Item = (TabPath, PanelTab)> + '_ {
    let canvas = dock.find_tab(&PanelTab::Canvas).map(|path| path.node);
    dock.iter_all_tabs().filter_map(move |(path, panel)| {
        (path.surface == SurfaceIndex::main()
            && panel.closeable()
            && side_of(dock.main_surface(), path.node, canvas?) == Some(edge))
        .then_some((path, *panel))
    })
}

fn side_of(tree: &Tree<PanelTab>, node: NodeIndex, canvas: NodeIndex) -> Option<DockEdge> {
    if node == canvas {
        return None;
    }
    let canvas_branch: Vec<_> = std::iter::successors(Some(canvas), |n| n.parent()).collect();
    let mut child = node;
    while let Some(parent) = child.parent() {
        if canvas_branch.contains(&parent) {
            // Panels above or below the canvas, including the command strip,
            // do not belong to either edge.
            return match &tree[parent] {
                Node::Horizontal(_) if child == parent.left() => Some(DockEdge::Left),
                Node::Horizontal(_) => Some(DockEdge::Right),
                _ => None,
            };
        }
        child = parent;
    }
    None
}

pub(super) fn dock_at_edge(dock: &mut DockState<PanelTab>, panel: PanelTab, edge: DockEdge) {
    if !panel.closeable() {
        return;
    }
    let here = edge_tabs(dock, edge).find(|(_, tab)| *tab == panel);
    if let Some((path, _)) = here {
        let _ = dock.set_active_tab(path);
        return;
    }
    if let Some(path) = dock.find_tab(&panel) {
        dock.remove_tab(path);
    }
    // Prefer an existing palette group to the command line, whose tab can
    // collapse separately.
    let beside = edge_tabs(dock, edge)
        .min_by_key(|(_, tab)| *tab == PanelTab::CommandLine)
        .map(|(path, _)| path.node);
    if let Some(node) = beside {
        dock.main_surface_mut()[node].append_tab(panel);
    } else {
        let tree = dock.main_surface_mut();
        match edge {
            DockEdge::Left => tree.split_left(NodeIndex::root(), PROPERTIES_SPLIT, vec![panel]),
            DockEdge::Right => tree.split_right(NodeIndex::root(), CANVAS_SPLIT, vec![panel]),
        };
    }
    if let Some(path) = dock.find_tab(&panel) {
        let _ = dock.set_active_tab(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edge_lists_its_own_panels_and_moves_an_existing_panel_without_duplication() {
        let mut dock = crate::dock::default_layout();
        let panels = |dock: &DockState<PanelTab>, edge| {
            edge_tabs(dock, edge)
                .map(|(_, tab)| tab)
                .collect::<Vec<_>>()
        };
        assert_eq!(panels(&dock, DockEdge::Left), [PanelTab::Properties]);
        let right = panels(&dock, DockEdge::Right);
        assert!(right.contains(&PanelTab::Layers));
        assert!(!right.contains(&PanelTab::Properties));

        dock_at_edge(&mut dock, PanelTab::Blocks, DockEdge::Right);
        dock_at_edge(&mut dock, PanelTab::Properties, DockEdge::Right);
        assert!(panels(&dock, DockEdge::Left).is_empty());
        assert!(panels(&dock, DockEdge::Right).contains(&PanelTab::Blocks));
        assert_eq!(
            panels(&dock, DockEdge::Right)
                .iter()
                .filter(|&&tab| tab == PanelTab::Properties)
                .count(),
            1,
        );
    }

    #[test]
    fn floating_panels_and_panels_above_the_canvas_are_excluded() {
        let mut dock = DockState::new(vec![PanelTab::Canvas]);
        dock.main_surface_mut()
            .split_above(NodeIndex::root(), 0.2, vec![PanelTab::CommandLine]);
        dock.add_window(vec![PanelTab::Properties]);
        assert!(edge_tabs(&dock, DockEdge::Left).next().is_none());
        assert!(edge_tabs(&dock, DockEdge::Right).next().is_none());
    }
}
