//! Raster images inside block definitions: a title block with its logo.

use std::sync::Arc;

use super::{BlockDef, BlockEntity, BlockId, BlockObjectId, Insert};
use crate::{
    Attributes, Document, Entity, ImageEntity, LayerId, LayerLook, Point, RasterImageDef,
    RasterImageDefId, RasterResolutionUnits,
};

const LOGO: RasterImageDefId = RasterImageDefId(1);

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn definition(id: u64, name: &str) -> RasterImageDef {
    RasterImageDef {
        id: RasterImageDefId(id),
        name: name.to_owned(),
        path: format!("{name}.png"),
        size_px: (10, 20),
        pixel_size: (1.0, 1.0),
        loaded: true,
        resolution_units: RasterResolutionUnits::None,
    }
}

/// A 10 x 20 picture with its corner at (1, 2), one pixel to a unit.
fn picture(def: RasterImageDefId) -> Entity {
    let image = ImageEntity::new(def, p(1.0, 2.0), p(1.0, 0.0), p(0.0, 1.0), (10, 20));
    Entity::Image(Box::new(image.unwrap()))
}

fn block(id: u64, name: &str, entities: Vec<Entity>) -> Arc<BlockDef> {
    let entities = entities
        .into_iter()
        .enumerate()
        .map(|(i, e)| {
            let on_zero = Attributes::on_layer(LayerId::DEFAULT);
            BlockEntity::new(BlockObjectId(i as u64), e, on_zero)
        })
        .collect();
    Arc::new(BlockDef {
        unit: Default::default(),
        id: BlockId(id),
        name: name.to_owned(),
        base: p(0.0, 0.0),
        description: String::new(),
        entities,
        dynamic: None,
    })
}

fn line() -> Entity {
    Entity::Line {
        start: p(0.0, 0.0),
        end: p(50.0, 0.0),
    }
}

/// A drawing with the block "Title": the logo and a line.
fn drawing() -> Document {
    let mut doc = Document::default();
    doc.push_raster_def(definition(1, "logo"));
    doc.push_block(block(1, "Title", vec![picture(LOGO), line()]));
    doc
}

fn title(doc: &Document) -> Insert {
    Insert::new(doc.block(BlockId(1)).unwrap().clone(), p(100.0, 0.0))
}

fn image_of(entities: &[Entity]) -> ImageEntity {
    let mut found = entities.iter().filter_map(|e| match e {
        Entity::Image(i) => Some((**i).clone()),
        _ => None,
    });
    found.next().expect("a picture")
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
}

#[test]
fn a_block_takes_a_picture_its_drawing_defines() {
    let doc = drawing();
    assert_eq!(doc.validate(), Ok(()));
    let mut title = (**doc.block(BlockId(1)).unwrap()).clone();
    title.description = "again".to_owned();
    assert!(doc.redefined_blocks(title).is_ok());

    let mut lost = Document::default();
    lost.push_block(block(1, "Title", vec![picture(LOGO)]));
    assert!(lost.validate().is_err(), "it names no definition");
}

#[test]
fn a_reference_draws_the_picture_at_any_scale_turn_and_reflection() {
    let doc = drawing();
    for (x, y, rotation) in [
        (1.0, 1.0, 0.0),
        (2.0, 2.0, 0.7),
        (-1.5, 1.5, 0.3),
        (3.0, 0.5, 0.0),
        (-2.0, 1.0, 1.1),
    ] {
        let mut insert = title(&doc);
        (insert.scale_x, insert.scale_y, insert.rotation) = (x, y, rotation);
        let map = insert.transform();
        for drawn in [
            image_of(&insert.picture()),
            image_of(&Entity::Insert(Box::new(insert.clone())).explode().unwrap()),
        ] {
            for (pixel, inside) in [
                (p(0.0, 0.0), p(1.0, 2.0)),
                (p(10.0, 0.0), p(11.0, 2.0)),
                (p(10.0, 20.0), p(11.0, 22.0)),
            ] {
                let (at, wanted) = (drawn.world_from_pixel(pixel), map.apply(inside));
                assert!(near(at, wanted), "{x} {y} {rotation}: {at:?} {wanted:?}");
            }
        }
    }
}

#[test]
fn a_nested_picture_under_an_uneven_scale_is_exact() {
    let mut doc = drawing();
    let mut inner = title(&doc);
    inner.rotation = 0.5;
    let inside = inner.transform();
    doc.push_block(block(2, "Sheet", vec![Entity::Insert(Box::new(inner))]));
    let mut outer = Insert::new(doc.block(BlockId(2)).unwrap().clone(), p(5.0, 5.0));
    (outer.scale_x, outer.scale_y) = (2.0, 1.0);
    let map = inside.then(&outer.transform());
    let attrs = Attributes::on_layer(LayerId::DEFAULT);
    let exploded: Vec<Entity> = (outer
        .exploded(&attrs, &|_| LayerLook::OUTSIDE_BLOCK)
        .into_iter())
    .map(|piece| piece.entity)
    .collect();
    for drawn in [image_of(&outer.picture()), image_of(&exploded)] {
        assert!(near(
            drawn.world_from_pixel(p(10.0, 20.0)),
            map.apply(p(11.0, 22.0))
        ));
    }
    let found = doc.blocks_with_pictures();
    assert!(found.contains(&BlockId(1)) && found.contains(&BlockId(2)));
}

#[test]
fn a_picture_in_a_block_counts_once_and_names_its_block() {
    let mut doc = drawing();
    for _ in 0..3 {
        doc.add(Entity::Insert(Box::new(title(&doc))));
    }
    assert_eq!(doc.raster_uses(LOGO), 1);
    doc.add(picture(LOGO));
    assert_eq!(doc.raster_use_counts()[&LOGO], 2);
    let names: Vec<_> = (doc.blocks_showing(LOGO).iter())
        .map(|b| b.name.clone())
        .collect();
    assert_eq!(names, ["Title"]);
    assert!(doc.blocks_showing(RasterImageDefId(9)).is_empty());
}

#[test]
fn a_reference_plots_its_picture_under_the_lines() {
    let mut doc = drawing();
    doc.add(Entity::Insert(Box::new(title(&doc))));
    let region = crate::Bounds::from_points(p(100.0, 0.0), p(200.0, 50.0));
    let sheet = crate::plot_model::plot_region(&doc, region, 100.0, None).unwrap();
    assert_eq!(sheet.pictures.len(), 1);
    assert!(!sheet.pictures[0].over);
    assert!(near(sheet.pictures[0].origin, p(1.0, 2.0)));
}

#[test]
fn a_picture_attached_in_the_block_editor_comes_back_with_the_block() {
    let doc = drawing();
    let mut editor = doc.block_editor_document(BlockId(1)).unwrap();
    editor.push_raster_def(definition(2, "stamp"));
    editor.push_raster_def(definition(3, "unused"));
    editor.add(picture(RasterImageDefId(2)));
    let save = doc.block_edit_save(&editor, BlockId(1)).unwrap();
    let (defs, next) = save.rasters.expect("a definition more");
    let names: Vec<_> = defs.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["logo", "stamp"]);
    assert_eq!(next, 3);

    // Nothing new: the table is left alone.
    let editor = doc.block_editor_document(BlockId(1)).unwrap();
    let save = doc.block_edit_save(&editor, BlockId(1)).unwrap();
    assert!(save.rasters.is_none());
}

#[test]
fn an_id_the_drawing_gave_to_another_picture_meanwhile_is_not_shared() {
    let mut doc = drawing();
    let mut editor = doc.block_editor_document(BlockId(1)).unwrap();
    editor.push_raster_def(definition(2, "stamp"));
    editor.add(picture(RasterImageDefId(2)));
    doc.push_raster_def(definition(2, "plan"));
    // Saved twice, as a user does: the second time finds the first's copy.
    for _ in 0..2 {
        let save = doc.block_edit_save(&editor, BlockId(1)).unwrap();
        if let Some((defs, next)) = save.rasters {
            doc.replace_raster_defs(defs, next);
        }
        doc.set_blocks(save.blocks);
        assert_eq!(doc.validate(), Ok(()));
        let names: Vec<_> = doc.raster_defs().iter().map(|d| &d.name[..]).collect();
        assert_eq!(names, ["logo", "plan", "stamp"]);
        let shown: Vec<_> = doc.images().map(|i| i.def.0).collect();
        assert_eq!(shown, [1, 3]);
    }
}
