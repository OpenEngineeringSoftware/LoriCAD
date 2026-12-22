//! Layout viewports on the clipboard. Only a sheet holds a viewport, so a
//! copied drawing with one has a sheet of its own (a copy of the one copied
//! from, which also says at what scale the viewport reads), and everything
//! copied lies on it. Pasted on a sheet, a viewport shows the drawing it
//! lands in; pasted anywhere else it is left out, outline and all.

use std::collections::{HashMap, HashSet};

use super::merge::layer_match;
use crate::layout::{LayoutId, Viewport};
use crate::{Document, Entity, EntityId, Object, Point};

impl Document {
    /// `ids` with, for each clipped viewport or outline among them, the other
    /// one of the two; in drawing order, the order viewports stack in.
    pub fn with_whole_viewports(&self, ids: &[EntityId]) -> Vec<EntityId> {
        let mut all: HashSet<EntityId> = ids.iter().copied().collect();
        for (_, id, vp) in self.all_viewports() {
            if let Some(outline) = vp.clip {
                if all.contains(&id) || all.contains(&outline) {
                    all.extend([id, outline]);
                }
            }
        }
        (self.objects().iter().map(|o| o.id))
            .filter(|id| all.contains(id))
            .collect()
    }

    /// As [`Document::extract`], with the layout viewports among `ids` and
    /// those whose outline is, on a copy of their sheet.
    pub fn extract_with_viewports(&self, ids: &[EntityId]) -> Document {
        let whole = self.with_whole_viewports(ids);
        let sheet = whole
            .iter()
            .filter_map(|id| self.object(*id))
            .find(|o| matches!(o.entity, Entity::Viewport(_)))
            .and_then(|o| self.layout(o.layout?));
        match sheet {
            Some(sheet) => self.extract_onto(&whole, Some(sheet)),
            None => self.extract(ids),
        }
    }

    /// This copied drawing without its viewports and their outlines, in model
    /// space, or `None` when it has no viewport.
    pub fn without_viewports(&self) -> Option<Document> {
        let mut out: HashSet<EntityId> = HashSet::new();
        for (_, id, vp) in self.all_viewports() {
            out.insert(id);
            out.extend(vp.clip);
        }
        if out.is_empty() {
            return None;
        }
        let rest: Vec<EntityId> = (self.objects().iter().map(|o| o.id))
            .filter(|id| !out.contains(id))
            .collect();
        Some(self.extract(&rest))
    }

    /// Make the viewports among `made` (the copies of `source`'s objects, in
    /// the same order) this drawing's, for its sheet `layout`: clipped by the
    /// copy of their outline, with the frozen layers this drawing has by name,
    /// reading at the same scale on paper, and showing the same place when
    /// the two drawings are in different units.
    pub(super) fn adopt_viewports(&self, source: &Document, layout: LayoutId, made: &mut [Object]) {
        let copies: HashMap<EntityId, EntityId> = (source.objects().iter().zip(&*made))
            .map(|(from, to)| (from.id, to.id))
            .collect();
        for (from, to) in source.objects().iter().zip(made) {
            let (Some(sheet), Entity::Viewport(vp)) = (from.layout, &mut to.entity) else {
                continue;
            };
            vp.clip = vp.clip.and_then(|outline| copies.get(&outline).copied());
            vp.frozen = (vp.frozen.iter())
                .filter_map(|id| source.layer(*id))
                .filter_map(|theirs| self.layers.iter().find(|ours| layer_match(ours, theirs)))
                .map(|layer| layer.id)
                .collect();
            vp.frozen.sort_unstable();
            vp.frozen.dedup();
            let scale = self.viewport_real_size(layout) / source.viewport_real_size(sheet);
            rescale(vp, scale, self.units_per_unit_of(source));
        }
    }

    /// How many of this drawing's units one unit of `other` is; 1 when either
    /// drawing has no unit.
    fn units_per_unit_of(&self, other: &Document) -> f64 {
        let metres = |doc: &Document| doc.units().insert.metres();
        match (metres(other), metres(self)) {
            (Some(theirs), Some(ours)) => theirs / ours,
            _ => 1.0,
        }
    }
}

/// Multiply the stored scale of `vp` by `scale` and the model coordinates it
/// holds by `units`.
fn rescale(vp: &mut Viewport, scale: f64, units: f64) {
    if scale.is_finite() && scale > 0.0 {
        vp.scale *= scale;
    }
    let converted = |p: Point| Point::new(p.x * units, p.y * units);
    vp.view_center = converted(vp.view_center);
    vp.ccs.origin = converted(vp.ccs.origin);
}

#[cfg(test)]
mod tests {
    use super::super::Placement;
    use super::*;
    use crate::layer::Layer;
    use crate::{Attributes, InsertUnits, LayerId};

    const HERE: Placement = Placement::Loose { dx: 0.0, dy: 0.0 };

    fn circle() -> Entity {
        Entity::Circle {
            center: Point::new(100.0, 100.0),
            radius: 30.0,
        }
    }

    fn layer(doc: &mut Document, name: &str) -> LayerId {
        let id = doc.allocate_layer_id();
        doc.push_layer(Layer::new(id, name));
        id
    }

    /// A drawing with one sheet: its viewport at 1:50 in `unit`, clipped by a
    /// circle when `clipped`. Returns the sheet, the viewport and the circle.
    fn sheet(unit: InsertUnits, clipped: bool) -> (Document, LayoutId, EntityId, EntityId) {
        let mut doc = Document::default();
        let mut units = *doc.units();
        units.insert = unit;
        doc.set_units(units);
        let (layout, id) = doc.add_new_layout("A", 297.0, 210.0);
        doc.set_active_layout(Some(layout));
        let round = doc.add(circle());
        let mut vp = doc.viewport(id).unwrap().clone();
        vp.scale = doc.viewport_real_size(layout) / 50.0;
        vp.view_center = Point::new(10.0, 5.0);
        vp.twist = 0.5;
        vp.locked = true;
        if clipped {
            vp = doc.clipped_viewport(layout, Some(id), &vp, round).unwrap();
        }
        doc.replace(id, Entity::Viewport(Box::new(vp)));
        (doc, layout, id, round)
    }

    fn unit(code: i16) -> InsertUnits {
        InsertUnits::from_code(code.into()).unwrap()
    }

    #[test]
    fn a_viewport_pasted_on_another_sheet_is_the_same() {
        let (mut doc, _, id, _) = sheet(unit(4), false);
        let before = doc.viewport(id).unwrap().clone();
        let (other, first) = doc.add_new_layout("B", 420.0, 297.0);
        let copied = doc.extract_with_viewports(&[id]);
        assert_eq!(copied.validate(), Ok(()));
        let start = doc.clone();
        let done = doc.absorb(&copied, &HERE, Some(other));
        let made = done.ids()[0];
        assert_ne!(made, first);
        assert_eq!(doc.viewport_on(other, made), Some(&before));
        assert_eq!(doc.validate(), Ok(()));
        let after = doc.clone();
        doc.unabsorb(&done);
        assert_eq!(doc.objects(), start.objects());
        doc.reabsorb(&done);
        assert_eq!(doc, after);
    }

    #[test]
    fn a_clipped_viewport_takes_its_outline_along_whichever_is_copied() {
        let (mut doc, _, id, round) = sheet(unit(4), true);
        let (other, _) = doc.add_new_layout("B", 420.0, 297.0);
        for picked in [id, round] {
            let copied = doc.extract_with_viewports(&[picked]);
            assert_eq!(copied.len(), 2);
            let made = doc.absorb(&copied, &HERE, Some(other)).ids();
            let vp = (made.iter().find_map(|m| doc.viewport(*m))).unwrap();
            let outline = vp.clip.unwrap();
            assert!(made.contains(&outline), "its own outline, not the first's");
            assert!(doc.viewport_outline(other, vp).is_some());
        }
    }

    #[test]
    fn off_a_sheet_or_in_a_block_a_viewport_and_its_outline_are_left_out() {
        let (mut doc, layout, _, round) = sheet(unit(4), true);
        let line = doc.add(Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 1.0),
        });
        let copied = doc.extract_with_viewports(&[round, line]);
        assert_eq!(copied.len(), 3);
        let made = doc.absorb(&copied, &HERE, None).ids();
        assert_eq!(made.len(), 1);
        assert!(matches!(doc.get(made[0]), Some(Entity::Line { .. })));
        let block = Placement::Block {
            name: "B".into(),
            base: Point::default(),
            at: Point::default(),
        };
        doc.absorb(&copied, &block, Some(layout));
        assert_eq!(doc.block_named("B").unwrap().entities.len(), 1);
        assert_eq!(doc.validate(), Ok(()));
        assert!(copied.without_viewports().unwrap().layouts().is_empty());
        assert!(doc.extract(&[line]).without_viewports().is_none());
    }

    #[test]
    fn another_drawing_shows_the_same_place_at_the_same_scale_whatever_its_unit() {
        let (metres, _, id, _) = sheet(unit(6), false);
        assert_eq!(metres.viewport(id).unwrap().scale, 20.0);
        let (mut millimetres, layout, _, _) = sheet(unit(4), false);
        let copied = metres.extract_with_viewports(&[id]);
        let made = millimetres.absorb(&copied, &HERE, Some(layout)).ids()[0];
        let vp = millimetres.viewport(made).unwrap();
        assert!((vp.scale - 0.02).abs() < 1e-12, "1:50, {}", vp.scale);
        assert!((vp.view_center.x - 10_000.0).abs() < 1e-6);
        assert!((vp.view_center.y - 5_000.0).abs() < 1e-6);
        assert_eq!(vp.width, metres.viewport(id).unwrap().width);
    }

    #[test]
    fn frozen_layers_are_matched_by_name_and_none_is_added() {
        let (mut src, _, id, _) = sheet(unit(4), false);
        let (walls, doors) = (layer(&mut src, "Walls"), layer(&mut src, "Doors"));
        let mut vp = src.viewport(id).unwrap().clone();
        vp.set_frozen(&[walls, doors], true);
        src.replace(id, Entity::Viewport(Box::new(vp)));
        let (mut dst, layout, _, _) = sheet(unit(4), false);
        layer(&mut dst, "Other");
        let ours = layer(&mut dst, "DOORS");
        let copied = src.extract_with_viewports(&[id]);
        let made = dst.absorb(&copied, &HERE, Some(layout)).ids()[0];
        assert_eq!(dst.viewport(made).unwrap().frozen, [ours]);
        assert!(dst.layers().iter().all(|l| l.name != "Walls"));
    }

    #[test]
    fn a_viewport_s_own_layer_comes_with_it() {
        let (mut src, layout, id, _) = sheet(unit(4), false);
        let frames = layer(&mut src, "Frames");
        let vp = src.viewport(id).unwrap().clone();
        let made = src.allocate_id();
        let entity = Entity::Viewport(Box::new(vp));
        let attrs = Attributes::on_layer(frames);
        src.push(Object::new(made, entity, attrs, Some(layout)));
        let (mut dst, layout, _, _) = sheet(unit(4), false);
        let copied = src.extract_with_viewports(&[made]);
        let pasted = dst.absorb(&copied, &HERE, Some(layout)).ids()[0];
        let on = dst.object(pasted).unwrap().attrs.layer;
        assert_eq!(dst.layer(on).unwrap().name, "Frames");
    }
}
