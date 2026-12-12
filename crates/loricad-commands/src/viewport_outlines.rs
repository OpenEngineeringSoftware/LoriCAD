//! A clipped layout viewport goes with its outline. When an edit erases the
//! object that clips a viewport (ERASE, Delete, cutting it to the clipboard),
//! the viewport is erased too, as in AutoCAD. When an edit reshapes the
//! object (its grips, MIRROR, a STRETCH that catches part of it, PEDIT...),
//! the viewport's rectangle becomes the object's new box and the drawing
//! stays where it is on the sheet, as when a rectangular viewport's corner
//! is dragged. Moving or copying a clipped viewport with its outline is the
//! app's (`viewport_frames.rs`): the view goes with it there. Like the
//! associations (`associations.rs`), what this does joins the edit's undo
//! step. The user picks a clipped viewport by its outline, never alone, so
//! erasing one goes through its outline. The outline and its viewport keep
//! the same layer, colour and linetype: whichever an edit changed passes
//! them to the other, so a layer turned off or not plotted hides both.

use loricad_core::{Attributes, Bounds, Document, Entity, EntityId};

use crate::transaction::Batch;
use crate::{Action, Changes, ModifyAttributes, ModifyEntities, RemoveEntities};

/// How far a box may move, in sheet units, and still count as the same.
const SAME: f64 = 1e-6;

/// The edit that erases the viewports whose outline `changes` removed and
/// reframes those whose outline it changed, or `None` when there are none.
pub(crate) fn follow(doc: &Document, changes: &Changes) -> Option<Box<dyn Action>> {
    if changes.removed.is_empty() && changes.changed.is_empty() && changes.added.is_empty() {
        return None;
    }
    let mut erased = Vec::new();
    let mut reshaped = Vec::new();
    let mut restyled = Vec::new();
    for (layout, id, vp) in doc.all_viewports() {
        let Some(outline) = vp.clip else {
            continue;
        };
        restyled.extend(matched(doc, changes, id, outline));
        if changes.removed.contains(&outline) && doc.get(outline).is_none() {
            erased.push(id);
        } else if changes.changed.contains(&outline) {
            // An outline that cannot clip (opened, crossing itself) leaves
            // the viewport as it was: its last good shape.
            let Ok(frame) = doc.viewport_clip_frame(layout, outline, Some(id)) else {
                continue;
            };
            if !same(frame, vp.paper_bounds()) {
                reshaped.push((id, Entity::Viewport(Box::new(vp.reframed(frame)))));
            }
        }
    }
    let mut actions: Vec<Box<dyn Action>> = Vec::new();
    let name = match (erased.is_empty(), reshaped.is_empty()) {
        (true, true) if restyled.is_empty() => return None,
        (true, true) => "Match viewport outline",
        (false, _) => "Erase viewport",
        (true, false) => "Reshape viewport",
    };
    if !reshaped.is_empty() {
        actions.push(Box::new(ModifyEntities::new(name, reshaped)));
    }
    if !restyled.is_empty() {
        actions.push(Box::new(ModifyAttributes::new(name, restyled)));
    }
    if !erased.is_empty() {
        actions.push(Box::new(RemoveEntities::new(erased)));
    }
    Some(Box::new(Batch {
        name: name.to_owned(),
        actions,
    }))
}

/// The ids of what `follow` would act on, for tests.
#[cfg(test)]
fn viewport_ids(doc: &Document) -> Vec<loricad_core::EntityId> {
    doc.all_viewports().map(|(_, id, _)| id).collect()
}

/// The layer, colour and linetype of whichever of viewport `id` and its
/// `outline` the edit changed (or added), for the other one when they differ;
/// the viewport's when both changed.
fn matched(
    doc: &Document,
    changes: &Changes,
    id: EntityId,
    outline: EntityId,
) -> Option<(EntityId, Attributes)> {
    let (vp, line) = (doc.object(id)?, doc.object(outline)?);
    if vp.attrs == line.attrs || line.layout != vp.layout {
        return None;
    }
    let touched = |i: EntityId| changes.changed.contains(&i) || changes.added.contains(&i);
    if touched(id) {
        Some((outline, vp.attrs.clone()))
    } else if touched(outline) {
        Some((id, line.attrs.clone()))
    } else {
        None
    }
}

fn same(a: Bounds, b: Bounds) -> bool {
    [
        a.min.x - b.min.x,
        a.min.y - b.min.y,
        a.max.x - b.max.x,
        a.max.y - b.max.y,
    ]
    .iter()
    .all(|d| d.abs() <= SAME)
}

#[cfg(test)]
mod tests {
    use loricad_core::{Attr, Entity, Point, Viewport};

    use crate::{RemoveEntities, Session, SetLayouts};

    fn circle() -> Entity {
        Entity::Circle {
            center: Point::new(100.0, 100.0),
            radius: 40.0,
        }
    }

    /// A session with one layout holding two viewports, the first clipped by
    /// a circle; returns the circle's id.
    fn clipped() -> (Session, loricad_core::EntityId) {
        let mut session = Session::default();
        let (layout, mut vp) = session.document().new_layout("Layout1", 297.0, 210.0);
        let id = layout.id;
        session.perform(SetLayouts::new("Layout", vec![layout]));
        // The outline lies on the sheet, as VPCLIP requires.
        let attrs = session.document().new_object_attributes();
        let on_sheet = crate::AddCopies::new("Add", vec![(circle(), attrs.clone())]);
        session.perform(on_sheet.in_layout(Some(id)));
        let circle = session.document().objects()[0].id;
        vp.clip = Some(circle);
        let second = Viewport::framing(Point::new(250.0, 100.0), 50.0, 50.0, None);
        let both = vec![
            (Entity::Viewport(Box::new(vp)), attrs.clone()),
            (Entity::Viewport(Box::new(second)), attrs),
        ];
        session.perform(crate::AddCopies::new("Add", both).in_layout(Some(id)));
        (session, circle)
    }

    fn viewports(session: &Session) -> Vec<u64> {
        super::viewport_ids(session.document())
            .into_iter()
            .map(|id| id.0)
            .collect()
    }

    fn first(session: &Session) -> Viewport {
        session.document().all_viewports().next().unwrap().2.clone()
    }

    #[test]
    fn the_outline_and_its_viewport_keep_one_layer_and_colour() {
        let (mut session, circle) = clipped();
        let viewport = super::viewport_ids(session.document())[0];
        let attrs = |s: &Session, id| s.document().object(id).unwrap().attrs.clone();
        let red = loricad_core::Attributes {
            color: Attr::Set(loricad_core::Color::Rgb(255, 0, 0)),
            ..attrs(&session, viewport)
        };
        let change = |id| crate::ModifyAttributes::new("Colour", vec![(id, red.clone())]);
        // The viewport changed: its outline follows, in the same undo step.
        session.perform(change(viewport));
        assert_eq!(attrs(&session, circle), red);
        session.undo();
        assert_eq!(attrs(&session, circle).color, Attr::ByLayer);
        assert_eq!(attrs(&session, viewport).color, Attr::ByLayer);
        // The outline changed: the viewport follows.
        session.perform(change(circle));
        assert_eq!(attrs(&session, viewport), red);
    }

    #[test]
    fn erasing_the_outline_erases_its_viewport_in_the_same_undo_step() {
        let (mut session, circle) = clipped();
        session.perform(RemoveEntities::new(vec![circle]));
        let before = viewports(&clipped().0);
        assert_eq!(viewports(&session), before[1..]);
        session.undo();
        assert_eq!(viewports(&session), before);
        assert!(session.document().get(circle).is_some());
        session.redo();
        assert_eq!(viewports(&session), before[1..]);
    }

    #[test]
    fn a_transaction_that_erases_the_outline_erases_the_viewport() {
        let (mut session, circle) = clipped();
        session
            .transaction("Erase", |tx| {
                tx.remove(vec![circle]);
                Ok::<(), ()>(())
            })
            .unwrap();
        assert_eq!(viewports(&session).len(), 1);
        session.undo();
        assert_eq!(viewports(&session).len(), 2);
    }

    #[test]
    fn other_erasures_leave_viewports_alone() {
        let (mut session, _) = clipped();
        session.perform(crate::AddEntity::new(circle()));
        let other = session.document().objects().last().unwrap().id;
        session.perform(RemoveEntities::new(vec![other]));
        assert_eq!(viewports(&session).len(), 2);
    }
    #[test]
    fn reshaping_the_outline_reframes_its_viewport_and_keeps_the_drawing() {
        let (mut session, circle) = clipped();
        let vp = first(&session);
        let mark = Point::new(130.0, 100.0);
        let model = vp.paper_to_model(mark);
        let bigger = Entity::Circle {
            center: Point::new(100.0, 100.0),
            radius: 60.0,
        };
        session.perform(crate::ModifyEntities::new("Modify", vec![(circle, bigger)]));
        let after = first(&session);
        let b = after.paper_bounds();
        assert!((b.min.x - 40.0).abs() < 1e-9 && (b.max.y - 160.0).abs() < 1e-9);
        let still = after.paper_to_model(mark);
        assert!((still.x - model.x).abs() < 1e-9 && (still.y - model.y).abs() < 1e-9);
        session.undo();
        assert_eq!(first(&session), vp);
    }

    #[test]
    fn an_outline_that_can_no_longer_clip_leaves_the_viewport_as_it_was() {
        let (mut session, circle) = clipped();
        let vp = first(&session);
        let open = Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(10.0, 0.0),
        };
        session.perform(crate::ModifyEntities::new("Modify", vec![(circle, open)]));
        assert_eq!(first(&session), vp);
    }
}
