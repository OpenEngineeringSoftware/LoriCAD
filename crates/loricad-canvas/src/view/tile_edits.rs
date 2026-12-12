//! Telling the tile stores what edits touched (see `View::set_edits`), so that
//! each makes again only the tiles they reach.

use loricad_core::dirty::Dirty;
use loricad_core::Document;

use super::tile_paint::OVERSCAN_PX;
use super::View;
use crate::layer_cache::TileStore;

/// What the edits from drawing `from` to drawing `at` touched.
pub(super) struct Edits {
    from: (u64, u64),
    at: (u64, u64),
    dirty: Dirty,
    /// A store has judged by it: the next edit starts a new span, so that
    /// this does not grow while nothing is painted.
    used: bool,
}

/// Take in what edits touched, to bring the account to the drawing `token`.
pub(super) fn note(edits: &mut Option<Edits>, token: (u64, u64), dirty: Dirty) {
    match edits {
        Some(e) if e.at.0 == token.0 => {
            if e.at == token {
                e.dirty.merge(dirty);
            } else if e.used {
                *e = Edits {
                    from: e.at,
                    at: token,
                    dirty,
                    used: false,
                };
            } else {
                e.dirty.merge(dirty);
                e.at = token;
            }
        }
        _ => {
            *edits = Some(Edits {
                from: token,
                at: token,
                dirty,
                used: false,
            })
        }
    }
}

impl View {
    /// The drawing is `token` now: tiles that were right for the drawing as it
    /// was stay right if what the edits since touched is not in them; with no
    /// word of the edits (the store was not painted for a while, or the view
    /// was not told), or an edit of more than objects, every tile is made again.
    pub(super) fn judge_edits(
        &self,
        store: &mut TileStore,
        token: (u64, u64),
        document: &Document,
        scale: f32,
    ) {
        let Some(seen) = store.seen.replace(token) else {
            return;
        };
        if seen == token {
            return;
        }
        let mut edits = self.edits.borrow_mut();
        let Some(e) = edits.as_mut() else {
            return;
        };
        // However it goes, a store has judged by this span: the next edit
        // starts another.
        e.used = true;
        if e.from != seen || e.at != token || e.dirty.all {
            return;
        }
        let boxes: Vec<_> = e
            .dirty
            .ids()
            .iter()
            .filter_map(|id| document.object(*id))
            .map(|o| o.bounds())
            .collect();
        store.keep_clean((seen, token), e.dirty.ids(), &boxes, OVERSCAN_PX / scale);
    }
}
