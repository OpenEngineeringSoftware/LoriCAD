//! Apply persisted page setup to already-generated sheet-space geometry.

use crate::plot::pens::Pens;
use crate::plot::{clip_polyline, Painted, PlotError, PlotPath, PlotSheet};
use crate::plot_plan::{prints_lineweights, PlotValidationError};
use crate::plot_settings::flags;
use crate::{
    plot_text::clip_polygon, Bounds, PlotArea, PlotRotation, PlotScale, PlotSettings, Point,
};

/// The sheet placed on the paper. `pens` give the lines their widths, which
/// a plot without lineweights keeps, as in AutoCAD.
pub(super) fn apply(
    mut sheet: PlotSheet,
    settings: &PlotSettings,
    pens: Option<&Pens>,
) -> Result<PlotSheet, PlotError> {
    if pens.is_none() && identity_layout(settings, &sheet) {
        return Ok(sheet);
    }
    // What lies outside the printable area is cut off, as on a printer: the
    // plot leaves the margins blank, whatever the drawing reaches into them.
    let paper = printable_on_media(settings);
    let source = source_bounds(&sheet, settings)?;
    let (at, factor) = placement(settings, &source);
    let map = |p: Point| {
        rotate(
            settings,
            Point::new(
                at.x + (p.x - source.min.x) * factor,
                at.y + (p.y - source.min.y) * factor,
            ),
        )
    };
    let exact = prints_lineweights(settings);
    let mut placed = PlotSheet {
        pictures: Vec::new(),
        folder: sheet.folder.take(),
        width: settings.paper_width_mm,
        height: settings.paper_height_mm,
        paths: Vec::new(),
        fills: Vec::new(),
        notes: std::mem::take(&mut sheet.notes),
    };
    for picture in &sheet.pictures {
        let window = Bounds::from_points(map(picture.window.min), map(picture.window.max));
        let origin = map(picture.origin);
        let along = |step: Point| {
            let far = map(Point::new(
                picture.origin.x + step.x,
                picture.origin.y + step.y,
            ));
            Point::new(far.x - origin.x, far.y - origin.y)
        };
        placed.pictures.push(crate::plot::PlotPicture {
            origin,
            u: along(picture.u),
            v: along(picture.v),
            window: intersect(&window, &paper),
            ..picture.clone()
        });
    }
    for item in sheet.paint_order() {
        match item {
            Painted::Path(path) => {
                let points: Vec<_> = path.points.iter().copied().map(map).collect();
                let own = if exact { path.width } else { 0.0 };
                let mut width = pens.and_then(|p| p.width(path.rgb)).unwrap_or(own);
                if settings.flags & flags::SCALE_LINEWEIGHTS != 0 {
                    // Against 1:1, where an inch of sheet is 25.4 mm of paper.
                    width *= factor / settings.paper_unit_mm();
                }
                for (points, closed) in clip_polyline(&points, path.closed, &paper) {
                    placed.paths.push(PlotPath {
                        points,
                        closed,
                        width,
                        ..path.clone()
                    });
                }
            }
            Painted::Fill(fill) => {
                let contours: Vec<_> = fill
                    .contours
                    .iter()
                    .map(|contour| {
                        let mapped: Vec<_> = contour.iter().copied().map(map).collect();
                        clip_polygon(&mapped, &paper)
                    })
                    .filter(|contour| !contour.is_empty())
                    .collect();
                if !contours.is_empty() {
                    placed.push_text_fill(contours, fill.rgb, fill.role);
                }
            }
        }
    }
    Ok(placed)
}

/// Where `source` goes on the upright paper: the paper point its lower-left
/// corner lands on, and paper millimetres per source unit.
pub(super) fn placement(settings: &PlotSettings, source: &Bounds) -> (Point, f64) {
    let printable = upright_printable(settings);
    let factor = scale_factor(settings, source, &printable);
    let scaled = Point::new(
        (source.max.x - source.min.x) * factor,
        (source.max.y - source.min.y) * factor,
    );
    let at = if settings.area == PlotArea::Layout {
        // A layout plots from the corner of its printable area, centred or
        // not: as in AutoCAD, its sheet's origin is that corner.
        Point::new(
            printable.min.x + settings.origin_mm.x,
            printable.min.y + settings.origin_mm.y,
        )
    } else if settings.flags & flags::PLOT_CENTERED != 0 {
        Point::new(
            printable.min.x + (printable.max.x - printable.min.x - scaled.x) / 2.0,
            printable.min.y + (printable.max.y - printable.min.y - scaled.y) / 2.0,
        )
    } else {
        // The offset, as AutoCAD's: on the page as it is read, from the
        // printable corner to the plotted drawing's lower-left corner.
        Point::new(
            printable.min.x + settings.origin_mm.x,
            printable.min.y + settings.origin_mm.y,
        )
    };
    (at, factor)
}

/// The offset this placement comes to (what DXF codes 46 and 47 keep): from
/// the printable corner of the page as it is read to the plotted drawing's
/// lower-left corner, with paper millimetres per source unit. For a centred
/// plot it is the centring.
pub(super) fn placed_origin(settings: &PlotSettings, source: &Bounds) -> (Point, f64) {
    let (at, factor) = placement(settings, source);
    let printable = upright_printable(settings);
    (
        Point::new(at.x - printable.min.x, at.y - printable.min.y),
        factor,
    )
}

/// The paper upright, in the drawing's own orientation: the page as it is
/// read, with its lower-left corner at the origin.
pub(super) fn upright_paper(settings: &PlotSettings) -> Bounds {
    Bounds::from_points(
        unrotate(settings, Point::new(0.0, 0.0)),
        unrotate(
            settings,
            Point::new(settings.paper_width_mm, settings.paper_height_mm),
        ),
    )
}

/// An upright point (the drawing's own orientation) to physical media.
fn rotate(settings: &PlotSettings, p: Point) -> Point {
    let (w, h) = (settings.paper_width_mm, settings.paper_height_mm);
    match settings.rotation {
        PlotRotation::Degrees0 => p,
        PlotRotation::CounterClockwise90 => Point::new(w - p.y, p.x),
        PlotRotation::Degrees180 => Point::new(w - p.x, h - p.y),
        PlotRotation::Clockwise90 => Point::new(p.y, h - p.x),
    }
}

/// The inverse of [`rotate`]: a point on the media in upright coordinates.
fn unrotate(settings: &PlotSettings, p: Point) -> Point {
    let (w, h) = (settings.paper_width_mm, settings.paper_height_mm);
    match settings.rotation {
        PlotRotation::Degrees0 => p,
        PlotRotation::CounterClockwise90 => Point::new(p.y, w - p.x),
        PlotRotation::Degrees180 => Point::new(w - p.x, h - p.y),
        PlotRotation::Clockwise90 => Point::new(h - p.y, p.x),
    }
}

fn identity_layout(settings: &PlotSettings, sheet: &PlotSheet) -> bool {
    matches!(settings.area, PlotArea::Layout)
        && matches!(settings.scale, PlotScale::Standard { value, .. } if value == 1.0)
        && settings.paper_unit_mm() == 1.0
        && settings.paper_width_mm == sheet.width
        && settings.paper_height_mm == sheet.height
        && settings.rotation == PlotRotation::Degrees0
        && settings.margins_mm == [0.0; 4]
        && settings.origin_mm == Point::new(0.0, 0.0)
        && settings.flags & (flags::PLOT_CENTERED | flags::SCALE_LINEWEIGHTS) == 0
        && settings.flags & flags::PRINT_LINEWEIGHTS != 0
}

pub(super) fn source_bounds(
    sheet: &PlotSheet,
    settings: &PlotSettings,
) -> Result<Bounds, PlotError> {
    match settings.area {
        PlotArea::Layout | PlotArea::Limits => Ok(Bounds::from_points(
            Point::new(0.0, 0.0),
            Point::new(sheet.width, sheet.height),
        )),
        PlotArea::Window { first, second } => Ok(Bounds::from_points(first, second)),
        PlotArea::Extents => {
            geometry_bounds(sheet).ok_or(PlotError::Invalid(PlotValidationError::NothingToPlot))
        }
        PlotArea::Display | PlotArea::View(_) => Err(PlotError::UnsupportedArea),
    }
}

/// The overlap of two boxes, never inverted.
fn intersect(a: &Bounds, b: &Bounds) -> Bounds {
    let min = Point::new(a.min.x.max(b.min.x), a.min.y.max(b.min.y));
    let max = Point::new(
        a.max.x.min(b.max.x).max(min.x),
        a.max.y.min(b.max.y).max(min.y),
    );
    Bounds::from_points(min, max)
}

fn geometry_bounds(sheet: &PlotSheet) -> Option<Bounds> {
    let corners = sheet.pictures.iter().flat_map(|p| p.corners());
    let points = sheet
        .paths
        .iter()
        .flat_map(|path| path.points.iter())
        .chain(
            sheet
                .fills
                .iter()
                .flat_map(|fill| fill.contours.iter().flatten()),
        )
        .copied()
        .chain(corners);
    points.fold(None, |bounds, point| {
        Some(match bounds {
            None => Bounds::from_points(point, point),
            Some(bounds) => Bounds::from_points(
                Point::new(bounds.min.x.min(point.x), bounds.min.y.min(point.y)),
                Point::new(bounds.max.x.max(point.x), bounds.max.y.max(point.y)),
            ),
        })
    })
}

/// The printable area on the physical media: the paper less its margins.
fn printable_on_media(settings: &PlotSettings) -> Bounds {
    let [left, bottom, right, top] = settings.margins_mm;
    Bounds::from_points(
        Point::new(left, bottom),
        Point::new(
            settings.paper_width_mm - right,
            settings.paper_height_mm - top,
        ),
    )
}

/// The printable area as the drawing sees it: the drawing is placed upright
/// in the printable area turned back by the rotation, then each point is
/// turned onto the physical media.
fn upright_printable(settings: &PlotSettings) -> Bounds {
    let printable = printable_on_media(settings);
    Bounds::from_points(
        unrotate(settings, printable.min),
        unrotate(settings, printable.max),
    )
}

/// Paper millimetres per unit of `source`, before anything is made from it
/// (to know how fine a curve has to be flattened).
pub(super) fn plan_scale(settings: &PlotSettings, source: &Bounds) -> f64 {
    scale_factor(settings, source, &upright_printable(settings))
}

fn scale_factor(settings: &PlotSettings, source: &Bounds, printable: &Bounds) -> f64 {
    match settings.scale.ratio() {
        // The paper side of the ratio is in the setup's paper units.
        Some(ratio) => ratio * settings.paper_unit_mm(),
        None => {
            let source_width = (source.max.x - source.min.x).max(f64::EPSILON);
            let source_height = (source.max.y - source.min.y).max(f64::EPSILON);
            ((printable.max.x - printable.min.x) / source_width)
                .min((printable.max.y - printable.min.y) / source_height)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plot::{PlotPath, PlotSheet};

    fn apply(sheet: PlotSheet, settings: &PlotSettings) -> Result<PlotSheet, PlotError> {
        super::apply(sheet, settings, None)
    }

    fn sheet() -> PlotSheet {
        PlotSheet {
            pictures: Vec::new(),
            folder: None,
            width: 100.0,
            height: 50.0,
            paths: vec![PlotPath {
                points: vec![Point::new(10.0, 10.0), Point::new(30.0, 20.0)],
                closed: false,
                rgb: [0, 0, 0],
                width: 0.25,
            }],
            fills: Vec::new(),
            notes: Vec::new(),
        }
    }

    #[test]
    fn custom_scale_window_and_offset_map_exactly() {
        let mut settings = PlotSettings::for_layout(100.0, 50.0);
        settings.area = PlotArea::Window {
            first: Point::new(10.0, 10.0),
            second: Point::new(50.0, 30.0),
        };
        settings.scale = PlotScale::Custom {
            paper_units: 2.0,
            drawing_units: 1.0,
        };
        settings.margins_mm = [5.0, 7.0, 5.0, 3.0];
        settings.origin_mm = Point::new(3.0, 4.0);
        let plotted = apply(sheet(), &settings).unwrap();
        assert_eq!(plotted.paths[0].points[0], Point::new(8.0, 11.0));
        assert_eq!(plotted.paths[0].points[1], Point::new(48.0, 31.0));
        assert_eq!(plotted.paths[0].width, 0.25);
    }

    #[test]
    fn extents_fit_and_center_uses_the_printable_rectangle() {
        let mut settings = PlotSettings::for_layout(120.0, 80.0);
        settings.area = PlotArea::Extents;
        settings.scale = PlotScale::Standard {
            kind: crate::StandardScale::Fit,
            value: 1.0,
        };
        settings.flags |= flags::PLOT_CENTERED;
        settings.margins_mm = [10.0; 4];
        let plotted = apply(sheet(), &settings).unwrap();
        assert_eq!(plotted.paths[0].points[0], Point::new(10.0, 15.0));
        assert_eq!(plotted.paths[0].points[1], Point::new(110.0, 65.0));
    }

    #[test]
    fn every_rotation_turns_the_drawing_onto_the_media_and_back() {
        let mut settings = PlotSettings::for_layout(100.0, 50.0);
        let p = Point::new(30.0, 10.0);
        for rotation in [
            PlotRotation::Degrees0,
            PlotRotation::CounterClockwise90,
            PlotRotation::Degrees180,
            PlotRotation::Clockwise90,
        ] {
            settings.rotation = rotation;
            let back = unrotate(&settings, rotate(&settings, p));
            assert!((back.x - p.x).abs() < 1e-9 && (back.y - p.y).abs() < 1e-9);
        }
    }

    #[test]
    fn a_quarter_turn_fits_the_drawing_to_the_turned_printable_area() {
        let mut settings = PlotSettings::for_layout(100.0, 50.0);
        settings.area = PlotArea::Extents;
        settings.scale = PlotScale::Standard {
            kind: crate::StandardScale::Fit,
            value: 1.0,
        };
        settings.rotation = PlotRotation::CounterClockwise90;
        let plotted = apply(sheet(), &settings).unwrap();
        // 20 x 10 of drawing fits 50 x 100 upright at 2.5, so it spans 50 x 25 upright from the corner.
        let [a, b] = [plotted.paths[0].points[0], plotted.paths[0].points[1]];
        assert!((a.x - 100.0).abs() < 1e-9 && a.y.abs() < 1e-9, "{a:?}");
        assert!(
            (b.x - 75.0).abs() < 1e-9 && (b.y - 50.0).abs() < 1e-9,
            "{b:?}"
        );
        assert_eq!((plotted.width, plotted.height), (100.0, 50.0));
    }

    #[test]
    fn a_layout_plots_from_the_printable_corner_even_with_centre_set() {
        let mut settings = PlotSettings::for_layout(120.0, 80.0);
        settings.flags |= flags::PLOT_CENTERED;
        settings.margins_mm = [10.0; 4];
        let plotted = apply(sheet(), &settings).unwrap();
        assert_eq!(
            plotted.paths[0].points[0],
            Point::new(20.0, 20.0),
            "10 in from the sheet corner, 10 for the margin"
        );
    }

    #[test]
    fn a_custom_scale_in_inches_is_converted_to_millimetres() {
        let mut settings = PlotSettings::for_layout(100.0, 50.0);
        settings.paper_units = crate::PaperUnits::Inches;
        let source = Bounds::from_points(Point::new(0.0, 0.0), Point::new(10.0, 10.0));
        settings.scale = PlotScale::Custom {
            paper_units: 1.0,
            drawing_units: 10.0,
        };
        assert!((plan_scale(&settings, &source) - 2.54).abs() < 1e-12);
        settings.paper_units = crate::PaperUnits::Millimeters;
        assert!((plan_scale(&settings, &source) - 0.1).abs() < 1e-12);
    }

    #[test]
    fn extents_of_an_empty_sheet_is_nothing_to_plot() {
        let mut settings = PlotSettings::for_layout(100.0, 50.0);
        settings.area = PlotArea::Extents;
        let mut empty = sheet();
        empty.paths.clear();
        assert_eq!(
            apply(empty, &settings),
            Err(PlotError::Invalid(PlotValidationError::NothingToPlot))
        );
    }

    #[test]
    fn what_reaches_into_the_margins_is_cut_off() {
        // A line across the whole sheet, plotted at 1:1 on paper of the same
        // size with 5 mm margins on the left and 10 mm on the right: it stops
        // at the printable area, as the preview's dashed frame shows.
        let mut settings = PlotSettings::for_layout(100.0, 50.0);
        settings.margins_mm = [5.0, 5.0, 10.0, 5.0];
        let mut across = sheet();
        across.paths[0].points = vec![Point::new(-20.0, 10.0), Point::new(120.0, 10.0)];
        let plotted = apply(across, &settings).unwrap();
        let xs: Vec<f64> = plotted.paths[0].points.iter().map(|p| p.x).collect();
        assert_eq!(xs, vec![5.0, 90.0]);
    }

    #[test]
    fn display_and_named_view_are_refused_without_view_state() {
        let mut settings = PlotSettings::for_layout(100.0, 50.0);
        settings.area = PlotArea::Display;
        assert_eq!(apply(sheet(), &settings), Err(PlotError::UnsupportedArea));
        settings.area = PlotArea::View("Front".into());
        assert_eq!(apply(sheet(), &settings), Err(PlotError::UnsupportedArea));
    }

    #[test]
    fn a_sheet_in_inches_plots_an_inch_to_a_unit_at_1_to_1() {
        // As AutoCAD saves an imperial layout: a standard 1:1, in inches.
        let mut settings = PlotSettings::for_layout(279.4, 215.9);
        settings.paper_units = crate::PaperUnits::Inches;
        let mut drawn = sheet();
        drawn.paths[0].points = vec![Point::new(0.0, 0.0), Point::new(11.0, 8.5)];
        let plotted = apply(drawn.clone(), &settings).unwrap();
        let end = plotted.paths[0].points[1];
        assert!((end.x - 279.4).abs() < 1e-9 && (end.y - 215.9).abs() < 1e-9);
        settings.flags |= flags::SCALE_LINEWEIGHTS;
        let plotted = apply(drawn, &settings).unwrap();
        assert!(
            (plotted.paths[0].width - 0.25).abs() < 1e-12,
            "1:1 keeps it"
        );
    }
}
