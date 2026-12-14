//! Find and Replace (`FIND`): the state of the window and what its buttons
//! do to the active drawing. The search and the replacement of text are in
//! `loricad_core::find_text`; the window is `app/find_dialog.rs`.

use std::collections::BTreeMap;

use loricad_canvas::Space;
use loricad_core::find_text::{self, Hit, Options, Query, Reach};
use loricad_core::spell::{correct, slots_of, with_slot_text, Scope, Slot};
use loricad_core::{EntityId, Point};
use loricad_ui::key;

use crate::state::AppState;

/// Which text is read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Where {
    #[default]
    Drawing,
    /// The space being worked in: model space, or the layout's sheet.
    Space,
    /// The objects that were selected when this was chosen.
    Objects,
}

/// What a search was run on, to know when its results are out of date.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    uid: u64,
    revision: u64,
    what: String,
    options: Options,
    reach: Reach,
    place: Where,
    objects: Vec<EntityId>,
    space: Option<loricad_core::LayoutId>,
}

/// The window's state while the program runs.
#[derive(Default)]
pub struct Find {
    pub open: bool,
    /// The search string, and what replaces it.
    pub what: String,
    pub with: String,
    pub options: Options,
    pub reach: Reach,
    pub place: Where,
    /// The selection taken when "Selected objects" was last chosen.
    pub objects: Vec<EntityId>,
    pub hits: Vec<Hit>,
    /// The hit shown in the drawing, by position in `hits`.
    pub current: Option<usize>,
    /// What the last button did, in words.
    pub note: String,
    /// Put the keyboard in the search box (the window just opened).
    pub focus: bool,
    stamp: Option<Stamp>,
}

impl AppState {
    /// Open the window, reading the selection as the place to look when
    /// there is one.
    pub fn open_find(&mut self) {
        let selected: Vec<EntityId> = self.selection().iter().copied().collect();
        let find = &mut self.command_dialogs.find;
        if !find.open {
            find.open = true;
            find.focus = true;
            find.note.clear();
            find.stamp = None;
            if !selected.is_empty() {
                find.objects = selected;
                find.place = Where::Objects;
            } else if find.place == Where::Objects {
                find.place = Where::Drawing;
            }
        }
    }

    /// Take the current selection as the place to look.
    pub(crate) fn find_use_selection(&mut self) {
        let selected: Vec<EntityId> = self.selection().iter().copied().collect();
        let find = &mut self.command_dialogs.find;
        if !selected.is_empty() {
            find.objects = selected;
            find.place = Where::Objects;
        }
    }

    fn find_stamp(&self) -> Stamp {
        let find = &self.command_dialogs.find;
        Stamp {
            uid: self.docs[self.active].uid,
            revision: self.session().revision(),
            what: find.what.clone(),
            options: find.options,
            reach: find.reach,
            place: find.place,
            objects: if find.place == Where::Objects {
                find.objects.clone()
            } else {
                Vec::new()
            },
            space: self.session().document().active_layout(),
        }
    }

    /// Search again if anything the results depend on has changed.
    pub(crate) fn find_refresh(&mut self) {
        let stamp = self.find_stamp();
        if self.command_dialogs.find.stamp.as_ref() == Some(&stamp) {
            return;
        }
        let query = Query::new(&stamp.what, stamp.options);
        let hits = match &query {
            Some(query) => self.find_run(&stamp, query),
            None => Vec::new(),
        };
        let find = &mut self.command_dialogs.find;
        if find.current.is_some_and(|c| c >= hits.len()) {
            find.current = None;
        }
        find.hits = hits;
        find.stamp = Some(stamp);
    }

    fn find_run(&self, stamp: &Stamp, query: &Query) -> Vec<Hit> {
        let doc = self.session().document();
        match stamp.place {
            Where::Drawing => find_text::find_all(doc, Scope::Drawing, stamp.reach, query),
            Where::Space => find_text::find_all(doc, Scope::Space(stamp.space), stamp.reach, query),
            Where::Objects => {
                find_text::find_all(doc, Scope::Objects(&stamp.objects), stamp.reach, query)
            }
        }
    }

    /// Show hit `index` in the drawing: its space, selected, in view.
    pub(crate) fn find_go(&mut self, index: usize) {
        let Some(hit) = self.command_dialogs.find.hits.get(index).cloned() else {
            return;
        };
        self.command_dialogs.find.current = Some(index);
        let id = hit.place.id;
        let here = self.space();
        match (hit.layout, here) {
            (None, Space::Model) => {}
            (None, _) => self.enter_model(),
            (Some(l), Space::Paper(c)) if c == l => {}
            (Some(l), _) => self.enter_layout(l),
        }
        let bounds = self.session().document().object(id).map(|o| o.bounds());
        let doc = &mut self.docs[self.active];
        doc.selection = std::iter::once(id).collect();
        if let Some(b) = bounds.filter(|b| b.is_finite()) {
            // Room round it, so the text is seen among its neighbours.
            let pad = (b.max.x - b.min.x).max(b.max.y - b.min.y).max(1e-6);
            doc.view.request_zoom_window(
                Point::new(b.min.x - pad, b.min.y - pad),
                Point::new(b.max.x + pad, b.max.y + pad),
            );
        }
    }

    /// Find Next (or Previous), going round past the end.
    pub(crate) fn find_step(&mut self, forward: bool) {
        self.find_refresh();
        let find = &mut self.command_dialogs.find;
        let count = find.hits.len();
        if count == 0 {
            find.note = key!("Nothing found.").to_owned();
            return;
        }
        find.note.clear();
        let next = match (find.current, forward) {
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(c), true) => (c + 1) % count,
            (Some(c), false) => (c + count - 1) % count,
        };
        self.find_go(next);
    }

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
        let Some(object) = doc.object(hit.place.id) else {
            return;
        };
        if locked(doc, object) {
            self.command_dialogs.find.note = key!("That text is on a locked layer.").to_owned();
            return;
        }
        let new = slots_of(&object.entity)
            .into_iter()
            .find(|(slot, _, _)| *slot == hit.place.slot)
            .and_then(|(_, form, text)| correct(text, form, hit.range.clone(), &with).ok())
            .and_then(|text| with_slot_text(&object.entity, hit.place.slot, text));
        let Some(new) = new else {
            self.command_dialogs.find.note = key!("That text could not be changed.").to_owned();
            return;
        };
        self.interrupt_command();
        let id = hit.place.id;
        let _ = self.docs[self.active].session.transaction("Replace", |tx| {
            tx.modify(id, |_| new);
            Ok::<(), ()>(())
        });
        self.find_refresh();
        // Carry on after what was put in, so a replacement that holds the
        // search string is not found again.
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
        let objects_changed = edits.len();
        if !edits.is_empty() {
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
                    Ok::<(), ()>(())
                });
        }
        self.find_refresh();
        let mut note = match done {
            0 => key!("Nothing was replaced.").to_owned(),
            n => format!(
                "{} in {}.",
                crate::text::plural(n, "replacement"),
                crate::text::plural(objects_changed, "object")
            ),
        };
        if skipped > 0 {
            note += &format!(
                " {} left on locked layers.",
                crate::text::plural(skipped, "match")
            );
        }
        if refused > 0 {
            note += &format!(
                " {} not changed (cut by formatting).",
                crate::text::plural(refused, "match")
            );
        }
        let find = &mut self.command_dialogs.find;
        find.current = None;
        find.note = note;
    }
}

/// Whether the object is on a locked layer, which a replacement leaves alone.
fn locked(doc: &loricad_core::Document, object: &loricad_core::Object) -> bool {
    doc.layer(object.attrs.layer).is_some_and(|l| l.locked)
}

#[cfg(test)]
#[path = "find_replace_tests.rs"]
mod tests;
