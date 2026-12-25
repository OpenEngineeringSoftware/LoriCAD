//! Block references and their attributes as R2000 entities: `INSERT` with
//! group 66 = 1, one `ATTRIB` owned by it for each attribute, and `SEQEND`;
//! and `ATTDEF`.
//!
//! An `ATTRIB` is written where it is drawn (the insert's transform applied
//! to the block's coordinates), unmirrored, in the normal plane. For text
//! that is justified, the first point is where its baseline starts and the
//! second the point it is justified at. A multiline one carries its value in an
//! embedded text (`attribute_lines`).

use loricad_core::arc;
use loricad_core::block::{
    shown_contents, AttributeDefinition, AttributeFlags, AttributeText, FieldText, TextHorizontal,
    TextVertical,
};
use loricad_core::{Document, EntityId, Insert, Object, SingleLineText};

use super::attribute_lines::embedded;
use super::entities::entity_head;
use super::text::first_point;
use super::{Handles, Ids};
use crate::dxf::write::{dxf_name, finite, Out};
use crate::FileError;

fn across(t: &AttributeText) -> i32 {
    match t.horizontal {
        TextHorizontal::Left => 0,
        TextHorizontal::Center => 1,
        TextHorizontal::Right => 2,
    }
}

fn down(t: &AttributeText) -> i32 {
    match t.vertical {
        TextVertical::Baseline => 0,
        TextVertical::Bottom => 1,
        TextVertical::Middle => 2,
        TextVertical::Top => 3,
    }
}

/// The `AcDbText` part both records share.
fn text_part(
    out: &mut Out,
    document: &Document,
    t: &AttributeText,
    value: &str,
) -> Result<(), FileError> {
    let (x, y) = (finite(t.position.x)?, finite(t.position.y)?);
    out.pair(100, "AcDbText");
    let first = if t.lines.is_some() {
        t.position
    } else {
        let mut line = SingleLineText::new(t.position, t.height, value, t.style);
        line.placement = t.clone();
        first_point(document, &line)
    };
    out.point3(10, finite(first.x)?, finite(first.y)?, 0.0);
    out.pair(40, finite(t.height)?);
    out.pair(1, value);
    if t.rotation != 0.0 {
        out.pair(50, finite(arc::normalize(t.rotation).to_degrees())?);
    }
    if t.width_factor != 1.0 {
        out.pair(41, finite(t.width_factor)?);
    }
    if t.oblique != 0.0 {
        out.pair(51, finite(t.oblique.to_degrees())?);
    }
    let style = document
        .text_style(t.style)
        .map_or_else(|| "Standard".to_owned(), |s| dxf_name(&s.name));
    out.pair(7, style);
    if t.generation_flags != 0 {
        out.pair(71, i32::from(t.generation_flags));
    }
    let (h, v) = (across(t), down(t));
    if h != 0 {
        out.pair(72, h);
    }
    // AutoCAD places multiline text by this point whatever its
    // justification.
    if h != 0 || v != 0 || t.lines.is_some() {
        out.point3(11, x, y, 0.0);
    }
    Ok(())
}

/// The part after the text: tag, modes, length, vertical alignment, lock.
fn attribute_part(
    out: &mut Out,
    tag: &str,
    flags: AttributeFlags,
    length: u16,
    t: &AttributeText,
    lock: bool,
) {
    out.pair(2, tag);
    out.pair(70, i32::from(flags.0));
    if length != 0 {
        out.pair(73, i32::from(length));
    }
    if down(t) != 0 {
        out.pair(74, down(t));
    }
    // AutoCAD writes the lock of a multiline attribute either way.
    if lock || t.lines.is_some() {
        out.pair(280, i32::from(lock));
    }
}

/// What the single-line text holds: the value, or nothing for a multiline
/// one, whose value is in its embedded text.
fn single_line_value(t: &AttributeText, value: &FieldText) -> String {
    match t.lines {
        Some(_) => String::new(),
        None => value.display(),
    }
}

/// The version 280 AutoCAD writes after the subclass of a multiline
/// attribute.
fn version(out: &mut Out, t: &AttributeText) {
    if t.lines.is_some() {
        out.pair(280, 0);
    }
}

/// The body of an `ATTDEF` (its head is already written).
pub(super) fn attribute_definition(
    out: &mut Out,
    document: &Document,
    d: &AttributeDefinition,
) -> Result<(), FileError> {
    let value = single_line_value(&d.text, &d.default_value);
    text_part(out, document, &d.text, &value)?;
    out.pair(100, "AcDbAttributeDefinition");
    version(out, &d.text);
    out.pair(3, &d.prompt);
    attribute_part(
        out,
        &d.tag,
        d.flags,
        d.field_length,
        &d.text,
        d.lock_position,
    );
    let contents = shown_contents(&d.default_value);
    embedded(out, document, &d.text, &contents, true)?;
    crate::dxf::attribute_numbering::write(out, d);
    Ok(())
}

/// An `INSERT` with its attributes.
pub(super) fn insert(
    out: &mut Out,
    h: &mut Handles,
    ids: &Ids,
    document: &Document,
    (object, insert): (&Object, &Insert),
    owner: u32,
    paper: bool,
) -> Result<(), FileError> {
    let head = (object.id, &object.attrs);
    let handle = entity_head(out, h, ids, document, head, "INSERT", owner, paper);
    out.pair(100, "AcDbBlockReference");
    if !insert.attributes.is_empty() {
        out.pair(66, 1);
    }
    out.pair(2, &insert.block.name);
    out.point3(
        10,
        finite(insert.insertion.x)?,
        finite(insert.insertion.y)?,
        0.0,
    );
    out.pair(41, finite(insert.scale_x)?);
    out.pair(42, finite(insert.scale_y)?);
    out.pair(43, 1.0);
    if insert.rotation != 0.0 {
        out.pair(50, finite(arc::normalize(insert.rotation).to_degrees())?);
    }
    if insert.attributes.is_empty() {
        return Ok(());
    }
    // No object has this id, so nothing is looked up under it.
    let none = EntityId(u64::MAX);
    for r in &insert.attributes {
        let attrs = insert.attribute_attributes(r, &object.attrs);
        entity_head(
            out,
            h,
            ids,
            document,
            (none, &attrs),
            "ATTRIB",
            handle,
            paper,
        );
        let text = insert.attribute_text_in_drawing(&r.text);
        text_part(out, document, &text, &single_line_value(&text, &r.value))?;
        out.pair(100, "AcDbAttribute");
        version(out, &text);
        attribute_part(out, &r.tag, r.flags, r.field_length, &text, r.lock_position);
        embedded(out, document, &text, &shown_contents(&r.value), false)?;
    }
    entity_head(out, h, ids, document, head, "SEQEND", handle, paper);
    Ok(())
}

#[cfg(test)]
mod tests {
    use loricad_core::{Point, TextStyleId};

    use super::*;

    /// Groups 10, 20, 11 and 21 of an attribute's text part.
    fn points(t: &AttributeText, value: &str) -> [f64; 4] {
        let mut out = Out::new();
        text_part(&mut out, &Document::default(), t, value).unwrap();
        let lines: Vec<&str> = out.text.split("\r\n").collect();
        [10, 20, 11, 21].map(|code: i32| {
            let pairs = &mut lines.as_chunks::<2>().0.iter();
            let found = pairs.find(|[c, _]| c.trim().parse() == Ok(code));
            found.unwrap()[1].trim().parse().unwrap()
        })
    }

    #[test]
    fn a_justified_attribute_has_the_start_of_its_baseline() {
        let mut t = AttributeText::new(Point::new(50.0, 9.0), 7.0, TextStyleId::STANDARD);
        t.horizontal = TextHorizontal::Center;
        t.vertical = TextVertical::Middle;
        let [x, y, ax, ay] = points(&t, "123456");
        assert_eq!([ax, ay], [50.0, 9.0]);
        assert!((y - 5.5).abs() < 1e-6, "half its height down: {y}");
        assert!(x < 40.0, "half its width to the left: {x}");

        t.horizontal = TextHorizontal::Right;
        let [right, ..] = points(&t, "123456");
        assert!((right - 50.0 - 2.0 * (x - 50.0)).abs() < 1e-6, "{right}");

        t.rotation = std::f64::consts::FRAC_PI_2;
        let [x, y, ..] = points(&t, "123456");
        assert!((x - 53.5).abs() < 1e-6 && y < 0.0, "turned: {x}, {y}");
    }

    #[test]
    fn an_empty_justified_attribute_is_written() {
        let mut t = AttributeText::new(Point::new(1.0, 2.0), 2.5, TextStyleId::STANDARD);
        t.horizontal = TextHorizontal::Center;
        let [x, y, ..] = points(&t, "");
        assert!((x - 1.0).abs() < 2.5 && (y - 2.0).abs() < 1e-6, "{x}, {y}");
    }
}
