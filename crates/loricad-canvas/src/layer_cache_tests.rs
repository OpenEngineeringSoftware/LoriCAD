//! The kept picture (tiles): used when it should be, made again when anything
//! it depends on changes. That a tile is the pixels of the whole picture is
//! tested in `view/tile_paint_tests.rs`.

use std::collections::BTreeSet;

use egui::epaint::Primitive;
use egui::{Color32, Context, Event, Pos2, RawInput, Rect, Vec2};
use loricad_core::{Document, Entity, EntityId, MText, Point, PointStyle, TextStyleId};

use crate::layer_cache::AUTO_MIN_OBJECTS;
use crate::{CacheConfig, CacheMode, Camera, CanvasStyle, GridSettings, SnapModes, View};

const SCREEN: Vec2 = Vec2::new(1000.0, 700.0);

fn style() -> CanvasStyle {
    CanvasStyle {
        background: Color32::from_rgb(0x25, 0x25, 0x25),
        surround: Color32::from_rgb(0x16, 0x16, 0x16),
        crosshair: Color32::from_gray(215),
        grid_minor: Color32::from_white_alpha(18),
        grid_major: Color32::from_white_alpha(36),
        axis_x: Color32::GRAY,
        axis_y: Color32::GRAY,
        entity: Color32::WHITE,
        hover: Color32::from_rgba_unmultiplied(20, 115, 230, 60),
        selected: Color32::from_rgb(120, 200, 255),
        selected_glow: Color32::from_rgba_unmultiplied(20, 115, 230, 120),
        snap: Color32::YELLOW,
        window: Color32::LIGHT_BLUE,
        crossing: Color32::LIGHT_GREEN,
    }
}

/// A grid of short lines and a few texts, all on screen at `camera()`.
fn drawing(lines: usize) -> Document {
    let mut entities: Vec<Entity> = (0..lines)
        .map(|i| {
            let (x, y) = ((i % 40) as f64 * 20.0, (i / 40) as f64 * 20.0);
            Entity::Line {
                start: Point::new(x, y),
                end: Point::new(x + 12.0, y + 7.0),
            }
        })
        .collect();
    for i in 0..4 {
        entities.push(Entity::MText(Box::new(MText::new(
            Point::new(10.0 + 90.0 * f64::from(i), 300.0),
            3.0,
            format!("note {i}"),
            TextStyleId::STANDARD,
        ))));
    }
    Document::from_entities(entities)
}

fn camera() -> Camera {
    Camera {
        center: Point::new(400.0, 300.0),
        zoom: 1.0,
        twist: 0.0,
    }
}

/// Tiles in `mode`, made without waiting for the view to stand still.
fn config(mode: CacheMode) -> CacheConfig {
    CacheConfig {
        mode,
        settle_ms: 0,
        ..CacheConfig::default()
    }
}

struct Rig {
    ctx: Context,
    view: View,
    style: CanvasStyle,
    screen: Vec2,
    pointer: f32,
}

impl Rig {
    /// A view that keeps its picture (`mode`), told the drawing is
    /// `(1, 0)`; or one that was never told, if `token` is none.
    fn new(mode: CacheMode, token: Option<(u64, u64)>) -> Self {
        let mut view = View::default();
        view.camera = camera();
        view.set_cache_config(config(mode));
        view.set_document_token(token);
        Self {
            ctx: Context::default(),
            view,
            style: style(),
            screen: SCREEN,
            pointer: 100.0,
        }
    }

    /// One frame; the pointer moves a little each time. Returns the triangles
    /// as the exact bits of corners and colours, in order.
    fn frame(&mut self, doc: &Document, selection: &BTreeSet<EntityId>) -> Vec<[u32; 3]> {
        self.pointer += 3.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.screen)),
            events: vec![Event::PointerMoved(Pos2::new(self.pointer, 200.0))],
            ..RawInput::default()
        };
        let (view, style) = (&mut self.view, &self.style);
        let mut out = self.ctx.run_ui(input, |root| {
            egui::CentralPanel::default()
                .frame(egui::Frame::new())
                .show(root, |ui| {
                    view.show(
                        ui,
                        style,
                        &GridSettings {
                            visible: true,
                            spacing: 10.0,
                        },
                        doc,
                        selection,
                        &SnapModes::default(),
                    );
                });
        });
        out.textures_delta.clear();
        let mut triangles = Vec::new();
        for m in self.ctx.tessellate(out.shapes, 1.0) {
            let Primitive::Mesh(mesh) = m.primitive else {
                continue;
            };
            for t in mesh.indices.chunks(3) {
                for &i in t {
                    let v = mesh.vertices[i as usize];
                    let colour = u32::from_le_bytes(v.color.to_array());
                    triangles.push([v.pos.x.to_bits(), v.pos.y.to_bits(), colour]);
                }
            }
        }
        triangles
    }

    fn builds(&self) -> u64 {
        self.view.cache_stats().builds
    }
}

fn none() -> BTreeSet<EntityId> {
    BTreeSet::new()
}

/// Frames until no tile is made any more; the tiles made in all.
fn settle(rig: &mut Rig, doc: &Document) -> u64 {
    settle_selecting(rig, doc, &none())
}

/// Frames until no tile is made any more, with `selection` held.
fn settle_selecting(rig: &mut Rig, doc: &Document, selection: &BTreeSet<EntityId>) -> u64 {
    let started = std::time::Instant::now();
    let (mut last, mut quiet) = (rig.builds(), 0);
    while quiet < 5 {
        rig.frame(doc, selection);
        let now = rig.builds();
        let still = now == last && !rig.view.tiles_busy();
        quiet = if still { quiet + 1 } else { 0 };
        last = now;
        assert!(
            started.elapsed() < std::time::Duration::from_secs(30),
            "it settles"
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    last
}

#[test]
fn frames_where_only_the_pointer_moves_make_no_tiles() {
    let doc = drawing(200);
    let mut rig = Rig::new(CacheMode::On, Some((1, 0)));
    let made = settle(&mut rig, &doc);
    assert!(made > 0 && rig.view.cache_stats().bytes > 0);
    for _ in 0..6 {
        rig.frame(&doc, &none());
    }
    assert_eq!(rig.builds(), made);
}

#[test]
fn a_view_that_was_not_told_the_drawing_keeps_nothing() {
    let doc = drawing(200);
    let mut rig = Rig::new(CacheMode::On, None);
    for _ in 0..3 {
        rig.frame(&doc, &none());
    }
    assert_eq!(rig.view.cache_stats().builds, 0);
}

#[test]
fn off_keeps_nothing_and_automatic_waits_for_a_big_drawing() {
    let doc = drawing(200);
    let mut off = Rig::new(CacheMode::Off, Some((1, 0)));
    let mut auto = Rig::new(CacheMode::Automatic, Some((1, 0)));
    for _ in 0..3 {
        off.frame(&doc, &none());
        auto.frame(&doc, &none());
    }
    assert_eq!(off.builds(), 0);
    assert_eq!(auto.builds(), 0, "a small drawing is painted directly");
    let big = drawing(AUTO_MIN_OBJECTS);
    settle(&mut auto, &big);
    assert!(auto.builds() > 0);
}

#[test]
#[allow(unused_assignments)]
fn anything_the_picture_depends_on_makes_the_tiles_again() {
    let doc = drawing(200);
    let mut rig = Rig::new(CacheMode::On, Some((1, 0)));
    let mut count = settle(&mut rig, &doc);
    // An edit not told to the view, a pan between pixels, a zoom: each makes
    // tiles again, then settles.
    macro_rules! changes {
        ($what:expr, $change:expr) => {{
            $change;
            let now = settle(&mut rig, &doc);
            assert!(now > count, "{} makes tiles again", $what);
            count = now;
        }};
    }
    changes!(
        "an edit (the revision)",
        rig.view.set_document_token(Some((1, 1)))
    );
    changes!("another drawing", rig.view.set_document_token(Some((2, 1))));
    changes!("panning", rig.view.camera.center = Point::new(410.5, 300.0));
    changes!("zooming", rig.view.camera.zoom = 1.25);
    changes!("a bigger window", rig.screen = Vec2::new(1100.0, 700.0));
    changes!("the line colour", rig.style.entity = Color32::YELLOW);
    changes!(
        "a text being edited",
        rig.view.set_hidden_entity(Some(EntityId(0)))
    );
}

#[test]
fn the_point_style_is_part_of_the_key() {
    let mut doc = drawing(100);
    doc.add(Entity::Point {
        at: Point::new(5.0, 5.0),
    });
    let mut rig = Rig::new(CacheMode::On, Some((1, 0)));
    let made = settle(&mut rig, &doc);
    doc.set_point_style(PointStyle {
        mode: 35,
        size: 6.0,
    });
    assert!(settle(&mut rig, &doc) > made);
}

#[test]
fn a_selected_or_hovered_entity_is_drawn_over_the_tiles_without_making_them_again() {
    let doc = drawing(200);
    let first = doc.objects()[0].id;
    let mut rig = Rig::new(CacheMode::On, Some((1, 0)));
    // Off the canvas, so that nothing is hovered.
    rig.pointer = -2000.0;
    let made = settle(&mut rig, &doc);
    let plain = rig.frame(&doc, &none());
    let selected = rig.frame(&doc, &BTreeSet::from([first]));
    assert_eq!(rig.builds(), made, "selecting makes no tile");
    assert!(selected.len() > plain.len(), "the highlight is drawn");
    let back = rig.frame(&doc, &none());
    assert_eq!(back.len(), plain.len());
    assert_eq!(rig.builds(), made);
}

#[test]
fn clearing_the_tiles_makes_them_again() {
    let doc = drawing(100);
    let mut rig = Rig::new(CacheMode::On, Some((1, 0)));
    let made = settle(&mut rig, &doc);
    rig.view.clear_layer_cache();
    assert_eq!(rig.builds(), 0);
    assert_eq!(settle(&mut rig, &doc), made);
}

mod coverage;
mod layouts;
mod tiles;
