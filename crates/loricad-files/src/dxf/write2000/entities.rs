//! Viewports and drawing objects as R2000 entities.

use loricad_core::{arc, Attr, Attributes, Document, Entity, EntityId, Layout, Object, Viewport};

use super::colours::object_groups;
use super::{hex, weight_code, Handles, Ids};
use crate::dxf::write::{dxf_layer_name, finite, Out};
use crate::FileError;

/// The sheet-wide viewport AutoCAD keeps first in a layout, and `made_up`,
/// the viewport of a sheet the drawing does not have (see `sheets`). The
/// drawing's own viewports are objects of the sheet (`write_viewport`).
pub(super) fn write_viewports(
    out: &mut Out,
    h: &mut Handles,
    ids: &Ids,
    layout: &Layout,
    index: usize,
    made_up: Option<&Viewport>,
) -> Result<(), FileError> {
    let owner = ids.records[index];
    // The paper on the sheet: the page as it is read, its printable corner
    // at the origin.
    let (w, hgt) = layout.page_size();
    let corner = layout.printable_corner();
    let middle = loricad_core::Point::new(w / 2.0 - corner.x, hgt / 2.0 - corner.y);
    let head = |out: &mut Out, handle: u32| {
        out.pair(0, "VIEWPORT");
        out.pair(5, hex(handle));
        out.pair(330, hex(owner));
        out.pair(100, "AcDbEntity");
        out.pair(67, 1);
        out.pair(8, 0);
    };
    let sheet = Viewport {
        center: middle,
        width: w * 1.1,
        height: hgt * 1.1,
        view_center: middle,
        scale: 1.0,
        locked: false,
        on: true,
        // AutoCAD keeps the paper space's frozen layers here.
        frozen: layout.paper_frozen.clone(),
        ccs: loricad_core::Ccs::WORLD,
        twist: 0.0,
        clip: None,
        given_scale: None,
    };
    head(out, ids.overall[index]);
    body(out, ids, &sheet, (1, 1), (557_088, None))?;
    if let Some(v) = made_up {
        head(out, h.next());
        body(out, ids, v, (2, 2), (0, None))?;
    }
    Ok(())
}

/// A viewport of the drawing, after its head: numbered from 2 in the order
/// of its sheet, as AutoCAD does after the sheet-wide one.
fn write_viewport(
    out: &mut Out,
    ids: &Ids,
    document: &Document,
    object: &Object,
    v: &Viewport,
) -> Result<(), FileError> {
    let layout = object.layout.unwrap_or(loricad_core::LayoutId(0));
    let place = document
        .viewports(layout)
        .iter()
        .position(|(id, _)| *id == object.id)
        .unwrap_or(0);
    let id = i32::try_from(place + 2).unwrap_or(2);
    let status = if v.on { id } else { 0 };
    let flags = if v.locked { 0x4000 } else { 0 } | if v.on { 0 } else { 0x2_0000 };
    // A clipped viewport's rectangle is its outline's box, as in AutoCAD.
    match ids.outlines.viewports.get(&object.id) {
        Some(&(_, outline)) => {
            let (window, _) = document.viewport_window(layout, v);
            body(out, ids, &window, (status, id), (flags, Some(outline)))
        }
        None => body(out, ids, v, (status, id), (flags, None)),
    }
}

/// What follows a `VIEWPORT`'s head: its window, view and settings.
fn body(
    out: &mut Out,
    ids: &Ids,
    v: &Viewport,
    (status, id): (i32, i32),
    (flags, outline): (i32, Option<u32>),
) -> Result<(), FileError> {
    out.pair(100, "AcDbViewport");
    out.point3(10, finite(v.center.x)?, finite(v.center.y)?, 0.0);
    out.pair(40, finite(v.width)?);
    out.pair(41, finite(v.height)?);
    out.pair(68, status);
    out.pair(69, id);
    // The view centre in the view's own axes, which the twist turns.
    let (s, c) = v.twist.sin_cos();
    let (x, y) = (v.view_center.x, v.view_center.y);
    out.pair(12, finite(x * c - y * s)?);
    out.pair(22, finite(x * s + y * c)?);
    out.pair(13, 0.0);
    out.pair(23, 0.0);
    out.pair(14, 10.0);
    out.pair(24, 10.0);
    out.pair(15, 10.0);
    out.pair(25, 10.0);
    out.point3(16, 0.0, 0.0, 1.0);
    out.point3(17, 0.0, 0.0, 0.0);
    out.pair(42, 50.0);
    out.pair(43, 0.0);
    out.pair(44, 0.0);
    out.pair(45, finite(v.height / v.scale)?);
    out.pair(50, 0.0);
    out.pair(51, finite(v.twist.to_degrees())?);
    out.pair(72, 100);
    for layer in &v.frozen {
        if let Some(handle) = ids.layers.get(layer) {
            out.pair(331, hex(*handle));
        }
    }
    // A non-rectangular viewport's outline object.
    if let Some(outline) = outline {
        out.pair(340, hex(outline));
    }
    out.pair(90, flags | if outline.is_some() { 0x1_0000 } else { 0 });
    out.pair(1, "");
    out.pair(281, 0);
    // The viewport keeps its own coordinate system (UCSVP) when it has one.
    out.pair(71, i32::from(!v.ccs.is_world()));
    out.pair(74, 0);
    crate::dxf::ccs::write_axes(out, 110, v.ccs);
    out.pair(79, 0);
    out.pair(146, 0.0);
    Ok(())
}

/// The start of an entity: its kind, handle, owner, layer and properties.
/// Returns the handle (an `INSERT`'s attributes are owned by it).
#[allow(clippy::too_many_arguments)]
pub(super) fn entity_head(
    out: &mut Out,
    h: &mut Handles,
    ids: &Ids,
    document: &Document,
    (id, attrs): (EntityId, &Attributes),
    kind: &str,
    owner: u32,
    paper: bool,
) -> u32 {
    let layer = document
        .layer(attrs.layer)
        .map_or_else(|| "0".to_owned(), |l| dxf_layer_name(document, l));
    out.pair(0, kind);
    let drawing_object =
        kind != "SEQEND" && (owner == ids.model_record || ids.records.contains(&owner));
    let group_handle = drawing_object
        .then(|| ids.groups.entities.get(&id).copied())
        .flatten();
    let handle = group_handle
        .or_else(|| {
            (kind != "SEQEND")
                .then(|| {
                    ids.annotations
                        .get(&id)
                        .copied()
                        .or_else(|| ids.clip_handles(id).map(|handles| handles.insert))
                        .or_else(|| ids.outlines.objects.get(&id).map(|o| o.0))
                        .or_else(|| ids.images.entity(id))
                        .or_else(|| ids.scales.viewport(id))
                })
                .flatten()
        })
        .unwrap_or_else(|| h.next());
    out.pair(5, hex(handle));
    super::clip::extension(out, ids, id, kind);
    ids.scales.extension(out, id);
    let shapes = drawing_object
        .then(|| ids.outlines.objects.get(&id).map(|o| o.1))
        .flatten();
    if group_handle.is_some() || shapes.is_some() {
        ids.groups.reactors(out, id, shapes);
    }
    out.pair(330, hex(owner));
    out.pair(100, "AcDbEntity");
    if paper {
        out.pair(67, 1);
    }
    out.pair(8, &layer);
    match &attrs.linetype {
        Attr::Set(id) => out.pair(6, crate::dxf::linetypes::name_for(document, *id)),
        Attr::ByBlock => out.pair(6, "ByBlock"),
        Attr::ByLayer => {}
    }
    if attrs.linetype_scale != 1.0 {
        out.pair(48, attrs.linetype_scale);
    }
    let (index, true_color) = object_groups(&attrs.color);
    if let Some(index) = index {
        out.pair(62, index);
    }
    match attrs.lineweight {
        Attr::Set(weight) => out.pair(370, weight_code(weight)),
        Attr::ByBlock => out.pair(370, -2),
        Attr::ByLayer => {}
    }
    if let Some(rgb) = true_color {
        out.pair(420, rgb);
    }
    handle
}

/// One drawing object as an entity owned by `owner`; `paper` marks sheet entities (group 67).
pub(super) fn write_object(
    out: &mut Out,
    h: &mut Handles,
    ids: &Ids,
    document: &Document,
    object: &Object,
    owner: u32,
    paper: bool,
) -> Result<(), FileError> {
    let head = |out: &mut Out, h: &mut Handles, kind: &str| {
        entity_head(
            out,
            h,
            ids,
            document,
            (object.id, &object.attrs),
            kind,
            owner,
            paper,
        )
    };
    match &object.entity {
        Entity::Dimension(d) => {
            head(out, h, super::dimension::record_name(d));
            super::dimension::entity(out, ids, document, object, d)?;
        }
        Entity::Insert(i) => {
            super::insert::insert(out, h, ids, document, (object, i), owner, paper)?
        }
        Entity::AttributeDefinition(d) => {
            head(out, h, "ATTDEF");
            super::insert::attribute_definition(out, document, d)?;
        }
        Entity::Table(t) => {
            head(out, h, "ACAD_TABLE");
            super::table::entity(out, ids, document, object, t)?;
        }
        Entity::Leader(l) => {
            head(out, h, "LEADER");
            super::leader::entity(out, ids, document, (l, &object.attrs))?;
        }
        Entity::MLeader(m) => {
            head(out, h, "MULTILEADER");
            super::mleader::entity(out, ids, document, m)?;
        }
        Entity::MText(text) => {
            head(out, h, "MTEXT");
            super::text::mtext(out, ids.version, document, text)?;
        }
        Entity::Text(text) => {
            head(out, h, "TEXT");
            super::text::single_line(out, document, text)?;
        }
        Entity::Hatch(hatch) => {
            head(out, h, "HATCH");
            super::hatch::hatch(out, ids.version, hatch)?;
        }
        Entity::Xline { origin, direction } | Entity::Ray { origin, direction } => {
            let ray = matches!(object.entity, Entity::Ray { .. });
            head(out, h, if ray { "RAY" } else { "XLINE" });
            out.pair(100, if ray { "AcDbRay" } else { "AcDbXline" });
            out.point3(10, finite(origin.x)?, finite(origin.y)?, 0.0);
            out.point3(11, finite(direction.x)?, finite(direction.y)?, 0.0);
        }
        Entity::Point { at } => {
            head(out, h, "POINT");
            out.pair(100, "AcDbPoint");
            out.point3(10, finite(at.x)?, finite(at.y)?, 0.0);
        }
        Entity::Line { start, end } => {
            head(out, h, "LINE");
            out.pair(100, "AcDbLine");
            out.point3(10, finite(start.x)?, finite(start.y)?, 0.0);
            out.point3(11, finite(end.x)?, finite(end.y)?, 0.0);
        }
        Entity::Circle { center, radius } => {
            head(out, h, "CIRCLE");
            out.pair(100, "AcDbCircle");
            out.point3(10, finite(center.x)?, finite(center.y)?, 0.0);
            out.pair(40, finite(*radius)?);
        }
        Entity::Arc {
            center,
            radius,
            start,
            end,
        } => {
            head(out, h, "ARC");
            out.pair(100, "AcDbCircle");
            out.point3(10, finite(center.x)?, finite(center.y)?, 0.0);
            out.pair(40, finite(*radius)?);
            out.pair(100, "AcDbArc");
            out.pair(50, finite(arc::normalize(*start).to_degrees())?);
            out.pair(51, finite(arc::normalize(*end).to_degrees())?);
        }
        Entity::Ellipse(e) => {
            if let Err(why) = e.validate() {
                return Err(FileError::Invalid(format!(
                    "an ellipse is not valid: {why}"
                )));
            }
            head(out, h, "ELLIPSE");
            out.pair(100, "AcDbEllipse");
            out.point3(10, finite(e.center.x)?, finite(e.center.y)?, 0.0);
            out.point3(11, finite(e.major_axis.x)?, finite(e.major_axis.y)?, 0.0);
            out.point3(210, 0.0, 0.0, 1.0);
            out.pair(40, finite(e.radius_ratio)?);
            out.pair(41, finite(e.start)?);
            out.pair(42, finite(e.end)?);
        }
        Entity::Spline(s) => {
            if let Err(why) = s.validate() {
                return Err(FileError::Invalid(format!("a spline is not valid: {why}")));
            }
            head(out, h, "SPLINE");
            spline(out, s)?;
        }
        Entity::Rectangle { min, max } => {
            let corners = [
                loricad_core::Point::new(min.x, min.y),
                loricad_core::Point::new(max.x, min.y),
                loricad_core::Point::new(max.x, max.y),
                loricad_core::Point::new(min.x, max.y),
            ];
            head(out, h, "LWPOLYLINE");
            lwpolyline(
                out,
                &corners,
                &[],
                &[],
                true,
                object.attrs.continuous_generation,
            )?;
        }
        Entity::Polyline {
            points,
            closed,
            bulges,
            widths,
        } => {
            head(out, h, "LWPOLYLINE");
            lwpolyline(
                out,
                points,
                bulges,
                widths,
                *closed,
                object.attrs.continuous_generation,
            )?;
        }
        Entity::Viewport(v) => {
            head(out, h, "VIEWPORT");
            write_viewport(out, ids, document, object, v)?;
        }
        Entity::Image(i) => {
            head(out, h, "IMAGE");
            super::image::entity(out, ids, document, (object.id, i))?;
        }
    }
    crate::dxf::zone_scale::write(out, &object.entity, &object.attrs)
}

/// A spline's `AcDbSpline` part: flags, counts, tolerances, then every knot,
/// weight (rational splines only), control point and fit point.
fn spline(out: &mut Out, s: &loricad_core::Spline) -> Result<(), FileError> {
    let fit = s.fit.as_ref();
    let flags = i32::from(s.closed)
        | if s.periodic { 2 } else { 0 }
        | if s.is_rational() { 4 } else { 0 }
        | 8
        | if s.degree == 1 { 16 } else { 0 };
    out.pair(100, "AcDbSpline");
    out.point3(210, 0.0, 0.0, 1.0);
    out.pair(70, flags);
    out.pair(71, s.degree);
    out.pair(72, s.knots.len());
    out.pair(73, s.control_points.len());
    out.pair(74, fit.map_or(0, |f| f.points.len()));
    out.pair(42, finite(s.knot_tolerance)?);
    out.pair(43, finite(s.control_point_tolerance)?);
    let fit_tolerance = fit.map_or(loricad_core::spline::DEFAULT_FIT_TOLERANCE, |f| f.tolerance);
    out.pair(44, finite(fit_tolerance)?);
    if let Some(t) = fit.and_then(|f| f.start_tangent) {
        out.point3(12, finite(t.x)?, finite(t.y)?, 0.0);
    }
    if let Some(t) = fit.and_then(|f| f.end_tangent) {
        out.point3(13, finite(t.x)?, finite(t.y)?, 0.0);
    }
    for k in &s.knots {
        out.pair(40, finite(*k)?);
    }
    for w in s.weights.iter().flatten() {
        out.pair(41, finite(*w)?);
    }
    for q in &s.control_points {
        out.point3(10, finite(q.x)?, finite(q.y)?, 0.0);
    }
    for q in fit.map_or(&[][..], |f| &f.points) {
        out.point3(11, finite(q.x)?, finite(q.y)?, 0.0);
    }
    Ok(())
}

fn lwpolyline(
    out: &mut Out,
    points: &[loricad_core::Point],
    bulges: &[f64],
    widths: &[(f64, f64)],
    closed: bool,
    continuous: bool,
) -> Result<(), FileError> {
    out.pair(100, "AcDbPolyline");
    out.pair(90, points.len());
    out.pair(70, i32::from(closed) | if continuous { 128 } else { 0 });
    for (i, p) in points.iter().enumerate() {
        out.pair(10, finite(p.x)?);
        out.pair(20, finite(p.y)?);
        let (start, end) = loricad_core::width::at(widths, i);
        if start != 0.0 || end != 0.0 {
            out.pair(40, finite(start)?);
            out.pair(41, finite(end)?);
        }
        let bulge = loricad_core::bulge::at(bulges, i);
        if bulge != 0.0 {
            out.pair(42, finite(bulge)?);
        }
    }
    Ok(())
}
