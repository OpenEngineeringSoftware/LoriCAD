//! Layouts: sheets of paper that show the drawing through viewports.
//!
//! Model space is the drawing's objects. A layout is a sheet (in millimetres)
//! holding viewports, each a rectangle on the sheet that shows part of model
//! space at a scale. Switching between model and paper editing never moves an
//! object: a viewport only maps coordinates (`model_to_paper`, `paper_to_model`).
//! Views are plan views, so the mapping is a uniform scale and an offset.

use crate::{Bounds, LayerId, PlotRotation, PlotSettings, Point};

pub mod clip;
mod scale;
mod zone;

pub use scale::{fitting_scale, read_scale, same_scale, scale_label};
pub use zone::ScaleZone;

/// Permanent identity of a layout. Never reused within a drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LayoutId(pub u64);

/// A viewport is an object on its layout's sheet: it is known by the id of
/// that object.
pub type ViewportId = crate::EntityId;

/// Sheet sizes (width, height in millimetres, landscape) offered for a new layout.
pub const PAPER_SIZES: &[(&str, f64, f64)] = &[
    ("A4", 297.0, 210.0),
    ("A3", 420.0, 297.0),
    ("A2", 594.0, 420.0),
    ("A1", 841.0, 594.0),
    ("A0", 1189.0, 841.0),
    ("Letter", 279.4, 215.9),
    ("Tabloid", 431.8, 279.4),
];

/// The standard paper size a sheet is, in either orientation (within half a
/// millimetre), or `None` for a custom size.
pub fn paper_size_name(width: f64, height: f64) -> Option<&'static str> {
    let close = |a: f64, b: f64| (a - b).abs() < 0.5;
    PAPER_SIZES
        .iter()
        .find(|(_, w, h)| {
            (close(width, *w) && close(height, *h)) || (close(width, *h) && close(height, *w))
        })
        .map(|(name, ..)| *name)
}

/// A standard paper size by name, landscape or portrait.
pub fn paper_size(name: &str, landscape: bool) -> Option<(f64, f64)> {
    let (_, w, h) = PAPER_SIZES.iter().find(|(n, ..)| *n == name)?;
    Some(if landscape { (*w, *h) } else { (*h, *w) })
}

/// The smallest sheet a layout may have, in millimetres each way.
pub const MIN_SHEET: f64 = 10.0;

/// A window on the sheet showing model space. It is an object of its
/// layout's paper space ([`crate::Entity::Viewport`]), with a layer, a colour
/// and a linetype like any other; its border is drawn with them.
///
/// `scale` is paper millimetres per model unit (a 1:50 viewport has `scale`
/// 0.02 in a drawing in millimetres and 20 in one in metres: see
/// `Document::viewport_real_size`). The model point `view_center` appears at the
/// middle of the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Viewport {
    /// Middle of the window on the sheet.
    pub center: Point,
    pub width: f64,
    pub height: f64,
    pub view_center: Point,
    pub scale: f64,
    /// A locked viewport keeps its view: zooming and panning move the sheet.
    pub locked: bool,
    /// An off viewport shows nothing but keeps its place on the sheet.
    pub on: bool,
    /// Layers hidden in this viewport only (VPLAYER), kept sorted. Other
    /// viewports and model space still show them.
    pub frozen: Vec<LayerId>,
    /// The custom coordinate system used while working through this
    /// viewport; the Model tab and other viewports have their own.
    pub ccs: crate::ccs::Ccs,
    /// How far the view turns model space on the sheet, in radians
    /// counter-clockwise (AutoCAD's view twist): `view_center` stays at
    /// `center` and model space turns about it.
    pub twist: f64,
    /// The sheet object whose shape the window takes (non-rectangular
    /// viewport), else its rectangle. See `Document::viewport_outline`.
    pub clip: Option<crate::EntityId>,
}

impl Viewport {
    /// A window on the sheet that frames `model` (or the origin) as large as it
    /// fits, at a scale rounded down to a tidy ratio.
    pub fn framing(center: Point, width: f64, height: f64, model: Option<Bounds>) -> Self {
        let mut vp = Self {
            center,
            width,
            height,
            view_center: Point::new(0.0, 0.0),
            scale: 1.0,
            locked: false,
            on: true,
            frozen: Vec::new(),
            ccs: crate::ccs::Ccs::WORLD,
            twist: 0.0,
            clip: None,
        };
        if let Some(b) = model {
            vp.view_center = Point::new((b.min.x + b.max.x) / 2.0, (b.min.y + b.max.y) / 2.0);
            if let Some(fit) = vp.fit_of(b) {
                vp.scale = tidy_scale(fit);
            }
        }
        vp
    }

    /// The scale at which `model` fills the window but for a small border.
    fn fit_of(&self, model: Bounds) -> Option<f64> {
        let (w, h) = (model.max.x - model.min.x, model.max.y - model.min.y);
        let fit = (self.width / w.max(1e-9)).min(self.height / h.max(1e-9)) * 0.9;
        (fit.is_finite() && fit > 0.0).then_some(fit)
    }

    /// Whether a layer is frozen in this viewport.
    pub fn is_frozen(&self, layer: LayerId) -> bool {
        self.frozen.binary_search(&layer).is_ok()
    }

    /// Freeze or thaw layers here, keeping the list sorted and without repeats.
    pub fn set_frozen(&mut self, layers: &[LayerId], freeze: bool) {
        set_in(&mut self.frozen, layers, freeze);
    }

    /// Whether the window can be drawn and inverted: finite and not flat.
    pub fn is_valid(&self) -> bool {
        let finite = [
            self.center.x,
            self.center.y,
            self.view_center.x,
            self.view_center.y,
            self.width,
            self.height,
            self.scale,
            self.twist,
        ]
        .iter()
        .all(|v| v.is_finite());
        finite && self.width > 0.0 && self.height > 0.0 && self.scale > 0.0
    }

    /// A model offset turned as the sheet shows it (exact with no twist).
    fn turned(&self, v: Point, sign: f64) -> Point {
        if self.twist == 0.0 {
            return v;
        }
        let (s, c) = (sign * self.twist).sin_cos();
        Point::new(v.x * c - v.y * s, v.x * s + v.y * c)
    }

    pub fn model_to_paper(&self, p: Point) -> Point {
        let v = self.turned(
            Point::new(p.x - self.view_center.x, p.y - self.view_center.y),
            1.0,
        );
        Point::new(
            self.center.x + self.scale * v.x,
            self.center.y + self.scale * v.y,
        )
    }

    pub fn paper_to_model(&self, p: Point) -> Point {
        let v = self.turned(
            Point::new(
                (p.x - self.center.x) / self.scale,
                (p.y - self.center.y) / self.scale,
            ),
            -1.0,
        );
        Point::new(self.view_center.x + v.x, self.view_center.y + v.y)
    }

    /// The window on the sheet.
    pub fn paper_bounds(&self) -> Bounds {
        Bounds::from_points(
            Point::new(
                self.center.x - self.width / 2.0,
                self.center.y - self.height / 2.0,
            ),
            Point::new(
                self.center.x + self.width / 2.0,
                self.center.y + self.height / 2.0,
            ),
        )
    }

    /// The box round the part of model space the window shows.
    pub fn model_bounds(&self) -> Bounds {
        let b = self.paper_bounds();
        let corners = [
            b.min,
            Point::new(b.max.x, b.min.y),
            b.max,
            Point::new(b.min.x, b.max.y),
        ]
        .map(|p| self.paper_to_model(p));
        corners[1..]
            .iter()
            .fold(Bounds::from_points(corners[0], corners[0]), |b, p| {
                b.union(Bounds::from_points(*p, *p))
            })
    }

    /// The same window with its view changed to frame `model` (the box of
    /// what is to be seen) as large as it fits, measured along the sheet,
    /// at a tidy scale; its twist is kept.
    pub fn refit(&self, model: Bounds) -> Self {
        let corners = [
            model.min,
            Point::new(model.max.x, model.min.y),
            model.max,
            Point::new(model.min.x, model.max.y),
        ]
        .map(|p| self.turned(p, 1.0));
        let along = corners[1..]
            .iter()
            .fold(Bounds::from_points(corners[0], corners[0]), |b, p| {
                b.union(Bounds::from_points(*p, *p))
            });
        let framed = Viewport::framing(self.center, self.width, self.height, Some(along));
        Viewport {
            view_center: self.turned(framed.view_center, -1.0),
            scale: framed.scale,
            ..self.clone()
        }
    }

    /// The same view through the window `frame` of the sheet: model space
    /// stays where it is on the sheet.
    pub fn reframed(&self, frame: Bounds) -> Self {
        let center = Point::new(
            (frame.min.x + frame.max.x) / 2.0,
            (frame.min.y + frame.max.y) / 2.0,
        );
        Viewport {
            center,
            width: frame.max.x - frame.min.x,
            height: frame.max.y - frame.min.y,
            view_center: self.paper_to_model(center),
            ..self.clone()
        }
    }

    pub fn contains_paper(&self, p: Point) -> bool {
        let b = self.paper_bounds();
        p.x >= b.min.x && p.x <= b.max.x && p.y >= b.min.y && p.y <= b.max.y
    }

    /// Change the scale, keeping the model point `about` where it is on the sheet.
    pub fn zoomed_about_paper(&self, about: Point, factor: f64) -> Self {
        if !factor.is_finite() || factor <= 0.0 {
            return self.clone();
        }
        let fixed = self.paper_to_model(about);
        let mut vp = self.clone();
        vp.scale = (self.scale * factor).clamp(1e-6, 1e6);
        let moved = vp.paper_to_model(about);
        vp.view_center = Point::new(
            vp.view_center.x + fixed.x - moved.x,
            vp.view_center.y + fixed.y - moved.y,
        );
        vp
    }

    /// Slide the view of model space so its content moves by (`dx`, `dy`) on the sheet.
    pub fn panned_by_paper(&self, dx: f64, dy: f64) -> Self {
        let mut vp = self.clone();
        let v = self.turned(Point::new(dx / self.scale, dy / self.scale), -1.0);
        vp.view_center = Point::new(self.view_center.x - v.x, self.view_center.y - v.y);
        vp
    }
}

/// Round a scale down to 1, 2, 2.5, 5 times a power of ten (1:50, 1:100, 2:1...).
fn tidy_scale(scale: f64) -> f64 {
    let exp = scale.log10().floor();
    let base = 10f64.powf(exp);
    let m = scale / base;
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .into_iter()
        .rev()
        .find(|s| *s <= m + 1e-9)
        .unwrap_or(1.0);
    step * base
}

/// Read a viewport scale: `1:50` (one paper unit is 50 model units), `2:1`,
/// `1/50`, or a bare number taken as paper units per model unit.
pub fn parse_scale(text: &str) -> Option<f64> {
    let text = text.trim();
    let ratio = text.split_once(':').or_else(|| text.split_once('/'));
    let scale = match ratio {
        Some((paper, model)) => {
            paper.trim().parse::<f64>().ok()? / model.trim().parse::<f64>().ok()?
        }
        None => text.parse::<f64>().ok()?,
    };
    (scale.is_finite() && scale > 0.0).then_some(scale)
}

/// A scale as people write it: `1:50`, `2:1`, `1:1`; odd ones as a number.
pub fn format_scale(scale: f64) -> String {
    let tidy = |n: f64| (n - n.round()).abs() < 1e-9 * n.max(1.0);
    if scale >= 1.0 && tidy(scale) {
        format!("{}:1", scale.round())
    } else if scale < 1.0 && tidy(1.0 / scale) {
        format!("1:{}", (1.0 / scale).round())
    } else {
        format!("{scale}")
    }
}

/// A named sheet. Its viewports and the rest of what is drawn on it are
/// objects of its paper space (see `Document::viewports`).
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub id: LayoutId,
    pub name: String,
    /// Sheet size in millimetres.
    pub width: f64,
    pub height: f64,
    /// Device-independent settings used to plot this layout.
    pub plot: PlotSettings,
    /// Layers hidden on this layout's sheet only (VP Freeze in paper space),
    /// kept sorted. Its viewports and other layouts still show them. DXF
    /// keeps the list on the layout's sheet-wide viewport.
    pub paper_frozen: Vec<LayerId>,
}

impl Layout {
    /// Whether a layer is frozen on this layout's sheet.
    pub fn is_paper_frozen(&self, layer: LayerId) -> bool {
        self.paper_frozen.binary_search(&layer).is_ok()
    }

    /// Freeze or thaw layers on the sheet, keeping the list sorted.
    pub fn set_paper_frozen(&mut self, layers: &[LayerId], freeze: bool) {
        set_in(&mut self.paper_frozen, layers, freeze);
    }

    /// The sheet as it is read: `width` by `height` is the paper as it feeds
    /// the printer, so a plot turned a quarter on it (how AutoCAD keeps a
    /// landscape A4) reads the other way round. The sheet's objects and
    /// viewports lie on this page.
    pub fn page_size(&self) -> (f64, f64) {
        let (width, height, _) = crate::plot::page_as_read(
            self.width,
            self.height,
            self.plot.margins_mm,
            self.plot.rotation,
        );
        (width, height)
    }

    /// The lower-left corner of the printable area on the upright paper: the
    /// paper's margins (left, bottom, right, top) turned with the plot. As in
    /// AutoCAD, it is the sheet's origin, so the paper's own corner lies at
    /// minus this.
    pub fn printable_corner(&self) -> Point {
        let [left, bottom, right, top] = self.plot.margins_mm;
        let (x, y) = match self.plot.rotation {
            PlotRotation::Degrees0 => (left, bottom),
            PlotRotation::CounterClockwise90 => (bottom, right),
            PlotRotation::Degrees180 => (right, top),
            PlotRotation::Clockwise90 => (top, left),
        };
        Point::new(x, y)
    }

    /// The paper on the sheet, its printable corner at the origin (where a
    /// plot of the layout area puts it; `plot::paper_on_sheet` follows the
    /// other areas, the scale and the offset too).
    pub fn sheet_bounds(&self) -> Bounds {
        let (width, height) = self.page_size();
        let corner = self.printable_corner();
        Bounds::from_points(
            Point::new(-corner.x, -corner.y),
            Point::new(width - corner.x, height - corner.y),
        )
    }

    /// Give a new layout its margins, what is on its paper staying where it
    /// is: the origin moves to the new printable corner. Returns how far the
    /// sheet's objects (its viewports) move for that.
    pub fn set_margins_keeping_paper(&mut self, margins: [f64; 4]) -> Point {
        let before = self.printable_corner();
        self.plot.margins_mm = margins;
        let after = self.printable_corner();
        Point::new(before.x - after.x, before.y - after.y)
    }

    /// The sheet is usable: positive size and a sound page setup.
    pub fn is_valid(&self) -> bool {
        self.width.is_finite()
            && self.height.is_finite()
            && self.width > 0.0
            && self.height > 0.0
            && self.plot.is_valid()
            && (self.plot.paper_width_mm - self.width).abs() < 1e-9
            && (self.plot.paper_height_mm - self.height).abs() < 1e-9
    }
}

mod frame;

/// Add `layers` to a sorted list without repeats, or take them out.
fn set_in(list: &mut Vec<LayerId>, layers: &[LayerId], freeze: bool) {
    if freeze {
        list.extend_from_slice(layers);
        list.sort_unstable();
        list.dedup();
    } else {
        list.retain(|l| !layers.contains(l));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_viewport_maps_both_ways_pans_and_refits() {
        let vp = Viewport {
            twist: std::f64::consts::FRAC_PI_2,
            clip: None,
            scale: 0.5,
            view_center: Point::new(100.0, 0.0),
            center: Point::new(50.0, 40.0),
            ..viewport()
        };
        // Model +X runs up the sheet.
        let up = vp.model_to_paper(Point::new(110.0, 0.0));
        assert!((up.x - 50.0).abs() < 1e-9 && (up.y - 45.0).abs() < 1e-9);
        let p = Point::new(-30.0, 77.0);
        let back = vp.paper_to_model(vp.model_to_paper(p));
        assert!((back.x - p.x).abs() < 1e-9 && (back.y - p.y).abs() < 1e-9);
        let moved = vp.panned_by_paper(0.0, 5.0);
        let still = moved.model_to_paper(Point::new(110.0, 0.0));
        assert!((still.y - 50.0).abs() < 1e-9, "content moved up the sheet");
        let b = Bounds::from_points(Point::new(0.0, 0.0), Point::new(400.0, 10.0));
        let fitted = vp.refit(b);
        for corner in [b.min, b.max] {
            assert!(fitted.contains_paper(fitted.model_to_paper(corner)));
        }
        assert_eq!(fitted.twist, vp.twist);
    }

    #[test]
    fn a_plot_turned_a_quarter_turns_the_sheet_as_it_is_read() {
        // AutoCAD's landscape A4: portrait paper, plot turned a quarter.
        let mut plot = PlotSettings::for_layout(210.0, 297.0);
        plot.margins_mm = [4.0, 5.0, 6.0, 7.0];
        plot.rotation = crate::PlotRotation::CounterClockwise90;
        let mut layout = Layout {
            id: LayoutId(1),
            name: "A4".into(),
            width: 210.0,
            height: 297.0,
            plot,
            paper_frozen: Vec::new(),
        };
        assert_eq!(layout.page_size(), (297.0, 210.0));
        let sheet = layout.sheet_bounds();
        assert_eq!(
            (sheet.min, sheet.max),
            (Point::new(-5.0, -6.0), Point::new(292.0, 204.0))
        );
        assert_eq!(layout.printable_corner(), Point::new(5.0, 6.0));
        layout.plot.rotation = crate::PlotRotation::Clockwise90;
        assert_eq!(layout.page_size(), (297.0, 210.0));
        assert_eq!(layout.printable_corner(), Point::new(7.0, 4.0));
        layout.plot.rotation = crate::PlotRotation::Degrees180;
        assert_eq!(layout.page_size(), (210.0, 297.0));
        assert_eq!(layout.printable_corner(), Point::new(6.0, 7.0));
        layout.plot.rotation = crate::PlotRotation::Degrees0;
        assert_eq!(layout.printable_corner(), Point::new(4.0, 5.0));
    }

    fn viewport() -> Viewport {
        Viewport {
            center: Point::new(150.0, 100.0),
            width: 200.0,
            height: 120.0,
            view_center: Point::new(5000.0, 3000.0),
            scale: 0.02,
            locked: false,
            on: true,
            frozen: Vec::new(),
            ccs: crate::ccs::Ccs::WORLD,
            twist: 0.0,
            clip: None,
        }
    }

    fn close(a: Point, b: Point) -> bool {
        (a.x - b.x).abs() < 1e-9 * a.x.abs().max(1.0)
            && (a.y - b.y).abs() < 1e-9 * a.y.abs().max(1.0)
    }

    #[test]
    fn model_to_paper_and_back_round_trips() {
        let vp = viewport();
        for p in [
            Point::new(0.0, 0.0),
            Point::new(5000.0, 3000.0),
            Point::new(-1234.5, 99999.0),
        ] {
            assert!(close(vp.paper_to_model(vp.model_to_paper(p)), p));
        }
        assert_eq!(vp.model_to_paper(vp.view_center), vp.center);
    }

    #[test]
    fn scale_is_paper_height_over_model_height() {
        let vp = viewport();
        let m = vp.model_bounds();
        let model_height = m.max.y - m.min.y;
        assert!((vp.height / model_height - vp.scale).abs() < 1e-12);
        assert!((model_height - 6000.0).abs() < 1e-9, "120 mm at 1:50");
    }

    #[test]
    fn containment_follows_the_window() {
        let vp = viewport();
        assert!(vp.contains_paper(Point::new(150.0, 100.0)));
        assert!(
            vp.contains_paper(Point::new(50.0, 40.0)),
            "corner is inside"
        );
        assert!(!vp.contains_paper(Point::new(49.9, 100.0)));
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let vp = viewport();
        let about = Point::new(120.0, 80.0);
        let before = vp.paper_to_model(about);
        let zoomed = vp.zoomed_about_paper(about, 2.0);
        assert!((zoomed.scale - 0.04).abs() < 1e-12);
        assert!(close(zoomed.paper_to_model(about), before));
        assert_eq!(vp.zoomed_about_paper(about, f64::NAN), vp);
        assert_eq!(vp.zoomed_about_paper(about, -1.0), vp);
    }

    #[test]
    fn panning_moves_content_with_the_pointer() {
        let vp = viewport();
        let p = Point::new(5100.0, 3100.0);
        let before = vp.model_to_paper(p);
        let after = vp.panned_by_paper(10.0, -4.0).model_to_paper(p);
        assert!((after.x - before.x - 10.0).abs() < 1e-9);
        assert!((after.y - before.y + 4.0).abs() < 1e-9);
    }

    #[test]
    fn degenerate_viewports_are_not_valid() {
        assert!(viewport().is_valid());
        for bad in [
            Viewport {
                width: 0.0,
                ..viewport()
            },
            Viewport {
                height: -1.0,
                ..viewport()
            },
            Viewport {
                scale: 0.0,
                ..viewport()
            },
            Viewport {
                scale: f64::NAN,
                ..viewport()
            },
            Viewport {
                center: Point::new(f64::INFINITY, 0.0),
                ..viewport()
            },
        ] {
            assert!(!bad.is_valid());
        }
    }

    #[test]
    fn framing_fits_the_model_at_a_tidy_scale() {
        let b = Bounds::from_points(Point::new(0.0, 0.0), Point::new(10000.0, 6000.0));
        let vp = Viewport::framing(Point::new(150.0, 100.0), 280.0, 190.0, Some(b));
        assert_eq!(vp.view_center, Point::new(5000.0, 3000.0));
        assert!((vp.scale - 0.025).abs() < 1e-12, "1:40, got {}", vp.scale);
        let shown = vp.model_bounds();
        assert!(shown.min.x <= b.min.x && shown.max.x >= b.max.x);
        let empty = Viewport::framing(Point::new(0.0, 0.0), 10.0, 10.0, None);
        assert_eq!(empty.scale, 1.0);
    }

    #[test]
    fn tidy_scales_round_down() {
        for (input, want) in [
            (0.0213, 0.02),
            (0.03, 0.025),
            (0.07, 0.05),
            (1.0, 1.0),
            (3.0, 2.5),
            (120.0, 100.0),
        ] {
            assert!((tidy_scale(input) - want).abs() < 1e-12, "{input}");
        }
    }

    #[test]
    fn layers_freeze_and_thaw_per_viewport_without_repeats() {
        let mut vp = viewport();
        let (a, b, c) = (LayerId(3), LayerId(1), LayerId(2));
        vp.set_frozen(&[a, b, a], true);
        assert_eq!(vp.frozen, [b, a], "sorted, no repeats");
        assert!(vp.is_frozen(a) && !vp.is_frozen(c));
        vp.set_frozen(&[b, c], false);
        assert_eq!(vp.frozen, [a]);
        vp.set_frozen(&[a], false);
        assert!(vp.frozen.is_empty());
    }

    #[test]
    fn standard_paper_sizes_are_found_in_either_orientation() {
        assert_eq!(paper_size_name(297.0, 210.0), Some("A4"));
        assert_eq!(paper_size_name(210.0, 297.0), Some("A4"));
        assert_eq!(paper_size_name(420.2, 297.0), Some("A3"));
        assert_eq!(paper_size_name(300.0, 200.0), None);
        assert_eq!(paper_size("A3", true), Some((420.0, 297.0)));
        assert_eq!(paper_size("A3", false), Some((297.0, 420.0)));
        assert_eq!(paper_size("B5", true), None);
    }

    #[test]
    fn scales_are_read_and_written_as_ratios() {
        for (text, want) in [
            ("1:50", 0.02),
            (" 2 : 1 ", 2.0),
            ("1/100", 0.01),
            ("0.5", 0.5),
        ] {
            assert!((parse_scale(text).unwrap() - want).abs() < 1e-12, "{text}");
        }
        for bad in ["", "abc", "1:0", "0:5", "-1:2", "1:", "nan"] {
            assert_eq!(parse_scale(bad), None, "{bad:?}");
        }
        for (scale, text) in [(0.02, "1:50"), (1.0, "1:1"), (4.0, "4:1"), (0.025, "1:40")] {
            assert_eq!(format_scale(scale), text);
            assert!((parse_scale(&format_scale(scale)).unwrap() - scale).abs() < 1e-12);
        }
        assert_eq!(format_scale(0.3), "0.3");
    }
}
