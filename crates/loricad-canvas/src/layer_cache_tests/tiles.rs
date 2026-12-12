//! The model tab drawn as tiles (`Render::Tiles`): the first picture makes the
//! tiles of the screen and a ring round it, a pan makes only what it uncovers,
//! an edit and a zoom make them again, and threads make them when the drawing
//! is shared.

use std::sync::Arc;
use std::time::{Duration, Instant};

use loricad_core::dirty::Dirty;

use super::*;

fn tiles_config() -> CacheConfig {
    CacheConfig {
        mode: CacheMode::On,
        render: Render::Tiles,
        // No wait before tiles are made, so a test need not sleep.
        settle_ms: 0,
        ..CacheConfig::default()
    }
}

fn rig() -> Rig {
    let mut rig = Rig::new(CacheMode::On, Some((1, 0)));
    rig.view.set_cache_config(tiles_config());
    rig.view.set_edits((1, 0), Dirty::default());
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

fn settling_rig(delay_ms: u32) -> Rig {
    let mut rig = Rig::new(CacheMode::On, Some((1, 0)));
    rig.view.set_cache_config(CacheConfig {
        settle_ms: delay_ms,
        ..tiles_config()
    });
    rig.pointer = -2000.0;
    rig
}

#[test]
fn a_burst_of_zoom_notches_makes_tiles_once_after_the_view_stands_still() {
    let doc = drawing(300);
    let mut rig = settling_rig(200);
    settle(&mut rig, &doc);
    let before = rig.builds();
    // Four notches in a few frames, each a new generation.
    for _ in 0..4 {
        rig.view.camera.zoom *= 1.1;
        assert!(!rig.frame(&doc, &none()).is_empty(), "the old tiles show");
    }
    assert_eq!(rig.builds(), before, "nothing is made while it moves");
    assert!(rig.view.cache_stats().moved > 0, "shown moved meanwhile");
    std::thread::sleep(Duration::from_millis(220));
    // One generation's tiles: not four.
    assert_eq!(settle(&mut rig, &doc), before + WANTED);
}

#[test]
fn a_zoom_before_the_new_tiles_are_made_still_shows_the_last_whole_picture() {
    let doc = drawing(300);
    let mut rig = settling_rig(60);
    settle(&mut rig, &doc);
    rig.view.camera.zoom *= 1.2;
    rig.frame(&doc, &none());
    std::thread::sleep(Duration::from_millis(80));
    // The second generation has begun making tiles (some made, not all)...
    rig.frame(&doc, &none());
    // ...and a third starts. The first, whole, is what is shown moved.
    rig.view.camera.zoom *= 1.2;
    let moved = rig.view.cache_stats().moved;
    assert!(!rig.frame(&doc, &none()).is_empty());
    assert!(rig.view.cache_stats().moved > moved, "not a blank screen");
}

#[test]
fn a_zoom_out_that_leaves_the_old_tiles_covering_little_is_not_waited_for() {
    let doc = drawing(300);
    let mut rig = settling_rig(5_000);
    settle(&mut rig, &doc);
    let before = rig.builds();
    // Out by a factor of ten: the old tiles cover a tenth of each side.
    rig.view.camera.zoom *= 0.1;
    for _ in 0..30 {
        rig.frame(&doc, &none());
    }
    assert!(rig.builds() > before, "tiles are made at once");
}

/// What the app does each frame: the drawing is `token` now, and `dirty` is
/// what edits since the last frame touched.
fn told(rig: &mut Rig, token: (u64, u64), dirty: Dirty) {
    rig.view.set_document_token(Some(token));
    rig.view.set_edits(token, dirty);
}

/// The drawing with its first line moved a little, and what that touched.
fn nudged(doc: &Document) -> (Document, Dirty) {
    let mut doc = doc.clone();
    let id = doc.objects()[0].id;
    doc.replace(
        id,
        Entity::Line {
            start: Point::new(1.0, 1.0),
            end: Point::new(14.0, 9.0),
        },
    );
    (doc, Dirty::of([id]))
}

#[test]
fn an_edit_told_to_the_view_makes_only_the_tiles_it_touched() {
    let doc = drawing(300);
    let mut rig = rig();
    settle(&mut rig, &doc);
    let (doc, dirty) = nudged(&doc);
    told(&mut rig, (1, 1), dirty);
    let made = settle(&mut rig, &doc) - WANTED;
    assert!(
        (1..=4).contains(&made),
        "{made} tiles of {WANTED} made again"
    );
}

#[test]
fn an_edit_of_more_than_objects_or_not_told_makes_every_tile_again() {
    let doc = drawing(300);
    let mut rig = rig();
    settle(&mut rig, &doc);
    let (doc, _) = nudged(&doc);
    told(&mut rig, (1, 1), Dirty::everything());
    assert_eq!(settle(&mut rig, &doc), 2 * WANTED);
    // Told of an edit that is not the one the token says.
    rig.view.set_document_token(Some((1, 3)));
    rig.view.set_edits((1, 2), Dirty::of([doc.objects()[0].id]));
    assert_eq!(settle(&mut rig, &doc), 3 * WANTED);
}

#[test]
fn a_tile_kept_after_an_edit_is_the_picture_a_fresh_one_makes() {
    let doc = drawing(300);
    let mut kept = rig();
    settle(&mut kept, &doc);
    let (doc, dirty) = nudged(&doc);
    told(&mut kept, (1, 1), dirty);
    settle(&mut kept, &doc);
    let mut fresh = rig();
    fresh.view.set_document_token(Some((1, 1)));
    settle(&mut fresh, &doc);
    assert_eq!(kept.frame(&doc, &none()), fresh.frame(&doc, &none()));
}

fn on_a_sheet() -> (Document, Rig) {
    let (doc, layout) = layouts::sheet_drawing();
    let mut rig = layouts::on_sheet(CacheMode::On, layout);
    rig.view.set_cache_config(tiles_config());
    rig.view.set_edits((1, 0), Dirty::default());
    (doc, rig)
}

#[test]
fn a_sheet_and_its_viewport_each_keep_their_own_tiles() {
    let (doc, mut rig) = on_a_sheet();
    let made = settle(&mut rig, &doc);
    assert_eq!(rig.view.tile_slots(), 2, "the viewport and the sheet");
    assert!(made > 0 && rig.view.cache_stats().bytes > 0);
    assert!(!rig.frame(&doc, &none()).is_empty(), "the tiles are drawn");
    // Frames with nothing changed make nothing more.
    assert_eq!(settle(&mut rig, &doc), made);
}

#[test]
fn an_edit_told_to_a_sheet_makes_again_only_what_it_touched() {
    let (doc, mut rig) = on_a_sheet();
    let made = settle(&mut rig, &doc);
    let (doc, dirty) = nudged(&doc);
    told(&mut rig, (1, 1), dirty);
    let again = settle(&mut rig, &doc) - made;
    assert!(again < made, "{again} of {made} tiles made again");
}

fn selecting(doc: &Document, from: usize, n: usize) -> BTreeSet<EntityId> {
    doc.objects()[from..from + n].iter().map(|o| o.id).collect()
}

/// Frames until no tile is made any more, with `selection` held.
fn settle_selecting(rig: &mut Rig, doc: &Document, selection: &BTreeSet<EntityId>) -> u64 {
    let started = Instant::now();
    let (mut last, mut quiet) = (rig.builds(), 0);
    while quiet < 5 {
        rig.frame(doc, selection);
        let now = rig.builds();
        let still = now == last && !rig.view.tiles_busy();
        quiet = if still { quiet + 1 } else { 0 };
        last = now;
        assert!(started.elapsed() < Duration::from_secs(30), "it settles");
        std::thread::sleep(Duration::from_millis(2));
    }
    last
}

#[test]
fn a_large_selection_has_tiles_of_its_own_and_a_small_one_has_none() {
    let doc = drawing(300);
    let mut rig = rig();
    let lines = settle(&mut rig, &doc);
    assert_eq!(rig.view.tile_slots(), 1);
    let large = selecting(&doc, 0, 40);
    let both = settle_selecting(&mut rig, &doc, &large);
    assert_eq!(rig.view.tile_slots(), 2, "lines and the highlight");
    assert!(both > lines, "the highlight tiles were made");
    // Another selection replaces the highlight's tiles, it does not add to them.
    let other = selecting(&doc, 100, 40);
    settle_selecting(&mut rig, &doc, &other);
    assert_eq!(rig.view.tile_slots(), 2);
    // A small selection is drawn live: the highlight's tiles are let go.
    let small = selecting(&doc, 0, 2);
    rig.frame(&doc, &small);
    assert_eq!(rig.view.tile_slots(), 1);
}

#[test]
fn an_edit_to_selected_objects_makes_only_their_highlight_tiles_again() {
    let doc = drawing(300);
    let mut rig = rig();
    let large = selecting(&doc, 0, 40);
    let made = settle_selecting(&mut rig, &doc, &large);
    let (doc, dirty) = nudged(&doc);
    told(&mut rig, (1, 1), dirty);
    let again = settle_selecting(&mut rig, &doc, &large) - made;
    assert!(
        (1..=8).contains(&again),
        "{again} of {made} tiles made again"
    );
}
