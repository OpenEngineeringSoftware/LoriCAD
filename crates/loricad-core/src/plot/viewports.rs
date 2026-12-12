//! Each viewport of a layout as it plots: its rectangle, or its outline.

use super::{add_viewed, clipped, PlotError, PlotSheet, TOLERANCE_MM};
use crate::{Document, Point};

/// What each viewport shows of model space. Its border is a sheet object
/// (`add_paper`).
pub(super) fn add_viewports(
    sheet: &mut PlotSheet,
    document: &Document,
    layout: &crate::Layout,
) -> Result<(), PlotError> {
    let viewports = document.viewports(layout.id);
    for (_, vp) in viewports.into_iter().filter(|(_, v)| v.on && v.is_valid()) {
        match document.viewport_window(layout.id, vp) {
            (window, Some(outline)) => {
                // Its border is the outline's object, a sheet object.
                let mut part = sheet.empty_like();
                add_viewport(&mut part, document, &window)?;
                clipped::append_cut(sheet, part, &outline);
            }
            (_, None) => add_viewport(sheet, document, vp)?,
        }
    }
    Ok(())
}

/// What one viewport shows of model space, cut to its rectangle.
fn add_viewport(
    sheet: &mut PlotSheet,
    document: &Document,
    vp: &crate::Viewport,
) -> Result<(), PlotError> {
    let (frame, shown, tolerance) = (
        vp.paper_bounds(),
        vp.model_bounds(),
        TOLERANCE_MM / vp.scale,
    );
    let plotted = |layer| !vp.is_frozen(layer) && document.plots(layer);
    let objects = document
        .visible_in(None)
        .filter(|o| plotted(o.attrs.layer) && o.bounds().intersects(&shown));
    let pieces = objects.flat_map(|o| document.drawn_with_frame(o));
    for object in pieces.filter(|o| plotted(o.attrs.layer)) {
        let to_paper = |p: Point| vp.model_to_paper(p);
        add_viewed(
            sheet,
            document,
            &object,
            tolerance,
            (&to_paper, &frame, &shown),
        )?;
    }
    Ok(())
}
