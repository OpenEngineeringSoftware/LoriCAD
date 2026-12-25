use loricad_core::{Entity, ImageClipBoundary, ImageEntity, Point};

use super::super::read;
use crate::Loaded;

type Pairs<'a> = Vec<(i32, &'a str)>;

fn file(blocks: &[(i32, &str)], entities: &[(i32, &str)], objects: &[(i32, &str)]) -> Loaded {
    let mut text = String::new();
    for (name, body) in [
        ("BLOCKS", blocks),
        ("ENTITIES", entities),
        ("OBJECTS", objects),
    ] {
        for (code, value) in [(0, "SECTION"), (2, name)]
            .iter()
            .chain(body)
            .chain(&[(0, "ENDSEC")])
        {
            text.push_str(&format!("{code:>3}\r\n{value}\r\n"));
        }
    }
    text.push_str("  0\r\nEOF\r\n");
    read(text.as_bytes()).unwrap()
}

/// The objects of a drawing with one picture of 200 by 100 pixels.
fn objects() -> Pairs<'static> {
    vec![
        (0, "DICTIONARY"),
        (5, "C"),
        (3, "ACAD_IMAGE_DICT"),
        (350, "8A"),
        (0, "DICTIONARY"),
        (5, "8A"),
        (3, "Fa\\U+00E7ade"),
        (350, "8B"),
        (0, "IMAGEDEF"),
        (5, "8B"),
        (90, "0"),
        (1, ".\\photos\\facade.jpg"),
        (10, "200.0"),
        (20, "100.0"),
        (11, "0.005"),
        (21, "0.005"),
        (280, "1"),
        (281, "0"),
    ]
}

/// An image as AutoCAD writes it, with the given size and what follows.
fn entity(width: &'static str, rest: &[(i32, &'static str)]) -> Pairs<'static> {
    let mut pairs = vec![
        (0, "IMAGE"),
        (5, "8C"),
        (8, "0"),
        (100, "AcDbRasterImage"),
        (10, "1.0"),
        (20, "2.0"),
        (30, "0.0"),
        (11, "0.5"),
        (21, "0.0"),
        (31, "0.0"),
        (12, "0.0"),
        (22, "0.5"),
        (32, "0.0"),
        (13, width),
        (23, "100.0"),
        (340, "8b"),
        (70, "7"),
    ];
    pairs.extend_from_slice(rest);
    pairs
}

fn only_image(loaded: &Loaded) -> ImageEntity {
    loaded.document.validate().unwrap();
    match &loaded.document.objects()[0].entity {
        Entity::Image(image) => (**image).clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_image_and_its_named_definition_come_in() {
    let rest = [
        (280, "1"),
        (281, "50"),
        (282, "50"),
        (283, "0"),
        (71, "1"),
        (91, "2"),
        (14, "-0.5"),
        (24, "-0.5"),
        (14, "199.5"),
        (24, "99.5"),
    ];
    let loaded = file(&[], &entity("200.0", &rest), &objects());
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let def = &loaded.document.raster_defs()[0];
    assert_eq!(
        (def.name.as_str(), def.path.as_str()),
        ("Façade", ".\\photos\\facade.jpg")
    );
    let image = only_image(&loaded);
    assert_eq!(image.corners()[2], Point::new(101.0, 52.0));
    assert_eq!((image.clipping, image.clip), (false, None), "the whole");
}

#[test]
fn a_closed_polygon_boundary_is_turned_the_right_way_up() {
    let rest = [
        (280, "1"),
        (71, "2"),
        (91, "4"),
        (14, "-0.5"),
        (24, "-0.5"),
        (14, "99.5"),
        (24, "-0.5"),
        (14, "-0.5"),
        (24, "49.5"),
        (14, "-0.5"),
        (24, "-0.5"),
    ];
    let image = only_image(&file(&[], &entity("200.0", &rest), &objects()));
    assert!(image.clipping);
    let expected = vec![
        Point::new(0.0, 100.0),
        Point::new(100.0, 100.0),
        Point::new(0.0, 50.0),
    ];
    assert_eq!(
        image.clip.unwrap().boundary,
        ImageClipBoundary::Polygon(expected)
    );
}

#[test]
fn an_image_of_another_size_than_its_file_covers_the_same_place() {
    let rest = [
        (280, "1"),
        (71, "1"),
        (14, "-0.5"),
        (24, "-0.5"),
        (14, "49.5"),
        (24, "99.5"),
    ];
    let image = only_image(&file(&[], &entity("100.0", &rest), &objects()));
    assert_eq!(image.size_px, (200, 100));
    assert_eq!(image.corners()[2], Point::new(51.0, 52.0));
    // Half of the 100 pixels the entity counts is half of the 200.
    let expected = ImageClipBoundary::Rectangle {
        first: Point::new(0.0, 0.0),
        second: Point::new(100.0, 100.0),
    };
    assert_eq!(image.clip.unwrap().boundary, expected);
}

#[test]
fn an_image_without_its_definition_is_damaged() {
    let loaded = file(&[], &entity("200.0", &[]), &[]);
    assert!(loaded.document.objects().is_empty());
    assert_eq!(loaded.warnings, ["Skipped 1 damaged objects."]);
}

#[test]
fn an_image_in_a_block_is_read_into_it() {
    let mut blocks = vec![(0, "BLOCK"), (8, "0"), (2, "Title"), (10, "0"), (20, "0")];
    blocks.extend(entity("200.0", &[]));
    blocks.extend([
        (0, "LINE"),
        (8, "0"),
        (10, "0"),
        (20, "0"),
        (11, "1"),
        (21, "0"),
    ]);
    blocks.push((0, "ENDBLK"));
    let loaded = file(&blocks, &[], &objects());
    loaded.document.validate().unwrap();
    assert_eq!(loaded.document.blocks()[0].entities.len(), 2);
    assert_eq!(loaded.document.images().count(), 1);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
}
