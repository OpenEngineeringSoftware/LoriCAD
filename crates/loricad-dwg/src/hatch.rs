//! Planar DWG hatches, per the Open Design Specification, §20.4.75.

use crate::bit::BitReader;
use crate::error::{DwgError, DwgErrorKind};
use crate::limits::DwgLimits;
use crate::object::ObjectStreams;
use crate::version::DwgVersion;

const MAX_LOOPS: u32 = 4096;
const MAX_EDGES: u32 = 65_536;
const MAX_VERTICES: u32 = 1_000_000;
const MAX_TOTAL: usize = 2_000_000;

#[derive(Clone, Debug, PartialEq)]
pub struct DwgHatch {
    pub elevation: f64,
    pub name: String,
    pub style: u16,
    pub pattern_type: u16,
    pub loops: Vec<DwgHatchLoop>,
    pub pattern: Option<DwgHatchPattern>,
    pub seed_points: Vec<[f64; 2]>,
    pub pixel_size: Option<f64>,
    pub associative: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DwgHatchLoop {
    pub flags: u32,
    pub boundary: DwgHatchBoundary,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DwgHatchBoundary {
    Polyline {
        points: Vec<[f64; 2]>,
        bulges: Vec<f64>,
        closed: bool,
    },
    Edges(Vec<DwgHatchEdge>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum DwgHatchEdge {
    Line {
        start: [f64; 2],
        end: [f64; 2],
    },
    Arc {
        center: [f64; 2],
        radius: f64,
        start: f64,
        end: f64,
        ccw: bool,
    },
    Ellipse {
        center: [f64; 2],
        axis: [f64; 2],
        ratio: f64,
        start: f64,
        end: f64,
        ccw: bool,
    },
    Spline(Box<DwgHatchSpline>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct DwgHatchSpline {
    pub degree: u32,
    pub periodic: bool,
    pub knots: Vec<f64>,
    pub controls: Vec<[f64; 2]>,
    pub weights: Vec<f64>,
    pub fits: Vec<[f64; 2]>,
    pub tangents: Option<[[f64; 2]; 2]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DwgHatchPattern {
    pub angle: f64,
    pub scale: f64,
    pub double: bool,
    pub lines: Vec<DwgPatternLine>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DwgPatternLine {
    pub angle: f64,
    pub base: [f64; 2],
    pub offset: [f64; 2],
    pub dashes: Vec<f64>,
}

enum Decoded {
    Hatch(DwgHatch),
    Unsupported(&'static str),
}

fn count(d: &BitReader<'_>, n: u32, max: u32, min_bits: u64) -> Result<usize, DwgError> {
    if n > max {
        return Err(d.error(DwgErrorKind::LimitExceeded {
            limit: "hatch items",
            value: u64::from(n),
        }));
    }
    if u64::from(n) * min_bits > d.remaining() {
        return Err(d.error(DwgErrorKind::Truncated));
    }
    Ok(n as usize)
}

fn budget(d: &BitReader<'_>, total: &mut usize, n: usize) -> Result<(), DwgError> {
    *total += n;
    if *total > MAX_TOTAL {
        return Err(d.error(DwgErrorKind::LimitExceeded {
            limit: "hatch boundary items",
            value: *total as u64,
        }));
    }
    Ok(())
}

/// `with_fits`: the fit points and their tangents follow (R2010 and later).
fn spline(
    d: &mut BitReader<'_>,
    total: &mut usize,
    with_fits: bool,
) -> Result<DwgHatchSpline, DwgError> {
    let degree = d.bl()?;
    let rational = d.bit()?;
    let periodic = d.bit()?;
    let knots = d.bl()?;
    let controls = d.bl()?;
    let knots = count(d, knots, MAX_VERTICES, 2)?;
    let controls = count(d, controls, MAX_VERTICES, 128)?;
    budget(d, total, knots + controls)?;
    let knots = (0..knots).map(|_| d.bd()).collect::<Result<_, _>>()?;
    let mut points = Vec::new();
    let mut weights = Vec::new();
    for _ in 0..controls {
        points.push(d.rd2()?);
        if rational {
            weights.push(d.bd()?);
        }
    }
    let fits = if with_fits { d.bl()? } else { 0 };
    let fits = count(d, fits, MAX_VERTICES, 128)?;
    budget(d, total, fits)?;
    let fits: Vec<_> = (0..fits).map(|_| d.rd2()).collect::<Result<_, _>>()?;
    let tangents = if fits.is_empty() {
        None
    } else {
        Some([d.rd2()?, d.rd2()?])
    };
    Ok(DwgHatchSpline {
        degree,
        periodic,
        knots,
        controls: points,
        weights,
        fits,
        tangents,
    })
}

fn edge(
    d: &mut BitReader<'_>,
    total: &mut usize,
    with_fits: bool,
) -> Result<Option<DwgHatchEdge>, DwgError> {
    Ok(Some(match d.rc()? {
        1 => DwgHatchEdge::Line {
            start: d.rd2()?,
            end: d.rd2()?,
        },
        2 => DwgHatchEdge::Arc {
            center: d.rd2()?,
            radius: d.bd()?,
            start: d.bd()?,
            end: d.bd()?,
            ccw: d.bit()?,
        },
        3 => DwgHatchEdge::Ellipse {
            center: d.rd2()?,
            axis: d.rd2()?,
            ratio: d.bd()?,
            start: d.bd()?,
            end: d.bd()?,
            ccw: d.bit()?,
        },
        4 => DwgHatchEdge::Spline(Box::new(spline(d, total, with_fits)?)),
        _ => return Ok(None),
    }))
}

fn boundary(
    d: &mut BitReader<'_>,
    flags: u32,
    total: &mut usize,
    with_fits: bool,
) -> Result<Option<DwgHatchBoundary>, DwgError> {
    if flags & 2 != 0 {
        let bulged = d.bit()?;
        let closed = d.bit()?;
        let n = d.bl()?;
        let n = count(d, n, MAX_VERTICES, 128)?;
        budget(d, total, n)?;
        let mut points = Vec::with_capacity(n);
        let mut bulges = Vec::new();
        for _ in 0..n {
            points.push(d.rd2()?);
            if bulged {
                bulges.push(d.bd()?);
            }
        }
        return Ok(Some(DwgHatchBoundary::Polyline {
            points,
            bulges,
            closed,
        }));
    }
    let n = d.bl()?;
    let n = count(d, n, MAX_EDGES, 8)?;
    budget(d, total, n)?;
    let mut edges = Vec::new();
    for _ in 0..n {
        let Some(e) = edge(d, total, with_fits)? else {
            return Ok(None);
        };
        edges.push(e);
    }
    Ok(Some(DwgHatchBoundary::Edges(edges)))
}

fn pattern(d: &mut BitReader<'_>) -> Result<DwgHatchPattern, DwgError> {
    let angle = d.bd()?;
    let scale = d.bd()?;
    let double = d.bit()?;
    let n = d.bs()?;
    let n = count(d, u32::from(n), 64, 12)?;
    let mut lines = Vec::with_capacity(n);
    for _ in 0..n {
        let angle = d.bd()?;
        let base = d.bd2()?;
        let offset = d.bd2()?;
        let n = d.bs()?;
        let n = count(d, u32::from(n), 64, 2)?;
        let dashes = (0..n).map(|_| d.bd()).collect::<Result<_, _>>()?;
        lines.push(DwgPatternLine {
            angle,
            base,
            offset,
            dashes,
        });
    }
    Ok(DwgHatchPattern {
        angle,
        scale,
        double,
        lines,
    })
}

pub(crate) fn read(
    s: &mut ObjectStreams<'_>,
    limits: &DwgLimits,
) -> Result<DwgHatch, &'static str> {
    match decode(s, limits) {
        Ok(Decoded::Hatch(hatch)) => Ok(hatch),
        Ok(Decoded::Unsupported(reason)) => Err(reason),
        Err(error) => Err(match error.kind {
            DwgErrorKind::LimitExceeded { .. } => "HATCH (too large)",
            _ => "HATCH (unreadable)",
        }),
    }
}

fn decode(s: &mut ObjectStreams<'_>, limits: &DwgLimits) -> Result<Decoded, DwgError> {
    let with_fits = s.version() >= DwgVersion::R2010;
    if s.data.bl()? != 0 {
        return Ok(Decoded::Unsupported("HATCH (gradient fill)"));
    }
    s.data.bl()?; // reserved
    s.data.bd()?; // gradient angle
    s.data.bd()?; // shift
    s.data.bl()?; // single colour
    s.data.bd()?; // tint
    let stops = s.data.bl()?;
    let stops = count(&s.data, stops, 8, 8)?;
    for _ in 0..stops {
        s.data.bd()?;
        crate::common::read_table_color(s, limits)?;
    }
    s.text(limits.max_string_code_units)?; // gradient name
    let d = &mut s.data;
    let elevation = d.bd()?;
    let [x, y, z] = d.bd3()?;
    if !(x.is_finite() && y.is_finite() && z.is_finite() && z > 0.0)
        || x.abs() > z * 1e-9
        || y.abs() > z * 1e-9
    {
        return Ok(Decoded::Unsupported(
            "HATCH (not facing up in the drawing plane)",
        ));
    }
    let name = s.text(limits.max_string_code_units)?;
    let d = &mut s.data;
    let solid = d.bit()?;
    let associative = d.bit()?;
    let n = d.bl()?;
    let n = count(d, n, MAX_LOOPS, 6)?;
    let mut loops = Vec::with_capacity(n);
    let mut total = 0;
    for _ in 0..n {
        let flags = d.bl()?;
        let Some(boundary) = boundary(d, flags, &mut total, with_fits)? else {
            return Ok(Decoded::Unsupported("HATCH (unknown boundary edge)"));
        };
        // The following handles are for optional associations, not geometry.
        d.bl()?;
        loops.push(DwgHatchLoop { flags, boundary });
    }
    let style = d.bs()?;
    let pattern_type = d.bs()?;
    let pattern = if solid { None } else { Some(pattern(d)?) };
    let pixel_size = if loops.iter().any(|l| l.flags & 4 != 0) {
        Some(d.bd()?)
    } else {
        None
    };
    let n = d.bl()?;
    let n = count(d, n, 1024, 128)?;
    let seed_points = (0..n).map(|_| d.rd2()).collect::<Result<_, _>>()?;
    Ok(Decoded::Hatch(DwgHatch {
        elevation,
        name,
        style,
        pattern_type,
        loops,
        pattern,
        seed_points,
        pixel_size,
        associative,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{BitWriter, Buffers};

    #[test]
    fn reads_a_pattern_and_its_closed_polyline() {
        let mut data = BitWriter::new();
        data.bl(0).bl(0).bd(0.0).bd(0.0).bl(0).bd(0.0).bl(0); // Gradient header.
        data.bd(0.0).bd3([0.0, 0.0, 1.0]).bit(false).bit(true);
        data.bl(1).bl(2).bit(false).bit(true).bl(4);
        for point in [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]] {
            data.rd2(point);
        }
        data.bl(1).bs(0).bs(1); // One source reference, normal style, predefined.
        data.bd(0.5).bd(2.0).bit(false).bs(1);
        data.bd(0.5).bd(0.0).bd(0.0).bd(0.0).bd(1.0).bs(2);
        data.bd(3.0).bd(-2.0).bl(0);
        let mut strings = BitWriter::new();
        strings.text("").text("ANSI31");
        let mut buffers = Buffers::new(&data, &strings, &BitWriter::new());
        let limits = DwgLimits::default();
        let hatch = read(&mut buffers.streams(), &limits).unwrap();
        assert_eq!(hatch.name, "ANSI31");
        assert!(hatch.associative);
        let [boundary] = &hatch.loops[..] else {
            panic!("expected one loop")
        };
        let DwgHatchBoundary::Polyline { points, closed, .. } = &boundary.boundary else {
            panic!("expected polyline");
        };
        assert!(*closed);
        assert_eq!(points[2], [4.0, 4.0]);
        let pattern = hatch.pattern.unwrap();
        assert_eq!((pattern.angle, pattern.scale), (0.5, 2.0));
        assert_eq!(pattern.lines[0].offset, [0.0, 1.0]);
        assert_eq!(pattern.lines[0].dashes, [3.0, -2.0]);
        buffers.data.truncate(buffers.data.len() - 3);
        assert_eq!(
            read(&mut buffers.streams(), &limits),
            Err("HATCH (unreadable)")
        );
    }
}
