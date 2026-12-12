//! The model tab drawn as tiles (`Render::Tiles`): the first picture makes the
//! tiles of the screen and a ring round it, a pan makes only what it uncovers,
//! an edit and a zoom make them again, and threads make them when the drawing
//! is shared.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;

fn tiles_config() -> CacheConfig {
    CacheConfig {
        mode: CacheMode::On,
        render: Render::Tiles,
        ..CacheConfig::default()
    }
}

fn rig() -> Rig {
    let mut rig = Rig::new(CacheMode::On, Some((1, 0)));
    rig.view.set_cache_config(tiles_config());
    rig.pointer = -2000.0;
    rig
}

/// Frames until no tile is made any more; the tiles made in all.
fn settle(rig: &mut Rig, doc: &Document) -> u64 {
    let started = Instant::now();
    let (mut last, mut quiet) = (rig.builds(), 0);
    while quiet < 5 {
        rig.frame(doc, &none());
        let now = rig.builds();
        let still = now == last && !rig.view.tiles_busy();
        quiet = if still { quiet + 1 } else { 0 };
        last = now;
        assert!(started.elapsed() < Duration::from_secs(30), "it settles");
        std::thread::sleep(Duration::from_millis(2));
    }
    last
}

/// Tiles on screen at `camera()` over `SCREEN`: the grid is laid with the
/// screen's middle at a tile corner, so 4 across and 4 down, and a ring round.
const VISIBLE: u64 = 16;
const WANTED: u64 = 36;

#[test]
fn the_first_picture_makes_the_screens_tiles_and_a_ring_round_them() {
    let doc = drawing(300);
    let mut rig = rig();
    assert_eq!(settle(&mut rig, &doc), WANTED);
    let drawn = rig.frame(&doc, &none());
    assert!(!drawn.is_empty(), "the tiles are drawn");
    assert!(rig.view.cache_stats().bytes > 0);
}

#[test]
fn a_pan_of_whole_pixels_makes_only_the_tiles_it_uncovers() {
    let doc = drawing(300);
    let mut rig = rig();
    settle(&mut rig, &doc);
    // 256 pixels is one column of tiles: six new ones, ring included.
    rig.view.camera.center.x -= 256.0;
    assert_eq!(settle(&mut rig, &doc), WANTED + 6);
    // Back again: the column that left the ring was let go, so it is made
    // again, and the rest are kept.
    rig.view.camera.center.x += 256.0;
    assert_eq!(settle(&mut rig, &doc), WANTED + 12);
}

#[test]
fn an_edit_makes_the_tiles_again_and_the_old_ones_show_meanwhile() {
    let doc = drawing(300);
    let mut rig = rig();
    settle(&mut rig, &doc);
    rig.view.set_document_token(Some((1, 1)));
    assert!(
        !rig.frame(&doc, &none()).is_empty(),
        "the old tiles are drawn at once"
    );
    assert_eq!(settle(&mut rig, &doc), 2 * WANTED);
}

#[test]
fn a_zoom_makes_a_new_generation_and_shows_the_old_one_moved_meanwhile() {
    let doc = drawing(300);
    let mut rig = rig();
    settle(&mut rig, &doc);
    rig.view.camera.zoom = 2.0;
    assert!(
        !rig.frame(&doc, &none()).is_empty(),
        "the old tiles are drawn at once"
    );
    let made = settle(&mut rig, &doc);
    assert!(made >= WANTED + VISIBLE, "{made} tiles");
}

#[test]
fn threads_make_the_tiles_when_the_drawing_is_shared() {
    let doc = Arc::new(drawing(300));
    let mut rig = rig();
    rig.view.set_shared_document(Arc::downgrade(&doc));
    assert_eq!(settle(&mut rig, &doc), WANTED);
    rig.view.set_document_token(Some((1, 1)));
    assert_eq!(settle(&mut rig, &doc), 2 * WANTED);
}

#[test]
fn other_ways_of_drawing_are_not_touched_by_tiles() {
    let doc = drawing(300);
    let mut rig = Rig::new(CacheMode::On, Some((1, 0)));
    rig.view.set_cache_config(CacheConfig {
        render: Render::Image,
        ..tiles_config()
    });
    rig.frame(&doc, &none());
    assert_eq!(rig.builds(), 1, "one image, no tiles");
}
