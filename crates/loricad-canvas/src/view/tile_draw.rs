//! Drawing the tiles of one place: the new picture, the picture before a zoom
//! shown alone until the new one is whole, and the cross-fade between them.

use egui::emath::TSTransform;
use egui::{Painter, Rect};

use super::View;
use crate::layer_cache::tiles::{moved, Generation};
use crate::layer_cache::{Coord, TileStore};

/// The opacity of the new and of the old picture `t` (0 to 1) into the fade.
/// The old picture is drawn with the ink the new one has (`ink_matched`), so a
/// straight cross-fade keeps the drawing as bright as it is; stacking them at
/// full opacity would flash.
fn cross_fade(t: f32) -> (f32, f32) {
    (t, 1.0 - t)
}

/// The opacity to draw an old picture scaled by `scale` at, so that it holds
/// the ink the new one will: a line scaled up is wider, so it is fainter; one
/// scaled down is thinner, so it is drawn a second time over itself. Without
/// this a zoom dims or brightens the whole drawing, then it snaps back.
fn ink_matched(scale: f32) -> (f32, f32) {
    let scale = scale.clamp(0.1, 10.0);
    if scale >= 1.0 {
        (1.0 / scale, 0.0)
    } else {
        (1.0, (1.0 / scale - 1.0).min(1.0))
    }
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
                let (first, second) = ink_matched(by.scaling);
                image.draw(painter, Some(by), opacity * first);
                if second > 0.0 {
                    image.draw(painter, Some(by), opacity * second);
                }
                drew = true;
            }
        }
        drew
    }
}

#[cfg(test)]
mod hold_tests {
    use super::{cross_fade, holds_back, ink_matched};

    #[test]
    fn an_old_picture_scaled_keeps_the_ink_of_the_new_one() {
        assert_eq!(ink_matched(1.0), (1.0, 0.0));
        assert_eq!(ink_matched(2.0), (0.5, 0.0), "wider lines, fainter");
        let (first, second) = ink_matched(0.5);
        assert_eq!((first, second), (1.0, 1.0), "thinner lines, drawn twice");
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
