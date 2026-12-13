//! Tiles are the picture: the pixels of every tile are the pixels of the same
//! rectangle of the picture made as one tile over the whole canvas.

use egui::{Context, Painter, Pos2, RawInput, Rect, Vec2};
use loricad_core::{Document, Entity, Point};

use super::layer_paint::Frame;
use super::tile_paint::corner_of;
use super::*;
use crate::layer_cache::Tess;

const CANVAS: Vec2 = Vec2::new(300.0, 200.0);

fn style() -> CanvasStyle {
    CanvasStyle {
        background: egui::Color32::BLACK,
        surround: egui::Color32::BLACK,
        crosshair: egui::Color32::WHITE,
        grid_minor: egui::Color32::TRANSPARENT,
        grid_major: egui::Color32::TRANSPARENT,
        axis_x: egui::Color32::GRAY,
        axis_y: egui::Color32::GRAY,
        entity: egui::Color32::WHITE,
        hover: egui::Color32::BLUE,
        selected: egui::Color32::LIGHT_BLUE,
        selected_glow: egui::Color32::BLUE,
        snap: egui::Color32::YELLOW,
        window: egui::Color32::LIGHT_BLUE,
        crossing: egui::Color32::LIGHT_GREEN,
    }
}

/// Lines, circles, an arc-like polyline, closed shapes and a scatter of tiny
/// polylines, across the canvas and past its edges, so that many objects
/// cross the tiles' borders.
fn drawing() -> Document {
    let mut entities = Vec::new();
    for i in 0..60 {
        let t = f64::from(i);
        entities.push(Entity::Line {
            start: Point::new(-150.0 + t * 5.0, -100.0),
            end: Point::new(150.0 - t * 5.0, 100.0),
        });
        entities.push(Entity::Circle {
            center: Point::new(-120.0 + t * 4.0, (t * 7.0) % 120.0 - 60.0),
            radius: 4.0 + t * 0.7,
        });
    }
    entities.push(Entity::Rectangle {
        min: Point::new(-300.0, -50.0),
        max: Point::new(300.0, 50.0),
    });
    entities.push(Entity::Polyline {
        points: vec![
            Point::new(-90.0, -60.0),
            Point::new(-20.0, 40.0),
            Point::new(60.0, -30.0),
            Point::new(120.0, 70.0),
        ],
        closed: false,
        bulges: vec![0.0, 0.8, -0.4, 0.0],
        widths: Vec::new(),
    });
    for i in 0..200 {
        let (x, y) = (
            f64::from(i % 20) * 13.0 - 130.0,
            f64::from(i / 20) * 17.0 - 80.0,
        );
        entities.push(Entity::Polyline {
            points: (0..4)
                .map(|k| Point::new(x + f64::from(k) * 0.07, y + f64::from(k % 2) * 0.2))
                .collect(),
            closed: false,
            bulges: Vec::new(),
            widths: Vec::new(),
        });
    }
    Document::from_entities(entities)
}

struct Setup {
    view: View,
    scratch: Context,
    style: CanvasStyle,
    document: Document,
    canvas: Rect,
    tess: Tess,
}

fn setup(zoom: f64, twist: f64) -> Setup {
    let scratch = Context::default();
    scratch
        .run_pass(RawInput::default(), |_| {})
        .drop_without_applying_deltas();
    let mut view = View::default();
    view.camera.zoom = zoom;
    view.camera.twist = twist;
    let tess = Tess::of(&scratch);
    Setup {
        view,
        scratch,
        style: style(),
        document: drawing(),
        canvas: Rect::from_min_size(Pos2::ZERO, CANVAS),
        tess,
    }
}

/// Runs `check` with a frame over the whole canvas.
fn with_frame<R>(s: &Setup, check: impl FnOnce(&Frame<'_>) -> R) -> R {
    let painter = Painter::new(
        s.scratch.clone(),
        egui::LayerId::background(),
        s.canvas.expand(100.0),
    );
    let frame = Frame {
        painter: &painter,
        rect: s.canvas,
        style: &s.style,
        document: &s.document,
        space: None,
        frozen: &[],
        tess: &s.tess,
    };
    check(&frame)
}

/// Every tile of `side` points equals the same pixels of the whole picture.
fn tiles_equal_the_whole(s: &Setup, side: f32) {
    with_frame(s, |frame| {
        // The whole picture is one tile as big as the canvas.
        let whole = s.view.make_tile(frame, s.canvas, 1.0).rastered.image;
        let origin = corner_of(s.canvas, 1.0);
        let mut ink = 0;
        let mut y = s.canvas.min.y;
        while y < s.canvas.max.y {
            let mut x = s.canvas.min.x;
            while x < s.canvas.max.x {
                let tile = Rect::from_min_max(
                    Pos2::new(x, y),
                    Pos2::new(
                        (x + side).min(s.canvas.max.x),
                        (y + side).min(s.canvas.max.y),
                    ),
                );
                let made = s.view.make_tile(frame, tile, 1.0).rastered.image;
                let at = corner_of(tile, 1.0);
                let (ox, oy) = ((at.x - origin.x) as usize, (at.y - origin.y) as usize);
                for j in 0..made.size[1] {
                    for i in 0..made.size[0] {
                        let pixel = made.at(i, j);
                        assert_eq!(
                            pixel,
                            whole.at(ox + i, oy + j),
                            "tile at ({x}, {y}), pixel ({i}, {j})"
                        );
                        ink += usize::from(pixel[3] > 0);
                    }
                }
                x += side;
            }
            y += side;
        }
        assert!(ink > 500, "the picture is not blank: {ink} pixels");
    });
}

#[test]
fn tiles_are_the_pixels_of_the_whole_picture() {
    tiles_equal_the_whole(&setup(1.0, 0.0), 64.0);
}

#[test]
fn tiles_are_the_picture_zoomed_in_and_zoomed_out() {
    tiles_equal_the_whole(&setup(4.0, 0.0), 64.0);
    tiles_equal_the_whole(&setup(0.3, 0.0), 64.0);
}

#[test]
fn tiles_are_the_picture_when_the_view_is_turned() {
    tiles_equal_the_whole(&setup(1.5, 0.6), 64.0);
}

#[test]
fn tiles_of_other_sizes_are_the_same_picture() {
    tiles_equal_the_whole(&setup(1.0, 0.0), 37.0);
    tiles_equal_the_whole(&setup(1.0, 0.0), 128.0);
}

#[test]
fn a_tile_of_empty_space_is_blank_and_costs_no_triangles() {
    let s = setup(1.0, 0.0);
    with_frame(&s, |frame| {
        let away = Rect::from_min_size(Pos2::new(5000.0, 5000.0), Vec2::splat(64.0));
        let tile = s.view.make_tile(frame, away, 1.0);
        assert!(tile.rastered.image.pixels.iter().all(|&b| b == 0));
        assert!(tile.rastered.leftover.is_empty());
    });
}

#[test]
fn a_view_on_another_thread_makes_the_same_tile() {
    let tile = Rect::from_min_max(Pos2::new(64.0, 64.0), Pos2::new(128.0, 128.0));
    let make = move || {
        let s = setup(2.0, 0.3);
        with_frame(&s, |frame| {
            s.view.make_tile(frame, tile, 1.0).rastered.image
        })
    };
    let here = make();
    let there = std::thread::spawn(make)
        .join()
        .expect("the thread finishes");
    assert!(here.pixels.iter().any(|&b| b != 0), "the tile has ink");
    assert_eq!(here, there);
}

/// A reference to a block of three crossing lines, centred on `at`.
fn cross(at: Point) -> Entity {
    use loricad_core::{
        Attributes, BlockDef, BlockEntity, BlockId, BlockObjectId, Insert, LayerId,
    };
    let line = |i: u64, a: (f64, f64), b: (f64, f64)| BlockEntity {
        id: BlockObjectId(i),
        entity: Entity::Line {
            start: Point::new(a.0, a.1),
            end: Point::new(b.0, b.1),
        },
        attrs: Attributes::on_layer(LayerId::DEFAULT),
    };
    let block = BlockDef {
        unit: Default::default(),
        id: loricad_core::BlockId(7),
        name: "Cross".into(),
        base: Point::new(0.0, 0.0),
        description: String::new(),
        entities: vec![
            line(0, (-20.0, 0.0), (20.0, 0.0)),
            line(1, (0.0, -20.0), (0.0, 20.0)),
            line(2, (-15.0, -15.0), (15.0, 15.0)),
        ],
        dynamic: None,
    };
    let _ = BlockId(0);
    Entity::Insert(Box::new(Insert::new(std::sync::Arc::new(block), at)))
}

#[test]
fn a_block_reference_far_outside_the_canvas_is_drawn_in_its_tile() {
    // The tiles of a generation lie anywhere on the grid, however far the view
    // has been panned from the canvas it began on: what is culled is what is
    // outside the tile, not outside that canvas.
    let mut s = setup(1.0, 0.0);
    let at = Point::new(2000.0, 1500.0);
    s.document.add(cross(at));
    let on_screen = s.view.camera.world_to_screen(at, s.canvas);
    assert!(!s.canvas.contains(on_screen), "it is off the canvas");
    let tile = Rect::from_center_size(on_screen, Vec2::splat(64.0));
    let image = with_frame(&s, |frame| {
        s.view.make_tile(frame, tile, 1.0).rastered.image
    });
    assert!(image.pixels.iter().any(|&b| b != 0), "the block has ink");
}

#[test]
fn text_far_outside_the_canvas_is_drawn_in_its_tile() {
    // Large text builds only the lines that reach the screen; a tile uncovered
    // by a pan must not be judged against the canvas the generation began on.
    let mut s = setup(2.0, 0.0);
    let at = Point::new(2000.0, 1500.0);
    s.document
        .add(Entity::MText(Box::new(loricad_core::MText::new(
            at,
            20.0,
            String::from("Note"),
            loricad_core::TextStyleId::STANDARD,
        ))));
    let on_screen = s.view.camera.world_to_screen(at, s.canvas);
    assert!(!s.canvas.contains(on_screen), "it is off the canvas");
    let tile = Rect::from_min_size(on_screen + Vec2::new(0.0, -64.0), Vec2::splat(256.0));
    let image = with_frame(&s, |frame| {
        s.view.make_tile(frame, tile, 1.0).rastered.image
    });
    assert!(image.pixels.iter().any(|&b| b != 0), "the text has ink");
}
