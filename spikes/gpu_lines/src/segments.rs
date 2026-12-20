//! The drawing as straight segments, flattened once at a world tolerance,
//! in `f32` relative to the middle of the drawing (so the large coordinates of
//! a survey drawing keep their precision), sorted into a grid of chunks so a
//! frame draws only the chunks on screen.

use std::collections::BTreeMap;
use std::ops::Range;

use loricad_core::linetype::paths::curve_outlines;
use loricad_core::{Bounds, Color, Document, Entity, Object, Point};

/// One segment as the GPU reads it: 20 bytes.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Seg {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub rgba: [u8; 4],
}

/// A square of the grid: its segments (a range of the sorted list) and the
/// box they reach, relative to the origin.
pub struct Chunk {
    pub range: Range<u32>,
    pub min: [f32; 2],
    pub max: [f32; 2],
}

/// What a kind of object gave.
#[derive(Default, Clone, Copy)]
pub struct Tally {
    pub objects: usize,
    pub segments: usize,
}

pub struct Built {
    pub segs: Vec<Seg>,
    pub chunks: Vec<Chunk>,
    /// The drawing's middle: every segment is relative to it.
    pub origin: Point,
    pub bounds: Bounds,
    pub tolerance: f64,
    pub drawn: BTreeMap<&'static str, Tally>,
    pub skipped: BTreeMap<&'static str, usize>,
}

/// Chunks across and down.
const GRID: usize = 64;
/// How deep block references are followed.
const DEPTH: u32 = 8;
const FOREGROUND: [u8; 4] = [225, 225, 225, 255];

fn kind(entity: &Entity) -> &'static str {
    match entity {
        Entity::Line { .. } => "line",
        Entity::Circle { .. } => "circle",
        Entity::Arc { .. } => "arc",
        Entity::Rectangle { .. } => "rectangle",
        Entity::Polyline { .. } => "polyline",
        Entity::Dimension(_) => "dimension",
        Entity::Ellipse(_) => "ellipse",
        Entity::Spline(_) => "spline",
        Entity::MText(_) => "mtext",
        Entity::Text(_) => "text",
        Entity::AttributeDefinition(_) => "attribute definition",
        Entity::Insert(_) => "insert",
        Entity::Hatch(_) => "hatch (boundary only)",
        Entity::Image(_) => "image",
        Entity::MLeader(_) => "mleader",
        Entity::Leader(_) => "leader",
        Entity::Table(_) => "table",
        Entity::Viewport(_) => "viewport",
        Entity::Point { .. } => "point",
        Entity::Xline { .. } => "xline",
        Entity::Ray { .. } => "ray",
    }
}

struct Flatten<'a> {
    doc: &'a Document,
    tolerance: f64,
    origin: Point,
    out: Vec<Seg>,
    built: BTreeMap<&'static str, Tally>,
    skipped: BTreeMap<&'static str, usize>,
}

impl Flatten<'_> {
    fn path(&mut self, points: &[Point], closed: bool, rgba: [u8; 4]) {
        let at = |p: &Point| [(p.x - self.origin.x) as f32, (p.y - self.origin.y) as f32];
        for pair in points.windows(2) {
            self.out.push(Seg {
                a: at(&pair[0]),
                b: at(&pair[1]),
                rgba,
            });
        }
        if let (true, Some(first), Some(last)) =
            (closed && points.len() > 2, points.first(), points.last())
        {
            self.out.push(Seg {
                a: at(last),
                b: at(first),
                rgba,
            });
        }
    }

    /// A drawable entity's lines; false if it has none this spike draws.
    fn entity(&mut self, entity: &Entity, rgba: [u8; 4]) -> bool {
        match entity {
            Entity::Dimension(d) => self.pictured(&d.picture(), rgba),
            Entity::Leader(l) => self.pictured(&l.picture(), rgba),
            Entity::MLeader(m) => self.pictured(&m.picture(), rgba),
            Entity::Table(t) => self.pictured(&t.picture(), rgba),
            Entity::Hatch(h) => match h.contours(self.tolerance) {
                Ok(contours) => {
                    for c in contours {
                        self.path(&c, true, rgba);
                    }
                    true
                }
                Err(_) => false,
            },
            _ => match curve_outlines(entity, self.tolerance, false) {
                Ok(Some(outlines)) => {
                    for (points, closed) in outlines {
                        self.path(&points, closed, rgba);
                    }
                    true
                }
                _ => false,
            },
        }
    }

    fn pictured(&mut self, pieces: &[Entity], rgba: [u8; 4]) -> bool {
        for piece in pieces {
            self.entity(piece, rgba);
        }
        true
    }

    fn object(&mut self, object: &Object, depth: u32) {
        let name = kind(&object.entity);
        let before = self.out.len();
        let drew = match &object.entity {
            Entity::Insert(_) if depth < DEPTH => match self.doc.insert_pieces(object) {
                Some(pieces) => {
                    for piece in &pieces {
                        self.object(piece, depth + 1);
                    }
                    true
                }
                None => false,
            },
            entity => {
                let rgba = match self.doc.color_of(object) {
                    Color::Foreground => FOREGROUND,
                    Color::Rgb(r, g, b) => [r, g, b, 255],
                };
                self.entity(entity, rgba)
            }
        };
        if depth > 0 {
            return; // counted with the reference that holds it
        }
        match drew {
            true => {
                let tally = self.built.entry(name).or_default();
                tally.objects += 1;
                tally.segments += self.out.len() - before;
            }
            false => *self.skipped.entry(name).or_default() += 1,
        }
    }
}

/// The model space of `doc`, flattened within `tolerance` drawing units.
pub fn build(doc: &Document, tolerance: f64) -> Option<Built> {
    let bounds = doc.bounds()?;
    let origin = Point::new(
        (bounds.min.x + bounds.max.x) * 0.5,
        (bounds.min.y + bounds.max.y) * 0.5,
    );
    let mut f = Flatten {
        doc,
        tolerance,
        origin,
        out: Vec::new(),
        built: BTreeMap::new(),
        skipped: BTreeMap::new(),
    };
    for object in doc.visible_in_rect(None, &[], bounds) {
        f.object(object, 0);
    }
    let (segs, chunks) = chunked(f.out, &bounds, origin);
    Some(Built {
        segs,
        chunks,
        origin,
        bounds,
        tolerance,
        drawn: f.built,
        skipped: f.skipped,
    })
}

/// Sort the segments by the chunk their middle is in.
fn chunked(segs: Vec<Seg>, bounds: &Bounds, origin: Point) -> (Vec<Seg>, Vec<Chunk>) {
    let lo = [
        (bounds.min.x - origin.x) as f32,
        (bounds.min.y - origin.y) as f32,
    ];
    let size = [
        ((bounds.max.x - bounds.min.x) as f32).max(1e-6),
        ((bounds.max.y - bounds.min.y) as f32).max(1e-6),
    ];
    let cell = |s: &Seg| {
        let at = |i: usize| {
            let mid = (s.a[i] + s.b[i]) * 0.5;
            (((mid - lo[i]) / size[i] * GRID as f32) as usize).min(GRID - 1)
        };
        at(1) * GRID + at(0)
    };
    let mut keyed: Vec<(usize, Seg)> = segs.into_iter().map(|s| (cell(&s), s)).collect();
    keyed.sort_by_key(|(k, _)| *k);
    let mut chunks = Vec::new();
    let mut start = 0;
    while start < keyed.len() {
        let key = keyed[start].0;
        let mut end = start;
        let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
        while end < keyed.len() && keyed[end].0 == key {
            let s = &keyed[end].1;
            for i in 0..2 {
                min[i] = min[i].min(s.a[i]).min(s.b[i]);
                max[i] = max[i].max(s.a[i]).max(s.b[i]);
            }
            end += 1;
        }
        chunks.push(Chunk {
            range: start as u32..end as u32,
            min,
            max,
        });
        start = end;
    }
    (keyed.into_iter().map(|(_, s)| s).collect(), chunks)
}

/// The runs of segments to draw for the world box `min`..`max` (relative to
/// the origin): visible chunks, neighbours joined.
pub fn visible(chunks: &[Chunk], min: [f32; 2], max: [f32; 2]) -> Vec<Range<u32>> {
    let mut runs: Vec<Range<u32>> = Vec::new();
    for c in chunks {
        let shows =
            c.max[0] >= min[0] && c.min[0] <= max[0] && c.max[1] >= min[1] && c.min[1] <= max[1];
        if !shows {
            continue;
        }
        match runs.last_mut() {
            Some(last) if last.end == c.range.start => last.end = c.range.end,
            _ => runs.push(c.range.clone()),
        }
    }
    runs
}
