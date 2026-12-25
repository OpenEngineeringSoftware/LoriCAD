//! DIMENSION entities and the pieces around them: each dimension names an
//! anonymous block (`*D1`, `*D2`...) that holds its picture, and a DIMSTYLE
//! from the table, with the variables it overrides as extended data.
//!
//! Every kind is written; a dimension with a jog line is written as its
//! picture (see `dimensions::is_real`). An arc length and a jogged radius are
//! entities of their own, `ARC_DIMENSION` and `LARGE_RADIAL_DIMENSION`, with
//! the groups of a DIMENSION, as AutoCAD 2018 writes them, in a file of
//! AutoCAD 2007 or later with their classes. AutoCAD has opened, and drawn
//! again, horizontal, radius, diameter and three-point angular ones; the
//! others have only been through ezdxf, whose audit passes.

use std::f64::consts::TAU;

use loricad_core::{DimKind, DimText, Dimension, Document, Entity, Object, Point};

use super::{hex, Ids};
use crate::dxf::dimensions::has_own_entity;
use crate::dxf::dimstyle_codec::{codes, differences, text_of, xdata_code};
use crate::dxf::write::{finite, Out};
use crate::FileError;

/// The text of the style's DIMSTYLE record: AutoCAD's defaults with the
/// variables `style` keeps written over them.
pub(super) fn style_pairs(
    ids: &Ids,
    document: &Document,
    style: &loricad_core::DimStyle,
) -> Vec<(i32, String)> {
    let mut pairs: Vec<(i32, String)> = super::tables::DIMSTYLE
        .iter()
        .map(|(code, value)| (*code, (*value).to_owned()))
        .collect();
    let kept = codes(style).into_iter().map(|(c, v)| (c, text_of(&v)));
    for (code, text) in kept.chain(ids.arrows.of_style(style)) {
        match pairs.iter_mut().find(|(c, _)| *c == code) {
            Some(slot) => slot.1 = text,
            None => pairs.push((code, text)),
        }
    }
    if let Some(handle) = text_style(ids, document, style) {
        pairs.push((340, hex(handle)));
    }
    pairs
}

/// The handle of the text style `style` is written in (`DIMTXSTY`).
fn text_style(ids: &Ids, document: &Document, style: &loricad_core::DimStyle) -> Option<u32> {
    let mut all = document.text_styles().iter().zip(&ids.text_styles);
    all.find(|(t, _)| t.id == style.text_style).map(|(_, h)| *h)
}

/// The block a real dimension names: its picture, owned by `record`.
pub(super) fn block_pieces(object: &Object) -> Vec<Object> {
    // The dimension keeps its scale zone's scale, not the text in its picture.
    let attrs = loricad_core::Attributes {
        annotation_scale: None,
        ..object.attrs.clone()
    };
    object
        .dimension_picture()
        .unwrap_or_default()
        .iter()
        .map(|piece| Object::new(super::blocks::NO_OBJECT, piece.clone(), attrs.clone(), None))
        .collect()
}

fn point(out: &mut Out, code: i32, p: Point) -> Result<(), FileError> {
    out.point3(code, finite(p.x)?, finite(p.y)?, 0.0);
    Ok(())
}

/// An aligned dimension's line runs the way its points do.
fn line_angle(p1: Point, p2: Point, rotation: Option<f64>) -> f64 {
    rotation.unwrap_or_else(|| (p2.y - p1.y).atan2(p2.x - p1.x))
}

/// The entity `d` is written as.
pub(super) fn record_name(d: &Dimension) -> &'static str {
    match &d.kind {
        DimKind::ArcLength { .. } => "ARC_DIMENSION",
        DimKind::Radial { jog: Some(_), .. } => "LARGE_RADIAL_DIMENSION",
        _ => "DIMENSION",
    }
}

/// How many arc lengths and jogged radii the drawing is written with: those
/// in its blocks are written as pictures.
pub(super) fn own_entities(document: &Document) -> (usize, usize) {
    let count = |name: &str| {
        let objects = document.objects().iter().filter(|o| is_written(&o.entity));
        objects
            .filter(|o| matches!(&o.entity, Entity::Dimension(d) if record_name(d) == name))
            .count()
    };
    (count("ARC_DIMENSION"), count("LARGE_RADIAL_DIMENSION"))
}

/// The groups of a DIMENSION after the entity header, the way AutoCAD
/// orders them: the common part, then the kind's.
pub(super) fn entity(
    out: &mut Out,
    ids: &Ids,
    document: &Document,
    object: &Object,
    d: &Dimension,
) -> Result<(), FileError> {
    let Some((block, _)) = ids.dim_blocks.get(&object.id) else {
        return Err(FileError::Invalid("a dimension has no block".into()));
    };
    let Some(text) = d.text_anchor() else {
        return Err(FileError::Invalid("a dimension draws nothing".into()));
    };
    let (kind_flag, definition) = match &d.kind {
        DimKind::Linear {
            line_point,
            rotation,
            ..
        } => (i32::from(rotation.is_none()), *line_point),
        // 32, which AutoCAD sets on every dimension: the block is this one's.
        DimKind::Radial {
            center,
            jog: Some(_),
            ..
        } => (9 + 32, *center),
        DimKind::Radial {
            center,
            diameter: false,
            ..
        } => (4, *center),
        DimKind::Radial {
            center,
            chord_point,
            diameter: true,
            ..
        } => (
            3,
            Point::new(
                2.0 * center.x - chord_point.x,
                2.0 * center.y - chord_point.y,
            ),
        ),
        DimKind::Angular {
            arc_point,
            p2,
            lines,
            ..
        } => (
            if *lines { 2 } else { 5 },
            if *lines { *p2 } else { *arc_point },
        ),
        // The definition point is the origin of the system it measures in.
        DimKind::Ordinate { x_datum, frame, .. } => {
            (6 + if *x_datum { 64 } else { 0 }, frame.origin)
        }
        // The type of a three-point angle: the entity's name tells them apart.
        DimKind::ArcLength { arc_point, .. } => {
            (5 + 32, d.arc_point_over_arc().unwrap_or(*arc_point))
        }
    };
    let flags = kind_flag | if d.text_pos.is_some() { 128 } else { 0 };
    out.pair(100, "AcDbDimension");
    out.pair(2, block);
    point(out, 10, definition)?;
    point(out, 11, text)?;
    out.pair(70, flags);
    out.pair(71, 5);
    // The reader tells by it which of the two arcs between its ends an arc
    // length is of.
    if let Some(measured) = d.measurement().filter(|_| has_own_entity(d)) {
        out.pair(42, finite(measured)?);
    }
    match &d.text {
        DimText::Measured => {}
        DimText::Hidden => out.pair(1, " "),
        DimText::Custom(text) => out.pair(1, text),
    }
    out.pair(3, &d.style.name);
    // The oblique angle is a common group: AutoCAD refuses a 52 inside the
    // aligned dimension's own part ("Unexpected DXF group code: 52").
    if let DimKind::Linear {
        p1,
        p2,
        rotation,
        oblique: Some(oblique),
        ..
    } = &d.kind
    {
        // Measured from the dimension line.
        let line = line_angle(*p1, *p2, *rotation);
        out.pair(52, finite((oblique - line).rem_euclid(TAU).to_degrees())?);
    }
    if let Some(angle) = d.text_angle {
        out.pair(53, finite(angle.rem_euclid(TAU).to_degrees())?);
    }
    // The horizontal direction: the negative of the system's turn.
    if let DimKind::Ordinate { frame, .. } = &d.kind {
        if frame.angle != 0.0 {
            out.pair(51, finite((-frame.angle).rem_euclid(TAU).to_degrees())?);
        }
    }
    match &d.kind {
        DimKind::Linear {
            p1, p2, rotation, ..
        } => {
            out.pair(100, "AcDbAlignedDimension");
            point(out, 13, *p1)?;
            point(out, 14, *p2)?;
            let line = line_angle(*p1, *p2, *rotation);
            out.pair(50, finite(line.rem_euclid(TAU).to_degrees())?);
            if rotation.is_some() {
                out.pair(100, "AcDbRotatedDimension");
            }
        }
        DimKind::Radial {
            chord_point,
            jog: Some((shown, at)),
            ..
        } => {
            out.pair(100, "AcDbRadialDimensionLarge");
            point(out, 13, *shown)?;
            point(out, 14, *at)?;
            point(out, 15, *chord_point)?;
            out.pair(40, 0.0);
        }
        DimKind::Radial {
            chord_point,
            leader_length,
            diameter,
            ..
        } => {
            out.pair(
                100,
                if *diameter {
                    "AcDbDiametricDimension"
                } else {
                    "AcDbRadialDimension"
                },
            );
            point(out, 15, *chord_point)?;
            out.pair(40, finite(*leader_length)?);
        }
        DimKind::Angular {
            vertex,
            p1,
            p2,
            arc_point,
            lines,
        } => {
            if *lines {
                out.pair(100, "AcDb2LineAngularDimension");
                point(out, 13, *vertex)?;
                point(out, 14, *p1)?;
                point(out, 15, *vertex)?;
                point(out, 16, *arc_point)?;
            } else {
                out.pair(100, "AcDb3PointAngularDimension");
                point(out, 13, *p1)?;
                point(out, 14, *p2)?;
                point(out, 15, *vertex)?;
            }
        }
        DimKind::Ordinate {
            feature,
            leader_end,
            ..
        } => {
            out.pair(100, "AcDbOrdinateDimension");
            point(out, 13, *feature)?;
            point(out, 14, *leader_end)?;
        }
        DimKind::ArcLength {
            center,
            start,
            end,
            leader,
            ..
        } => {
            let angle = |p: &Point| (p.y - center.y).atan2(p.x - center.x).rem_euclid(TAU);
            out.pair(100, "AcDbArcDimension");
            point(out, 13, *start)?;
            point(out, 14, *end)?;
            point(out, 15, *center)?;
            // Not a part of an arc (70); its angles; whether it has a leader
            // (71), whose points AutoCAD always gives as the arc's ends.
            out.pair(70, 0);
            out.pair(40, finite(angle(start))?);
            out.pair(41, finite(angle(end))?);
            out.pair(71, i32::from(*leader));
            point(out, 16, *start)?;
            point(out, 17, *end)?;
        }
    }
    overrides(out, ids, document, d);
    Ok(())
}

/// The variables the dimension has changed from the style it names, as
/// `ACAD` / `DSTYLE` extended data.
fn overrides(out: &mut Out, ids: &Ids, document: &Document, d: &Dimension) {
    let base = document
        .dim_style_named(&d.style.name)
        .cloned()
        .unwrap_or_default();
    let changed = differences(&d.style, &base);
    let text_style = (d.style.text_style != base.text_style)
        .then(|| text_style(ids, document, &d.style))
        .flatten();
    let arrows = ids.arrows.changes(&d.style, &base);
    if changed.is_empty() && arrows.is_empty() && text_style.is_none() {
        return;
    }
    out.pair(1001, "ACAD");
    out.pair(1000, "DSTYLE");
    out.pair(1002, "{");
    for (code, value) in changed {
        out.pair(1070, code);
        out.pair(xdata_code(&value), text_of(&value));
    }
    for (code, kind, value) in arrows {
        out.pair(1070, code);
        out.pair(kind, value);
    }
    if let Some(handle) = text_style {
        out.pair(1070, 340);
        out.pair(1005, hex(handle));
    }
    out.pair(1002, "}");
}

/// Whether an object is a dimension this module writes.
pub(super) fn is_written(entity: &Entity) -> bool {
    matches!(entity, Entity::Dimension(d) if crate::dxf::dimensions::is_real(d))
}

/// The `*D` names of the drawing's real dimensions, in object order.
pub(super) fn block_names(document: &Document) -> Vec<(loricad_core::EntityId, String)> {
    document
        .objects()
        .iter()
        .filter(|o| is_written(&o.entity))
        .enumerate()
        .map(|(i, o)| (o.id, format!("*D{}", i + 1)))
        .collect()
}

#[cfg(test)]
mod own_entity_tests;

#[cfg(test)]
mod tests {
    use loricad_core::{AngleFormat, DimStyle, Layer};

    use super::*;
    use crate::dxf::read;
    use crate::dxf::write2000;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    /// AutoCAD stops reading with "Unexpected DXF group code: 52" when the
    /// oblique angle is written inside the aligned dimension's own part.
    #[test]
    fn the_oblique_angle_is_a_common_group_before_the_aligned_part() {
        let style = DimStyle::default();
        let mut slanted = Dimension::linear(p(40.0, 0.0), p(70.0, 0.0), p(55.0, 10.0), 0.0, &style);
        if let DimKind::Linear { oblique, .. } = &mut slanted.kind {
            *oblique = Some(1.2);
        }
        let mut doc = Document::default();
        doc.add(Entity::Dimension(Box::new(slanted)));
        let bytes = write2000::write(&doc).unwrap().bytes;
        let text = String::from_utf8(bytes).unwrap().replace('\r', "");
        let lines: Vec<&str> = text.lines().collect();
        let at = |code: &str, value: Option<&str>| {
            lines.chunks(2).position(|c| {
                c[0].trim() == code && value.is_none_or(|v| c.get(1).is_some_and(|x| *x == v))
            })
        };
        let aligned = at("100", Some("AcDbAlignedDimension")).unwrap();
        let oblique = lines
            .chunks(2)
            .position(|c| c[0].trim() == "52")
            .expect("an oblique angle");
        assert!(oblique < aligned, "52 comes before the aligned part");
    }

    fn all_kinds() -> Vec<Dimension> {
        let style = DimStyle::default();
        let mut linear = Dimension::linear(p(0.0, 0.0), p(30.0, 10.0), p(15.0, 20.0), 0.5, &style);
        linear.text = DimText::Custom("<> TYP".to_owned());
        let mut aligned = Dimension::aligned(p(0.0, 0.0), p(30.0, 10.0), p(5.0, -8.0), &style);
        aligned.text_pos = Some(p(40.0, -12.0));
        aligned.text_angle = Some(0.25);
        let mut slanted = Dimension::linear(p(40.0, 0.0), p(70.0, 0.0), p(55.0, 10.0), 0.0, &style);
        if let DimKind::Linear { oblique, .. } = &mut slanted.kind {
            *oblique = Some(1.2);
        }
        let mut hidden = Dimension::radius(p(100.0, 0.0), p(110.0, 0.0), &style);
        hidden.text = DimText::Hidden;
        // Typed words are multiline text contents, as AutoCAD files them:
        // underline, a line break and a sign written as `\U+`.
        let mut formatted = Dimension::diameter(p(100.0, 30.0), p(100.0, 40.0), &style);
        formatted.text = DimText::Custom("{\\L<>}\\P4 TROUS ±0,1".to_owned());
        vec![
            linear,
            aligned,
            slanted,
            hidden,
            formatted,
            Dimension::angular(
                p(0.0, 50.0),
                p(20.0, 50.0),
                p(0.0, 70.0),
                p(14.0, 64.0),
                false,
                &style,
            ),
            Dimension::angular(
                p(50.0, 50.0),
                p(70.0, 50.0),
                p(70.0, 70.0),
                p(65.0, 53.0),
                true,
                &style,
            ),
            Dimension::ordinate(p(30.0, 80.0), p(30.0, 95.0), true, &style),
            Dimension::ordinate(p(30.0, 80.0), p(50.0, 80.0), false, &style),
        ]
    }

    fn read_back(document: &Document) -> Document {
        let bytes = write2000::write(document).unwrap().bytes;
        read::read(&bytes).unwrap().document
    }

    fn near(a: Point, b: Point) -> bool {
        (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
    }

    #[test]
    fn every_kind_comes_back_with_its_points_text_and_style() {
        let mut document = Document::default();
        let styled = DimStyle {
            text_height: 4.0,
            precision: 3,
            angle_format: AngleFormat::DecimalDegrees,
            angle_precision: 1,
            ..DimStyle::default()
        };
        document.set_dim_style(styled);
        let wanted = all_kinds();
        for d in &wanted {
            document.add(Entity::Dimension(Box::new(d.clone())));
        }
        let back = read_back(&document);
        let got: Vec<Dimension> = back
            .objects()
            .iter()
            .filter_map(|o| match &o.entity {
                Entity::Dimension(d) => Some((**d).clone()),
                _ => None,
            })
            .collect();
        assert_eq!(got.len(), wanted.len());
        for (got, want) in got.iter().zip(&wanted) {
            assert_eq!(
                std::mem::discriminant(&got.kind),
                std::mem::discriminant(&want.kind)
            );
            assert!(
                got.points()
                    .iter()
                    .zip(want.points())
                    .all(|(a, b)| near(*a, b)),
                "{want:?}"
            );
            assert_eq!(got.text, want.text);
            assert_eq!(got.text_pos.is_some(), want.text_pos.is_some());
            let moved = got.text_pos.zip(want.text_pos);
            assert!(moved.is_none_or(|(a, b)| near(a, b)), "{want:?}");
            assert_eq!(got.text_angle.is_some(), want.text_angle.is_some());
            assert!((got.measurement().unwrap() - want.measurement().unwrap()).abs() < 1e-9);
            // They were made in the default style, which the file's table
            // does not have; the dimensions carry the difference.
            assert_eq!(got.style.text_height, want.style.text_height);
        }
    }

    #[test]
    fn the_style_table_and_a_dimensions_overrides_survive() {
        let mut document = Document::default();
        let mut big = DimStyle {
            name: "Big".to_owned(),
            text_height: 6.0,
            arrow: loricad_core::Arrow::Tick,
            ..DimStyle::default()
        };
        document.set_dim_style(big.clone());
        let mut d = Dimension::aligned(p(0.0, 0.0), p(10.0, 0.0), p(0.0, 5.0), &big);
        d.style.precision = 0;
        document.add(Entity::Dimension(Box::new(d)));
        let back = read_back(&document);
        assert!(back.dim_style_named("Big").is_some());
        assert_eq!(
            back.dim_styles()[0].name,
            "Standard",
            "Standard stays first"
        );
        big.name = "Big".to_owned();
        let Entity::Dimension(got) = &back.objects()[0].entity else {
            panic!("a dimension");
        };
        assert_eq!(got.style.name, "Big");
        assert_eq!(got.style.text_height, 6.0);
        assert_eq!(got.style.arrow, loricad_core::Arrow::Tick);
        assert_eq!(got.style.precision, 0, "the override came back");
        assert_eq!(got.label(), "10");
    }

    #[test]
    fn the_text_style_of_a_style_and_of_one_dimension_survive() {
        let mut document = Document::default();
        let arial = document.allocate_text_style_id();
        document.push_text_style(loricad_core::TextStyle::new(arial, "Arial"));
        let standard = loricad_core::TextStyleId::STANDARD;
        let mut plans = DimStyle {
            name: "Plans".to_owned(),
            text_style: arial,
            ..DimStyle::default()
        };
        document.set_dim_style(plans.clone());
        for text_style in [arial, standard] {
            plans.text_style = text_style;
            let d = Dimension::aligned(p(0.0, 0.0), p(10.0, 0.0), p(0.0, 5.0), &plans);
            document.add(Entity::Dimension(Box::new(d)));
        }
        let back = read_back(&document);
        let names: Vec<_> = back
            .objects()
            .iter()
            .filter_map(|o| match &o.entity {
                Entity::Dimension(d) => back.text_style(d.style.text_style),
                _ => None,
            })
            .map(|t| t.name.as_str())
            .collect();
        assert_eq!(names, ["Arial", "Standard"]);
    }

    #[test]
    fn a_dimension_keeps_its_layer_and_its_block_is_anonymous() {
        let mut document = Document::default();
        let layer = document.allocate_layer_id();
        document.push_layer(Layer::new(layer, "Dims"));
        document.add_with(
            Entity::Dimension(Box::new(all_kinds().remove(0))),
            loricad_core::Attributes::on_layer(layer),
        );
        let text = String::from_utf8(write2000::write(&document).unwrap().bytes).unwrap();
        assert!(text.contains("AcDbDimension"));
        assert!(text.contains("*D1"));
        let back = read_back(&document);
        let object = &back.objects()[0];
        assert_eq!(back.layer(object.attrs.layer).unwrap().name, "Dims");
    }
}
