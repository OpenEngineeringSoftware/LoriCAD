//! Raster images: the `IMAGE` entity and the objects behind it, as AutoCAD
//! writes them. The root dictionary's `ACAD_IMAGE_DICT` names each `IMAGEDEF`
//! (the file, its size and whether it is loaded), an `IMAGEDEF_REACTOR` ties
//! each image to its definition, and `ACAD_IMAGE_VARS` is the drawing's
//! `RASTERVARIABLES`. The picture's file is named by its path, never copied.

use std::collections::{HashMap, HashSet};

use loricad_core::{
    BlockEntity, BlockId, BlockObjectId, Document, Entity, EntityId, ImageClipBoundary,
    ImageEntity, ImageQuality, Point, RasterImageDef, RasterImageDefId,
};

use super::version::Version;
use super::{hex, Handles, Ids};
use crate::dxf::write::{dxf_name, finite, Out};
use crate::FileError;

/// The handles of the drawing's images and of their objects.
#[derive(Default)]
pub(super) struct ImageHandles {
    /// The `ACAD_IMAGE_DICT` dictionary and the `RASTERVARIABLES`, when the
    /// drawing has a definition.
    dictionary: Option<(u32, u32)>,
    /// One per definition, in table order.
    defs: Vec<u32>,
    /// Every image, those of block definitions after the drawing's own.
    images: Vec<Written>,
    places: HashMap<EntityId, usize>,
    /// The id an image of a block is written under.
    in_blocks: HashMap<(BlockId, BlockObjectId), EntityId>,
}

/// One image of the file.
struct Written {
    handle: u32,
    reactor: u32,
    def: RasterImageDefId,
    size_px: (u32, u32),
}

impl ImageHandles {
    pub fn new(document: &Document, h: &mut Handles) -> Self {
        if document.raster_defs().is_empty() {
            return Self::default();
        }
        let mut made = Self {
            dictionary: Some((h.next(), h.next())),
            defs: document.raster_defs().iter().map(|_| h.next()).collect(),
            ..Self::default()
        };
        for object in document.objects() {
            if let Entity::Image(image) = &object.entity {
                made.add(object.id, image, h);
            }
        }
        // An object of a block has no id in the drawing: its images take
        // theirs from the far end, below the one no object is written under.
        let mut free = u64::MAX;
        for def in document.blocks() {
            if document.is_xref_block(def.id) {
                continue;
            }
            for child in &def.entities {
                if let Entity::Image(image) = &child.entity {
                    free -= 1;
                    made.in_blocks.insert((def.id, child.id), EntityId(free));
                    made.add(EntityId(free), image, h);
                }
            }
        }
        made
    }

    fn add(&mut self, id: EntityId, image: &ImageEntity, h: &mut Handles) {
        self.places.insert(id, self.images.len());
        self.images.push(Written {
            handle: h.next(),
            reactor: h.next(),
            def: image.def,
            size_px: image.size_px,
        });
    }

    /// The id object `child` of block `block` is written under, when it is an
    /// image.
    pub fn in_block(&self, block: BlockId, child: &BlockEntity) -> Option<EntityId> {
        self.in_blocks.get(&(block, child.id)).copied()
    }

    /// The handle of the image `id`.
    pub fn entity(&self, id: EntityId) -> Option<u32> {
        self.places.get(&id).map(|at| self.images[*at].handle)
    }

    /// Definitions and images, for the CLASSES section.
    pub fn counts(&self) -> (usize, usize) {
        (self.defs.len(), self.images.len())
    }

    /// The root dictionary's entries.
    pub fn entries(&self) -> Vec<(String, u32)> {
        self.dictionary.map_or_else(Vec::new, |(names, variables)| {
            vec![
                ("ACAD_IMAGE_DICT".to_owned(), names),
                ("ACAD_IMAGE_VARS".to_owned(), variables),
            ]
        })
    }
}

/// A pixel position as DXF has it: from the top left corner, down, and
/// measured from the middle of the first pixel.
fn file_point(p: Point, height: f64) -> Point {
    Point::new(p.x - 0.5, height - 0.5 - p.y)
}

/// The bit of group 70 that shows an image not square with the screen, always
/// written: this app shows a picture at any angle, and without the bit AutoCAD
/// leaves a turned one as an empty frame.
const SHOW_WHEN_TURNED: i32 = 2;

/// What follows an `IMAGE`'s head.
pub(super) fn entity(
    out: &mut Out,
    ids: &Ids,
    document: &Document,
    (id, image): (EntityId, &ImageEntity),
) -> Result<(), FileError> {
    let def = document
        .raster_defs()
        .iter()
        .position(|d| d.id == image.def)
        .and_then(|at| ids.images.defs.get(at));
    let place = ids.images.places.get(&id);
    let (Some(def), Some(place)) = (def, place) else {
        return Err(FileError::Invalid(
            "an image names a picture the drawing does not have".into(),
        ));
    };
    if let Err(why) = image.validate() {
        return Err(FileError::Invalid(format!("an image is not valid: {why}")));
    }
    let (width, height) = (f64::from(image.size_px.0), f64::from(image.size_px.1));
    out.pair(100, "AcDbRasterImage");
    out.pair(90, 0);
    for (code, p) in [(10, image.insertion), (11, image.u), (12, image.v)] {
        out.point3(code, finite(p.x)?, finite(p.y)?, 0.0);
    }
    out.pair(13, width);
    out.pair(23, height);
    out.pair(340, hex(*def));
    // An image without a boundary has the clip switch on all the same.
    let switch = image.clipping || image.clip.is_none();
    out.pair(
        70,
        i32::from(image.show)
            | SHOW_WHEN_TURNED
            | (i32::from(switch) << 2)
            | (i32::from(image.transparency) << 3),
    );
    out.pair(280, i32::from(image.clipping));
    out.pair(281, image.brightness);
    out.pair(282, image.contrast);
    out.pair(283, image.fade);
    out.pair(360, hex(ids.images.images[*place].reactor));
    let whole = ImageClipBoundary::Rectangle {
        first: Point::new(0.0, 0.0),
        second: Point::new(width, height),
    };
    let points = match image.clip.as_ref().map_or(&whole, |clip| &clip.boundary) {
        ImageClipBoundary::Rectangle { first, second } => {
            out.pair(71, 1);
            let (a, b) = (file_point(*first, height), file_point(*second, height));
            vec![
                Point::new(a.x.min(b.x), a.y.min(b.y)),
                Point::new(a.x.max(b.x), a.y.max(b.y)),
            ]
        }
        ImageClipBoundary::Polygon(points) => {
            out.pair(71, 2);
            // Closed by its first vertex again.
            let around = points.iter().chain(points.first());
            around.map(|p| file_point(*p, height)).collect()
        }
    };
    out.pair(91, points.len());
    for p in points {
        out.pair(14, finite(p.x)?);
        out.pair(24, finite(p.y)?);
    }
    if ids.version >= Version::R2010 {
        out.pair(290, i32::from(inverted(image)));
    }
    Ok(())
}

/// Whether the boundary hides what is inside it, which only a file of
/// AutoCAD 2010 says.
fn inverted(image: &ImageEntity) -> bool {
    image.clip.as_ref().is_some_and(|clip| clip.inside)
}

/// Whether an image of the drawing has an inverted boundary.
pub(super) fn any_inverted(document: &Document) -> bool {
    document.images().any(inverted)
}

/// The dictionary, the definitions, the reactors and the raster variables.
pub(super) fn objects(
    out: &mut Out,
    ids: &Ids,
    document: &Document,
    root: u32,
) -> Result<(), FileError> {
    let handles = &ids.images;
    let Some((dictionary, variables)) = handles.dictionary else {
        return Ok(());
    };
    out.pair(0, "DICTIONARY");
    out.pair(5, hex(dictionary));
    out.pair(330, hex(root));
    out.pair(100, "AcDbDictionary");
    out.pair(281, 1);
    for (name, handle) in names(document).iter().zip(&handles.defs) {
        out.pair(3, name);
        out.pair(350, hex(*handle));
    }
    for (def, handle) in document.raster_defs().iter().zip(&handles.defs) {
        let shown: Vec<&Written> = (handles.images.iter())
            .filter(|image| image.def == def.id)
            .collect();
        definition(out, def, *handle, dictionary, &shown)?;
    }
    for image in &handles.images {
        out.pair(0, "IMAGEDEF_REACTOR");
        out.pair(5, hex(image.reactor));
        out.pair(330, hex(image.handle));
        out.pair(100, "AcDbRasterImageDefReactor");
        out.pair(90, 2);
        out.pair(330, hex(image.handle));
    }
    let settings = document.raster_settings();
    out.pair(0, "RASTERVARIABLES");
    out.pair(5, hex(variables));
    out.pair(102, "{ACAD_REACTORS");
    out.pair(330, hex(root));
    out.pair(102, "}");
    out.pair(330, hex(root));
    out.pair(100, "AcDbRasterVariables");
    out.pair(90, 0);
    out.pair(70, settings.frame.code());
    out.pair(71, i32::from(settings.quality == ImageQuality::High));
    out.pair(72, settings.user_units.code());
    Ok(())
}

/// One `IMAGEDEF`, with the images that show it and their reactors.
fn definition(
    out: &mut Out,
    def: &RasterImageDef,
    handle: u32,
    dictionary: u32,
    shown: &[&Written],
) -> Result<(), FileError> {
    out.pair(0, "IMAGEDEF");
    out.pair(5, hex(handle));
    out.pair(102, "{ACAD_REACTORS");
    out.pair(330, hex(dictionary));
    for image in shown {
        out.pair(330, hex(image.reactor));
    }
    out.pair(102, "}");
    out.pair(330, hex(dictionary));
    out.pair(100, "AcDbRasterImageDef");
    out.pair(90, 0);
    out.pair(1, &def.path);
    // A definition that does not know its size has the one its image has.
    let size = match (def.size_px, shown.first()) {
        ((0, 0), Some(image)) => image.size_px,
        (size, _) => size,
    };
    out.pair(10, f64::from(size.0));
    out.pair(20, f64::from(size.1));
    out.pair(11, finite(def.pixel_size.0)?);
    out.pair(21, finite(def.pixel_size.1)?);
    out.pair(280, i32::from(def.loaded));
    out.pair(281, def.resolution_units.code());
    Ok(())
}

/// The definitions' names as dictionary keys, each once.
fn names(document: &Document) -> Vec<String> {
    let mut taken = HashSet::new();
    let defs = document.raster_defs().iter();
    defs.map(|def| {
        let base = dxf_name(&def.name);
        let mut name = base.clone();
        let mut n = 1;
        while !taken.insert(name.to_lowercase()) {
            name = format!("{base} {n}");
            n += 1;
        }
        name
    })
    .collect()
}

#[cfg(test)]
#[path = "image_tests.rs"]
mod tests;
