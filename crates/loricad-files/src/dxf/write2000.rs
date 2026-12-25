//! Writing DXF R2000 (AC1015), or the later version a drawing needs
//! (`version.rs`): every DXF but one exported as R12 (`write.rs`). R2000 keeps
//! lineweights, true colours, `ELLIPSE` and `SPLINE`, named layouts, their
//! sheet sizes and
//! viewports (scale, lock, layers frozen in them) and what is drawn on each
//! sheet. The structure follows what AutoCAD writes (and what ezdxf, which
//! reads and writes it widely, produces): block records and blocks per
//! space, `LAYOUT` objects in the `ACAD_LAYOUT` dictionary, the first sheet's
//! entities in `ENTITIES` with group 67 = 1 and the others inside their
//! `*Paper_SpaceN` blocks. Not tested against AutoCAD itself.

use std::borrow::Cow;
use std::collections::HashMap;

use loricad_core::{Color, Document, Entity, LayerId, Layout, Lineweight, Viewport};

mod arrows;
mod attribute_lines;
mod blocks;
mod classes;
mod clip;
mod dimension;
mod encode;
mod entities;
mod groups;
mod hatch;
mod image;
mod insert;
mod leader;
mod mleader;
mod notes;
mod objects;
mod outlines;
mod scale_list;
mod table;
mod table_style;
mod tables;
mod text;
mod version;

use super::block_file::BlockExtras;
use entities::{write_object, write_viewports};
use objects::write_objects;
use tables::{block_name, write_tables};

use super::units::header as units_header;
use super::write::{finite, Out};
use crate::{Encoded, FileError};

/// Hands out handles (hexadecimal ids) one after another.
struct Handles(u32);

impl Handles {
    fn next(&mut self) -> u32 {
        self.0 += 1;
        self.0
    }
}

pub(super) fn hex(handle: u32) -> String {
    format!("{handle:X}")
}

/// The handles that other objects refer to, made before anything is written.
struct Ids {
    version: version::Version,
    model_record: u32,
    model_layout: u32,
    /// Per layout, in tab order.
    records: Vec<u32>,
    layouts: Vec<u32>,
    overall: Vec<u32>,
    layers: HashMap<LayerId, u32>,
    placeholder: u32,
    /// One per text style, in table order.
    text_styles: Vec<u32>,
    bylayer_ltype: u32,
    /// The `ACAD_MLEADERSTYLE` dictionary and one per multileader style.
    mleader_dict: u32,
    mleader_styles: Vec<u32>,
    /// The `ACAD_TABLESTYLE` dictionary and one per table style (none when
    /// the drawing has no table).
    table_dict: u32,
    table_styles: Vec<u32>,
    /// Each table's anonymous block name and block record.
    table_blocks: HashMap<loricad_core::EntityId, (String, u32)>,
    /// The text a leader annotates, which a leader names by handle.
    annotations: HashMap<loricad_core::EntityId, u32>,
    /// Each dimension's anonymous block name and block record.
    dim_blocks: HashMap<loricad_core::EntityId, (String, u32)>,
    /// One per dimension style, in table order.
    dim_styles: Vec<u32>,
    /// The block record of each of the drawing's block definitions.
    blocks: HashMap<loricad_core::BlockId, u32>,
    /// The blocks dimension styles name their arrowheads by.
    arrows: arrows::ArrowBlocks,
    /// The handles of each clipped reference's insert, extension dictionary,
    /// `ACAD_FILTER` dictionary and `SPATIAL_FILTER`.
    clips: Vec<(loricad_core::EntityId, clip::ClipHandles)>,
    images: image::ImageHandles,
    outlines: outlines::OutlineHandles,
    scales: scale_list::ScaleHandles,
    groups: groups::GroupHandles,
}

/// The sheets to write. AutoCAD requires `*Paper_Space` and a layout besides
/// Model, so a drawing with none gets an empty `Layout1` with one viewport,
/// as a new drawing in AutoCAD has: that viewport is returned too.
fn sheets(document: &Document) -> (Cow<'_, [Layout]>, Option<Viewport>) {
    if document.layouts().is_empty() {
        let (layout, viewport) = document.new_layout("Layout1", 420.0, 297.0);
        (Cow::Owned(vec![layout]), Some(viewport))
    } else {
        (Cow::Borrowed(document.layouts()), None)
    }
}

use encode::encoded;

/// The nearest lineweight AutoCAD accepts (hundredths of a millimetre).
fn weight_code(weight: Lineweight) -> i32 {
    if weight == Lineweight::DEFAULT {
        return -3;
    }
    let nearest = Lineweight::STANDARD
        .iter()
        .min_by_key(|w| w.0.abs_diff(weight.0))
        .copied()
        .unwrap_or(Lineweight::DEFAULT);
    i32::from(nearest.0)
}

fn true_color(color: Color) -> Option<i32> {
    match color {
        Color::Foreground => None,
        Color::Rgb(r, g, b) => Some((i32::from(r) << 16) | (i32::from(g) << 8) | i32::from(b)),
    }
}

#[cfg(test)]
pub fn write(document: &Document) -> Result<Encoded, FileError> {
    write_with(document, None)
}

pub fn write_with(document: &Document, extras: Option<&BlockExtras>) -> Result<Encoded, FileError> {
    let (layouts, made_up) = sheets(document);
    let mut h = Handles(0x0F);
    let has_tables = table::count(document) > 0;
    let mut ids = Ids {
        version: version::Version::of(document),
        model_record: h.next(),
        model_layout: h.next(),
        records: layouts.iter().map(|_| h.next()).collect(),
        layouts: layouts.iter().map(|_| h.next()).collect(),
        overall: layouts.iter().map(|_| h.next()).collect(),
        layers: HashMap::new(),
        placeholder: h.next(),
        text_styles: document.text_styles().iter().map(|_| h.next()).collect(),
        bylayer_ltype: h.next(),
        mleader_dict: h.next(),
        mleader_styles: document.mleader_styles().iter().map(|_| h.next()).collect(),
        table_dict: if has_tables { h.next() } else { 0 },
        table_styles: document
            .table_styles()
            .iter()
            .filter(|_| has_tables)
            .map(|_| h.next())
            .collect(),
        table_blocks: HashMap::new(),
        annotations: HashMap::new(),
        dim_blocks: HashMap::new(),
        dim_styles: document.dim_styles().iter().map(|_| h.next()).collect(),
        blocks: HashMap::new(),
        arrows: Default::default(),
        clips: Vec::new(),
        images: image::ImageHandles::new(document, &mut h),
        outlines: Default::default(),
        scales: Default::default(),
        groups: Default::default(),
    };
    for def in document.blocks() {
        ids.blocks.insert(def.id, h.next());
    }
    ids.arrows = arrows::ArrowBlocks::new(document, &ids.blocks, &mut h);
    ids.clips = clip::handles(document, &mut h);
    for (id, name) in dimension::block_names(document) {
        ids.dim_blocks.insert(id, (name, h.next()));
    }
    for (id, name) in table::block_names(document) {
        ids.table_blocks.insert(id, (name, h.next()));
    }
    for id in leader::annotation_ids(document) {
        ids.annotations.insert(id, h.next());
    }
    ids.outlines = outlines::OutlineHandles::new(document, &layouts, &mut h);
    ids.scales = scale_list::ScaleHandles::new(document, &layouts, &ids.outlines, &mut h);
    ids.groups = groups::GroupHandles::new(document, &ids, &mut h);
    let leaders = mleader::has_any(document);
    for layer in document.layers() {
        ids.layers.insert(layer.id, h.next());
    }

    let multileaders = document
        .objects()
        .iter()
        .filter(|o| matches!(o.entity, loricad_core::Entity::MLeader(_)))
        .count();
    let (arc_lengths, jogged_radii) = dimension::own_entities(document);
    let classes = classes::section(
        ids.version,
        &classes::Counts {
            layouts: layouts.len() + 1,
            mleader_styles: document.mleader_styles().len(),
            multileaders,
            tables: table::count(document),
            table_styles: ids.table_styles.len(),
            clips: ids.clips.len(),
            arc_lengths,
            jogged_radii,
            images: ids.images.counts(),
            scales: ids.scales.count(),
        },
    );

    let mut tables = Out::new();
    write_tables(&mut tables, &mut h, &ids, document);

    // Model space entities, then the first sheet's, go in ENTITIES; the
    // other sheets' go inside their blocks.
    let mut blocks = Out::new();
    blocks.section("BLOCKS");
    let mut entities = Out::new();
    entities.section("ENTITIES");
    block(
        &mut blocks,
        &mut h,
        "*Model_Space",
        ids.model_record,
        |_, _| Ok(()),
    )?;
    for object in document.objects().iter().filter(|o| o.layout.is_none()) {
        write_object(
            &mut entities,
            &mut h,
            &ids,
            document,
            object,
            ids.model_record,
            false,
        )?;
    }
    for (i, layout) in layouts.iter().enumerate() {
        let owner = ids.records[i];
        let mut sheet = |out: &mut Out, h: &mut Handles| -> Result<(), FileError> {
            write_viewports(out, h, &ids, layout, i, made_up.as_ref())?;
            for object in document
                .objects()
                .iter()
                .filter(|o| o.layout == Some(layout.id))
            {
                write_object(out, h, &ids, document, object, owner, true)?;
            }
            Ok(())
        };
        if i == 0 {
            block(&mut blocks, &mut h, &block_name(0), owner, |_, _| Ok(()))?;
            sheet(&mut entities, &mut h)?;
        } else {
            block(&mut blocks, &mut h, &block_name(i), owner, &mut sheet)?;
        }
    }
    for object in document
        .objects()
        .iter()
        .filter(|o| dimension::is_written(&o.entity))
    {
        let Some((name, record)) = ids.dim_blocks.get(&object.id) else {
            continue;
        };
        block(&mut blocks, &mut h, name, *record, |out, h| {
            for piece in dimension::block_pieces(object) {
                write_object(out, h, &ids, document, &piece, *record, false)?;
            }
            Ok(())
        })?;
    }
    for object in document.objects() {
        let (Entity::Table(t), Some((name, record))) =
            (&object.entity, ids.table_blocks.get(&object.id))
        else {
            continue;
        };
        block(&mut blocks, &mut h, name, *record, |out, h| {
            for piece in table::block_pieces(object, t) {
                write_object(out, h, &ids, document, &piece, *record, false)?;
            }
            Ok(())
        })?;
    }
    for def in document.blocks() {
        blocks::write_definition(&mut blocks, &mut h, &ids, document, def)?;
    }
    ids.arrows.write(&mut blocks, &mut h)?;
    blocks.end_section();
    entities.end_section();

    let mut objects = Out::new();
    write_objects(
        &mut objects,
        &mut h,
        &ids,
        document,
        leaders,
        extras.map(|b| b.marker),
    )?;

    let mut out = Out::new();
    out.section("HEADER");
    out.pair(9, "$ACADVER");
    out.pair(1, ids.version.code());
    out.pair(9, "$ACADMAINTVER");
    out.pair(70, 6);
    out.pair(9, "$DWGCODEPAGE");
    out.pair(3, "ANSI_1252");
    out.pair(9, "$LTSCALE");
    out.pair(40, finite(document.linetype_scale())?);
    super::header::write(&mut out, document);
    out.pair(9, "$INSBASE");
    match extras {
        Some(b) => out.point3(10, finite(b.insbase.x)?, finite(b.insbase.y)?, 0.0),
        None => out.point3(
            10,
            finite(document.insert_base().x)?,
            finite(document.insert_base().y)?,
            0.0,
        ),
    }
    out.pair(9, "$VISRETAIN");
    out.pair(70, i32::from(document.visretain()));
    if ids.version >= version::Version::R2010 {
        out.pair(9, "$XCLIPFRAME");
        out.pair(280, i32::from(document.xclip_frame()));
    }
    let (lo, hi) = match document.model_bounds() {
        Some(b) => (
            (finite(b.min.x)?, finite(b.min.y)?),
            (finite(b.max.x)?, finite(b.max.y)?),
        ),
        None => ((1e20, 1e20), (-1e20, -1e20)),
    };
    out.pair(9, "$EXTMIN");
    out.point3(10, lo.0, lo.1, if lo.0 > 1e19 { 1e20 } else { 0.0 });
    out.pair(9, "$EXTMAX");
    out.point3(10, hi.0, hi.1, if hi.0 < -1e19 { -1e20 } else { 0.0 });
    out.pair(9, "$HANDSEED");
    out.pair(5, hex(h.0 + 1));
    out.pair(9, "$TILEMODE");
    out.pair(70, 1);
    out.pair(9, "$INSUNITS");
    out.pair(70, document.units().insert.code());
    out.pair(9, "$MEASUREMENT");
    out.pair(70, i32::from(document.units().metric()));
    for (name, code, value) in units_header(document.units()) {
        out.pair(9, name);
        out.pair(code, value);
    }
    out.end_section();
    for part in [classes, tables, blocks, entities, objects] {
        out.text.push_str(&part.text);
    }
    out.pair(0, "EOF");

    let notes = notes::notes(document);
    Ok(Encoded {
        bytes: encoded(&out.text, ids.version),
        notes,
    })
}

/// A BLOCK ... ENDBLK pair around whatever `body` writes.
fn block(
    out: &mut Out,
    h: &mut Handles,
    name: &str,
    record: u32,
    body: impl FnMut(&mut Out, &mut Handles) -> Result<(), FileError>,
) -> Result<(), FileError> {
    block_at(
        out,
        h,
        (name, ""),
        (record, loricad_core::Point::default()),
        (
            i32::from(name.starts_with("*D") || name.starts_with("*T")),
            false,
        ),
        "",
        body,
    )
}

/// A BLOCK ... ENDBLK pair with its description and base point, its flags
/// (group 70), and whether it is an external reference the user unloaded.
fn block_at(
    out: &mut Out,
    h: &mut Handles,
    (name, description): (&str, &str),
    (record, base): (u32, loricad_core::Point),
    (flags, unloaded): (i32, bool),
    path: &str,
    mut body: impl FnMut(&mut Out, &mut Handles) -> Result<(), FileError>,
) -> Result<(), FileError> {
    out.pair(0, "BLOCK");
    out.pair(5, hex(h.next()));
    out.pair(330, hex(record));
    out.pair(100, "AcDbEntity");
    out.pair(8, 0);
    out.pair(100, "AcDbBlockBegin");
    out.pair(2, name);
    out.pair(70, flags);
    if unloaded {
        // As AutoCAD writes it: the reference is not read when it opens.
        out.pair(71, 1);
    }
    out.point3(10, finite(base.x)?, finite(base.y)?, 0.0);
    out.pair(3, name);
    out.pair(1, path);
    if !description.is_empty() {
        out.pair(4, description);
    }
    body(out, h)?;
    out.pair(0, "ENDBLK");
    out.pair(5, hex(h.next()));
    out.pair(330, hex(record));
    out.pair(100, "AcDbEntity");
    out.pair(8, 0);
    out.pair(100, "AcDbBlockEnd");
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use loricad_core::{Attr, Attributes, Ellipse, Entity, Layer, Layout, LayoutId, Point, Spline};

    use super::*;

    /// A drawing with a Walls layer, a model line, and two layouts: "Plan" (a
    /// locked 1:50 viewport with Walls frozen in it, an off viewport, a line on
    /// the sheet) and "Detail" (a circle on its sheet).
    fn drawing() -> Document {
        let p = Point::new;
        let mut doc = Document::default();
        let walls = doc.allocate_layer_id();
        doc.push_layer(Layer::new(walls, "Walls"));
        doc.add_with(
            Entity::Line {
                start: p(0.0, 0.0),
                end: p(10.0, 5.0),
            },
            Attributes::on_layer(walls),
        );
        let (plan, mut main) = doc.new_layout("Plan", 420.0, 297.0);
        main.scale = 0.02;
        main.locked = true;
        main.set_frozen(&[walls], true);
        let off = loricad_core::Viewport {
            on: false,
            frozen: Vec::new(),
            ..main.clone()
        };
        let plan_id = plan.id;
        let detail = Layout {
            id: LayoutId(plan_id.0 + 1),
            name: "Detail".into(),
            width: 200.0,
            height: 150.0,
            plot: loricad_core::PlotSettings::for_layout(200.0, 150.0),
            paper_frozen: Vec::new(),
        };
        let detail_id = detail.id;
        doc.set_layouts(vec![plan, detail]);
        doc.push_viewport(plan_id, main);
        // The off viewport is on a layer of its own, with its own colour.
        let frames = doc.allocate_layer_id();
        doc.push_layer(Layer::new(frames, "Viewports"));
        doc.set_active_layout(Some(plan_id));
        doc.add_with(
            Entity::Viewport(Box::new(off)),
            Attributes {
                color: Attr::Set(Color::Rgb(0, 255, 0)),
                ..Attributes::on_layer(frames)
            },
        );
        doc.set_active_layout(Some(plan_id));
        doc.add(Entity::Line {
            start: p(5.0, 5.0),
            end: p(50.0, 5.0),
        });
        doc.set_active_layout(Some(detail_id));
        doc.add(Entity::Circle {
            center: p(100.0, 75.0),
            radius: 30.0,
        });
        doc.set_active_layout(None);
        doc
    }

    type Pairs = Vec<(i32, String)>;

    /// The file as (group code, value) pairs.
    fn pairs(bytes: &[u8]) -> Pairs {
        let text = String::from_utf8_lossy(bytes).into_owned();
        let lines: Vec<&str> = text.split("\r\n").collect();
        lines
            .chunks(2)
            .filter(|c| c.len() == 2)
            .map(|c| (c[0].trim().parse().unwrap(), c[1].to_owned()))
            .collect()
    }

    /// The first object of `kind` at or after `from`: where it starts, and its
    /// pairs up to the next group 0.
    fn object<'a>(
        pairs: &'a Pairs,
        kind: &str,
        from: usize,
    ) -> Option<(usize, &'a [(i32, String)])> {
        let start = from
            + pairs[from..]
                .iter()
                .position(|(c, v)| *c == 0 && v == kind)?;
        let len = pairs[start + 1..]
            .iter()
            .position(|(c, _)| *c == 0)
            .unwrap_or(pairs.len());
        Some((start, &pairs[start..(start + 1 + len).min(pairs.len())]))
    }

    fn value(object: &[(i32, String)], code: i32) -> Option<&str> {
        object
            .iter()
            .find(|(c, _)| *c == code)
            .map(|(_, v)| v.as_str())
    }

    #[test]
    fn an_external_reference_round_trips_by_name_path_and_layer_flags() {
        use std::sync::Arc;

        use loricad_core::{
            BlockDef, BlockEntity, BlockObjectId, Insert, XrefDef, XrefKind, XrefLayer,
            XrefPathType, XrefReport,
        };

        let mut doc = Document::default();
        let walls = doc.allocate_layer_id();
        doc.push_layer(Layer::new(walls, "base|Walls"));
        let root_id = doc.allocate_block_id();
        let root = Arc::new(BlockDef {
            id: root_id,
            name: "base".into(),
            base: Point::new(0.0, 0.0),
            description: String::new(),
            unit: Default::default(),
            entities: vec![BlockEntity::new(
                BlockObjectId(0),
                Entity::Line {
                    start: Point::new(0.0, 0.0),
                    end: Point::new(1.0, 1.0),
                },
                Attributes::on_layer(LayerId::DEFAULT),
            )],
            dynamic: None,
        });
        doc.push_block(root.clone());
        doc.set_xrefs(vec![XrefDef {
            block: root_id,
            path: "parts/base.dwg".into(),
            path_type: XrefPathType::Relative,
            kind: XrefKind::Overlay,
            unloaded: false,
            stamp: Some(loricad_core::XrefStamp {
                length: 1,
                modified: 1,
            }),
            layers: vec![XrefLayer {
                source: "Walls".into(),
                layer: walls,
            }],
            blocks: Vec::new(),
            clip: None,
            report: XrefReport::default(),
        }]);
        doc.add(Entity::Insert(Box::new(Insert::new_xref(
            root,
            Point::new(10.0, 5.0),
        ))));
        doc.set_insert_base(Point::new(1.0, 2.0));
        doc.set_visretain(false);

        let bytes = write(&doc).unwrap().bytes;
        let pairs = pairs(&bytes);
        // The BLOCK record called "base", headers included.
        let blocks: Vec<Vec<(i32, String)>> = pairs
            .iter()
            .enumerate()
            .filter(|(_, (c, v))| *c == 0 && v == "BLOCK")
            .map(|(at, _)| {
                pairs[at..]
                    .iter()
                    .skip(1)
                    .take_while(|(c, _)| *c != 0)
                    .cloned()
                    .collect()
            })
            .collect();
        let block = blocks
            .iter()
            .find(|b| value(b, 2) == Some("base"))
            .expect("the reference's block");
        assert_eq!(value(block, 70), Some("44"), "xref, overlay and loaded");
        assert_eq!(value(block, 71), None, "not unloaded");
        assert_eq!(value(block, 1), Some("parts/base.dwg"));
        let layer = {
            let at = pairs
                .iter()
                .position(|(c, v)| *c == 2 && v == "base|Walls")
                .unwrap();
            let start = pairs[..at].iter().rposition(|(c, _)| *c == 0).unwrap();
            pairs[start..].iter().take(30).cloned().collect::<Vec<_>>()
        };
        assert_eq!(value(&layer, 70), Some("48"), "dependent and resolved");

        let back = crate::dxf::read::read(&bytes).unwrap();
        assert_eq!(back.document.xrefs().len(), 1);
        let xref = &back.document.xrefs()[0];
        assert_eq!(xref.path, "parts/base.dwg");
        assert_eq!(xref.kind, XrefKind::Overlay);
        assert!(
            !xref.unloaded,
            "DXF keeps the reference, not the snapshot: it is read again"
        );
        assert_eq!(xref.layers[0].source, "Walls");
        assert_eq!(back.document.insert_base(), Point::new(1.0, 2.0));
        assert!(!back.document.visretain());
        assert!(back.document.block(xref.block).unwrap().entities.is_empty());
        let Entity::Insert(insert) = &back.document.objects()[0].entity else {
            panic!("the reference's insert");
        };
        assert!(insert.is_xref);
        assert_eq!(insert.insertion, Point::new(10.0, 5.0));

        // One the user unloaded is written as AutoCAD writes it, and stays so.
        let mut xrefs = doc.xrefs().to_vec();
        xrefs[0].unloaded = true;
        doc.set_xrefs(xrefs);
        let bytes = write(&doc).unwrap().bytes;
        let text = String::from_utf8_lossy(&bytes);
        assert!(
            text.contains(" 70\r\n12\r\n 71\r\n1\r\n"),
            "flags 12, then 71 = 1"
        );
        let again = crate::dxf::read::read(&bytes).unwrap();
        assert!(again.document.xrefs()[0].unloaded);
    }

    #[test]
    fn only_a_reference_layer_keeps_a_pipe_in_its_dxf_name() {
        let mut doc = Document::default();
        let id = doc.allocate_layer_id();
        doc.push_layer(Layer::new(id, "a|b"));
        let bytes = write(&doc).unwrap().bytes;
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("a_b") && !text.contains("a|b"));
    }

    #[test]
    fn embedded_plot_settings_round_trip_semantically() {
        let mut original = drawing();
        let mut layouts = original.layouts().to_vec();
        let plot = &mut layouts[0].plot;
        plot.device_name = "Office Printer.pc3".into();
        plot.canonical_media_name = "ISO_A3_(420.00_x_297.00_MM)".into();
        plot.margins_mm = [4.0, 5.0, 6.0, 7.0];
        plot.origin_mm = Point::new(2.0, 3.0);
        plot.area = loricad_core::PlotArea::Window {
            first: Point::new(10.0, 20.0),
            second: Point::new(300.0, 200.0),
        };
        plot.scale = loricad_core::PlotScale::Custom {
            paper_units: 1.0,
            drawing_units: 50.0,
        };
        plot.flags = loricad_core::plot_settings::flags::PRINT_LINEWEIGHTS;
        plot.rotation = loricad_core::PlotRotation::CounterClockwise90;
        plot.style_sheet = "monochrome.ctb".into();
        plot.shade.resolution = loricad_core::ShadeResolution::Custom;
        plot.shade.custom_dpi = 600;
        plot.paper_image_origin_mm = Point::new(0.5, 1.5);
        original.set_layouts(layouts);
        let encoded = write(&original).unwrap();
        let loaded = crate::dxf::read::read(&encoded.bytes).unwrap();
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        assert_eq!(
            loaded.document.layouts()[0].plot,
            original.layouts()[0].plot
        );

        let pairs = pairs(&encoded.bytes);
        let (model_at, _) = object(&pairs, "LAYOUT", 0).unwrap();
        let (_, layout) = object(&pairs, "LAYOUT", model_at + 1).unwrap();
        assert_eq!(value(layout, 2), Some("Office Printer.pc3"));
        assert_eq!(value(layout, 4), Some("ISO_A3_(420.00_x_297.00_MM)"));
        assert_eq!(value(layout, 7), Some("monochrome.ctb"));
        assert_eq!(value(layout, 74), Some("4"));
        assert_eq!(value(layout, 78), Some("600"));
    }

    #[test]
    fn a_sheet_keeps_autocads_coordinates_and_a_turned_paper_reads_landscape() {
        // AutoCAD's landscape A4: the paper feeds portrait, the plot is turned.
        let mut original = drawing();
        let mut layouts = original.layouts().to_vec();
        (layouts[0].width, layouts[0].height) = (210.0, 297.0);
        let plot = &mut layouts[0].plot;
        (plot.paper_width_mm, plot.paper_height_mm) = (210.0, 297.0);
        plot.margins_mm = [4.0, 5.0, 6.0, 7.0];
        plot.rotation = loricad_core::PlotRotation::CounterClockwise90;
        original.set_layouts(layouts);
        let encoded = write(&original).unwrap();

        // As in AutoCAD, the sheet's origin is the printable corner: its
        // objects are written as they are.
        let pairs = pairs(&encoded.bytes);
        let mut from = 0;
        let sheet_line = loop {
            let (at, line) = object(&pairs, "LINE", from).unwrap();
            if value(line, 67) == Some("1") {
                break line;
            }
            from = at + 1;
        };
        let number = |code| value(sheet_line, code).unwrap().parse::<f64>().unwrap();
        assert_eq!((number(10), number(20)), (5.0, 5.0));

        let loaded = crate::dxf::read::read(&encoded.bytes).unwrap();
        let plan = &loaded.document.layouts()[0];
        // Read across, the page's left margin is the paper's bottom one (5)
        // and its bottom margin the paper's right one (6).
        let sheet = plan.sheet_bounds();
        assert_eq!(
            (sheet.min, sheet.max),
            (Point::new(-5.0, -6.0), Point::new(292.0, 204.0))
        );
        let line = loaded
            .document
            .objects_of_layout(plan.id)
            .into_iter()
            .find_map(|id| match loaded.document.get(id) {
                Some(Entity::Line { start, end }) => Some((*start, *end)),
                _ => None,
            })
            .unwrap();
        assert_eq!(line, (Point::new(5.0, 5.0), Point::new(50.0, 5.0)));
    }

    #[test]
    fn the_model_tabs_plot_settings_are_the_model_layouts() {
        let mut original = drawing();
        let mut plot = original.model_plot().clone();
        plot.paper_width_mm = 420.0;
        plot.paper_height_mm = 297.0;
        plot.margins_mm = [3.0, 4.0, 5.0, 6.0];
        plot.area = loricad_core::PlotArea::Window {
            first: Point::new(100.0, 200.0),
            second: Point::new(900.0, 700.0),
        };
        plot.scale = loricad_core::PlotScale::Custom {
            paper_units: 1.0,
            drawing_units: 20.0,
        };
        plot.rotation = loricad_core::PlotRotation::Degrees180;
        // A numeric scale is not the standard-scale bit; the paper's name is
        // what DXF derives from its size.
        plot.flags &= !loricad_core::plot_settings::flags::USE_STANDARD_SCALE;
        plot.canonical_media_name = "A3".into();
        original.set_model_plot(plot.clone());
        let encoded = write(&original).unwrap();
        let loaded = crate::dxf::read::read(&encoded.bytes).unwrap();
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let mut expected = plot;
        expected.flags |= loricad_core::plot_settings::flags::MODEL_TYPE;
        // Centred, it is written with its centring, as AutoCAD writes it: the
        // 40 × 25 mm window in the 412 × 287 mm printable area.
        expected.origin_mm = Point::new(186.0, 131.0);
        assert_eq!(loaded.document.model_plot(), &expected);
        let sheet = &loaded.document.layouts()[0].plot;
        assert_eq!(
            sheet.area,
            loricad_core::PlotArea::Layout,
            "the sheet's setup is its own"
        );
        assert_eq!(sheet.margins_mm, [0.0; 4]);
    }

    #[test]
    fn handles_are_unique_every_reference_resolves_and_the_seed_is_above_them_all() {
        let bytes = write(&drawing()).unwrap().bytes;
        let pairs = pairs(&bytes);
        let mut handles = HashSet::new();
        let mut max = 0;
        let mut seed = None;
        let mut in_seed = false;
        for (code, v) in &pairs {
            match code {
                9 => in_seed = v == "$HANDSEED",
                5 if in_seed => {
                    seed = u32::from_str_radix(v, 16).ok();
                    in_seed = false;
                }
                5 | 105 => {
                    assert!(handles.insert(v.clone()), "handle {v} used twice");
                    max = max.max(u32::from_str_radix(v, 16).unwrap());
                }
                _ => {}
            }
        }
        assert!(seed.unwrap() > max);
        for (code, v) in &pairs {
            if [330, 331, 340, 350, 390].contains(code) && v != "0" {
                assert!(
                    handles.contains(v),
                    "group {code} refers to missing handle {v}"
                );
            }
        }
        assert_eq!(pairs.last().unwrap(), &(0, "EOF".to_owned()));
    }

    /// AutoCAD refuses a 2000 file without `*Paper_Space` ("Missing Default
    /// entry Paper_Space in SymbolTable:BLOCK_RECORD"), so a drawing with no
    /// layouts is written with an empty one.
    #[test]
    fn a_drawing_with_no_layouts_is_written_with_a_paper_space_and_a_layout() {
        let mut doc = Document::default();
        let full = Ellipse::full(Point::new(1.0, 2.0), Point::new(3.0, 4.0), 0.25).unwrap();
        doc.add(Entity::Ellipse(full));
        assert!(doc.layouts().is_empty());
        let pairs = pairs(&write(&doc).unwrap().bytes);
        assert!(pairs.iter().any(|(c, v)| *c == 2 && v == "*Paper_Space"));
        let layouts = pairs
            .iter()
            .filter(|(c, v)| *c == 0 && v == "LAYOUT")
            .count();
        assert_eq!(layouts, 2, "Model and Layout1");
        assert!(pairs.iter().any(|(c, v)| *c == 1 && v == "Layout1"));
    }

    /// AutoCAD refuses a file whose Defpoints layer is plottable ("Invalid
    /// AcDbLayerTableRecord plot flag"), and a missing group 290 means
    /// plottable; other layers keep the default.
    #[test]
    fn the_defpoints_layer_is_written_not_plotted() {
        let mut doc = drawing();
        let id = doc.allocate_layer_id();
        doc.push_layer(Layer::new(id, "DEFPOINTS"));
        let pairs = pairs(&write(&doc).unwrap().bytes);
        fn layer<'a>(pairs: &'a Pairs, name: &str) -> &'a [(i32, String)] {
            let at = pairs
                .iter()
                .position(|(c, v)| *c == 2 && v == name)
                .unwrap();
            let start = pairs[..at].iter().rposition(|(c, _)| *c == 0).unwrap();
            object(pairs, "LAYER", start).unwrap().1
        }
        assert_eq!(value(layer(&pairs, "DEFPOINTS"), 290), Some("0"));
        assert_eq!(value(layer(&pairs, "Walls"), 290), None);
        assert_eq!(value(layer(&pairs, "0"), 290), None);
    }

    #[test]
    fn spaces_layouts_and_their_entities_are_where_autocad_puts_them() {
        let pairs = pairs(&write(&drawing()).unwrap().bytes);
        assert_eq!(pairs.iter().find(|(c, _)| *c == 1).unwrap().1, "AC1015");
        let names: Vec<&str> = pairs
            .iter()
            .filter(|(c, v)| *c == 2 && v.starts_with('*'))
            .map(|(_, v)| v.as_str())
            .collect();
        assert_eq!(
            names.iter().filter(|n| **n == "*Model_Space").count(),
            2,
            "record and block"
        );
        assert!(names.contains(&"*Paper_Space") && names.contains(&"*Paper_Space0"));
        // Each layout has a LAYOUT object, and the sheet size is in it.
        let model = object(&pairs, "LAYOUT", 0).unwrap().0;
        let plan = object(&pairs, "LAYOUT", model + 1).unwrap();
        assert_eq!(
            (value(plan.1, 44), value(plan.1, 45), value(plan.1, 71)),
            (Some("420"), Some("297"), Some("1"))
        );
        let detail = object(&pairs, "LAYOUT", plan.0 + 1).unwrap();
        assert_eq!(
            (value(detail.1, 44), value(detail.1, 71)),
            (Some("200"), Some("2"))
        );
        // Model entities carry no group 67; sheet entities do, and the second
        // sheet's are inside its block.
        let entities_at = pairs
            .iter()
            .position(|(c, v)| *c == 2 && v == "ENTITIES")
            .unwrap();
        let line = object(&pairs, "LINE", entities_at).unwrap();
        assert!(value(line.1, 67).is_none());
        let sheet_line = object(&pairs, "LINE", line.0 + 1).unwrap().1;
        assert_eq!(value(sheet_line, 67), Some("1"));
        let block_at = pairs
            .iter()
            .position(|(c, v)| *c == 2 && v == "*Paper_Space0")
            .unwrap();
        let circle = object(&pairs, "CIRCLE", block_at).unwrap();
        assert!(circle.0 < entities_at, "inside the BLOCKS section");
        assert_eq!(value(circle.1, 67), Some("1"));
    }

    #[test]
    fn viewports_keep_scale_lock_visibility_and_frozen_layers() {
        let pairs = pairs(&write(&drawing()).unwrap().bytes);
        let walls_record = {
            let at = pairs
                .iter()
                .position(|(c, v)| *c == 2 && v == "Walls")
                .unwrap();
            pairs[..at]
                .iter()
                .rev()
                .find(|(c, _)| *c == 5)
                .unwrap()
                .1
                .clone()
        };
        let mut found = Vec::new();
        let mut from = 0;
        while let Some((at, vp)) = object(&pairs, "VIEWPORT", from) {
            found.push(vp.to_vec());
            from = at + 1;
        }
        assert_eq!(found.len(), 4, "Plan: sheet-wide + two; Detail: sheet-wide");
        assert_eq!(
            found.iter().filter(|v| value(v, 69) == Some("1")).count(),
            2,
            "one sheet-wide per layout"
        );
        let main = found
            .iter()
            .find(|v| value(v, 69) == Some("2") && value(v, 68) == Some("2"))
            .unwrap();
        let off = found.iter().find(|v| value(v, 68) == Some("0")).unwrap();
        let number =
            |o: &[(i32, String)], code| -> f64 { value(o, code).unwrap().parse().unwrap() };
        assert!(
            (number(main, 41) / number(main, 45) - 0.02).abs() < 1e-12,
            "paper height over model height is the scale"
        );
        assert_eq!(value(main, 90), Some("16384"), "locked");
        let frozen: Vec<&str> = main
            .iter()
            .filter(|(c, _)| *c == 331)
            .map(|(_, v)| v.as_str())
            .collect();
        assert_eq!(frozen, [walls_record.as_str()]);
        assert_eq!(value(off, 68), Some("0"), "off");
        assert!(off.iter().all(|(c, _)| *c != 331));
    }

    #[test]
    fn an_independent_parser_accepts_it() {
        let bytes = write(&drawing()).unwrap().bytes;
        let parsed = dxf::Drawing::load(&mut std::io::Cursor::new(bytes)).expect("a valid DXF");
        assert!(parsed.layers().any(|l| l.name == "Walls"));
        // It reads the entities it knows (the model line and the sheet line).
        assert_eq!(
            parsed
                .entities()
                .filter(|e| matches!(e.specific, dxf::entities::EntityType::Line(_)))
                .count(),
            2
        );
    }

    #[test]
    fn colours_lineweights_and_widths_are_kept_in_r2000() {
        let mut doc = drawing();
        doc.add_with(
            Entity::Polyline {
                points: vec![Point::new(0.0, 0.0), Point::new(1.0, 0.0)],
                closed: false,
                bulges: vec![0.5, 0.0],
                widths: vec![(0.2, 0.2), (0.0, 0.0)],
            },
            Attributes {
                color: Attr::Set(Color::Rgb(1, 2, 3)),
                lineweight: Attr::Set(Lineweight(71)),
                ..Attributes::on_layer(LayerId::DEFAULT)
            },
        );
        let pairs = pairs(&write(&doc).unwrap().bytes);
        let (_, poly) = object(&pairs, "LWPOLYLINE", 0).unwrap();
        assert_eq!(value(poly, 420), Some("66051"), "true colour 0x010203");
        assert_eq!(
            value(poly, 370),
            Some("70"),
            "the nearest standard lineweight"
        );
        assert_eq!(value(poly, 42), Some("0.5"));
        assert_eq!(value(poly, 40), Some("0.2"));
    }

    #[test]
    fn by_block_is_written_and_read_back() {
        let mut doc = Document::default();
        doc.add_with(
            Entity::Line {
                start: Point::new(0.0, 0.0),
                end: Point::new(1.0, 0.0),
            },
            Attributes {
                color: Attr::ByBlock,
                linetype: Attr::ByBlock,
                lineweight: Attr::ByBlock,
                ..Attributes::on_layer(LayerId::DEFAULT)
            },
        );
        let bytes = write(&doc).unwrap().bytes;
        let pairs = pairs(&bytes);
        let (_, line) = object(&pairs, "LINE", 0).unwrap();
        assert_eq!(value(line, 62), Some("0"));
        assert_eq!(value(line, 6), Some("ByBlock"));
        assert_eq!(value(line, 370), Some("-2"));
        let back = crate::dxf::read::read(&bytes).unwrap();
        let attrs = &back.document.objects()[0].attrs;
        assert_eq!(
            (&attrs.color, &attrs.linetype, &attrs.lineweight),
            (&Attr::ByBlock, &Attr::ByBlock, &Attr::ByBlock)
        );
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    }

    #[test]
    fn construction_lines_and_rays_come_back_and_need_r2000() {
        let mut original = Document::default();
        let d = Point::new(0.6, 0.8);
        original.add(Entity::Xline {
            origin: Point::new(1.0, 2.0),
            direction: d,
        });
        original.add(Entity::Ray {
            origin: Point::new(-3.0, 4.0),
            direction: Point::new(0.0, -1.0),
        });
        let bytes = write(&original).unwrap().bytes;
        assert!(String::from_utf8_lossy(&bytes).contains("AC1015"));
        let back = crate::dxf::read::read(&bytes).unwrap().document;
        let kinds: Vec<_> = back.model_objects().map(|o| o.entity.clone()).collect();
        let want: Vec<_> = original.model_objects().map(|o| o.entity.clone()).collect();
        assert_eq!(kinds, want);
        assert!(back.bounds().is_none(), "they have no extents");
    }

    #[test]
    fn points_and_their_style_come_back() {
        let mut original = drawing();
        original.add(Entity::Point {
            at: Point::new(4.5, -1.0),
        });
        original.set_point_style(loricad_core::PointStyle {
            mode: 66,
            size: 2.5,
        });
        let back = crate::dxf::read::read(&write(&original).unwrap().bytes)
            .unwrap()
            .document;
        assert!(back.objects().iter().any(|o| o.entity
            == Entity::Point {
                at: Point::new(4.5, -1.0)
            }));
        assert_eq!(back.point_style(), original.point_style());
    }

    #[test]
    fn layers_frozen_in_paper_space_come_back_per_layout() {
        let mut original = drawing();
        let walls = original.layers()[1].id;
        let mut layouts = original.layouts().to_vec();
        layouts[1].set_paper_frozen(&[walls], true);
        original.set_layouts(layouts);
        let back = crate::dxf::read::read(&write(&original).unwrap().bytes)
            .unwrap()
            .document;
        let sheet = |name: &str| back.layouts().iter().find(|l| l.name == name).unwrap();
        let names = |ids: &[loricad_core::LayerId]| -> Vec<String> {
            let name = |id: &loricad_core::LayerId| back.layer(*id).unwrap().name.clone();
            ids.iter().map(name).collect()
        };
        assert_eq!(names(&sheet("Detail").paper_frozen), ["Walls"]);
        assert!(sheet("Plan").paper_frozen.is_empty());
        let plan = sheet("Plan").id;
        assert_eq!(names(&back.viewports(plan)[0].1.frozen), ["Walls"]);
    }

    #[test]
    fn what_we_write_reads_back_with_its_layouts() {
        let original = drawing();
        let back = crate::dxf::read::read(&write(&original).unwrap().bytes)
            .unwrap()
            .document;
        let names: Vec<_> = back.layouts().iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Plan", "Detail"]);
        let (plan, detail) = (&back.layouts()[0], &back.layouts()[1]);
        assert_eq!((plan.width, plan.height), (420.0, 297.0));
        assert_eq!((detail.width, detail.height), (200.0, 150.0));
        // The viewports: scale, place, lock, visibility and the frozen layer.
        let before = original.viewports(original.layouts()[0].id);
        let after = back.viewports(plan.id);
        assert_eq!(after.len(), 2);
        let walls = back.layers().iter().find(|l| l.name == "Walls").unwrap().id;
        for ((_, a), (_, b)) in before.iter().zip(&after) {
            assert_eq!((a.center, a.width, a.height), (b.center, b.width, b.height));
            assert!((a.scale - b.scale).abs() < 1e-9);
            assert_eq!(
                (a.view_center, a.locked, a.on),
                (b.view_center, b.locked, b.on)
            );
        }
        assert_eq!(after[0].1.frozen, [walls]);
        assert!(after[1].1.frozen.is_empty());
        // The off viewport keeps its layer and colour.
        let off = back.object(after[1].0).unwrap();
        assert_eq!(back.layer(off.attrs.layer).unwrap().name, "Viewports");
        assert_eq!(off.attrs.color, Attr::Set(Color::Rgb(0, 255, 0)));
        // What was drawn on each sheet besides its viewports, and in the model.
        let sheet = |layout: &Layout| -> Vec<Entity> {
            back.objects_of_layout(layout.id)
                .into_iter()
                .filter_map(|id| back.get(id).cloned())
                .filter(|e| !matches!(e, Entity::Viewport(_)))
                .collect()
        };
        assert_eq!(
            sheet(plan),
            [Entity::Line {
                start: Point::new(5.0, 5.0),
                end: Point::new(50.0, 5.0)
            }]
        );
        assert_eq!(
            sheet(detail),
            [Entity::Circle {
                center: Point::new(100.0, 75.0),
                radius: 30.0
            }]
        );
        assert_eq!(back.model_objects().count(), 1);
        assert_eq!(back.validate(), Ok(()));
    }

    #[test]
    fn ellipses_need_r2000_and_come_back_exactly() {
        let mut doc = Document::default();
        let full = Ellipse::full(Point::new(1.0, 2.0), Point::new(3.0, 4.0), 0.25).unwrap();
        let arc =
            Ellipse::new(Point::new(-5.0, 0.0), Point::new(0.0, 2.0), 1e-6, 5.5, 1.0).unwrap();
        doc.add(Entity::Ellipse(full));
        doc.add(Entity::Ellipse(arc));
        let encoded = write(&doc).unwrap();
        let bytes = encoded.bytes;
        assert!(String::from_utf8_lossy(&bytes).contains("AC1015"));
        let pairs = pairs(&bytes);
        let (_, first) = object(&pairs, "ELLIPSE", 0).unwrap();
        assert_eq!(value(first, 100), Some("AcDbEntity"));
        assert_eq!(value(first, 40), Some("0.25"));
        let parsed = dxf::Drawing::load(&mut std::io::Cursor::new(&bytes)).expect("a valid DXF");
        let found: Vec<dxf::entities::Ellipse> = parsed
            .entities()
            .filter_map(|e| match &e.specific {
                dxf::entities::EntityType::Ellipse(el) => Some(el.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].center.x, found[0].center.y), (1.0, 2.0));
        assert_eq!((found[0].major_axis.x, found[0].major_axis.y), (3.0, 4.0));
        assert_eq!(found[0].minor_axis_ratio, 0.25);
        assert_eq!(
            (found[1].start_parameter, found[1].end_parameter),
            (arc.start, arc.end)
        );
        let back = crate::dxf::read::read(&bytes).unwrap().document;
        let got: Vec<Entity> = back.model_objects().map(|o| o.entity.clone()).collect();
        assert_eq!(got, [Entity::Ellipse(full), Entity::Ellipse(arc)]);
        // R12 has no ellipse; it is refused rather than approximated.
        assert!(matches!(
            super::super::write::write_r12(&doc),
            Err(FileError::Unsupported(_))
        ));
    }

    #[test]
    fn splines_need_r2000_and_come_back_exactly() {
        let p = Point::new;
        let mut doc = Document::default();
        let fitted = Spline::from_fit_points(
            vec![p(0.0, 0.0), p(2.0, 3.0), p(5.0, 1.0), p(7.5, 2.25)],
            loricad_core::KnotParameterization::Chord,
        )
        .unwrap();
        let rational = Spline::new_nurbs(
            2,
            vec![p(1.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)],
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            Some(vec![1.0, 0.5f64.sqrt(), 1.0]),
            false,
            false,
        )
        .unwrap();
        let line =
            Spline::from_control_points(1, vec![p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0)]).unwrap();
        for s in [&fitted, &rational, &line] {
            doc.add(Entity::Spline(Box::new(s.clone())));
        }
        let encoded = write(&doc).unwrap();
        let bytes = encoded.bytes;
        assert!(String::from_utf8_lossy(&bytes).contains("AC1015"));
        let pairs = pairs(&bytes);
        let (at, first) = object(&pairs, "SPLINE", 0).unwrap();
        assert_eq!(value(first, 70), Some("8"), "planar");
        let (at, second) = object(&pairs, "SPLINE", at + 1).unwrap();
        assert_eq!(value(second, 70), Some("12"), "planar and rational");
        let (_, third) = object(&pairs, "SPLINE", at + 1).unwrap();
        assert_eq!(value(third, 70), Some("24"), "planar and linear");
        let parsed = dxf::Drawing::load(&mut std::io::Cursor::new(&bytes)).expect("a valid DXF");
        let found: Vec<dxf::entities::Spline> = parsed
            .entities()
            .filter_map(|e| match &e.specific {
                dxf::entities::EntityType::Spline(s) => Some(s.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(found.len(), 3);
        for (theirs, ours) in found.iter().zip([&fitted, &rational, &line]) {
            assert_eq!(theirs.degree_of_curve, i32::from(ours.degree));
            assert_eq!(theirs.knot_values, ours.knots);
            let points: Vec<Point> = theirs.control_points.iter().map(|q| p(q.x, q.y)).collect();
            assert_eq!(points, ours.control_points);
            assert_eq!(
                theirs.weight_values,
                ours.weights.clone().unwrap_or_default()
            );
        }
        assert_eq!(found[0].fit_points.len(), 4);
        // Our reader gets every value back; DXF has no place for how the
        // knots were spaced.
        let back = crate::dxf::read::read(&bytes).unwrap().document;
        let got: Vec<Entity> = back.model_objects().map(|o| o.entity.clone()).collect();
        let mut expected = fitted.clone();
        if let Some(fit) = &mut expected.fit {
            fit.parameterization = None;
        }
        assert_eq!(
            got,
            [
                Entity::Spline(Box::new(expected)),
                Entity::Spline(Box::new(rational)),
                Entity::Spline(Box::new(line))
            ]
        );
        // R12 has no spline; it is refused rather than approximated.
        assert!(matches!(
            super::super::write::write_r12(&doc),
            Err(FileError::Unsupported(_))
        ));
    }

    #[test]
    fn a_plain_drawing_keeps_its_lineweights_and_true_colours() {
        let mut document = Document::default();
        let id = document.allocate_layer_id();
        document.push_layer(loricad_core::Layer {
            color: Color::Rgb(12, 200, 99),
            lineweight: Lineweight(60),
            ..loricad_core::Layer::new(id, "Odd")
        });
        let encoded = write(&document).unwrap();
        assert!(String::from_utf8_lossy(&encoded.bytes).contains("AC1015"));
        assert!(encoded.notes.is_empty(), "{:?}", encoded.notes);
        let back = crate::dxf::read::read(&encoded.bytes).unwrap().document;
        let layer = back.layers().iter().find(|l| l.name == "Odd").unwrap();
        assert_eq!(layer.color, Color::Rgb(12, 200, 99));
        assert_eq!(layer.lineweight, Lineweight(60));
    }

    #[test]
    fn a_clip_boundary_round_trips_through_the_objects_section() {
        use std::sync::Arc;

        use loricad_core::{
            BlockDef, BlockEntity, BlockObjectId, Insert, XrefClip, XrefDef, XrefKind,
            XrefPathType, XrefReport,
        };

        let mut doc = Document::default();
        let root_id = doc.allocate_block_id();
        let root = Arc::new(BlockDef {
            id: root_id,
            name: "base".into(),
            base: Point::new(0.0, 0.0),
            description: String::new(),
            unit: Default::default(),
            entities: vec![BlockEntity::new(
                BlockObjectId(0),
                Entity::Line {
                    start: Point::new(0.0, 0.0),
                    end: Point::new(2.0, 0.0),
                },
                Attributes::on_layer(LayerId::DEFAULT),
            )],
            dynamic: None,
        });
        doc.push_block(root.clone());
        doc.set_xrefs(vec![XrefDef {
            block: root_id,
            path: "base.dwg".into(),
            path_type: XrefPathType::Relative,
            kind: XrefKind::Attach,
            unloaded: false,
            stamp: None,
            layers: Vec::new(),
            blocks: Vec::new(),
            clip: Some(XrefClip::new(vec![
                Point::new(0.0, -1.0),
                Point::new(1.5, -1.0),
                Point::new(1.5, 1.0),
                Point::new(0.0, 1.0),
            ])),
            report: XrefReport::default(),
        }]);
        doc.add(Entity::Insert(Box::new(Insert::new_xref(
            root,
            Point::default(),
        ))));
        doc.set_xclip_frame(1);
        doc.validate().unwrap();

        let bytes = write(&doc).unwrap().bytes;
        dxf::Drawing::load(&mut std::io::Cursor::new(bytes.clone())).expect("a valid DXF");
        let text = String::from_utf8_lossy(&bytes);
        // The dictionary is named right after the handle, or AutoCAD refuses
        // the file.
        let insert = text.split("\r\nINSERT\r\n").nth(1).unwrap();
        let mut lines = insert.split("\r\n").skip(2).map(str::trim);
        assert_eq!(lines.next(), Some("102"));
        assert_eq!(lines.next(), Some("{ACAD_XDICTIONARY"));
        for needed in ["ACAD_FILTER", "SPATIAL_FILTER", "$XCLIPFRAME"] {
            assert!(text.contains(needed), "{needed} is written");
        }
        let loaded = crate::dxf::read::read(&bytes).unwrap();
        assert!(
            loaded.warnings.iter().all(|w| !w.contains("clip boundary")),
            "{:?}",
            loaded.warnings
        );
        let clip = loaded.document.xrefs()[0]
            .clip
            .as_ref()
            .expect("the boundary came back");
        assert!(clip.enabled);
        assert_eq!(clip.boundary.len(), 4);
        assert!(
            (clip.boundary[2].x - 1.5).abs() < 1e-9,
            "{:?}",
            clip.boundary
        );
        assert_eq!(loaded.document.xclip_frame(), 1);
        loaded.document.validate().unwrap();
    }
}
