//! Shaping in an outline face. An installed font often lacks a character
//! (a TrueType style such as ISOCPEUR has no `ᵉ`): that character is drawn
//! in the bundled font instead, as a LC Roman run does, rather than as an
//! empty box. Only a character neither font has is reported missing.

use std::ops::Range;

use super::{is_space, Builder, Cluster, Elem, ShapedGlyph};
use crate::text::font::{self, FontFace};
use crate::text::layout::LayoutIssue;

impl Builder<'_> {
    /// Shape `text` in the state's outline face, falling back to the bundled
    /// face character by character. Sources are as for `segment`.
    pub(super) fn segment_outline(
        &mut self,
        text: &str,
        source: Range<usize>,
        literal: bool,
        state: usize,
    ) {
        let s = self.states[state];
        let face = s.outline_face();
        let fallback = FontFace::new(s.bold, s.italic);
        for (run, run_face) in face_runs(text, face, fallback) {
            let piece = text.get(run.clone()).unwrap_or("");
            self.segment_run(piece, run.start, run_face, &source, literal, state);
        }
    }

    /// Shape `text`, which starts at byte `offset` of the segment, in `face`.
    fn segment_run(
        &mut self,
        text: &str,
        offset: usize,
        face: FontFace,
        source: &Range<usize>,
        literal: bool,
        state: usize,
    ) {
        let cx = self.cx;
        let s = self.states[state];
        let Some((shaped, scale, tracking)) = self.shape_outline(text, &s, face) else {
            return;
        };
        let across = scale * cx.params.width_factor * s.width;
        let (infos, positions) = (shaped.glyph_infos(), shaped.glyph_positions());

        let mut starts: Vec<usize> = infos.iter().map(|i| i.cluster as usize).collect();
        starts.sort_unstable();
        starts.dedup();
        let mut i = 0;
        while i < infos.len() {
            let start = infos[i].cluster as usize;
            let mut cluster = Cluster {
                glyphs: Vec::new(),
                advance: 0.0,
                space: false,
                first: ' ',
                last: ' ',
                break_after: false,
                state,
                source: source.clone(),
                at_start: true,
                face,
                scale_y: scale,
                bars: Vec::new(),
                unit: false,
                weight: 0,
                slant: 0.0,
            };
            while i < infos.len() && infos[i].cluster as usize == start {
                let (info, pos) = (&infos[i], &positions[i]);
                if info.glyph_id == 0 {
                    self.issue(source.clone(), LayoutIssue::MissingGlyph);
                }
                cluster.glyphs.push(ShapedGlyph {
                    id: u16::try_from(info.glyph_id).unwrap_or(0),
                    size: 1.0,
                    dx: f64::from(pos.x_offset) * across,
                    dy: f64::from(pos.y_offset) * scale,
                });
                cluster.advance += f64::from(pos.x_advance) * across;
                i += 1;
            }
            // Tracking adds its space once, however many glyphs make the cluster.
            cluster.advance = (cluster.advance + tracking).max(0.0);
            let at = starts.partition_point(|&v| v <= start);
            let end = starts.get(at).copied().unwrap_or(text.len());
            let piece = text.get(start..end).unwrap_or("");
            cluster.first = piece.chars().next().unwrap_or(' ');
            cluster.last = piece.chars().next_back().unwrap_or(' ');
            cluster.space = !piece.is_empty() && piece.chars().all(is_space);
            if literal {
                cluster.source = source.start + offset + start..source.start + offset + end;
            } else {
                cluster.at_start = offset + start == 0;
            }
            self.elems.push(Elem::Cluster(cluster));
        }
    }
}

/// `text` cut into runs of one face: `face`, or `fallback` for a character
/// that `face` lacks and `fallback` has. A bundled face is never split.
pub(super) fn face_runs(
    text: &str,
    face: FontFace,
    fallback: FontFace,
) -> Vec<(Range<usize>, FontFace)> {
    let whole = vec![(0..text.len(), face)];
    if !matches!(face, FontFace::System(_)) {
        return whole;
    }
    let (Some(main), Some(spare)) = (font::face_of(face), font::face_of(fallback)) else {
        return whole;
    };
    let mut runs: Vec<(Range<usize>, FontFace)> = Vec::new();
    for (at, ch) in text.char_indices() {
        let end = at + ch.len_utf8();
        let lacking = main.glyph_index(ch).is_none() && spare.glyph_index(ch).is_some();
        let this = if lacking { fallback } else { face };
        match runs.last_mut() {
            Some((range, last)) if *last == this => range.end = end,
            _ => runs.push((at..end, this)),
        }
    }
    runs
}
