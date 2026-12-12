//! A clipped viewport and its outline are one window to the user: the
//! outline is what is picked (the viewport itself cannot be), and MOVE,
//! COPY, STRETCH and the grips take the viewport along, view and all. An
//! unclipped viewport is an object like any other and needs nothing here.
//! Reshaping or erasing the outline is `loricad_commands`'
//! `viewport_outlines`.

use loricad_commands::{AddCopies, Cancelled, Editor, Transaction};
use loricad_core::document::viewports::relinked_outlines;
use loricad_core::{Document, EntityId, Object};

/// The viewports clipped by an outline among `ids`.
pub(crate) fn clipped_by(doc: &Document, ids: &[EntityId]) -> Vec<EntityId> {
    doc.all_viewports()
        .filter(|(_, _, v)| v.clip.is_some_and(|c| ids.contains(&c)))
        .map(|(_, id, _)| id)
        .collect()
}

/// What the property panels show and edit for the objects `ids`: a
/// clipped viewport's outline stands for its viewport.
pub(crate) fn as_shown(doc: &Document, ids: impl Iterator<Item = EntityId>) -> Vec<EntityId> {
    let clips: Vec<(EntityId, EntityId)> = (doc.all_viewports())
        .filter_map(|(_, id, v)| Some((v.clip?, id)))
        .collect();
    if clips.is_empty() {
        return ids.collect();
    }
    let mut seen = std::collections::HashSet::new();
    (ids.map(|id| clips.iter().find(|(c, _)| *c == id).map_or(id, |(_, v)| *v)))
        .filter(|id| seen.insert(*id))
        .collect()
}

/// `ids` with the viewports their outlines clip, which go along.
pub(crate) fn with_clipped(doc: &Document, mut ids: Vec<EntityId>) -> Vec<EntityId> {
    for id in clipped_by(doc, &ids) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// The objects picked before the command, or else those the user selects,
/// with the viewports clipped by outlines among them; and how many the user
/// picked (a clipped viewport counting as one with its outline).
pub(crate) fn pick_or_select(
    ed: &mut Editor,
    message: &str,
) -> Result<(Vec<EntityId>, usize), Cancelled> {
    let ids = ed.pickset_or_select(message)?;
    let count = ids.len();
    let ids = ed.read(move |doc| with_clipped(doc, ids))?;
    Ok((ids, count))
}

/// Record copies of `objects` moved by (`dx`, `dy`); a copied viewport is
/// clipped by the copy of its outline.
pub(crate) fn record_copy(
    tx: &mut Transaction<'_>,
    name: &str,
    objects: &[Object],
    dx: f64,
    dy: f64,
) {
    if objects.is_empty() {
        return;
    }
    let copies = (objects.iter())
        .map(|o| (o.entity.translated(dx, dy), o.attrs.clone()))
        .collect();
    let sources: Vec<EntityId> = objects.iter().map(|o| o.id).collect();
    let before = tx.document().objects().len();
    tx.perform(AddCopies::new(name, copies).with_sources(sources.clone()));
    let added: Vec<EntityId> = (tx.document().objects().iter().skip(before))
        .map(|o| o.id)
        .collect();
    relink(tx, &sources, &added);
}

/// Point the viewports among `copies` (made in order from `sources`) at
/// the copies of their outlines.
pub(crate) fn relink(tx: &mut Transaction<'_>, sources: &[EntityId], copies: &[EntityId]) {
    let pairs: Vec<_> = sources
        .iter()
        .copied()
        .zip(copies.iter().copied())
        .collect();
    for (id, entity) in relinked_outlines(tx.document(), copies, &pairs) {
        tx.modify(id, move |_| entity);
    }
}

/// A grip edit that moves (`shift`) or copies objects: record the clipped
/// viewports whose outline is among `ids` moved or copied with it, and
/// return those outlines, which the grip edit then leaves alone.
pub(crate) fn record_shift(
    tx: &mut Transaction<'_>,
    name: &str,
    ids: &[EntityId],
    shift: Option<(f64, f64)>,
    copy: bool,
) -> Vec<EntityId> {
    let Some((dx, dy)) = shift else {
        return Vec::new();
    };
    let viewports = clipped_by(tx.document(), ids);
    if viewports.is_empty() {
        return Vec::new();
    }
    let doc = tx.document();
    let outlines: Vec<EntityId> = (viewports.iter())
        .filter_map(|v| doc.viewport(*v)?.clip)
        .collect();
    let both: Vec<Object> = (outlines.iter().chain(&viewports))
        .filter_map(|id| doc.object(*id).cloned())
        .collect();
    if copy {
        record_copy(tx, name, &both, dx, dy);
    } else {
        for o in both {
            tx.modify(o.id, move |e| e.translated(dx, dy));
        }
    }
    outlines
}
