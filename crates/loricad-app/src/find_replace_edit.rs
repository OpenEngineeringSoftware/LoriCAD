//! What the Replace and Replace All buttons of Find and Replace change in
//! the drawing. Text in an external reference is never changed (it is read
//! from another file); text in a block definition is put back by redefining
//! the block, so every insert of it follows.

use std::collections::BTreeMap;

use loricad_commands::{ModifyEntities, SetBlocks};
use loricad_core::find_text::{self, BlockEdits, Query, Target};
use loricad_core::spell::{correct, slots_of, with_slot_text, Scope, Slot};
use loricad_core::{BlockId, Document, EntityId, Object};
use loricad_ui::key;
use rust_i18n::t;

use crate::find_replace::Where;
use crate::state::AppState;

/// Whether the object is on a locked layer, which a replacement leaves alone.
fn locked(doc: &Document, object: &Object) -> bool {
    doc.layer(object.attrs.layer).is_some_and(|l| l.locked)
}

/// Redefine each block of `edits`, as part of `tx`. Returns the blocks that
/// could not be rebuilt.
fn redefine(tx: &mut loricad_commands::Transaction<'_>, edits: &BlockEdits) -> usize {
    let mut failed = 0;
    for (block, changes) in edits {
        let new = tx
            .document()
            .block(*block)
            .and_then(|def| find_text::with_block_text(def, changes));
        let change = new.and_then(|def| tx.document().redefined_blocks(def).ok());
        let Some(change) = change else {
            failed += 1;
            continue;
        };
        tx.perform(SetBlocks::new("Replace", change.blocks));
        if !change.objects.is_empty() {
            tx.perform(ModifyEntities::new("Replace", change.objects));
        }
    }
    failed
}

impl AppState {
    /// Replace the hit shown, then show the next. With none shown yet this
    /// only finds the first.
    pub(crate) fn find_replace_one(&mut self) {
        self.find_refresh();
        let find = &self.command_dialogs.find;
        let Some(hit) = find.current.and_then(|c| find.hits.get(c)).cloned() else {
            return self.find_step(true);
        };
        let with = find.with.clone();
        let doc = self.session().document();
        let refused = match &hit.target {
            Target::Object(place) => {
                let Some(object) = doc.object(place.id) else {
                    return;
                };
                if locked(doc, object) {
                    Some(key!("That text is on a locked layer."))
                } else {
                    let new = slots_of(&object.entity)
                        .into_iter()
                        .find(|(slot, _, _)| *slot == place.slot)
                        .and_then(|(_, form, text)| {
                            correct(text, form, hit.range.clone(), &with).ok()
                        })
                        .and_then(|text| with_slot_text(&object.entity, place.slot, text));
                    match new {
                        Some(new) => {
                            self.interrupt_command();
                            let id = place.id;
                            let _ = self.docs[self.active].session.transaction("Replace", |tx| {
                                tx.modify(id, |_| new);
                                Ok::<(), ()>(())
                            });
                            None
                        }
                        None => Some(key!("That text could not be changed.")),
                    }
                }
            }
            Target::Block { xref: Some(_), .. } => Some(key!(
                "That text is in an external reference, which cannot be changed."
            )),
            Target::Block {
                block,
                object,
                slot,
                ..
            } => match self.replaced_in_block(*block, *object, *slot, &hit.range, &with) {
                Some(edits) => {
                    self.interrupt_command();
                    let _ = self.docs[self.active].session.transaction("Replace", |tx| {
                        redefine(tx, &edits);
                        Ok::<(), ()>(())
                    });
                    None
                }
                None => Some(key!("That text could not be changed.")),
            },
        };
        if let Some(note) = refused {
            self.command_dialogs.find.note = note.to_owned();
            return;
        }
        self.find_refresh();
        // Carry on after what was put in, so a replacement that holds the
        // search string is not found again at once.
        let after = hit.range.start + with.len();
        let find = &mut self.command_dialogs.find;
        let next = find
            .hits
            .iter()
            .position(|h| (h.order, h.range.start) >= (hit.order, after));
        find.current = None;
        find.note = key!("Replaced.").to_owned();
        match next.or(if find.hits.is_empty() { None } else { Some(0) }) {
            Some(i) => self.find_go(i),
            None => self.command_dialogs.find.note = key!("Replaced. No more found.").to_owned(),
        }
    }

    /// The edit that puts `with` at `range` of one text in a block.
    fn replaced_in_block(
        &self,
        block: BlockId,
        object: loricad_core::BlockObjectId,
        slot: Slot,
        range: &std::ops::Range<usize>,
        with: &str,
    ) -> Option<BlockEdits> {
        let def = self.session().document().block(block)?;
        let entity = find_text::block_entity(def, object)?;
        let (_, form, text) = slots_of(entity).into_iter().find(|(s, _, _)| *s == slot)?;
        let text = correct(text, form, range.clone(), with).ok()?;
        Some(BTreeMap::from([(block, vec![(object, slot, text)])]))
    }

    /// Replace every match in what is being searched, as one undo step.
    pub(crate) fn find_replace_all(&mut self) {
        let find = &self.command_dialogs.find;
        let Some(query) = Query::new(&find.what, find.options) else {
            return;
        };
        let (with, reach, place) = (find.with.clone(), find.reach, find.place);
        let objects = find.objects.clone();
        let space = self.session().document().active_layout();
        let doc = self.session().document();
        let scope = match place {
            Where::Drawing => Scope::Drawing,
            Where::Space => Scope::Space(space),
            Where::Objects => Scope::Objects(&objects),
        };
        let (mut done, mut refused, mut skipped) = (0, 0, 0);
        let mut edits: BTreeMap<EntityId, Vec<(Slot, String)>> = BTreeMap::new();
        for item in find_text::items(doc, scope, reach) {
            let Some(object) = doc.object(item.place.id) else {
                continue;
            };
            let replaced = find_text::replace_all(&item.contents, item.form, &query, &with);
            if locked(doc, object) {
                skipped += replaced.done;
                continue;
            }
            done += replaced.done;
            refused += replaced.refused;
            if replaced.done > 0 {
                edits
                    .entry(item.place.id)
                    .or_default()
                    .push((item.place.slot, replaced.contents));
            }
        }
        let (mut in_blocks, mut in_xrefs) = (BlockEdits::new(), 0);
        if place == Where::Drawing {
            for item in find_text::block_items(doc, reach) {
                let replaced = find_text::replace_all(&item.contents, item.form, &query, &with);
                if item.xref.is_some() {
                    in_xrefs += replaced.done;
                } else if replaced.done > 0 {
                    done += replaced.done;
                    in_blocks.entry(item.block).or_default().push((
                        item.object,
                        item.slot,
                        replaced.contents,
                    ));
                }
                refused += replaced.refused;
            }
        }
        let changed = edits.len() + in_blocks.len();
        if changed > 0 {
            self.interrupt_command();
            let _ = self.docs[self.active]
                .session
                .transaction("Replace All", |tx| {
                    for (id, slots) in edits {
                        tx.modify(id, |entity| {
                            let mut now = entity.clone();
                            for (slot, contents) in &slots {
                                if let Some(next) = with_slot_text(&now, *slot, contents.clone()) {
                                    now = next;
                                }
                            }
                            now
                        });
                    }
                    refused += redefine(tx, &in_blocks);
                    Ok::<(), ()>(())
                });
        }
        self.find_refresh();
        let mut note = match done {
            0 => key!("Nothing was replaced.").to_owned(),
            n => t!(
                "Replacements: %{count}, objects changed: %{objects}.",
                count = n,
                objects = changed
            )
            .to_string(),
        };
        for (count, text) in [
            (skipped, key!("Left on locked layers: %{count}.")),
            (in_xrefs, key!("Left in external references: %{count}.")),
            (refused, key!("Not changed (cut by formatting): %{count}.")),
        ] {
            if count > 0 {
                note += " ";
                note += &loricad_ui::i18n::tr(text).replace("%{count}", &count.to_string());
            }
        }
        let find = &mut self.command_dialogs.find;
        find.current = None;
        find.note = note;
    }
}
