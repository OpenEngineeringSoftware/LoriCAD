//! From parsed nodes to shaped clusters: the character state at each point
//! of the contents, and the glyphs each run of text shapes to.

use std::ops::Range;

use rustybuzz::ttf_parser::Tag;
use rustybuzz::{Feature, GlyphBuffer, UnicodeBuffer};

use super::{Context, LayoutDiagnostic, LayoutIssue};
use crate::text::font::{self, FontFace};
use crate::text::fontctl::font_parts;
use crate::text::paragraph::ParagraphStyle;
use crate::text::parse::{Format, NodeKind, ParsedMText};
use crate::text::stack::split_stack;
use crate::text_style::{BUNDLED_FAMILY, LC_ROMAN_FAMILY};

pub(super) use crate::text::charstate::CharState;

mod outline;
mod stroke;

pub(super) struct ShapedGlyph {
    pub id: u16,
    /// A multiple of the run's size: 1, or the smaller size of a stack.
    pub size: f64,
    /// Offsets from the pen, in drawing units.
    pub dx: f64,
    pub dy: f64,
}

pub(super) struct Cluster {
    pub glyphs: Vec<ShapedGlyph>,
    pub advance: f64,
    /// Only white space, which may hang past the end of a line.
    pub space: bool,
    pub first: char,
    pub last: char,
    pub break_after: bool,
    pub state: usize,
    pub source: Range<usize>,
    /// Whether a caret may sit before it: always for literal text, and for
    /// text made from a control (a stack) only at the control's start.
    pub at_start: bool,
    /// The face it was shaped in, and drawing units per font unit in it.
    pub face: FontFace,
    pub scale_y: f64,
    /// Lines drawn with it (a fraction bar), relative to its origin.
    pub bars: Vec<Bar>,
    /// Stacked text: one unit that is never broken or split.
    pub unit: bool,
    /// For a stroke face, the pen width in thousandths of the cap height
    /// and the slant italic adds in degrees; 0 for an outline face.
    pub weight: u16,
    pub slant: f64,
}

/// A bar across a stack, in drawing units from the cluster's origin.
pub(super) struct Bar {
    pub x0: f64,
    pub x1: f64,
    pub y: f64,
    pub thickness: f64,
}

/// The size of stacked text, as a multiple of the text height.
const STACK_SIZE: f64 = 0.7;

pub(super) enum Elem {
    Cluster(Cluster),
    Tab {
        state: usize,
        source: Range<usize>,
    },
    Hard {
        source: Range<usize>,
    },
    /// A paragraph control: no width, but it sets the paragraph's indents and tabs.
    Para {
        style: ParagraphStyle,
        source: Range<usize>,
    },
}

pub(super) struct Built {
    pub elems: Vec<Elem>,
    pub states: Vec<CharState>,
    pub diagnostics: Vec<LayoutDiagnostic>,
}

fn is_space(c: char) -> bool {
    c.is_whitespace() && c != '\u{a0}'
}

fn is_cjk(c: char) -> bool {
    matches!(u32::from(c),
        0x2E80..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

struct Builder<'a> {
    cx: &'a Context,
    elems: Vec<Elem>,
    states: Vec<CharState>,
    diagnostics: Vec<LayoutDiagnostic>,
    stack: Vec<usize>,
}

pub(super) fn build(parsed: &ParsedMText, source: &str, cx: &Context) -> Built {
    let base = CharState {
        bold: cx.params.bold,
        italic: cx.params.italic,
        stroke: cx.params.stroke,
        system_face: cx.params.system_face,
        ..CharState::plain(cx.params.height)
    };
    let mut b = Builder {
        cx,
        elems: Vec::new(),
        states: vec![base],
        diagnostics: Vec::new(),
        stack: Vec::new(),
    };
    let mut state = 0;
    for node in &parsed.nodes {
        let range = node.source.clone();
        let text = &source[range.clone()];
        match &node.kind {
            NodeKind::Text => b.segment(text, range, true, state),
            NodeKind::EscapedChar => b.segment(&text[1..], range, false, state),
            NodeKind::NonBreakingSpace => b.segment("\u{a0}", range, false, state),
            NodeKind::Unicode(c) => b.segment(c.encode_utf8(&mut [0; 4]), range, false, state),
            NodeKind::Tab => b.elems.push(Elem::Tab {
                state,
                source: range,
            }),
            NodeKind::ParagraphBreak => b.elems.push(Elem::Hard { source: range }),
            NodeKind::Paragraph(style) => b.elems.push(Elem::Para {
                style: style.clone(),
                source: range,
            }),
            NodeKind::Stack => b.stack(text, range, state),
            NodeKind::Field => match crate::mtext::marker_index(text)
                .and_then(|n| b.cx.fields.get(n))
                .cloned()
            {
                Some(shown) => b.segment(&shown, range, false, state),
                None => b.issue(range, LayoutIssue::FieldNotEvaluated),
            },
            NodeKind::Opaque(reason) => b.issue(range, LayoutIssue::Skipped(*reason)),
            NodeKind::Push => b.stack.push(state),
            NodeKind::Pop => state = b.stack.pop().unwrap_or(state),
            NodeKind::Format(format) => {
                if let Some(mut next) = b.states[state].after(*format) {
                    if matches!(format, Format::Font(_)) {
                        let family = font_parts(text).family;
                        next.system_face = None;
                        if family.eq_ignore_ascii_case(LC_ROMAN_FAMILY) {
                            next.stroke = true;
                        } else if family.eq_ignore_ascii_case(BUNDLED_FAMILY) {
                            next.stroke = false;
                        } else if let Some(face) =
                            FontFace::installed(family, next.bold, next.italic)
                        {
                            next.stroke = false;
                            next.system_face = Some(face);
                        } else {
                            b.issue(range, LayoutIssue::FontSubstituted);
                        }
                    }
                    b.states.push(next);
                    state = b.states.len() - 1;
                }
            }
        }
    }
    b.mark_breaks();
    Built {
        elems: b.elems,
        states: b.states,
        diagnostics: b.diagnostics,
    }
}

impl Builder<'_> {
    fn issue(&mut self, range: Range<usize>, issue: LayoutIssue) {
        self.diagnostics.push(LayoutDiagnostic { range, issue });
    }

    /// Shape `text` and add its clusters. For literal text, byte `i` of it
    /// is byte `source.start + i` of the contents; otherwise a cluster's
    /// source is the whole node.
    fn segment(&mut self, text: &str, source: Range<usize>, literal: bool, state: usize) {
        if text.is_empty() {
            return;
        }
        let cx = self.cx;
        let s = self.states[state];
        if let Some(look) = stroke::look(cx, &s) {
            self.segment_stroke(&look, text, source, literal, state);
            return;
        }
        self.segment_outline(text, source, literal, state);
    }

    /// Shape `text` as one run at `size` times the text height: its glyphs
    /// with their pen offsets, and the run's advance.
    fn shape_flat(&self, text: &str, state: usize, size: f64) -> (Vec<ShapedGlyph>, f64) {
        if text.is_empty() {
            return (Vec::new(), 0.0);
        }
        let s = self.states[state];
        if let Some(look) = stroke::look(self.cx, &s) {
            return self.shape_flat_stroke(&look, text, state, size);
        }
        let face = s.outline_face();
        let Some((shaped, scale, tracking)) = self.shape_outline(text, &s, face) else {
            return (Vec::new(), 0.0);
        };
        let across = scale * self.cx.params.width_factor * s.width * size;
        let mut pen = 0.0;
        let mut glyphs = Vec::new();
        for (info, pos) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
            glyphs.push(ShapedGlyph {
                id: u16::try_from(info.glyph_id).unwrap_or(0),
                size,
                dx: pen + f64::from(pos.x_offset) * across,
                dy: f64::from(pos.y_offset) * scale * size,
            });
            pen += (f64::from(pos.x_advance) * across + tracking * size).max(0.0);
        }
        (glyphs, pen)
    }

    fn shape_outline(
        &self,
        text: &str,
        s: &CharState,
        face: FontFace,
    ) -> Option<(GlyphBuffer, f64, f64)> {
        let hb = font::face_of(face)?;
        let metrics = font::metrics_of(face)?;
        let scale = s.height / metrics.cap_height;
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        // AutoCAD MTEXT uses unkerned advances and rounds tracking toward
        // zero in font units, using the font's average character width.
        let mut features = &[][..];
        let no_kerning = [Feature::new(Tag::from_bytes(b"kern"), 0, ..)];
        let mut tracking = s.tracking_extra();
        if !self.cx.params.single_line && matches!(face, FontFace::System(_)) {
            features = &no_kerning;
            if let Some(width) = metrics.average_width {
                tracking = ((s.tracking - 1.0) * width).trunc() * scale;
            }
        }
        Some((rustybuzz::shape(hb, features, buffer), scale, tracking))
    }

    /// A stack: the numerator over the denominator at a smaller size, with
    /// a bar for `/`, none for `^`, and slanted for `#`. It is one cluster,
    /// so it wraps, is selected and is deleted as a unit.
    fn stack(&mut self, text: &str, range: Range<usize>, state: usize) {
        let payload = text.get(2..text.len().saturating_sub(1)).unwrap_or("");
        let parts = split_stack(payload);
        let Some(divider) = parts.divider else {
            self.segment(&parts.numerator, range, false, state);
            return;
        };
        let s = self.states[state];
        let look = stroke::look(self.cx, &s);
        let face = look
            .as_ref()
            .map_or_else(|| s.outline_face(), |_| FontFace::LcRoman);
        let cap_height = match &look {
            Some(l) => l.font.metrics.cap_height,
            None => match font::metrics_of(face) {
                Some(m) => m.cap_height,
                None => return,
            },
        };
        let h = s.height;
        let (num, nw) = self.shape_flat(&parts.numerator, state, STACK_SIZE);
        let (den, dw) = self.shape_flat(&parts.denominator, state, STACK_SIZE);
        let (mut glyphs, mut bars) = (Vec::new(), Vec::new());
        let mut place = |run: Vec<ShapedGlyph>, dx: f64, dy: f64| {
            glyphs.extend(run.into_iter().map(|g| ShapedGlyph {
                dx: g.dx + dx,
                dy: g.dy + dy,
                ..g
            }));
        };
        let width = if divider == '#' {
            let (slash, sw) = self.shape_flat("/", state, 1.0);
            place(num, 0.0, 0.35 * h);
            place(slash, nw, 0.0);
            place(den, nw + sw, -0.25 * h);
            nw + sw + dw
        } else {
            let width = nw.max(dw) + 0.16 * h;
            let (up, down) = if divider == '/' {
                (0.40 * h, -0.45 * h)
            } else {
                (0.45 * h, -0.35 * h)
            };
            place(num, (width - nw) / 2.0, up);
            place(den, (width - dw) / 2.0, down);
            if divider == '/' {
                bars.push(Bar {
                    x0: 0.0,
                    x1: width,
                    y: 0.32 * h,
                    thickness: 0.05 * h,
                });
            }
            width
        };
        self.elems.push(Elem::Cluster(Cluster {
            glyphs,
            advance: width,
            space: false,
            first: parts.numerator.chars().next().unwrap_or(' '),
            last: parts.denominator.chars().next_back().unwrap_or(' '),
            break_after: false,
            state,
            source: range,
            at_start: true,
            face,
            scale_y: h / cap_height,
            bars,
            unit: true,
            weight: look.as_ref().map_or(0, |l| l.weight),
            slant: look.as_ref().map_or(0.0, |l| l.slant),
        }));
    }

    /// Where a line may end: after white space and hyphens, and around
    /// ideographs.
    fn mark_breaks(&mut self) {
        let firsts: Vec<Option<char>> = self
            .elems
            .iter()
            .skip(1)
            .map(|e| match e {
                Elem::Cluster(c) => Some(c.first),
                _ => None,
            })
            .chain(std::iter::once(None))
            .collect();
        for (elem, next) in self.elems.iter_mut().zip(firsts) {
            if let Elem::Cluster(c) = elem {
                c.break_after = !c.unit
                    && (is_space(c.last)
                        || c.last == '-'
                        || is_cjk(c.last)
                        || next.is_some_and(is_cjk));
            }
        }
    }
}
