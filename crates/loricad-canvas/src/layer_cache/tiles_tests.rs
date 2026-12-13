//! The tile store: generations, the grid, what is wanted and kept.

use std::sync::Arc;

use egui::{Pos2, Rect, Vec2};
use loricad_core::Point;

use super::key::{Inputs, LayerKey};
use super::tiles::*;
use crate::camera::Camera;

fn key(token: (u64, u64), canvas: Rect, _camera: &Camera) -> LayerKey {
    LayerKey::new(Inputs {
        token,
        space: None,
        frozen: &[],
        canvas,
        line: egui::Color32::WHITE,
        point_style: loricad_core::PointStyle::default(),
        lineweights: false,
        hidden: None,
        hidden_cell: None,
        pixels_per_point: 1.0,
        tessellation: egui::epaint::TessellationOptions::default(),
    })
}

fn canvas() -> Rect {
    Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(800.0, 600.0))
}

fn camera() -> Camera {
    Camera {
        center: Point::new(100.0, 50.0),
        zoom: 2.0,
        twist: 0.0,
    }
}

fn entry(token: (u64, u64)) -> Entry {
    Entry {
        image: None,
        ids: Arc::from([]),
        token,
    }
}

#[test]
fn a_pan_of_whole_pixels_keeps_the_generation_and_moves_the_wanted_tiles() {
    let (canvas, mut cam) = (canvas(), camera());
    let mut store = TileStore::default();
    store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
    let id = store.current().expect("a generation").id;
    let before = store.wanted(&cam, canvas, canvas);
    // Dragging 300 pixels right moves the drawing 300 px right, so the
    // camera's centre goes 150 units left.
    cam.center.x -= 150.0;
    store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
    assert_eq!(store.current().expect("a generation").id, id);
    let after = store.wanted(&cam, canvas, canvas);
    assert_ne!(before.visible, after.visible);
    // Tiles the two have in common are the same tiles.
    let common = before
        .visible
        .iter()
        .filter(|c| after.visible.contains(c))
        .count();
    assert!(common > 0 && common < before.visible.len());
}

#[test]
fn a_pan_between_pixels_zoom_and_a_new_canvas_start_a_generation() {
    let (canvas, cam) = (canvas(), camera());
    let mut store = TileStore::default();
    store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
    let first = store.current().expect("a generation").id;
    let c = Coord { x: 0, y: 0 };
    store.install(first, c, entry((1, 0)));
    // The screen is covered (by the one tile that is there).
    store.trim(&[c], &[c], (1, 0), usize::MAX);
    let mut by_a_half = cam;
    by_a_half.center.x += 0.25; // a quarter pixel at zoom 2
    store.sync(&key((1, 0), canvas, &by_a_half), &by_a_half, canvas, 1.0);
    let second = store.current().expect("a generation").id;
    assert_ne!(second, first);
    assert!(store.previous().is_some(), "the old tiles stay to be shown");
    let mut zoomed = cam;
    zoomed.zoom = 3.0;
    store.sync(&key((1, 0), canvas, &zoomed), &zoomed, canvas, 1.0);
    assert_ne!(store.current().expect("a generation").id, second);
    let moved_canvas = canvas.translate(Vec2::new(10.0, 0.0));
    let id = store.current().expect("a generation").id;
    store.sync(
        &key((1, 0), moved_canvas, &zoomed),
        &zoomed,
        moved_canvas,
        1.0,
    );
    assert_ne!(store.current().expect("a generation").id, id);
}

#[test]
fn a_generation_that_never_covered_the_screen_is_not_kept_to_show_moved() {
    let (canvas, cam) = (canvas(), camera());
    let mut store = TileStore::default();
    store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
    let first = store.current().expect("a generation").id;
    let c = Coord { x: 0, y: 0 };
    store.install(first, c, entry((1, 0)));
    let mut zoomed = cam;
    zoomed.zoom = 3.0;
    // One tile made of the sixteen on screen: showing it would leave holes.
    store.sync(&key((1, 0), canvas, &zoomed), &zoomed, canvas, 1.0);
    assert!(store.previous().is_none());
}

#[test]
fn an_edit_keeps_the_tiles_and_asks_for_them_again() {
    let (canvas, cam) = (canvas(), camera());
    let mut store = TileStore::default();
    store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
    let id = store.current().expect("a generation").id;
    let c = Coord { x: 0, y: 0 };
    store.install(id, c, entry((1, 0)));
    assert!(!store.needs(c, (1, 0)));
    // The next revision of the drawing: the same generation.
    store.sync(&key((1, 1), canvas, &cam), &cam, canvas, 1.0);
    assert_eq!(store.current().expect("a generation").id, id);
    assert!(store.needs(c, (1, 1)), "made again");
    assert!(store.current().expect("a generation").entry(c).is_some());
}

#[test]
fn the_tiles_wanted_cover_the_canvas_nearest_the_middle_first() {
    let (canvas, cam) = (canvas(), camera());
    let mut store = TileStore::default();
    store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
    let wanted = store.wanted(&cam, canvas, canvas);
    // 800 x 600 at 256 px: the grid is laid with the canvas's middle at a
    // tile corner, so it takes 4 x 4 tiles to cover it.
    assert_eq!(wanted.visible.len(), 16);
    assert_eq!(wanted.around.len(), 36 - 16);
    let g = store.current().expect("a generation");
    let shown: f32 = wanted.visible.iter().map(|c| g.rect_of(*c).area()).sum();
    assert!(shown >= canvas.area());
    // The first is one of the four round the middle.
    let first = wanted.visible[0];
    assert!(first.x.abs() <= 1 && first.y.abs() <= 1, "{first:?}");
}

#[test]
fn tiles_far_from_the_screen_are_let_go_and_the_old_generation_with_them() {
    let (canvas, cam) = (canvas(), camera());
    let mut store = TileStore::default();
    store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
    let old = store.current().expect("a generation").id;
    store.install(old, Coord { x: 0, y: 0 }, entry((1, 0)));
    let mut zoomed = cam;
    zoomed.zoom = 4.0;
    store.sync(&key((1, 0), canvas, &zoomed), &zoomed, canvas, 1.0);
    let id = store.current().expect("a generation").id;
    let wanted = store.wanted(&zoomed, canvas, canvas);
    for c in &wanted.visible {
        store.install(id, *c, entry((1, 0)));
    }
    store.install(id, Coord { x: 90, y: 90 }, entry((1, 0)));
    let keep: Vec<Coord> = wanted
        .visible
        .iter()
        .chain(&wanted.around)
        .copied()
        .collect();
    store.trim(&keep, &wanted.visible, (1, 0), usize::MAX);
    assert_eq!(store.tile_count(), wanted.visible.len());
    assert!(store.previous().is_none(), "every visible tile is made");
}

#[test]
fn a_tile_made_for_another_generation_is_let_go() {
    let (canvas, cam) = (canvas(), camera());
    let mut store = TileStore::default();
    store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
    let old = store.current().expect("a generation").id;
    let mut zoomed = cam;
    zoomed.zoom = 4.0;
    store.sync(&key((1, 0), canvas, &zoomed), &zoomed, canvas, 1.0);
    assert!(!store.install(old, Coord { x: 0, y: 0 }, entry((1, 0))));
}

#[test]
fn a_canvas_whose_middle_is_between_pixels_keeps_its_generation_and_tiles_on_whole_pixels() {
    let cam = camera();
    let canvas = Rect::from_min_size(Pos2::new(40.5, 30.25), Vec2::new(801.0, 601.0));
    let mut store = TileStore::default();
    store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
    let id = store.current().expect("a generation").id;
    // Frame after frame, with nothing changed, it is the same generation.
    for _ in 0..3 {
        store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
        assert_eq!(store.current().expect("a generation").id, id);
    }
    let g = store.current().expect("a generation");
    let at = g.rect_of(Coord { x: 1, y: -1 }).min;
    assert_eq!((at.x.fract(), at.y.fract()), (0.0, 0.0), "{at:?}");
}

#[test]
fn a_part_of_the_canvas_wants_fewer_tiles_and_none_wants_none() {
    let (canvas, cam) = (canvas(), camera());
    let mut store = TileStore::default();
    store.sync(&key((1, 0), canvas, &cam), &cam, canvas, 1.0);
    let whole = store.wanted(&cam, canvas, canvas);
    let corner = Rect::from_min_size(canvas.min, Vec2::splat(100.0));
    let part = store.wanted(&cam, canvas, corner);
    assert!(!part.visible.is_empty() && part.visible.len() < whole.visible.len());
    assert!(part.visible.iter().all(|c| whole.visible.contains(c)));
    let nothing = store.wanted(&cam, canvas, Rect::NOTHING);
    assert!(nothing.visible.is_empty() && nothing.around.is_empty());
}

#[test]
fn a_zoom_to_the_camera_made_ahead_takes_its_tiles_with_it() {
    let (canvas, cam) = (canvas(), camera());
    let mut store = TileStore::default();
    let k = key((1, 0), canvas, &cam);
    store.sync(&k, &cam, canvas, 1.0);
    let mut next = cam;
    next.zoom_at(Pos2::new(300.0, 200.0), canvas, 1.1);
    store.plan_ahead(&[next], &k, canvas, 1.0);
    let id = store.ahead()[0].id;
    let wanted = store.ahead()[0].wanted(&next, canvas, canvas);
    for c in &wanted.visible {
        assert!(
            store.install(id, *c, entry((1, 0))),
            "kept for the ahead one"
        );
    }
    assert_eq!(store.tile_count(), 0, "not the current generation's");
    // The same prediction again keeps what was made.
    store.plan_ahead(&[next], &k, canvas, 1.0);
    assert_eq!(store.ahead()[0].id, id);
    store.sync(&k, &next, canvas, 1.0);
    assert_eq!(store.current().expect("a generation").id, id);
    assert_eq!(
        store.tile_count(),
        wanted.visible.len(),
        "its tiles are there"
    );
    assert!(store.ahead().is_empty());
    assert!(store.previous().is_none(), "nothing to fade from");
    // Another camera is not a prediction: a new generation, none made.
    let mut other = next;
    other.zoom_at(Pos2::new(10.0, 10.0), canvas, 1.3);
    store.sync(&k, &other, canvas, 1.0);
    assert_eq!(store.tile_count(), 0);
}
