//! Drawing the tiles of one place: the new picture, the picture before a zoom
//! shown alone until the new one is whole, and the cross-fade between them.

use egui::emath::TSTransform;
use egui::{Painter, Rect};

use super::View;
use crate::layer_cache::tiles::{moved, Generation};
use crate::layer_cache::{Coord, TileStore};

/// The opacity of the new and of the old picture `t` (0 to 1) into the fade.
/// Both at half opacity, one over the other, leave three quarters of the ink
/// and the picture dips: the old one stays whole while the new one comes in,
/// then goes as the new one is whole.
fn cross_fade(t: f32) -> (f32, f32) {
    ((2.0 * t).min(1.0), (2.0 * (1.0 - t)).min(1.0))
}

/// Whether the old picture alone is shown: some tile of the new one is not
/// made yet and the old one still covers the whole screen.
fn holds_back(waiting: usize, coverage: f32) -> bool {
    waiting > 0 && coverage >= 0.999
}

impl View {
    /// Draw the tiles of the screen; where one is not made yet, the generation
    /// before, moved.
    /// True if any came from the generation before.
    pub(super) fn draw_tiles(
        &self,
        painter: &Painter,
        rect: Rect,
        store: &mut TileStore,
        visible: &[Coord],
    ) -> bool {
        let fade = if store
            .current()
            .is_some_and(|n| visible.iter().all(|c| n.entry(*c).is_some()))
        {
            store.fade()
        } else {
            None
        };
        if fade.is_some() {
            painter.ctx().request_repaint();
        }
        let Some(now) = store.current() else {
            return false;
        };
        let mut from_before = false;
        let by = now.shift(&self.camera, rect);
        // A picture that is part new and part old flickers as each new tile
        // lands: while the old one covers the whole screen, show it alone and
        // swap to the new one in a single frame, when every tile is there.
        let waiting = visible.iter().filter(|c| now.entry(**c).is_none()).count();
        let hold = holds_back(waiting, store.previous_coverage(&self.camera, rect));
        for &c in visible {
            let place = now.rect_of(c).translate(by);
            let clipped = painter.with_clip_rect(place.intersect(painter.clip_rect()));
            if hold {
                from_before |= self.draw_previous(&clipped, rect, store.previous(), 1.0);
                continue;
            }
            match now.entry(c) {
                Some(entry) => {
                    let (opacity, old) = fade.map_or((1.0, 0.0), cross_fade);
                    if fade.is_some() {
                        from_before |= self.draw_previous(&clipped, rect, store.previous(), old);
                    }
                    if let Some(image) = &entry.image {
                        image.draw(&clipped, Some(TSTransform::from_translation(by)), opacity);
                    }
                }
                None => from_before |= self.draw_previous(&clipped, rect, store.previous(), 1.0),
            }
        }
        from_before
    }

    fn draw_previous(
        &self,
        painter: &Painter,
        rect: Rect,
        previous: Option<&Generation>,
        opacity: f32,
    ) -> bool {
        let Some(old) = previous else {
            return false;
        };
        let Some(by) = moved(old, &self.camera, rect) else {
            return false;
        };
        let mut drew = false;
        // Only the old tiles that reach the region being filled.
        let region = painter.clip_rect();
        for (c, entry) in old.entries() {
            let place = old.rect_of(c);
            let there = Rect::from_min_max(by * place.min, by * place.max);
            if let (true, Some(image)) = (there.intersects(region), &entry.image) {
                image.draw(painter, Some(by), opacity);
                drew = true;
            }
        }
        drew
    }
}

#[cfg(test)]
mod hold_tests {
    use super::{cross_fade, holds_back};

    #[test]
    fn a_cross_fade_never_leaves_less_than_a_whole_picture() {
        for step in 0..=20 {
            let (new, old) = cross_fade(step as f32 / 20.0);
            // Ink where both draw, over each other: 1 - (1 - new)(1 - old).
            assert!(1.0 - (1.0 - new) * (1.0 - old) >= 0.99, "{step}");
        }
        assert_eq!(cross_fade(0.0), (0.0, 1.0));
        assert_eq!(cross_fade(1.0), (1.0, 0.0));
    }

    #[test]
    fn the_old_picture_is_shown_alone_until_every_new_tile_is_made() {
        assert!(holds_back(3, 1.0), "some new tiles are missing");
        assert!(!holds_back(0, 1.0), "all there: swap");
        assert!(!holds_back(3, 0.6), "the old picture would leave holes");
    }
}
