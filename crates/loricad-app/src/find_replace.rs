//! Find and Replace (`FIND`): the state of the window and what its buttons
//! do to the active drawing. The search and the replacement of text are in
//! `loricad_core::find_text`; the window is `app/find_dialog.rs`.

use loricad_canvas::Space;
use loricad_core::find_text::{Hit, Options, Query, Reach, Target};
use loricad_core::spell::Scope;
use loricad_core::{find_text, Entity};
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
        } else {
            // Already open: the shortcut takes the keyboard back to the box.
            find.focus = true;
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

    /// Show hit `index` in the drawing: its space, selected, in view. A hit
    /// inside a block definition shows the first insert that holds it.
    pub(crate) fn find_go(&mut self, index: usize) {
        let Some(hit) = self.command_dialogs.find.hits.get(index).cloned() else {
            return;
        };
        self.command_dialogs.find.current = Some(index);
        let doc = self.session().document();
        let shown = match &hit.target {
            Target::Object(place) => Some((place.id, hit.layout)),
            Target::Block { block, xref, .. } => {
                let target = xref.unwrap_or(*block);
                doc.objects()
                    .iter()
                    .find(|o| {
                        matches!(&o.entity, Entity::Insert(i)
                            if i.block.id == target || i.block.holds(target))
                    })
                    .map(|o| (o.id, o.layout))
            }
        };
        let Some((id, layout)) = shown else {
            self.command_dialogs.find.note = key!("Not placed in the drawing.").to_owned();
            return;
        };
        let here = self.space();
        match (layout, here) {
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
}

#[cfg(test)]
#[path = "find_replace_tests.rs"]
mod tests;
