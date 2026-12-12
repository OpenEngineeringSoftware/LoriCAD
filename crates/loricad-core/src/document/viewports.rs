//! A layout's viewports are objects of its sheet ([`Entity::Viewport`]):
//! they are found among the sheet's objects, in drawing order, which is
//! also the order they stack in (the last on top).

use crate::layout::{LayoutId, Viewport, ViewportId};
use crate::{Document, Entity, Object, Point};

impl Document {
    /// The viewports of `layout`'s sheet, the last on top.
    pub fn viewports(&self, layout: LayoutId) -> Vec<(ViewportId, &Viewport)> {
        self.objects()
            .iter()
            .filter(|o| o.layout == Some(layout))
            .filter_map(|o| Some((o.id, viewport_in(o)?)))
            .collect()
    }

    /// Every viewport of every sheet, with its layout, in drawing order.
    pub fn all_viewports(&self) -> impl Iterator<Item = (LayoutId, ViewportId, &Viewport)> {
        self.objects()
            .iter()
            .filter_map(|o| Some((o.layout?, o.id, viewport_in(o)?)))
    }

    /// The viewport `id`, on whichever sheet it is.
    pub fn viewport(&self, id: ViewportId) -> Option<&Viewport> {
        viewport_in(self.object(id)?)
    }

    /// The viewport `id` if it is on `layout`'s sheet.
    pub fn viewport_on(&self, layout: LayoutId, id: ViewportId) -> Option<&Viewport> {
        let object = self.object(id)?;
        (object.layout == Some(layout)).then(|| viewport_in(object))?
    }

    /// Whether `layout`'s sheet holds a viewport.
    pub fn has_viewports(&self, layout: LayoutId) -> bool {
        self.objects()
            .iter()
            .any(|o| o.layout == Some(layout) && viewport_in(o).is_some())
    }

    /// The viewport `MSPACE` enters when none is named: the topmost one that is on.
    pub fn default_viewport(&self, layout: LayoutId) -> Option<ViewportId> {
        self.viewports(layout)
            .into_iter()
            .rev()
            .find(|(_, v)| v.on && v.is_valid())
            .map(|(id, _)| id)
    }

    /// Add `viewport` to `layout`'s sheet at once (no undo step), on the
    /// current layer: for files being built and tests.
    pub fn push_viewport(&mut self, layout: LayoutId, viewport: Viewport) -> ViewportId {
        let id = self.allocate_id();
        let attrs = self.new_object_attributes();
        self.push(Object::new(
            id,
            Entity::Viewport(Box::new(viewport)),
            attrs,
            Some(layout),
        ));
        id
    }

    /// The same sheet's viewports moved by `by`: what a sheet's change of
    /// margins does to them (`Layout::set_margins_keeping_paper`), as
    /// replacements for the objects.
    pub fn viewports_moved(&self, layout: LayoutId, by: Point) -> Vec<(ViewportId, Entity)> {
        self.viewports(layout)
            .into_iter()
            .map(|(id, v)| (id, Entity::Viewport(Box::new(v.moved_by(by.x, by.y)))))
            .collect()
    }
}

fn viewport_in(object: &Object) -> Option<&Viewport> {
    match &object.entity {
        Entity::Viewport(v) => Some(v),
        _ => None,
    }
}

/// Point the viewports among `copies` at the copies of their outline
/// objects, `pairs` being (original, copy), as after copying a sheet. The
/// copies to replace, with their new entity.
pub fn relinked_outlines(
    doc: &Document,
    copies: &[crate::EntityId],
    pairs: &[(crate::EntityId, crate::EntityId)],
) -> Vec<(crate::EntityId, Entity)> {
    copies
        .iter()
        .filter_map(|id| {
            let vp = doc.viewport(*id)?;
            let (_, to) = pairs.iter().find(|(from, _)| Some(*from) == vp.clip)?;
            let relinked = Viewport {
                clip: Some(*to),
                ..vp.clone()
            };
            Some((*id, Entity::Viewport(Box::new(relinked))))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_visible_viewport_wins_overlaps() {
        let mut doc = Document::default();
        let (layout, under) = doc.add_new_layout("A", 297.0, 210.0);
        let base = doc.viewport(under).unwrap().clone();
        let over = doc.push_viewport(
            layout,
            Viewport {
                width: 40.0,
                height: 40.0,
                ..base.clone()
            },
        );
        doc.push_viewport(layout, Viewport { on: false, ..base });
        let centre = Point::new(148.5, 105.0);
        assert_eq!(doc.viewport_at(layout, centre), Some(over));
        assert_eq!(
            doc.viewport_at(layout, Point::new(30.0, 105.0)),
            Some(under)
        );
        assert_eq!(doc.viewport_at(layout, Point::new(5.0, 5.0)), None);
        assert_eq!(doc.default_viewport(layout), Some(over));
        assert_eq!(doc.viewports(layout).len(), 3);
        assert_eq!(doc.validate(), Ok(()));
    }

    #[test]
    fn a_viewport_is_found_only_on_its_own_sheet() {
        let mut doc = Document::default();
        let (a, vp) = doc.add_new_layout("A", 297.0, 210.0);
        let (b, _) = doc.add_new_layout("B", 297.0, 210.0);
        assert!(doc.viewport_on(a, vp).is_some());
        assert!(doc.viewport_on(b, vp).is_none());
        assert_eq!(doc.all_viewports().count(), 2);
        let line = doc.add(Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 1.0),
        });
        assert!(doc.viewport(line).is_none());
    }
}
