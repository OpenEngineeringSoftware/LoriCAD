//! Import static SVG paths as editable CAD geometry.

use std::borrow::Cow;
use std::sync::{Arc, OnceLock};

use loricad_core::hatch::{
    HatchBoundary, HatchEdge, HatchEntity, HatchFill, HatchLoop, HatchLoopFlags, HatchSpline,
};
use loricad_core::{
    Attr, Attributes, Color, Document, Entity, InsertUnits, LayerId, Lineweight, Point, Spline,
};
use usvg::tiny_skia_path::{PathSegment, Point as SvgPoint};

use crate::{FileError, Loaded};

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_SEGMENTS: usize = 100_000;
const MAX_COORDINATE: f64 = 1e12;

pub fn read_svg_vectors(bytes: &[u8], units: InsertUnits) -> Result<Loaded, FileError> {
    if bytes.len() > MAX_BYTES {
        return Err(unsupported("SVG clipboard data exceeds 8 MiB"));
    }
    let text = svg_text(bytes)?;
    let options = usvg::Options {
        fontdb: Arc::clone(svg_fonts()),
        // Clipboard artwork cannot resolve file paths, network URLs or image data.
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..usvg::Options::default()
    };
    let tree = usvg::Tree::from_str(text.trim_end_matches('\0'), &options)
        .map_err(|e| FileError::Unreadable(e.to_string()))?;
    let mm_per_unit = units
        .metres()
        .map_or(loricad_core::plot::SVG_PIXEL_MM, |m| m * 1000.0);
    let mut document = Document::default();
    document.set_units(loricad_core::Units {
        insert: units,
        ..Default::default()
    });
    let mut import = Import {
        document,
        scale: loricad_core::plot::SVG_PIXEL_MM / mm_per_unit,
        segments: 0,
        approximated: false,
    };
    import.group(tree.root(), 0)?;
    if import.document.is_empty() {
        return Err(unsupported("the SVG contains no supported editable paths"));
    }
    let warnings = if import.approximated || text.contains("<image") {
        vec!["Some SVG appearances were simplified or omitted (images, transparency, clipping, gradients, compound fills or dashes).".to_owned()]
    } else {
        Vec::new()
    };
    Ok(Loaded {
        document: import.document,
        warnings,
        imported: true,
        measurement_corrected: false,
        flattened: 0,
    })
}

fn svg_text(bytes: &[u8]) -> Result<Cow<'_, str>, FileError> {
    let utf16 = if let Some(data) = bytes.strip_prefix(&[0xff, 0xfe]) {
        Some((data, u16::from_le_bytes as fn([u8; 2]) -> u16))
    } else if let Some(data) = bytes.strip_prefix(&[0xfe, 0xff]) {
        Some((data, u16::from_be_bytes as fn([u8; 2]) -> u16))
    } else if bytes.starts_with(&[b'<', 0]) {
        Some((bytes, u16::from_le_bytes as fn([u8; 2]) -> u16))
    } else {
        None
    };
    if let Some((data, read_word)) = utf16 {
        let (words, tail) = data.as_chunks::<2>();
        if tail.iter().any(|&byte| byte != 0) {
            return Err(FileError::Unreadable("truncated UTF-16 SVG".to_owned()));
        }
        let decoded: Vec<_> = words
            .iter()
            .copied()
            .map(read_word)
            .take_while(|&word| word != 0)
            .collect();
        return String::from_utf16(&decoded)
            .map(Cow::Owned)
            .map_err(|error| FileError::Unreadable(error.to_string()));
    }
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    std::str::from_utf8(bytes)
        .map(Cow::Borrowed)
        .map_err(|error| FileError::Unreadable(error.to_string()))
}

fn svg_fonts() -> &'static Arc<usvg::fontdb::Database> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut fonts = usvg::fontdb::Database::new();
        fonts.load_system_fonts();
        Arc::new(fonts)
    })
}

fn unsupported(details: &str) -> FileError {
    FileError::Unsupported(details.to_owned())
}

struct Import {
    document: Document,
    scale: f64,
    segments: usize,
    approximated: bool,
}

impl Import {
    fn group(&mut self, group: &usvg::Group, depth: usize) -> Result<(), FileError> {
        if depth > 64 {
            return Err(unsupported("SVG groups are too deeply nested"));
        }
        if group.opacity().get() == 0.0 {
            return Ok(());
        }
        self.approximated |= group.opacity().get() != 1.0
            || group.clip_path().is_some()
            || group.mask().is_some()
            || !group.filters().is_empty();
        for node in group.children() {
            match node {
                usvg::Node::Group(group) => self.group(group, depth + 1)?,
                usvg::Node::Path(path) if path.is_visible() => self.path(path)?,
                usvg::Node::Text(text) => self.group(text.flattened(), depth + 1)?,
                usvg::Node::Image(_) => self.approximated = true,
                _ => {}
            }
        }
        Ok(())
    }

    fn path(&mut self, path: &usvg::Path) -> Result<(), FileError> {
        let transform = path.abs_transform();
        let map = |mut point: SvgPoint| {
            transform.map_point(&mut point);
            Point::new(
                f64::from(point.x) * self.scale,
                -f64::from(point.y) * self.scale,
            )
        };
        let mut contours = Vec::new();
        let mut contour = Contour::default();
        for segment in path.data().segments() {
            self.segments += 1;
            if self.segments > MAX_SEGMENTS {
                return Err(unsupported("SVG contains too many path segments"));
            }
            match segment {
                PathSegment::MoveTo(p) => {
                    if !contour.edges.is_empty() {
                        contours.push(std::mem::take(&mut contour));
                    }
                    contour.start = map(p);
                    contour.end = contour.start;
                }
                PathSegment::LineTo(p) => contour.line(map(p)),
                PathSegment::QuadTo(c, p) => {
                    let (control, end) = (map(c), map(p));
                    contour.curve(
                        mix(contour.end, control, 2.0 / 3.0),
                        mix(end, control, 2.0 / 3.0),
                        end,
                    );
                }
                PathSegment::CubicTo(c1, c2, p) => contour.curve(map(c1), map(c2), map(p)),
                PathSegment::Close => {
                    contour.line(contour.start);
                    contour.closed = true;
                    contours.push(std::mem::take(&mut contour));
                }
            }
        }
        if !contour.edges.is_empty() {
            contours.push(contour);
        }
        if !contours.iter().all(Contour::is_valid) {
            return Err(unsupported("SVG coordinate exceeds the drawing limits"));
        }
        let fill = path.fill().filter(|fill| fill.opacity().get() > 0.0);
        let stroke = path.stroke().filter(|stroke| stroke.opacity().get() > 0.0);
        if path.paint_order() == usvg::PaintOrder::StrokeAndFill {
            self.stroke(stroke, transform, &contours)?;
            self.fill(fill, &contours)?;
        } else {
            self.fill(fill, &contours)?;
            self.stroke(stroke, transform, &contours)?;
        }
        Ok(())
    }

    fn fill(&mut self, fill: Option<&usvg::Fill>, contours: &[Contour]) -> Result<(), FileError> {
        let Some(fill) = fill else { return Ok(()) };
        let Some(color) = self.paint(fill.paint()) else {
            return Ok(());
        };
        self.approximated |= fill.opacity().get() != 1.0;
        let loops: Vec<_> = contours.iter().filter_map(Contour::fill_loop).collect();
        self.approximated |= loops.len() > 1 && fill.rule() == usvg::FillRule::NonZero;
        if !loops.is_empty() {
            let hatch = HatchEntity::new(loops, HatchFill::Solid);
            hatch
                .validate()
                .map_err(|e| FileError::Invalid(e.to_string()))?;
            self.document
                .add_with(Entity::Hatch(Box::new(hatch)), attributes(color));
        }
        Ok(())
    }

    fn stroke(
        &mut self,
        stroke: Option<&usvg::Stroke>,
        transform: usvg::Transform,
        contours: &[Contour],
    ) -> Result<(), FileError> {
        let Some(stroke) = stroke else { return Ok(()) };
        let Some(color) = self.paint(stroke.paint()) else {
            return Ok(());
        };
        self.approximated |= stroke.opacity().get() != 1.0 || stroke.dasharray().is_some();
        let (sx, sy) = transform.get_scale();
        let width = f64::from(stroke.width().get()) * (f64::from(sx) * f64::from(sy)).sqrt();
        let mut attrs = attributes(color);
        attrs.lineweight = Attr::Set(Lineweight(
            (width * loricad_core::plot::SVG_PIXEL_MM * 100.0)
                .round()
                .clamp(0.0, 211.0) as u16,
        ));
        for contour in contours {
            if let Some(entity) = contour.stroke()? {
                self.document.add_with(entity, attrs.clone());
            }
        }
        Ok(())
    }

    fn paint(&mut self, paint: &usvg::Paint) -> Option<Color> {
        let color = match paint {
            usvg::Paint::Color(color) => *color,
            usvg::Paint::LinearGradient(gradient) => {
                self.approximated = true;
                gradient.stops().first()?.color()
            }
            usvg::Paint::RadialGradient(gradient) => {
                self.approximated = true;
                gradient.stops().first()?.color()
            }
            usvg::Paint::Pattern(_) => {
                self.approximated = true;
                return None;
            }
        };
        Some(match (color.red, color.green, color.blue) {
            (0, 0, 0) => Color::Foreground,
            (r, g, b) => Color::Rgb(r, g, b),
        })
    }
}

fn attributes(color: Color) -> Attributes {
    let mut attrs = Attributes::on_layer(LayerId::DEFAULT);
    attrs.color = Attr::Set(color);
    attrs
}

fn mix(a: Point, b: Point, t: f64) -> Point {
    Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

#[derive(Clone, Copy)]
enum Edge {
    Line(Point),
    Cubic(Point, Point, Point),
}

impl Edge {
    fn end(&self) -> Point {
        match *self {
            Self::Line(end) | Self::Cubic(_, _, end) => end,
        }
    }

    fn controls(&self, start: Point) -> [Point; 3] {
        match *self {
            Self::Line(end) => [mix(start, end, 1.0 / 3.0), mix(start, end, 2.0 / 3.0), end],
            Self::Cubic(c1, c2, end) => [c1, c2, end],
        }
    }
}

#[derive(Default)]
struct Contour {
    start: Point,
    end: Point,
    edges: Vec<Edge>,
    closed: bool,
}

impl Contour {
    fn line(&mut self, end: Point) {
        if end != self.end {
            self.edges.push(Edge::Line(end));
            self.end = end;
        }
    }

    fn curve(&mut self, c1: Point, c2: Point, end: Point) {
        self.edges.push(Edge::Cubic(c1, c2, end));
        self.end = end;
    }

    fn is_valid(&self) -> bool {
        let sane = |p: Point| p.x.abs() <= MAX_COORDINATE && p.y.abs() <= MAX_COORDINATE;
        sane(self.start)
            && self
                .edges
                .iter()
                .all(|edge| edge.controls(self.start).into_iter().all(sane))
    }

    fn fill_loop(&self) -> Option<HatchLoop> {
        if self.edges.is_empty() || self.edges.len() == 1 && matches!(self.edges[0], Edge::Line(_))
        {
            return None;
        }
        let mut pos = self.start;
        let mut edges: Vec<_> = self
            .edges
            .iter()
            .map(|edge| {
                let start = pos;
                pos = edge.end();
                match *edge {
                    Edge::Line(end) => HatchEdge::Line { start, end },
                    Edge::Cubic(c1, c2, end) => HatchEdge::Spline(HatchSpline {
                        degree: 3,
                        periodic: false,
                        knots: vec![0., 0., 0., 0., 1., 1., 1., 1.],
                        control_points: vec![start, c1, c2, end],
                        weights: Vec::new(),
                        fit_points: Vec::new(),
                        start_tangent: None,
                        end_tangent: None,
                    }),
                }
            })
            .collect();
        if pos != self.start {
            edges.push(HatchEdge::Line {
                start: pos,
                end: self.start,
            });
        }
        Some(HatchLoop {
            flags: HatchLoopFlags::default(),
            boundary: HatchBoundary::Edges(edges),
            sources: Vec::new(),
        })
    }

    fn stroke(&self) -> Result<Option<Entity>, FileError> {
        if self.edges.is_empty() {
            return Ok(None);
        }
        if let [Edge::Line(end)] = self.edges.as_slice() {
            return Ok(Some(Entity::Line {
                start: self.start,
                end: *end,
            }));
        }
        if self.edges.iter().all(|edge| matches!(edge, Edge::Line(_))) {
            let mut points: Vec<_> = std::iter::once(self.start)
                .chain(self.edges.iter().map(Edge::end))
                .collect();
            if self.closed && points.last() == points.first() {
                points.pop();
            }
            if self.closed && points.len() == 2 {
                return Ok(Some(Entity::Line {
                    start: points[0],
                    end: points[1],
                }));
            }
            return Ok(Some(Entity::Polyline {
                points,
                closed: self.closed,
                bulges: Vec::new(),
                widths: Vec::new(),
            }));
        }
        let mut control = vec![self.start];
        let mut knots = vec![0.0; 4];
        let mut start = self.start;
        for (i, edge) in self.edges.iter().enumerate() {
            control.extend(edge.controls(start));
            start = edge.end();
            knots.extend([(i + 1) as f64; 3]);
        }
        knots.push(self.edges.len() as f64);
        let spline = Spline::new_nurbs(3, control, knots, None, self.closed, false)
            .map_err(|e| FileError::Invalid(e.to_string()))?;
        Ok(Some(Entity::Spline(Box::new(spline))))
    }
}
