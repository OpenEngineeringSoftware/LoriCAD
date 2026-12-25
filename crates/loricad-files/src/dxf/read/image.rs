//! Raster images: `IMAGE` entities, the `IMAGEDEF` each one shows and the
//! drawing's `RASTERVARIABLES`. The definitions are in the OBJECTS section,
//! after the entities, so they are read first (`scan_images`).

use std::collections::HashMap;

use loricad_core::{
    Entity, ImageClip, ImageClipBoundary, ImageEntity, ImageFrameMode, ImageQuality, Point,
    RasterImageDef, RasterImageDefId, RasterResolutionUnits, RasterUnits,
};

use super::{decode, Importer, Record};

/// The definition each `IMAGEDEF` handle became.
pub(super) type Defs = HashMap<String, RasterImageDefId>;

/// The longest side a definition may declare, in pixels.
const MAX_SIDE: f64 = 1_000_000.0;
/// The longest path and the most definitions a drawing holds.
const MAX_PATH: usize = 32_768;
const MAX_DEFS: usize = 4_096;

impl Importer {
    /// Reads the image definitions, named by `ACAD_IMAGE_DICT` (or else after
    /// their file), and the raster variables.
    pub(super) fn scan_images(&mut self, records: &[Record]) {
        let names = self.clips.names_in("ACAD_IMAGE_DICT");
        for record in records {
            match record.name.as_str() {
                "IMAGEDEF" => {
                    let handle = handle(record.text(5));
                    let path = decode(record.text(1).unwrap_or(""));
                    let usable = !path.is_empty()
                        && path.len() <= MAX_PATH
                        && !path.chars().any(char::is_control);
                    if !usable || self.images.len() >= MAX_DEFS {
                        continue;
                    }
                    let wanted = names
                        .get(&handle)
                        .map_or_else(|| stem(&path).to_owned(), |name| decode(name));
                    let def = RasterImageDef {
                        id: self.document.allocate_raster_def_id(),
                        name: self.document.unique_raster_name(&wanted),
                        path,
                        size_px: pixels(record, 10, 20).unwrap_or((0, 0)),
                        pixel_size: match (record.number(11), record.number(21)) {
                            (Some(x), Some(y)) if x > 0.0 && y > 0.0 => (x, y),
                            _ => (0.0, 0.0),
                        },
                        loaded: record.int(280) != Some(0),
                        resolution_units: RasterResolutionUnits::from_code(
                            record
                                .int(281)
                                .and_then(|v| u16::try_from(v).ok())
                                .unwrap_or(0),
                        ),
                    };
                    self.images.insert(handle, def.id);
                    self.document.push_raster_def(def);
                }
                "RASTERVARIABLES" => self.raster_variables(record),
                _ => {}
            }
        }
    }

    fn raster_variables(&mut self, record: &Record) {
        let code = |group: i32| record.int(group).and_then(|v| u8::try_from(v).ok());
        let mut settings = self.document.raster_settings();
        if let Some(frame) = code(70).and_then(ImageFrameMode::from_code) {
            settings.frame = frame;
        }
        match code(71) {
            Some(0) => settings.quality = ImageQuality::Draft,
            Some(_) => settings.quality = ImageQuality::High,
            None => {}
        }
        if let Some(units) = code(72).and_then(RasterUnits::from_code) {
            settings.user_units = units;
        }
        self.document.set_raster_settings(settings);
    }

    /// An `IMAGE`, of the drawing or of the block being read.
    pub(super) fn image(&mut self, record: &Record) {
        match self.image_of(record) {
            Some(image) => {
                self.flattened += usize::from(Self::lifted(record, &[30, 31, 32]));
                self.add(record, Entity::Image(Box::new(image)));
            }
            None => self.damaged += 1,
        }
    }

    fn image_of(&self, record: &Record) -> Option<ImageEntity> {
        let def = *self.images.get(&handle(record.text(340)))?;
        let own = pixels(record, 13, 23);
        let known = self.document.raster_def(def)?.size_px;
        let size = if known == (0, 0) { own? } else { known };
        // The size the entity states, when its file has changed since: the
        // picture still covers the same part of the drawing.
        let stated = own.unwrap_or(size);
        let stretch = (
            f64::from(stated.0) / f64::from(size.0),
            f64::from(stated.1) / f64::from(size.1),
        );
        let along = |p: Point, factor: f64| Point::new(p.x * factor, p.y * factor);
        let mut image = ImageEntity::new(
            def,
            Self::point(record, 10, 20)?,
            along(Self::point(record, 11, 21)?, stretch.0),
            along(Self::point(record, 12, 22)?, stretch.1),
            size,
        )
        .ok()?;
        let flags = record.int(70).unwrap_or(1);
        image.show = flags & 1 != 0;
        image.show_when_not_aligned = flags & 2 != 0;
        image.transparency = flags & 8 != 0;
        let level = |group: i32, default: u8| {
            record
                .int(group)
                .and_then(|v| u8::try_from(v.clamp(0, 100)).ok())
                .unwrap_or(default)
        };
        image.brightness = level(281, image.brightness);
        image.contrast = level(282, image.contrast);
        image.fade = level(283, image.fade);
        image.clip = boundary(record, stated).map(|boundary| ImageClip {
            boundary: scaled(boundary, stretch),
            inside: record.int(290) == Some(1),
        });
        image.clipping =
            image.clip.is_some() && flags & 4 != 0 && record.int(280).unwrap_or(0) != 0;
        if image.validate().is_err() {
            // A boundary this app cannot hold: the whole picture is kept.
            image.clip = None;
            image.clipping = false;
        }
        Some(image)
    }
}

fn handle(text: Option<&str>) -> String {
    text.unwrap_or("").trim().to_uppercase()
}

/// The file's name without its folders and extension. The path may be a
/// Windows one on any system.
fn stem(path: &str) -> &str {
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

/// A size in whole pixels, when it is a usable one.
fn pixels(record: &Record, x: i32, y: i32) -> Option<(u32, u32)> {
    let side = |code: i32| {
        let value = record.number(code)?.round();
        (1.0..=MAX_SIDE).contains(&value).then_some(value as u32)
    };
    Some((side(x)?, side(y)?))
}

/// The clip boundary in pixels up from the lower left corner; the file counts
/// them down from the top left, from the middle of the first one. `None` for
/// the whole picture, which is how an image without a boundary is written.
fn boundary(record: &Record, size: (u32, u32)) -> Option<ImageClipBoundary> {
    let (width, height) = (f64::from(size.0), f64::from(size.1));
    let mut points = Vec::new();
    let mut x = None;
    for group in &record.groups {
        match group.code {
            14 => x = group.value.trim().parse::<f64>().ok(),
            24 => {
                if let (Some(x), Ok(y)) = (x.take(), group.value.trim().parse::<f64>()) {
                    points.push(Point::new(x + 0.5, height - 0.5 - y));
                }
            }
            _ => {}
        }
    }
    if record.int(71) == Some(2) {
        if points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        return Some(ImageClipBoundary::Polygon(points));
    }
    let &[a, b] = points.as_slice() else {
        return None;
    };
    let first = Point::new(a.x.min(b.x), a.y.min(b.y));
    let second = Point::new(a.x.max(b.x), a.y.max(b.y));
    let near = |p: Point, x: f64, y: f64| (p.x - x).abs() < 1e-6 && (p.y - y).abs() < 1e-6;
    let whole = near(first, 0.0, 0.0) && near(second, width, height);
    (!whole).then_some(ImageClipBoundary::Rectangle { first, second })
}

/// The boundary on a picture whose pixels are `stretch` times as large.
fn scaled(boundary: ImageClipBoundary, stretch: (f64, f64)) -> ImageClipBoundary {
    let to = |p: Point| Point::new(p.x / stretch.0, p.y / stretch.1);
    match boundary {
        ImageClipBoundary::Rectangle { first, second } => ImageClipBoundary::Rectangle {
            first: to(first),
            second: to(second),
        },
        ImageClipBoundary::Polygon(points) => {
            ImageClipBoundary::Polygon(points.into_iter().map(to).collect())
        }
    }
}

#[cfg(test)]
#[path = "image_tests.rs"]
mod tests;
