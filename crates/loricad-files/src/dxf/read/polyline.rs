//! Polylines from DXF: lightweight (`LWPOLYLINE`) and old-style (`POLYLINE`
//! with `VERTEX` records), with their arc bulges and segment widths.

use loricad_core::{bulge, width, Entity, Point};

use super::{Importer, Record};

/// A polyline vertex and the segment that starts there.
pub(super) struct Vertex {
    at: Point,
    bulge: f64,
    /// Width at the start and end of the segment, `None` for the polyline's
    /// default.
    start: Option<f64>,
    end: Option<f64>,
}

/// The default widths of an old-style polyline, from its header record.
pub(super) fn header_widths(header: &Record) -> (f64, f64) {
    (
        header.number(40).unwrap_or(0.0),
        header.number(41).unwrap_or(0.0),
    )
}

/// A VERTEX record's vertex, or `None` for a point that is not on the curve.
pub(super) fn vertex(record: &Record, header: &Record) -> Option<Vertex> {
    let mut at = Importer::linework_point(record, 10)?;
    if header.int(70).unwrap_or(0) & 8 == 0 {
        at.z = header.number(30).unwrap_or(at.z);
    }
    Some(Vertex {
        at,
        bulge: record.number(42).unwrap_or(0.0),
        start: record.number(40),
        end: record.number(41),
    })
}

/// Vertices from a lightweight polyline's groups. Code 43 is a constant
/// width for every segment that gives none of its own.
pub(super) fn lw_vertices(record: &Record) -> (Vec<Vertex>, f64) {
    let elevation = record.number(38).unwrap_or(0.0);
    let mut vertices: Vec<Vertex> = Vec::new();
    for group in &record.groups {
        let value = group.value.parse::<f64>().ok().filter(|v| v.is_finite());
        match (group.code, value) {
            (10, Some(x)) => vertices.push(Vertex {
                at: Point::xyz(x, 0.0, elevation),
                bulge: 0.0,
                start: None,
                end: None,
            }),
            (20, Some(y)) => {
                if let Some(last) = vertices.last_mut() {
                    last.at.y = y;
                }
            }
            (40, Some(w)) => {
                if let Some(last) = vertices.last_mut() {
                    last.start = Some(w);
                }
            }
            (41, Some(w)) => {
                if let Some(last) = vertices.last_mut() {
                    last.end = Some(w);
                }
            }
            (42, Some(bulge)) => {
                if let Some(last) = vertices.last_mut() {
                    last.bulge = bulge;
                }
            }
            _ => {}
        }
    }
    (vertices, record.number(43).unwrap_or(0.0))
}

impl Importer {
    /// Add a polyline from its vertices. A bulge makes the segment from that
    /// vertex to the next an arc; `default` is the width of a segment that
    /// gives none.
    pub(super) fn polyline(
        &mut self,
        record: &Record,
        vertices: &[Vertex],
        default: (f64, f64),
        closed: bool,
    ) {
        if vertices.len() < 2 {
            self.damaged += 1;
            return;
        }
        let mut points: Vec<Point> = vertices.iter().map(|v| v.at).collect();
        // A bulge on the last vertex of an open polyline leads nowhere.
        let mut bulges: Vec<f64> = vertices
            .iter()
            .map(|v| if v.bulge.is_finite() { v.bulge } else { 0.0 })
            .collect();
        let mut widths: Vec<(f64, f64)> = vertices
            .iter()
            .map(|v| {
                let wide = |w: Option<f64>, default: f64| w.unwrap_or(default).max(0.0);
                (wide(v.start, default.0), wide(v.end, default.1))
            })
            .collect();
        if !closed {
            if let Some(last) = bulges.last_mut() {
                *last = 0.0;
            }
            if let Some(last) = widths.last_mut() {
                *last = (0.0, 0.0);
            }
        }
        if !bulge::has_arcs(&bulges) {
            bulges.clear();
        }
        if !width::has_widths(&widths) {
            widths.clear();
        }
        let spatial = record.name == "POLYLINE" && record.int(70).unwrap_or(0) & 8 != 0;
        if !spatial {
            let normal = Point::xyz(
                record.number(210).unwrap_or(0.0),
                record.number(220).unwrap_or(0.0),
                record.number(230).unwrap_or(1.0),
            );
            if normal.x == 0.0 && normal.y == 0.0 && normal.z != 0.0 {
                if normal.z < 0.0 {
                    for point in &mut points {
                        point.x = -point.x;
                        point.z = -point.z;
                    }
                    for bulge in &mut bulges {
                        *bulge = -*bulge;
                    }
                }
            } else if bulges.is_empty() && widths.is_empty() {
                if !world_points(&mut points, normal) {
                    self.damaged += 1;
                    return;
                }
            } else {
                self.skip("POLYLINE (tilted arcs or segment widths)");
                return;
            }
        }
        let elevated = points.iter().any(|point| point.z != 0.0);
        let entity = if !spatial
            && !elevated
            && points.len() == 2
            && !closed
            && bulges.is_empty()
            && widths.is_empty()
        {
            Entity::Line {
                start: points[0],
                end: points[1],
            }
        } else {
            // AutoCAD's donuts and circles are two vertices and two arcs.
            let polyline = Entity::Polyline {
                points,
                closed,
                bulges,
                widths,
            };
            if spatial || elevated {
                polyline
            } else {
                loricad_core::closed_pair::expanded(polyline)
            }
        };
        self.add(record, entity);
    }
}

/// Converts straight vertices in an object coordinate system to world coordinates.
fn world_points(points: &mut [Point], normal: Point) -> bool {
    let unit = |p: Point| {
        let length = p.x.hypot(p.y).hypot(p.z);
        (length > 0.0 && length.is_finite())
            .then(|| Point::xyz(p.x / length, p.y / length, p.z / length))
    };
    let Some(z) = unit(normal) else { return false };
    // The arbitrary axis algorithm chooses which world axis to cross with N.
    let x_axis = if z.x.abs() < 1.0 / 64.0 && z.y.abs() < 1.0 / 64.0 {
        Point::xyz(z.z, 0.0, -z.x)
    } else {
        Point::new(-z.y, z.x)
    };
    let Some(x) = unit(x_axis) else { return false };
    let y = Point::xyz(
        z.y * x.z - z.z * x.y,
        z.z * x.x - z.x * x.z,
        z.x * x.y - z.y * x.x,
    );
    for point in points.iter_mut() {
        *point = Point::xyz(
            point.x * x.x + point.y * y.x + point.z * z.x,
            point.x * x.y + point.y * y.y + point.z * z.y,
            point.x * x.z + point.y * y.z + point.z * z.z,
        );
    }
    points.iter().all(|point| point.is_finite())
}
