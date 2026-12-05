//! Undoable editing of object groups.

use loricad_core::{Document, ObjectGroup};

use crate::{Action, Changes};

pub struct SetGroups(Vec<ObjectGroup>);

impl SetGroups {
    pub fn new(groups: Vec<ObjectGroup>) -> Self {
        Self(groups)
    }
}

impl Action for SetGroups {
    fn name(&self) -> String {
        "Groups".to_owned()
    }

    fn apply(&mut self, doc: &mut Document) {
        self.0 = doc.set_groups(std::mem::take(&mut self.0));
    }

    fn revert(&mut self, doc: &mut Document) {
        self.apply(doc);
    }

    fn changes(&self) -> Changes {
        Changes {
            groups: true,
            ..Changes::default()
        }
    }
}
