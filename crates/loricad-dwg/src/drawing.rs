//! A drawing as the importer wants it: layers, the flat shapes of model
//! space in drawing order, and the named blocks with their shapes, with a
//! report of what was left out. It is built
//! in two passes (decode every object, then resolve references), because
//! objects refer to each other by handle in any order.

use std::sync::atomic::AtomicBool;

use crate::anonymous;
use crate::attrib;
use crate::database::{Database, Visit};
use crate::entities::{self, InsertData, Point3, Vertex2dData};
use crate::error::{DwgError, DwgErrorKind, DwgStage};
use crate::handles::DwgHandle;
use crate::header::DwgHeader;
use crate::limits::DwgLimits;
use crate::lineweight::{lineweight, DwgLineweight};
use crate::pass::{Pass, Record, Stored};
use crate::report::{Degradation, ImportReport, Skipped};
use crate::shapes::{self, DwgAttribute, Shape, MAX_ABS_COORDINATE};
use crate::spline;
use crate::tables::{self, DwgLinetypeDef};
use crate::text::{self, DwgTextStyle};
use crate::types::{FixedType, ObjectKind};
use crate::version::DwgVersion;

/// A colour, once "by block" has been resolved to "by layer".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DwgColor {
    ByLayer,
    ByBlock,
    /// An AutoCAD Color Index, 1 to 255.
    Aci(u8),
    True(u8, u8, u8),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DwgLinetype {
    ByLayer,
    ByBlock,
    Named(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct DwgLayer {
    pub handle: DwgHandle,
    pub name: String,
    pub frozen: bool,
    pub locked: bool,
    pub on: bool,
    pub plot: bool,
    pub color: DwgColor,
    pub linetype: Option<String>,
    pub lineweight: DwgLineweight,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DwgEntity {
    pub handle: DwgHandle,
    /// The handle of one of the drawing's layers.
    pub layer: DwgHandle,
    pub color: DwgColor,
    pub linetype: DwgLinetype,
    /// The entity's own linetype scale (1 when it has none or it is unusable).
    pub linetype_scale: f64,
    pub lineweight: DwgLineweight,
    pub shape: Shape,
}

mod attributes;
/// Block-table records (named blocks and external references).
mod defs;
use attributes::attributes;
pub(crate) use attributes::table_color;
pub use defs::{DwgBlock, DwgXref};

#[derive(Debug)]
pub struct Drawing {
    pub version: DwgVersion,
    pub header: DwgHeader,
    /// In the order of the layer table, which starts with layer 0.
    pub layers: Vec<DwgLayer>,
    /// The linetype table, including the three special records.
    pub linetypes: Vec<DwgLinetypeDef>,
    /// The entities of model space, in drawing order.
    pub entities: Vec<DwgEntity>,
    /// The named blocks, in the order they were made.
    pub blocks: Vec<DwgBlock>,
    /// The external references, in block-table order.
    pub xrefs: Vec<DwgXref>,
    /// The text styles, in handle order (the order they were made).
    pub text_styles: Vec<DwgTextStyle>,
    pub groups: Vec<crate::DwgGroup>,
    pub report: ImportReport,
}

fn decode(
    v: &mut Visit<'_, '_>,
    limits: &DwgLimits,
    pass: &mut Pass,
    header: &DwgHeader,
) -> Result<(), DwgError> {
    if v.common.is_some() && v.refs.is_some() && crate::groups::visit(v, limits, header, pass) {
        return Ok(());
    }
    let (Some(common), Some(refs)) = (&v.common, &v.refs) else {
        return Ok(());
    };
    if v.is_entity && !v.version.lists_owned() {
        pass.next.insert(v.handle, refs.next);
    }
    let ObjectKind::Fixed(kind) = v.kind else {
        if crate::mesh::store_class(v, limits, pass) {
            return Ok(());
        }
        if v.is_entity {
            pass.others.insert(v.handle, v.kind.name());
        }
        return Ok(());
    };
    let s = &mut *v.streams;
    let stored = match kind {
        FixedType::Layer => {
            let layer = tables::read_layer(s, v.handle, limits)?;
            pass.layers.insert(v.handle, layer);
            return Ok(());
        }
        FixedType::Linetype => {
            pass.linetypes
                .insert(v.handle, tables::read_linetype(s, limits)?);
            return Ok(());
        }
        FixedType::BlockHeader => {
            pass.blocks
                .insert(v.handle, tables::read_block_header(s, v.handle, limits)?);
            return Ok(());
        }
        FixedType::Style => {
            // A style that does not read leaves its text on the standard one.
            if let Ok(style) = text::read_style(s, v.handle, limits) {
                pass.styles.insert(v.handle, style);
            }
            return Ok(());
        }
        // Text that does not read is left out and counted, not a damaged file.
        FixedType::Text => match text::read_text(s, v.handle, limits) {
            Ok(t) => Stored::Text(t),
            Err(_) => return unread(pass, v.handle, "TEXT"),
        },
        FixedType::Attrib | FixedType::Attdef => {
            match attrib::read_attrib(s, v.handle, v.version, limits, kind == FixedType::Attdef) {
                Ok(a) if kind == FixedType::Attrib => Stored::Attrib(a),
                Ok(a) => Stored::Attdef(a),
                Err(_) => return unread(pass, v.handle, kind.name()),
            }
        }
        FixedType::Mtext => match text::read_mtext(s, v.handle, limits) {
            Ok(t) => Stored::MText(t),
            Err(_) => return unread(pass, v.handle, "MTEXT"),
        },
        FixedType::Hatch => match crate::hatch::read(s, limits) {
            Ok(hatch) => Stored::Hatch(Box::new(hatch)),
            Err(why) => {
                pass.others.insert(v.handle, why.to_owned());
                return Ok(());
            }
        },
        FixedType::Point => Stored::Point(entities::read_point(s)?),
        FixedType::Line => Stored::Line(entities::read_line(s)?),
        FixedType::Face3d => Stored::Face3d(crate::face::read_face3d(s)?),
        FixedType::Circle => Stored::Circle(entities::read_circle(s)?),
        FixedType::Arc => Stored::Arc(entities::read_arc(s)?),
        FixedType::Ellipse => Stored::Ellipse(entities::read_ellipse(s)?),
        FixedType::Spline => Stored::Spline(spline::read_spline(s, v.version, limits)?),
        FixedType::Lwpolyline => Stored::LwPolyline(entities::read_lwpolyline(s, limits)?),
        FixedType::Polyline2d => Stored::Polyline(entities::read_polyline2d(s, limits)?),
        FixedType::Vertex2d => Stored::Vertex(entities::read_vertex2d(s)?),
        FixedType::Polyline3d => Stored::Polyline3d(entities::read_polyline3d(s, limits)?),
        FixedType::Vertex3d => Stored::Vertex3d(entities::read_vertex3d(s)?),
        FixedType::VertexPface => Stored::Vertex3d(entities::read_vertex3d(s)?),
        FixedType::PolylinePface => Stored::Polyface(crate::mesh::read_polyface(s, limits)?),
        FixedType::VertexPfaceFace => Stored::FaceRecord(crate::mesh::read_face_record(s)?),
        FixedType::Insert => Stored::Insert(entities::read_insert(s, v.handle, limits)?),
        FixedType::Block | FixedType::Endblk | FixedType::Seqend => return Ok(()),
        other => {
            if other.is_entity() {
                pass.others.insert(v.handle, other.name().to_owned());
            }
            return Ok(());
        }
    };
    let look = crate::mesh::look_of(common, refs);
    pass.records.insert(v.handle, Record { look, stored });
    Ok(())
}

/// Notes a text entity whose fields did not read.
fn unread(pass: &mut Pass, handle: DwgHandle, name: &str) -> Result<(), DwgError> {
    pass.others.insert(handle, format!("{name} (unreadable)"));
    Ok(())
}

fn invalid(handle: DwgHandle) -> DwgError {
    DwgError::new(DwgErrorKind::InvalidObject, DwgStage::Object).of_object(handle)
}

fn shape_of(record: &Record, pass: &Pass, report: &mut ImportReport) -> Result<Shape, Skipped> {
    match &record.stored {
        Stored::Hatch(h) => {
            if h.associative {
                report.degrade(Degradation::HatchAssociationsDetached);
            }
            Ok(Shape::Hatch(h.clone()))
        }
        Stored::Point(d) => shapes::point(d, report),
        Stored::Line(d) => shapes::line(d, report),
        Stored::Face3d(d) => crate::face::face3d(d, report),
        Stored::Circle(d) => shapes::circle(d, report),
        Stored::Arc(d) => shapes::arc(d, report),
        Stored::Ellipse(d) => shapes::ellipse(d, report),
        Stored::Spline(d) => spline::spline(d, report),
        Stored::LwPolyline(d) => shapes::lwpolyline(d, report),
        Stored::Polyline(header) => {
            let vertices: Vec<&Vertex2dData> = header
                .vertices
                .iter()
                .filter_map(|h| match pass.records.get(h).map(|r| &r.stored) {
                    Some(Stored::Vertex(v)) => Some(v),
                    _ => None,
                })
                .collect();
            shapes::polyline2d(header, &vertices, report)
        }
        Stored::Polyline3d(header) => {
            let points: Vec<Point3> = header
                .vertices
                .iter()
                .filter_map(|h| match pass.records.get(h).map(|r| &r.stored) {
                    Some(Stored::Vertex3d(v)) => Some(v.point),
                    _ => None,
                })
                .collect();
            shapes::polyline3d(&points, header.closed, report)
        }
        Stored::Vertex(_) | Stored::Vertex3d(_) | Stored::FaceRecord(_) => {
            Err(Skipped::InvalidGeometry)
        }
        Stored::Polyface(_) | Stored::Mesh(_) => Err(Skipped::InvalidGeometry),
        Stored::Text(d) => text::text(d, report),
        // An attribute belongs to the reference that owns it (see `insert`).
        Stored::Attrib(_) => Err(Skipped::Unsupported("ATTRIB".into())),
        Stored::Attdef(d) => attrib::definition(d, report),
        Stored::MText(d) => text::mtext(d, report),
        Stored::Insert(d) => match d.block.and_then(|h| Some((h, pass.blocks.get(&h)?))) {
            Some((h, b)) if anonymous::is_importable(b) => {
                let mut shape = shapes::insert(d, h, report)?;
                if anonymous::is_anonymous(b) {
                    report.degrade(Degradation::AnonymousBlock);
                }
                if let Shape::Insert { attributes, .. } = &mut shape {
                    *attributes = owned_attributes(d, pass, report);
                }
                Ok(shape)
            }
            // An external reference is placed like a block; the converter
            // gives it the reference's empty root.
            Some((h, b)) if b.is_xref || b.overlaid => shapes::insert(d, h, report),
            _ => Err(Skipped::InvalidGeometry),
        },
    }
}

/// The attributes a reference owns, in order. One that cannot be read is
/// counted in the report and left out.
fn owned_attributes(d: &InsertData, pass: &Pass, report: &mut ImportReport) -> Vec<DwgAttribute> {
    let mut out = Vec::new();
    for handle in &d.attribute_handles {
        let Some(record) = pass.records.get(handle) else {
            continue;
        };
        let Stored::Attrib(data) = &record.stored else {
            continue;
        };
        match attrib::attribute(data, record.look.invisible, report) {
            Ok(attribute) => out.push(attribute),
            Err(why) => report.skip(why),
        }
    }
    out
}

/// The supported entities among `handles` (a block's, in its order), with
/// everything left out counted in the report.
fn entities_of(
    handles: &[DwgHandle],
    pass: &Pass,
    report: &mut ImportReport,
) -> Result<Vec<DwgEntity>, DwgError> {
    let mut entities = Vec::new();
    for handle in handles.iter().copied() {
        let Some(record) = pass.records.get(&handle) else {
            if let Some(name) = pass.others.get(&handle) {
                report.skip(Skipped::Unsupported(name.clone()));
            }
            continue;
        };
        if record.look.invisible {
            report.skip(Skipped::Invisible);
            continue;
        }
        let (before_d, before_n) = (
            report.degraded.values().sum::<u64>(),
            report.normalized.len(),
        );
        let (layer, color, linetype, lineweight) = attributes(handle, &record.look, pass, report)?;
        let shapes = crate::mesh::faces_of(record, pass, report)
            .unwrap_or_else(|| vec![shape_of(record, pass, report)]);
        for shape in shapes {
            match shape {
                Ok(shape) => {
                    let untouched = report.degraded.values().sum::<u64>() == before_d
                        && report.normalized.len() == before_n;
                    report.exact_entities += u64::from(untouched);
                    entities.push(DwgEntity {
                        handle,
                        layer,
                        color,
                        linetype: linetype.clone(),
                        linetype_scale: record.look.linetype_scale,
                        lineweight,
                        shape,
                    });
                }
                Err(why) => report.skip(why),
            }
        }
    }
    Ok(entities)
}

impl Drawing {
    /// Reads the drawing in `bytes`: the layers and the supported entities of
    /// model space. Everything else is counted in the report.
    pub fn read(
        bytes: &[u8],
        limits: &DwgLimits,
        cancelled: &AtomicBool,
    ) -> Result<Drawing, DwgError> {
        let db = Database::load(bytes, limits, cancelled)?;
        let mut pass = Pass::default();
        db.visit(limits, cancelled, |v| {
            decode(v, limits, &mut pass, &db.header)
        })?;
        if !db.version.lists_owned() {
            crate::chain::resolve(&mut pass)?;
        }

        let mut report = ImportReport::new(db.version);
        if !db.version.has_string_stream() && !crate::codepage::is_known(db.format.codepage) {
            report.degrade(Degradation::TextCodePageGuessed);
        }
        let model = db
            .header
            .model_space
            .and_then(|h| pass.blocks.get(&h))
            .ok_or_else(|| DwgError::new(DwgErrorKind::InvalidObject, DwgStage::Header))?;

        let entities = entities_of(&model.entities, &pass, &mut report)?;
        let mut blocks = Vec::new();
        let xrefs = defs::collect(&pass, &mut report);
        let roots = std::iter::once(&model.entities).chain(
            pass.blocks
                .values()
                .filter(|b| anonymous::is_importable(b) && !anonymous::is_anonymous(b))
                .map(|b| &b.entities),
        );
        let placed = anonymous::placed(&pass, roots);
        for (&block_handle, block) in &pass.blocks {
            if Some(block_handle) == db.header.model_space {
                continue;
            }
            if block.name.to_ascii_lowercase().starts_with("*paper_space") {
                for handle in &block.entities {
                    if pass.records.contains_key(handle) || pass.others.contains_key(handle) {
                        report.skip(Skipped::PaperSpace);
                    }
                }
                continue;
            }
            if !anonymous::is_importable(block)
                || (anonymous::is_anonymous(block) && !placed.contains(&block_handle))
            {
                continue;
            }
            let base = [block.base[0], block.base[1]];
            if !base
                .iter()
                .all(|v| v.is_finite() && v.abs() <= MAX_ABS_COORDINATE)
            {
                report.skip(Skipped::InvalidGeometry);
                continue;
            }
            blocks.push(DwgBlock {
                handle: block_handle,
                name: block.name.clone(),
                base,
                description: block.description.clone(),
                entities: entities_of(&block.entities, &pass, &mut report)?,
            });
        }

        let layers = pass
            .layers
            .iter()
            .map(|(&handle, l)| DwgLayer {
                handle,
                name: l.name.clone(),
                frozen: l.frozen,
                locked: l.locked,
                on: l.on,
                plot: l.plot,
                color: table_color(&l.color),
                linetype: l
                    .linetype
                    .and_then(|h| pass.linetypes.get(&h))
                    .map(|l| l.name.clone()),
                lineweight: match lineweight(l.lineweight) {
                    DwgLineweight::ByLayer => DwgLineweight::Default,
                    other => other,
                },
            })
            .collect();
        let linetypes = pass.linetypes.values().cloned().collect();
        let text_styles = pass.styles.values().cloned().collect();
        let groups = crate::groups::finish(pass);
        Ok(Drawing {
            version: db.version,
            header: db.header,
            layers,
            linetypes,
            entities,
            blocks,
            xrefs,
            text_styles,
            groups,
            report,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::TableColor;
    use crate::lineweight::BY_LAYER;
    use crate::pass::Look;
    use crate::tables::LayerData;

    const LAYER: DwgHandle = DwgHandle(0x10);

    fn named(name: &str) -> DwgLinetypeDef {
        DwgLinetypeDef {
            name: name.to_owned(),
            description: String::new(),
            pattern: None,
            complex: false,
        }
    }

    fn pass() -> Pass {
        let mut pass = Pass::default();
        let color = TableColor {
            index: 0,
            packed: 0xC300_0007,
            name: None,
            book_name: None,
        };
        let layer = LayerData {
            name: "0".into(),
            frozen: false,
            locked: false,
            on: true,
            plot: true,
            lineweight: 31,
            color,
            linetype: None,
        };
        pass.layers.insert(LAYER, layer);
        pass.linetypes.insert(DwgHandle(0x20), named("DASHED"));
        pass.linetypes.insert(DwgHandle(0x21), named("ByBlock"));
        pass
    }

    fn look() -> Look {
        Look {
            layer: Some(LAYER),
            color_index: 256,
            true_color: None,
            linetype_flags: 0,
            linetype: None,
            linetype_scale: 1.0,
            lineweight: BY_LAYER,
            invisible: false,
        }
    }

    fn resolve(look: &Look) -> (DwgColor, DwgLinetype, DwgLineweight, ImportReport) {
        let mut report = ImportReport::new(DwgVersion::R2013);
        let (layer, c, t, w) = attributes(DwgHandle(1), look, &pass(), &mut report).unwrap();
        assert_eq!(layer, LAYER);
        (c, t, w, report)
    }

    #[test]
    fn everything_by_layer_is_exact() {
        let (c, t, w, report) = resolve(&look());
        assert_eq!(
            (c, t, w),
            (
                DwgColor::ByLayer,
                DwgLinetype::ByLayer,
                DwgLineweight::ByLayer
            )
        );
        assert!(report.degraded.is_empty());
    }

    #[test]
    fn explicit_attributes_are_kept() {
        let l = Look {
            color_index: 3,
            linetype_flags: 3,
            linetype: Some(DwgHandle(0x20)),
            lineweight: 8,
            ..look()
        };
        let (c, t, w, report) = resolve(&l);
        assert_eq!(c, DwgColor::Aci(3));
        assert_eq!(t, DwgLinetype::Named("DASHED".into()));
        assert_eq!(w, DwgLineweight::Hundredths(30));
        assert!(report.degraded.is_empty());
        let l = Look {
            true_color: Some(0x10_20_30),
            linetype_flags: 2,
            ..look()
        };
        let (c, t, _, _) = resolve(&l);
        assert_eq!(
            (c, t),
            (
                DwgColor::True(0x10, 0x20, 0x30),
                DwgLinetype::Named("Continuous".into())
            )
        );
    }

    #[test]
    fn by_block_is_kept() {
        let l = Look {
            color_index: 0,
            linetype_flags: 1,
            lineweight: crate::lineweight::BY_BLOCK,
            ..look()
        };
        let (c, t, w, report) = resolve(&l);
        assert_eq!(
            (c, t, w),
            (
                DwgColor::ByBlock,
                DwgLinetype::ByBlock,
                DwgLineweight::ByBlock
            )
        );
        assert!(report.degraded.is_empty());
        let l = Look {
            linetype_flags: 3,
            linetype: Some(DwgHandle(0x21)),
            ..look()
        };
        assert_eq!(resolve(&l).1, DwgLinetype::ByBlock);
    }

    #[test]
    fn a_missing_linetype_falls_back_with_a_note() {
        let l = Look {
            linetype_flags: 3,
            linetype: Some(DwgHandle(0x99)),
            ..look()
        };
        let (_, t, _, report) = resolve(&l);
        assert_eq!(t, DwgLinetype::ByLayer);
        assert_eq!(report.degraded.get(&Degradation::MissingLinetype), Some(&1));
    }

    #[test]
    fn an_entity_on_a_layer_that_does_not_exist_is_corruption() {
        let l = Look {
            layer: Some(DwgHandle(0x77)),
            ..look()
        };
        let mut report = ImportReport::new(DwgVersion::R2013);
        let err = attributes(DwgHandle(5), &l, &pass(), &mut report).unwrap_err();
        assert_eq!(err.kind, DwgErrorKind::InvalidObject);
        assert_eq!(err.object_handle, Some(DwgHandle(5)));
        let none = Look {
            layer: None,
            ..look()
        };
        assert!(attributes(DwgHandle(5), &none, &pass(), &mut report).is_err());
    }

    #[test]
    fn lineweight_codes() {
        assert_eq!(lineweight(0), DwgLineweight::Hundredths(0));
        assert_eq!(lineweight(8), DwgLineweight::Hundredths(30));
        assert_eq!(lineweight(23), DwgLineweight::Hundredths(211));
        assert_eq!(lineweight(29), DwgLineweight::ByLayer);
        assert_eq!(lineweight(31), DwgLineweight::Default);
        assert_eq!(lineweight(24), DwgLineweight::Default);
    }

    fn external(overlaid: bool) -> tables::BlockData {
        tables::BlockData {
            name: "building".into(),
            anonymous: false,
            is_xref: true,
            overlaid,
            unloaded: false,
            path: "building.dwg".into(),
            base: [0.0; 3],
            description: String::new(),
            entities: Vec::new(),
            layout: None,
        }
    }

    #[test]
    fn a_reference_to_an_external_drawing_keeps_its_placement() {
        let root = DwgHandle(0x30);
        let insert = InsertData {
            insertion: [100.0, 50.0, 0.0],
            scale: [2.0, 2.0, 1.0],
            rotation: 0.5,
            extrusion: [0.0, 0.0, 1.0],
            block: Some(root),
            attributes: 0,
            attribute_handles: Vec::new(),
        };
        let record = Record {
            look: look(),
            stored: Stored::Insert(insert),
        };
        for overlaid in [false, true] {
            let mut pass = pass();
            pass.blocks.insert(root, external(overlaid));
            let mut report = ImportReport::new(DwgVersion::R2013);
            let shape = shape_of(&record, &pass, &mut report);
            assert_eq!(
                shape,
                Ok(Shape::Insert {
                    block: root,
                    insertion: [100.0, 50.0],
                    scale: [2.0, 2.0],
                    rotation: 0.5,
                    attributes: Vec::new(),
                }),
                "overlaid: {overlaid}"
            );
            assert!(report.skipped.is_empty() && report.degraded.is_empty());
        }
    }
}
