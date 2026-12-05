use std::time::Duration;

use loricad_core::{
    Entity, ImageEntity, ImageQuality, Point, RasterImageDefId, RasterResolutionUnits,
};
use loricad_raster::DRAFT_DOWNSAMPLE_SIDE;

use super::*;

/// A drawing with one image of the picture at `path`.
fn drawing(path: &str) -> Document {
    drawing_at(path, 50, 50)
}

fn drawing_at(path: &str, brightness: u8, contrast: u8) -> Document {
    let mut doc = Document::default();
    doc.push_raster_def(RasterImageDef {
        id: RasterImageDefId(1),
        name: "plan".into(),
        path: path.into(),
        size_px: (4, 3),
        pixel_size: (1.0, 1.0),
        loaded: true,
        resolution_units: RasterResolutionUnits::None,
    });
    let mut image = ImageEntity::new(
        RasterImageDefId(1),
        Point::new(0.0, 0.0),
        Point::new(1.0, 0.0),
        Point::new(0.0, 1.0),
        (4, 3),
    )
    .unwrap();
    image.brightness = brightness;
    image.contrast = contrast;
    doc.add(Entity::Image(Box::new(image)));
    doc
}

fn png(dir: &Path) -> String {
    let path = dir.join("plan.png");
    image::RgbaImage::from_pixel(4, 3, image::Rgba([10, 20, 30, 255]))
        .save(&path)
        .unwrap();
    path.to_string_lossy().into_owned()
}

/// Frames until the picture's slot is ready or has failed.
fn settle(cache: &mut RasterCache, ctx: &egui::Context, doc: &Document) -> ImageSlot {
    for _ in 0..200 {
        let slots = cache.slots(ctx, 1, (1, 1), doc, None);
        match slots.get(&ImageKey::plain(RasterImageDefId(1))) {
            Some(ImageSlot::Loading) | None => std::thread::sleep(Duration::from_millis(25)),
            Some(slot) => return slot.clone(),
        }
    }
    panic!("the picture never settled");
}

#[test]
fn a_picture_is_read_off_the_ui_thread_and_becomes_a_texture() {
    let dir = tempfile::tempdir().unwrap();
    let doc = drawing(&png(dir.path()));
    let ctx = egui::Context::default();
    let mut cache = RasterCache::default();
    let first = cache.slots(&ctx, 1, (1, 1), &doc, None);
    assert_eq!(
        first.get(&ImageKey::plain(RasterImageDefId(1))),
        Some(&ImageSlot::Loading)
    );
    assert!(matches!(
        settle(&mut cache, &ctx, &doc),
        ImageSlot::Ready(_)
    ));
    assert_eq!(cache.bytes(), 4 * 3 * 4);
}

#[test]
fn a_missing_file_says_so_and_starts_no_worker() {
    // An absolute path on any system, to a folder that is not there.
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-such-folder").join("plan.png");
    let doc = drawing(&missing.to_string_lossy());
    let ctx = egui::Context::default();
    let mut cache = RasterCache::default();
    let ImageSlot::Failed(why) = settle(&mut cache, &ctx, &doc) else {
        panic!("a failure was expected");
    };
    assert!(why.contains("plan.png"), "{why}");
    assert!(cache.link.is_none(), "no worker was started for nothing");
}

#[test]
fn a_file_that_is_not_a_picture_fails_with_a_reason() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plan.png");
    std::fs::write(&path, "not a picture").unwrap();
    let doc = drawing(&path.to_string_lossy());
    let ctx = egui::Context::default();
    let mut cache = RasterCache::default();
    assert!(matches!(
        settle(&mut cache, &ctx, &doc),
        ImageSlot::Failed(_)
    ));
    assert_eq!(cache.bytes(), 0);
}

#[test]
fn an_unloaded_definition_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut doc = drawing(&png(dir.path()));
    let mut defs = doc.raster_defs().to_vec();
    defs[0].loaded = false;
    let next = doc.next_raster_def_id();
    doc.replace_raster_defs(defs, next);
    let ctx = egui::Context::default();
    let mut cache = RasterCache::default();
    let slots = cache.slots(&ctx, 1, (1, 1), &doc, None);
    assert!(slots.is_empty());
    assert!(cache.link.is_none());
}

#[test]
fn what_images_no_longer_name_is_let_go() {
    let dir = tempfile::tempdir().unwrap();
    let mut doc = drawing(&png(dir.path()));
    let ctx = egui::Context::default();
    let mut cache = RasterCache::default();
    settle(&mut cache, &ctx, &doc);
    assert!(cache.bytes() > 0);
    // The image is erased: nothing names the definition any more.
    let id = doc.objects()[0].id;
    doc.remove(id);
    cache.slots(&ctx, 1, (1, 2), &doc, None);
    assert_eq!(cache.bytes(), 0);
    assert!(cache.entries.is_empty());
}

fn ready(ctx: &egui::Context, last_used: u64, bytes: usize) -> Entry {
    let texture = ctx.load_texture("t", egui::ColorImage::example(), Default::default());
    Entry {
        path: PathBuf::new(),
        side: 0,
        stamp: None,
        checked: Instant::now(),
        generation: 0,
        state: State::Ready { texture, bytes },
        last_used,
    }
}

fn key(n: u64) -> Key {
    (1, ImageKey::plain(RasterImageDefId(n)))
}

#[test]
fn over_the_budget_the_oldest_idle_picture_goes_first_and_in_use_ones_stay() {
    let ctx = egui::Context::default();
    let mut cache = RasterCache {
        frame: 100,
        ..RasterCache::default()
    };
    let third = TEXTURE_BUDGET / 3 + 1;
    for (n, last_used) in [(1, 10), (2, 50), (3, 100)] {
        cache.entries.insert(key(n), ready(&ctx, last_used, third));
        cache.bytes += third;
    }
    cache.evict();
    // A little over the budget: the oldest goes, and that is enough.
    assert!(!cache.entries.contains_key(&key(1)));
    assert!(cache.entries.contains_key(&key(2)));
    assert!(cache.entries.contains_key(&key(3)));
    assert!(cache.evicted.contains(&key(1)));
    assert_eq!(cache.bytes, 2 * third);
    // Over again: the other idle one goes, but the one just drawn stays
    // even though the budget is still passed.
    cache.bytes += TEXTURE_BUDGET;
    cache.evict();
    assert!(!cache.entries.contains_key(&key(2)));
    assert!(cache.entries.contains_key(&key(3)));
}

#[test]
fn a_let_go_picture_comes_back_only_when_it_is_drawn_again() {
    let mut cache = RasterCache::default();
    cache.evicted.insert(key(1));
    cache.evicted.insert(key(2));
    cache.mark_used(1, [ImageKey::plain(RasterImageDefId(1))].into());
    assert!(!cache.evicted.contains(&key(1)));
    assert!(cache.evicted.contains(&key(2)));
}

#[test]
fn a_closed_drawing_takes_its_textures_with_it() {
    let ctx = egui::Context::default();
    let mut cache = RasterCache::default();
    cache.entries.insert(
        (1, ImageKey::plain(RasterImageDefId(1))),
        ready(&ctx, 0, 100),
    );
    cache.entries.insert(
        (2, ImageKey::plain(RasterImageDefId(1))),
        ready(&ctx, 0, 50),
    );
    cache.bytes = 150;
    cache.keep_only(&[2].into());
    assert_eq!(cache.entries.len(), 1);
    assert_eq!(cache.bytes, 50);
}

#[test]
fn quality_decides_the_side_within_the_graphics_and_the_budget() {
    let ctx = egui::Context::default();
    let draft = side_for(&ctx, ImageQuality::Draft);
    let high = side_for(&ctx, ImageQuality::High);
    assert!(draft <= DRAFT_DOWNSAMPLE_SIDE && draft > 0);
    assert!(high >= draft);
    assert!(
        u64::from(high) * u64::from(high) * 4 <= (TEXTURE_BUDGET / 2) as u64,
        "one picture never takes more than half the budget"
    );
}

#[test]
fn a_changed_file_is_a_new_stamp() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.png");
    assert_eq!(stamp_of(&path), None);
    std::fs::write(&path, "one").unwrap();
    let first = stamp_of(&path).unwrap();
    std::fs::write(&path, "three").unwrap();
    assert_ne!(stamp_of(&path).unwrap(), first);
}

/// The same drawing with its image shown at these levels.
fn adjusted(path: &str, brightness: u8, contrast: u8) -> Document {
    drawing_at(path, brightness, contrast)
}

#[test]
fn an_adjusted_image_gets_its_own_texture_beside_the_plain_one() {
    let dir = tempfile::tempdir().unwrap();
    let doc = adjusted(&png(dir.path()), 80, 50);
    let ctx = egui::Context::default();
    let mut cache = RasterCache::default();
    let plain = ImageKey::plain(RasterImageDefId(1));
    let shown = ImageKey {
        brightness: 80,
        ..plain
    };
    let mut slots = cache.slots(&ctx, 1, (1, 1), &doc, None);
    for _ in 0..200 {
        let ready = |k: &ImageKey| matches!(slots.get(k), Some(ImageSlot::Ready(_)));
        if ready(&plain) && ready(&shown) {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
        slots = cache.slots(&ctx, 1, (1, 1), &doc, None);
    }
    let (Some(ImageSlot::Ready(a)), Some(ImageSlot::Ready(b))) =
        (slots.get(&plain), slots.get(&shown))
    else {
        panic!("both textures were expected: {slots:?}");
    };
    assert_ne!(a, b);
    assert_eq!(cache.bytes(), 2 * 4 * 3 * 4);
}

#[test]
fn the_worker_changes_the_pixels_only_for_an_adjusted_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = std::path::PathBuf::from(png(dir.path()));
    let plain = ImageKey::plain(RasterImageDefId(1));
    let lighter = ImageKey {
        brightness: 100,
        ..plain
    };
    let before = worker::load(&path, 64, plain, &[]).unwrap();
    let after = worker::load(&path, 64, lighter, &[]).unwrap();
    assert_eq!(before.image.pixels()[0].r(), 10);
    assert!(after.image.pixels()[0].r() > 10);
    assert_eq!(after.image.pixels()[0].a(), 255);
}
