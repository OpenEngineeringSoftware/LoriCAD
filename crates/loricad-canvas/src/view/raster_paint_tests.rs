//! Which pictures reach the screen, and where, loose or in a block.

use std::sync::Arc;

use egui::{Context, LayerId as EguiLayer, Pos2, RawInput, Rect, Shape, TextureId, Vec2};
use loricad_core::{
    Attributes, BlockDef, BlockEntity, BlockId, BlockObjectId, Insert, RasterImageDef,
    RasterResolutionUnits,
};

use super::*;

const LOGO: RasterImageDefId = RasterImageDefId(1);
const TEXTURE: TextureId = TextureId::User(7);

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A drawing whose block "Title" holds a 10 x 20 picture at its origin.
fn drawing() -> Document {
    let mut doc = Document::default();
    doc.push_raster_def(RasterImageDef {
        id: LOGO,
        name: "logo".to_owned(),
        path: "logo.png".to_owned(),
        size_px: (10, 20),
        pixel_size: (1.0, 1.0),
        loaded: true,
        resolution_units: RasterResolutionUnits::None,
    });
    let image = ImageEntity::new(LOGO, p(0.0, 0.0), p(1.0, 0.0), p(0.0, 1.0), (10, 20)).unwrap();
    doc.push_block(Arc::new(BlockDef {
        unit: Default::default(),
        id: BlockId(1),
        name: "Title".to_owned(),
        base: p(0.0, 0.0),
        description: String::new(),
        entities: vec![BlockEntity::new(
            BlockObjectId(0),
            Entity::Image(Box::new(image)),
            Attributes::on_layer(LayerId::DEFAULT),
        )],
        dynamic: None,
    }));
    doc
}

fn place(doc: &mut Document, at: Point, scale_x: f64) {
    let mut insert = Insert::new(doc.blocks()[0].clone(), at);
    insert.scale_x = scale_x;
    doc.add(Entity::Insert(Box::new(insert)));
}

/// The boxes, in drawing units, of the pictures painted.
fn painted(doc: &Document, frozen: &[LayerId]) -> Vec<[f64; 4]> {
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 400.0));
    let mut view = View::default();
    view.camera.center = p(0.0, 0.0);
    view.camera.zoom = 1.0;
    let slot = ImageSlot::Ready(TEXTURE);
    view.set_images(Arc::new(HashMap::from([(ImageKey::plain(LOGO), slot)])));
    let ctx = Context::default();
    let input = RawInput {
        screen_rect: Some(rect),
        ..RawInput::default()
    };
    let mut out = ctx.run_pass(input, |ctx| {
        let painter = ctx.layer_painter(EguiLayer::background());
        view.paint_pictures(&painter, rect, (doc, None, frozen), (&[], false));
    });
    out.textures_delta.clear();
    let meshes = out.shapes.iter().filter_map(|s| match &s.shape {
        Shape::Mesh(mesh) if mesh.texture_id == TEXTURE => Some(mesh.calc_bounds()),
        _ => None,
    });
    let unit = |at: Pos2| view.camera.screen_to_world(at, rect);
    meshes
        .map(|b| (unit(b.left_bottom()), unit(b.right_top())))
        .map(|(a, b)| [a.x, a.y, b.x, b.y].map(f64::round))
        .collect()
}

#[test]
fn each_reference_shows_its_picture_where_it_places_it() {
    let mut doc = drawing();
    place(&mut doc, p(20.0, 30.0), 1.0);
    place(&mut doc, p(-50.0, 0.0), 3.0);
    place(&mut doc, p(5000.0, 0.0), 1.0);
    assert_eq!(
        painted(&doc, &[]),
        [[20.0, 30.0, 30.0, 50.0], [-50.0, 0.0, -20.0, 20.0]],
        "the third is off the screen"
    );
}

#[test]
fn a_layer_frozen_in_the_viewport_hides_the_pictures_on_it() {
    let mut doc = drawing();
    place(&mut doc, p(0.0, 0.0), 1.0);
    assert!(painted(&doc, &[LayerId::DEFAULT]).is_empty());
}
