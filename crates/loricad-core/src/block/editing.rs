//! Saving the Block Editor's work back into the drawing.
//!
//! The editor works on its own drawing (`Document::block_editor_document`).
//! Saving makes the edited block's objects its new definition, base point at
//! the origin, and brings back what else changed there that the drawing
//! must know: new or changed layers, and blocks made or redefined while
//! editing. Layers deleted in the editor are not deleted from the drawing,
//! which may still use them.
//!
//! Everything is worked out on a copy first, so a save that cannot be made
//! (a block that would hold itself) changes nothing.

use std::collections::HashMap;
use std::sync::Arc;

use crate::block::{Affine, BlockDef, BlockEntity, BlockId, BlockObjectId};
use crate::{Document, Entity, EntityId, Layer, LayerId, Point, RasterImageDef, RasterImageDefId};

/// What saving the Block Editor changes in the drawing, ready to be
/// recorded as actions.
#[derive(Clone, Debug)]
pub struct BlockEditSave {
    pub new_layers: Vec<Layer>,
    pub changed_layers: Vec<Layer>,
    /// The whole image definition table and its id counter, when a picture
    /// attached or changed in the editor changes it.
    pub rasters: Option<(Vec<RasterImageDef>, u64)>,
    /// The whole block table after the save.
    pub blocks: Vec<Arc<BlockDef>>,
    /// Inserts that now point at new records.
    pub objects: Vec<(EntityId, Entity)>,
    /// Inserts whose values the new schema changed or dropped.
    pub states_changed: usize,
    /// Names of the actions removed because no object of theirs is left.
    pub removed_actions: Vec<String>,
    /// What else the save did to the schema, one line each.
    pub notes: Vec<String>,
}

impl Document {
    /// What saving `editor` (the Block Editor's drawing for block `id`)
    /// changes in this drawing.
    pub fn block_edit_save(
        &self,
        editor: &Document,
        id: BlockId,
    ) -> Result<BlockEditSave, &'static str> {
        let old = self
            .block(id)
            .ok_or(key!("The block being edited is no longer in the drawing."))?;
        // A name changed in the editor is in its copy of the block.
        let name = editor.block(id).map_or(&old.name, |b| &b.name);
        self.block_edit_write(editor, id, id, name, None)
    }

    /// Save world-space edits to the original block coordinate system.
    pub fn reference_edit_save(
        &self,
        editor: &Document,
        id: BlockId,
        to_world: Affine,
    ) -> Result<BlockEditSave, &'static str> {
        let old = self
            .block(id)
            .ok_or(key!("The block being edited is no longer in the drawing."))?;
        self.block_edit_write(editor, id, id, &old.name, Some(to_world))
    }

    /// BSAVEAS: what saving `editor` (the Block Editor's drawing for block
    /// `id`) under `name` changes in this drawing, and the block it saved
    /// into. Block `id` stays as it was. A block already called `name` is
    /// replaced, and its references follow; otherwise a new block is made.
    pub fn block_edit_save_as(
        &self,
        editor: &Document,
        id: BlockId,
        name: &str,
    ) -> Result<(BlockEditSave, BlockId), &'static str> {
        let name = name.trim();
        if self.block(id).is_none() {
            return Err(key!("The block being edited is no longer in the drawing."));
        }
        if let Some(problem) = crate::block::block_name_problem(name) {
            return Err(problem);
        }
        let (target, name) = match self.block_named(name) {
            Some(b) if self.is_xref_block(b.id) => {
                return Err(key!("An external reference cannot be replaced by a block."))
            }
            Some(b) => (b.id, b.name.clone()),
            // An id neither the drawing nor the editor has handed out.
            None => (
                BlockId(self.next_block_id().max(editor.next_block_id())),
                name.to_owned(),
            ),
        };
        let save = self.block_edit_write(editor, id, target, &name, None)?;
        Ok((save, target))
    }

    /// Saving `editor`, opened on block `id`, as block `target` called
    /// `name` (the same block for BSAVE).
    fn block_edit_write(
        &self,
        editor: &Document,
        id: BlockId,
        target: BlockId,
        name: &str,
        to_world: Option<Affine>,
    ) -> Result<BlockEditSave, &'static str> {
        let old = self
            .block(id)
            .ok_or(key!("The block being edited is no longer in the drawing."))?;
        if self.block_named(name).is_some_and(|b| b.id != target) {
            return Err(key!("Another block of the drawing already has that name."));
        }
        let frames = match to_world {
            None => None,
            Some(map) => Some(
                map.similarity()
                    .zip(map.inverse().and_then(|inverse| inverse.similarity()))
                    .ok_or(key!("This reference transform cannot be edited in place."))?,
            ),
        };
        let mut work = self.clone();
        let (mut new_layers, mut changed_layers) = (Vec::new(), Vec::new());
        for layer in editor.layers() {
            let mut layer = layer.clone();
            // The editor turns on layer 0 to make it current; it goes back
            // off with the drawing, as in AutoCAD.
            if layer.id == LayerId::DEFAULT && self.layer(layer.id).is_some_and(|l| !l.on) {
                layer.on = false;
            }
            let layer = &layer;
            match work.layer(layer.id) {
                None => {
                    new_layers.push(layer.clone());
                    work.push_layer(layer.clone());
                }
                Some(known) if frames.is_none() && known != layer => {
                    changed_layers.push(layer.clone());
                    work.replace_layer(layer.clone());
                }
                Some(_) => {}
            }
        }
        let renumbered = take_pictures(&mut work, editor);
        let rasters = (work.raster_defs() != self.raster_defs())
            .then(|| (work.raster_defs().to_vec(), work.next_raster_def_id()));
        // Blocks made or redefined in the editor, then the edited block.
        let mut defs: Vec<BlockDef> = editor
            .blocks()
            .iter()
            .filter(|b| {
                b.id != id
                    && b.id != target
                    && work
                        .block(b.id)
                        .is_none_or(|known| frames.is_none() && **known != ***b)
            })
            .map(|b| (**b).clone())
            .collect();
        let (mut notes, mut removed_actions) = (Vec::new(), Vec::new());
        let dynamic = match editor.block_editor_dynamic() {
            Some(draft) => {
                let pruned = draft.pruned(|o| editor.get(EntityId(o.0)).is_some());
                let ids = editor
                    .model_objects()
                    .map(|o| BlockObjectId(o.id.0))
                    .collect();
                pruned
                    .schema
                    .check(&ids)
                    .map_err(|_| key!("The block's parameters and actions are not valid."))?;
                (notes, removed_actions) = (pruned.notes, pruned.removed);
                Some(Box::new(pruned.schema))
            }
            None => None,
        };
        let mut edited = BlockDef {
            // The editor's insert unit is the block's (see
            // `Document::block_editor_document`).
            unit: if frames.is_some() {
                old.unit
            } else {
                editor.units().insert
            },
            id: target,
            name: name.to_owned(),
            base: if frames.is_some() {
                old.base
            } else {
                Point::default()
            },
            description: old.description.clone(),
            entities: edited_entities(editor, old, frames),
            // What the editor drafted (it starts as the block's own).
            dynamic,
        };
        // A copied definition arrives with its original's id.
        edited.renumber_duplicate_attributes(|| work.allocate_attribute_definition_id());
        defs.push(edited);
        for mut def in defs {
            for child in &mut def.entities {
                if let Entity::Image(image) = &mut child.entity {
                    image.def = *renumbered.get(&image.def).unwrap_or(&image.def);
                }
            }
            let change = work.redefined_blocks(def)?;
            work.set_blocks(change.blocks);
            for (object, entity) in change.objects {
                work.replace(object, entity);
            }
        }
        if work.validate().is_err() {
            return Err(key!("The block cannot be saved: it uses something the drawing does not have, such as two layers with one name."));
        }
        let objects: Vec<(EntityId, Entity)> = work
            .objects()
            .iter()
            .filter(|o| matches!(o.entity, Entity::Insert(_)) && self.get(o.id) != Some(&o.entity))
            .map(|o| (o.id, o.entity.clone()))
            .collect();
        let states_changed = objects
            .iter()
            .filter(|(id, now)| match (self.get(*id), now) {
                (Some(Entity::Insert(was)), Entity::Insert(now)) => {
                    was.dynamic.is_some() && was.dynamic != now.dynamic
                }
                _ => false,
            })
            .count();
        Ok(BlockEditSave {
            new_layers,
            changed_layers,
            rasters,
            blocks: work.blocks().to_vec(),
            objects,
            states_changed,
            removed_actions,
            notes,
        })
    }
}

/// Puts in `work` the image definitions the editor's pictures need and the
/// drawing lacks, and those changed there (unloaded, or given another path).
/// Returns the ids that could not be kept, because the drawing has given them
/// to another picture since the editor opened, with their new ones.
fn take_pictures(
    work: &mut Document,
    editor: &Document,
) -> HashMap<RasterImageDefId, RasterImageDefId> {
    let mut renumbered = HashMap::new();
    let used = editor.raster_use_counts();
    for def in editor.raster_defs() {
        let known = work.raster_def(def.id).cloned();
        if known.as_ref() == Some(def) {
            continue;
        }
        if known.as_ref().is_some_and(|known| known.name == def.name) {
            let mut defs = work.raster_defs().to_vec();
            for d in defs.iter_mut().filter(|d| d.id == def.id) {
                d.clone_from(def);
            }
            work.replace_raster_defs(defs, work.next_raster_def_id());
            continue;
        }
        if !used.contains_key(&def.id) {
            continue;
        }
        let same = (work.raster_defs().iter())
            .find(|d| d.path == def.path && d.size_px == def.size_px)
            .map(|d| d.id);
        let id = same.unwrap_or_else(|| {
            let mut new = def.clone();
            if known.is_some() {
                new.id = work.allocate_raster_def_id();
            }
            new.name = work.unique_raster_name(&def.name);
            let id = new.id;
            work.push_raster_def(new);
            id
        });
        renumbered.insert(def.id, id);
    }
    renumbered
}

/// The objects of `editor`'s model space as the block's own. For an edit in
/// place (`frames`: the block-to-drawing map and its inverse) an object the
/// user left alone keeps its original coordinates exactly, and the others are
/// mapped back from the drawing's.
fn edited_entities(
    editor: &Document,
    old: &BlockDef,
    frames: Option<(super::Similarity, super::Similarity)>,
) -> Vec<BlockEntity> {
    let Some((forward, inverse)) = frames else {
        return editor
            .model_objects()
            .map(|o| BlockEntity::new(BlockObjectId(o.id.0), o.entity.clone(), o.attrs.clone()))
            .collect();
    };
    let original: std::collections::HashMap<_, _> = old
        .entities
        .iter()
        .map(|object| (object.id, &object.entity))
        .collect();
    editor
        .model_objects()
        .map(|o| {
            let id = BlockObjectId(o.id.0);
            let entity = original
                .get(&id)
                .filter(|entity| super::similar(entity, &forward) == o.entity)
                .map_or_else(
                    || super::similar(&o.entity, &inverse),
                    |entity| (**entity).clone(),
                );
            BlockEntity::new(id, entity, o.attrs.clone())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::tests::{near, square_block};
    use crate::{Attributes, Insert};

    fn drawing() -> (Document, EntityId) {
        let mut doc = Document::default();
        doc.push_block(square_block());
        let placed = doc.add(Entity::Insert(Box::new(Insert::new(
            square_block(),
            Point::new(100.0, 0.0),
        ))));
        (doc, placed)
    }

    #[test]
    fn the_editor_shows_the_block_with_its_base_point_at_the_origin() {
        let (doc, _) = drawing();
        let editor = doc.block_editor_document(square_block().id).unwrap();
        assert_eq!(editor.len(), 2);
        let b = editor.objects()[0].entity.bounds();
        assert!(near(b.min, Point::new(0.0, 0.0)) && near(b.max, Point::new(1.0, 1.0)));
        assert!(editor.layouts().is_empty() && editor.blocks().len() == 1);
        assert_eq!(editor.validate(), Ok(()));
        assert_eq!(doc.block_editor_document(BlockId(9)), None);
    }

    #[test]
    fn saving_redefines_the_block_and_moves_every_reference_with_it() {
        let (doc, placed) = drawing();
        let id = square_block().id;
        let mut editor = doc.block_editor_document(id).unwrap();
        let circle = editor.objects()[1].id;
        editor.remove(circle);
        let walls = editor.allocate_layer_id();
        editor.push_layer(Layer::new(walls, "Walls"));
        editor.add_with(
            Entity::Line {
                start: Point::new(0.0, 0.0),
                end: Point::new(5.0, 0.0),
            },
            Attributes::on_layer(walls),
        );
        let save = doc.block_edit_save(&editor, id).unwrap();
        assert_eq!(save.new_layers.len(), 1);
        assert_eq!(save.objects.len(), 1);
        let (object, Entity::Insert(insert)) = &save.objects[0] else {
            panic!("the reference follows the new definition")
        };
        assert_eq!(*object, placed);
        let b = insert.bounds();
        assert!(near(b.min, Point::new(100.0, 0.0)) && near(b.max, Point::new(105.0, 1.0)));
    }

    #[test]
    fn the_editor_works_in_the_block_unit_and_saving_keeps_the_one_chosen_there() {
        let (doc, placed) = drawing();
        let id = square_block().id;
        let mut editor = doc.block_editor_document(id).unwrap();
        assert_eq!(editor.units().insert, square_block().unit);
        let mut units = *editor.units();
        units.insert = crate::InsertUnits::from_code(4).unwrap();
        editor.set_units(units);
        let save = doc.block_edit_save(&editor, id).unwrap();
        let block = save.blocks.iter().find(|b| b.id == id).unwrap();
        assert_eq!(block.unit.label(), "Millimeters");
        // The references already placed keep their size.
        let (_, Entity::Insert(insert)) = &save.objects[0] else {
            panic!("the reference follows the new record")
        };
        assert_eq!(save.objects[0].0, placed);
        let b = insert.bounds();
        assert!(near(b.min, Point::new(100.0, 0.0)) && near(b.max, Point::new(101.0, 1.0)));
    }

    #[test]
    fn save_as_makes_a_new_block_and_leaves_the_original_alone() {
        let (doc, _) = drawing();
        let id = square_block().id;
        let mut editor = doc.block_editor_document(id).unwrap();
        let circle = editor.objects()[1].id;
        editor.remove(circle);
        let (save, new) = doc.block_edit_save_as(&editor, id, " Copy ").unwrap();
        assert_ne!(new, id);
        assert!(
            save.objects.is_empty(),
            "no reference of the original moves"
        );
        let original = save.blocks.iter().find(|b| b.id == id).unwrap();
        assert_eq!(**original, **doc.block(id).unwrap());
        let copy = save.blocks.iter().find(|b| b.id == new).unwrap();
        assert_eq!((copy.name.as_str(), copy.entities.len()), ("Copy", 1));
        assert_eq!(
            doc.block_edit_save_as(&editor, id, "a*b").unwrap_err(),
            "A block name cannot contain < > / \\ \" : ; ? * | , = or `."
        );
    }

    #[test]
    fn save_as_an_existing_name_replaces_that_block_and_its_references_follow() {
        let (mut doc, _) = drawing();
        let id = square_block().id;
        let mut other = (*square_block()).clone();
        other.id = doc.allocate_block_id();
        other.name = "Other".to_owned();
        other.entities.truncate(1);
        let other_id = other.id;
        doc.push_block(Arc::new(other.clone()));
        let placed = doc.add(Entity::Insert(Box::new(Insert::new(
            Arc::new(other),
            Point::new(0.0, 50.0),
        ))));
        let editor = doc.block_editor_document(id).unwrap();
        let (save, target) = doc.block_edit_save_as(&editor, id, "OTHER").unwrap();
        assert_eq!(target, other_id);
        let replaced = save.blocks.iter().find(|b| b.id == other_id).unwrap();
        assert_eq!(
            (replaced.name.as_str(), replaced.entities.len()),
            ("Other", 2)
        );
        assert_eq!(save.objects.len(), 1);
        assert_eq!(save.objects[0].0, placed);
        assert_eq!(save.blocks.len(), doc.blocks().len());
    }

    #[test]
    fn a_name_changed_in_the_editor_is_saved_unless_another_block_has_it() {
        let (mut doc, _) = drawing();
        let id = square_block().id;
        let mut other = (*square_block()).clone();
        other.id = doc.allocate_block_id();
        other.name = "Other".to_owned();
        doc.push_block(Arc::new(other));
        let mut editor = doc.block_editor_document(id).unwrap();
        let rename = |editor: &mut Document, name: &str| {
            let mut def = (**editor.block(id).unwrap()).clone();
            def.name = name.to_owned();
            let blocks = editor
                .blocks()
                .iter()
                .map(|b| {
                    if b.id == id {
                        Arc::new(def.clone())
                    } else {
                        b.clone()
                    }
                })
                .collect();
            editor.set_blocks(blocks);
        };
        rename(&mut editor, "other");
        assert!(doc.block_edit_save(&editor, id).is_err());
        rename(&mut editor, "Renamed");
        let save = doc.block_edit_save(&editor, id).unwrap();
        let saved = save.blocks.iter().find(|b| b.id == id).unwrap();
        assert_eq!(saved.name, "Renamed");
        assert_eq!(save.objects.len(), 1, "its reference follows");
    }

    #[test]
    fn a_block_that_would_hold_itself_is_refused() {
        let (doc, _) = drawing();
        let id = square_block().id;
        let mut editor = doc.block_editor_document(id).unwrap();
        editor.add(Entity::Insert(Box::new(Insert::new(
            square_block(),
            Point::new(3.0, 3.0),
        ))));
        assert!(doc.block_edit_save(&editor, id).is_err());
    }
}
