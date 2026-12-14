//! Finding and removing buttons in a declared ribbon, for whatever changes a
//! ribbon after it is declared (the user's overlay). Neither touches layout
//! rules: run [`Ribbon::fitted`] afterwards.

use super::{Cell, Column, Item, Panel, Ribbon};

impl Panel {
    /// The buttons of the panel in order, as drawn (a button in two places is
    /// listed twice), the flyout's last.
    pub fn items(&self) -> Vec<Item> {
        let mut found: Vec<Item> = Vec::new();
        for column in &self.columns {
            match column {
                Column::Large(item) => found.push(*item),
                Column::LargeSplit(s) => found.extend(&s.items),
                Column::Stack(items) => found.extend(items),
                Column::Rows(rows) => {
                    for cell in rows.iter().flatten() {
                        match cell {
                            Cell::Button(item) | Cell::Icon(item) => found.push(*item),
                            Cell::Split(s) | Cell::IconSplit(s) => found.extend(&s.items),
                            Cell::Slot { .. } => {}
                        }
                    }
                }
                Column::Slot { .. } | Column::Stretch { .. } => {}
            }
        }
        found.extend(&self.extra);
        found
    }
}

impl Ribbon {
    /// Every button the ribbon declares, once each by command id.
    pub fn items(&self) -> Vec<Item> {
        let mut found: Vec<Item> = Vec::new();
        for item in self
            .tabs
            .iter()
            .flat_map(|t| &t.panels)
            .flat_map(Panel::items)
        {
            if !found.iter().any(|f| f.command == item.command) {
                found.push(item);
            }
        }
        found
    }

    /// Take out every button whose command `gone` accepts, and what is left
    /// empty (a split with no items, a row, a column).
    pub fn remove_commands(&mut self, gone: &dyn Fn(&str) -> bool) {
        for panel in self.tabs.iter_mut().flat_map(|t| &mut t.panels) {
            panel.extra.retain(|i| !gone(i.command));
            let mut kept = Vec::with_capacity(panel.columns.len());
            for mut column in std::mem::take(&mut panel.columns) {
                let alive = match &mut column {
                    Column::Large(item) => !gone(item.command),
                    Column::LargeSplit(s) => {
                        s.items.retain(|i| !gone(i.command));
                        !s.items.is_empty()
                    }
                    Column::Stack(items) => {
                        items.retain(|i| !gone(i.command));
                        !items.is_empty()
                    }
                    Column::Rows(rows) => {
                        for row in rows.iter_mut() {
                            row.retain_mut(|cell| match cell {
                                Cell::Button(item) | Cell::Icon(item) => !gone(item.command),
                                Cell::Split(s) | Cell::IconSplit(s) => {
                                    s.items.retain(|i| !gone(i.command));
                                    !s.items.is_empty()
                                }
                                Cell::Slot { .. } => true,
                            });
                        }
                        rows.retain(|row| !row.is_empty());
                        !rows.is_empty()
                    }
                    Column::Slot { .. } | Column::Stretch { .. } => true,
                };
                if alive {
                    kept.push(column);
                }
            }
            panel.columns = kept;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Panel, Tab};
    use super::*;

    fn item(command: &'static str) -> Item {
        Item::new(command, command, '\u{e000}')
    }

    fn ribbon() -> Ribbon {
        Ribbon {
            tabs: vec![Tab {
                title: "T",
                panels: vec![Panel {
                    title: "P",
                    columns: vec![
                        Column::Large(item("a")),
                        Column::Stack(vec![item("b"), item("c")]),
                        Column::Rows(vec![vec![Cell::Button(item("d")), Cell::Icon(item("b"))]]),
                    ],
                    extra: vec![item("e")],
                }],
                contextual: false,
                collapse_first: vec![],
            }],
        }
    }

    #[test]
    fn items_are_listed_once_each() {
        let commands: Vec<_> = ribbon().items().iter().map(|i| i.command).collect();
        assert_eq!(commands, ["a", "b", "c", "d", "e"]);
    }

    #[test]
    fn removing_a_command_removes_it_everywhere_and_what_it_empties() {
        let mut r = ribbon();
        r.remove_commands(&|c| c == "a" || c == "b" || c == "d");
        let panel = &r.tabs[0].panels[0];
        assert_eq!(panel.columns.len(), 1, "the large button, the row and b go");
        assert!(matches!(&panel.columns[0], Column::Stack(s) if s.len() == 1));
        assert_eq!(panel.extra.len(), 1);
    }
}
