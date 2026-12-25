use loricad_core::{
    Document, Entity, ImageClip, ImageClipBoundary, ImageEntity, ImageFrameMode, ImageQuality,
    Point, RasterImageDef, RasterImageDefId, RasterResolutionUnits, RasterSettings, RasterUnits,
};

use crate::{DxfFormat, FileFormat};

fn definition(doc: &mut Document, name: &str, path: &str) -> RasterImageDefId {
    let id = doc.allocate_raster_def_id();
    doc.push_raster_def(RasterImageDef {
        id,
        name: name.to_owned(),
        path: path.to_owned(),
        size_px: (100, 60),
        pixel_size: (0.25, 0.25),
        loaded: true,
        resolution_units: RasterResolutionUnits::Centimeter,
    });
    id
}

fn image(def: RasterImageDefId) -> ImageEntity {
    ImageEntity::new(
        def,
        Point::new(10.0, 20.0),
        Point::new(0.25, 0.0),
        Point::new(0.0, 0.25),
        (100, 60),
    )
    .unwrap()
}

fn rectangle(inside: bool) -> Option<ImageClip> {
    Some(ImageClip {
        boundary: ImageClipBoundary::Rectangle {
            first: Point::new(5.0, 10.0),
            second: Point::new(80.0, 30.0),
        },
        inside,
    })
}

fn add(doc: &mut Document, image: ImageEntity) {
    doc.add(Entity::Image(Box::new(image)));
}

fn text_of(doc: &Document) -> String {
    String::from_utf8(DxfFormat.write(doc).unwrap().bytes).unwrap()
}

fn images(doc: &Document) -> Vec<ImageEntity> {
    let objects = doc.objects().iter();
    objects
        .filter_map(|o| match &o.entity {
            Entity::Image(image) => Some((**image).clone()),
            _ => None,
        })
        .collect()
}

/// Every object of `text` as its name and its groups.
fn records(text: &str) -> Vec<(String, Vec<(i32, String)>)> {
    let lines: Vec<&str> = text.split("\r\n").collect();
    let mut out: Vec<(String, Vec<(i32, String)>)> = Vec::new();
    for [code, value] in lines.as_chunks::<2>().0 {
        match code.trim().parse().unwrap() {
            0 => out.push(((*value).to_owned(), Vec::new())),
            code => out.last_mut().unwrap().1.push((code, (*value).to_owned())),
        }
    }
    out
}

#[test]
fn images_come_back_as_they_were() {
    let mut doc = Document::default();
    let plan = definition(&mut doc, "Plan scanné", "images\\plan scanné.png");
    let logo = definition(&mut doc, "logo", "C:\\Logos\\logo.jpg");
    add(&mut doc, image(plan));
    let mut turned = image(plan).rotated(Point::new(3.0, 4.0), 0.7);
    turned.clip = rectangle(false);
    turned.clipping = true;
    turned.transparency = true;
    (turned.brightness, turned.contrast, turned.fade) = (60, 40, 25);
    add(&mut doc, turned);
    let mut cut = image(logo).mirrored(Point::new(0.0, 0.0), Point::new(0.0, 1.0));
    cut.clip = Some(ImageClip {
        boundary: ImageClipBoundary::Polygon(vec![
            Point::new(0.0, 0.0),
            Point::new(90.0, 5.0),
            Point::new(20.0, 55.0),
        ]),
        inside: false,
    });
    add(&mut doc, cut);
    doc.set_raster_settings(RasterSettings {
        frame: ImageFrameMode::DisplayOnly,
        quality: ImageQuality::Draft,
        user_units: RasterUnits::Millimeter,
    });

    let loaded = DxfFormat.read(text_of(&doc).as_bytes()).unwrap();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let back = &loaded.document;
    back.validate().unwrap();
    assert_eq!(back.raster_defs(), doc.raster_defs());
    assert_eq!(back.raster_settings(), doc.raster_settings());
    let (before, after) = (images(&doc), images(back));
    assert_eq!(before.len(), after.len());
    for (a, b) in before.iter().zip(&after) {
        assert_eq!((a.def, a.size_px), (b.def, b.size_px));
        for (p, q) in a.corners().iter().zip(b.corners()) {
            assert!((p.x - q.x).abs() < 1e-9 && (p.y - q.y).abs() < 1e-9);
        }
        assert_eq!((a.clipping, &a.clip), (b.clipping, &b.clip));
        assert_eq!(
            (a.transparency, a.brightness, a.contrast, a.fade),
            (b.transparency, b.brightness, b.contrast, b.fade)
        );
    }
}

#[test]
fn an_inverted_clip_is_kept_in_a_2010_file_and_only_there() {
    let mut doc = Document::default();
    let def = definition(&mut doc, "a", "a.png");
    let mut clipped = image(def);
    clipped.clip = rectangle(false);
    clipped.clipping = true;
    add(&mut doc, clipped.clone());
    let image_of = |text: &str| records(text).into_iter().find(|r| r.0 == "IMAGE").unwrap();
    let text = text_of(&doc);
    assert!(text.contains("AC1015"));
    assert!(image_of(&text).1.iter().all(|(code, _)| *code != 290));

    clipped.clip = rectangle(true);
    add(&mut doc, clipped);
    let text = text_of(&doc);
    assert!(text.contains("AC1024"));
    assert!(image_of(&text).1.contains(&(290, "0".to_owned())));
    let back = DxfFormat.read(text.as_bytes()).unwrap().document;
    let inside: Vec<bool> = images(&back)
        .iter()
        .map(|i| i.clip.as_ref().unwrap().inside)
        .collect();
    assert_eq!(inside, [false, true]);
}

#[test]
fn the_boundary_counts_down_from_the_middle_of_the_top_left_pixel() {
    let mut doc = Document::default();
    let def = definition(&mut doc, "a", "a.png");
    add(&mut doc, image(def));
    let mut clipped = image(def);
    clipped.clip = rectangle(false);
    clipped.clipping = true;
    add(&mut doc, clipped);
    let corners: Vec<Vec<String>> = records(&text_of(&doc))
        .into_iter()
        .filter(|(name, _)| name == "IMAGE")
        .map(|(_, groups)| {
            let kept = groups.into_iter().filter(|(c, _)| matches!(c, 14 | 24));
            kept.map(|(_, value)| value).collect()
        })
        .collect();
    assert_eq!(corners[0], ["-0.5", "-0.5", "99.5", "59.5"], "the whole");
    assert_eq!(corners[1], ["4.5", "29.5", "79.5", "49.5"]);
}

#[test]
fn every_handle_an_image_uses_names_an_object_of_the_file() {
    let mut doc = Document::default();
    let def = definition(&mut doc, "a", "a.png");
    definition(&mut doc, "unused", "b.png");
    add(&mut doc, image(def));
    add(&mut doc, image(def));
    let records = records(&text_of(&doc));
    let handle = |groups: &[(i32, String)]| groups.iter().find(|g| g.0 == 5).map(|g| g.1.clone());
    let all: Vec<String> = records.iter().filter_map(|(_, g)| handle(g)).collect();
    let unique: std::collections::HashSet<&String> = all.iter().collect();
    assert_eq!(unique.len(), all.len(), "no handle is used twice");
    let mut kinds = std::collections::BTreeMap::new();
    for (name, groups) in &records {
        if !matches!(
            name.as_str(),
            "IMAGE" | "IMAGEDEF" | "IMAGEDEF_REACTOR" | "RASTERVARIABLES"
        ) {
            continue;
        }
        *kinds.entry(name.as_str()).or_insert(0) += 1;
        for (code, value) in groups {
            if matches!(code, 330 | 340 | 360) {
                assert!(unique.contains(value), "{name} {code} {value}");
            }
        }
    }
    let expected = [
        ("IMAGE", 2),
        ("IMAGEDEF", 2),
        ("IMAGEDEF_REACTOR", 2),
        ("RASTERVARIABLES", 1),
    ];
    assert_eq!(kinds.into_iter().collect::<Vec<_>>(), expected);
}

/// A drawing with the block "Title", a clipped logo placed twice, and the
/// same picture on its own.
fn title_block() -> Document {
    let mut doc = Document::default();
    let def = definition(&mut doc, "logo", "logo.png");
    add(&mut doc, image(def));
    let mut logo = image(def);
    logo.clip = rectangle(false);
    logo.clipping = true;
    doc.push_block(std::sync::Arc::new(loricad_core::BlockDef {
        unit: Default::default(),
        id: loricad_core::BlockId(1),
        name: "Title".to_owned(),
        base: Point::new(0.0, 0.0),
        description: String::new(),
        entities: vec![loricad_core::BlockEntity::new(
            loricad_core::BlockObjectId(0),
            Entity::Image(Box::new(logo)),
            loricad_core::Attributes::on_layer(loricad_core::LayerId::DEFAULT),
        )],
        dynamic: None,
    }));
    for x in [0.0, 50.0] {
        let block = doc.blocks()[0].clone();
        let placed = loricad_core::Insert::new(block, Point::new(x, 0.0));
        doc.add(Entity::Insert(Box::new(placed)));
    }
    doc
}

#[test]
fn an_image_in_a_block_comes_back_in_it() {
    let doc = title_block();
    let loaded = DxfFormat.read(text_of(&doc).as_bytes()).unwrap();
    let back = loaded.document;
    assert_eq!(back.validate(), Ok(()));
    assert_eq!(back.raster_defs().len(), 1);
    let kinds: Vec<_> = (back.objects().iter())
        .map(|o| (o.entity.kind(), o.layout.is_some()))
        .collect();
    use loricad_core::EntityKind::{Image, Insert, Viewport};
    // The reader gives every file a sheet with its viewport.
    let wanted = [
        (Image, false),
        (Insert, false),
        (Insert, false),
        (Viewport, true),
    ];
    assert_eq!(kinds, wanted);
    let held = |doc: &Document| match &doc.blocks()[0].entities[0].entity {
        Entity::Image(image) => (**image).clone(),
        other => panic!("not an image: {other:?}"),
    };
    let (was, now) = (held(&doc), held(&back));
    assert_eq!((now.insertion, now.u, now.v), (was.insertion, was.u, was.v));
    assert_eq!((now.clip, now.clipping), (was.clip, true));
    assert_eq!(back.raster_uses(now.def), 2);
}

#[test]
fn an_image_in_a_block_has_its_own_handles_and_belongs_to_the_block() {
    let text = text_of(&title_block());
    let records = records(&text);
    let named = |kind: &str| -> Vec<Vec<(i32, String)>> {
        let found = records.iter().filter(|(name, _)| name == kind);
        found.map(|(_, groups)| groups.clone()).collect()
    };
    let group = |groups: &[(i32, String)], code: i32| {
        let found = groups.iter().find(|(c, _)| *c == code);
        found.map(|(_, value)| value.clone()).unwrap()
    };
    let images = named("IMAGE");
    let reactors = named("IMAGEDEF_REACTOR");
    assert_eq!((images.len(), reactors.len()), (2, 2));
    for image in &images {
        let mine = group(image, 360);
        let reactor = reactors.iter().find(|r| group(r, 5) == mine).unwrap();
        assert_eq!(group(reactor, 330), group(image, 5));
    }
    assert_ne!(group(&images[0], 5), group(&images[1], 5));
    let title = named("BLOCK_RECORD")
        .into_iter()
        .find(|r| group(r, 2) == "Title")
        .unwrap();
    let owned = images.iter().filter(|i| group(i, 330) == group(&title, 5));
    assert_eq!(owned.count(), 1);
}

#[test]
fn a_grouped_image_on_a_sheet_stays_on_it_and_in_its_group() {
    let mut doc = Document::default();
    let def = definition(&mut doc, "logo", "logo.png");
    let (layout, _) = doc.new_layout("Plan", 420.0, 297.0);
    let sheet = layout.id;
    doc.set_layouts(vec![layout]);
    doc.set_active_layout(Some(sheet));
    let id = doc.add(Entity::Image(Box::new(image(def))));
    doc.set_active_layout(None);
    let mut group = loricad_core::ObjectGroup::new("Title".into(), false);
    group.entities.push(id);
    doc.set_groups(vec![group]);

    let back = DxfFormat.read(text_of(&doc).as_bytes()).unwrap().document;
    back.validate().unwrap();
    let members = &back.groups()[0].entities;
    let object = back.object(members[0]).unwrap();
    assert!(matches!(object.entity, Entity::Image(_)));
    assert_eq!(object.layout, Some(back.layouts()[0].id));
}

#[test]
fn names_dxf_cannot_tell_apart_are_numbered() {
    let mut doc = Document::default();
    definition(&mut doc, "a/b", "a.png");
    definition(&mut doc, "a?b", "b.png");
    assert_eq!(super::names(&doc), ["a_b", "a_b 1"]);
}

#[test]
fn clean_up_steps_are_said_to_be_left_out() {
    let mut doc = Document::default();
    let def = definition(&mut doc, "a", "a.png");
    let mut cleaned = image(def);
    cleaned.ops.push(loricad_core::PixelOp::Invert);
    add(&mut doc, cleaned);
    let notes = DxfFormat.write(&doc).unwrap().notes;
    assert!(notes.iter().any(|n| n.contains("IMAGECLEAN")), "{notes:?}");
}

/// Without bit 2 of group 70 AutoCAD shows a turned picture as an empty frame.
#[test]
fn every_image_is_shown_when_it_is_not_square_with_the_screen() {
    let mut doc = Document::default();
    let def = definition(&mut doc, "a", "a.png");
    for show_when_not_aligned in [false, true] {
        let mut turned = image(def).rotated(Point::new(0.0, 0.0), 0.5);
        turned.show_when_not_aligned = show_when_not_aligned;
        add(&mut doc, turned);
    }
    let flags: Vec<String> = records(&text_of(&doc))
        .into_iter()
        .filter(|(name, _)| name == "IMAGE")
        .flat_map(|(_, groups)| groups.into_iter().filter(|(code, _)| *code == 70))
        .map(|(_, value)| value.trim().to_owned())
        .collect();
    assert_eq!(flags, ["7", "7"]);
}
