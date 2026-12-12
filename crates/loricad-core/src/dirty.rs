use crate::document::EntityId;

/// More ids than this are not worth listing: everything is taken as changed.
const LIMIT: usize = 20_000;

/// What edits touched, for a picture kept of the drawing: the objects added,
/// removed or changed, or "everything" when an edit reached more than objects
/// (the layer table, a block, the units...) or was not followed.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Dirty {
    pub all: bool,
    /// Sorted, without repeats; meaningless when `all`.
    ids: Vec<EntityId>,
}

impl Dirty {
    pub fn everything() -> Self {
        Self {
            all: true,
            ids: Vec::new(),
        }
    }

    pub fn of(ids: impl IntoIterator<Item = EntityId>) -> Self {
        let mut d = Self {
            all: false,
            ids: ids.into_iter().collect(),
        };
        d.tidy();
        d
    }

    pub fn is_empty(&self) -> bool {
        !self.all && self.ids.is_empty()
    }

    /// The objects touched, sorted; empty when `all`.
    pub fn ids(&self) -> &[EntityId] {
        &self.ids
    }

    pub fn merge(&mut self, other: Dirty) {
        if self.all {
            return;
        }
        if other.all {
            *self = Self::everything();
            return;
        }
        self.ids.extend(other.ids);
        self.tidy();
    }

    fn tidy(&mut self) {
        self.ids.sort_unstable();
        self.ids.dedup();
        if self.ids.len() > LIMIT {
            *self = Self::everything();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merging_keeps_ids_sorted_and_everything_wins() {
        let mut d = Dirty::of([EntityId(3), EntityId(1)]);
        d.merge(Dirty::of([EntityId(2), EntityId(3)]));
        assert_eq!(d.ids(), &[EntityId(1), EntityId(2), EntityId(3)]);
        assert!(!d.all);
        d.merge(Dirty::everything());
        assert!(d.all && d.ids().is_empty());
        d.merge(Dirty::of([EntityId(1)]));
        assert!(d.all);
    }

    #[test]
    fn too_many_ids_become_everything() {
        let d = Dirty::of((0..=LIMIT as u64).map(EntityId));
        assert!(d.all);
    }
}
