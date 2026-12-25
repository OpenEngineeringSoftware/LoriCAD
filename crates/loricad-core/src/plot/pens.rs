//! A plot style table read from a file: a style for each of AutoCAD's 255
//! colour numbers, its "pens".
//!
//! A [`Color`](crate::Color) keeps its shade, not its number, so the pen is
//! found again from the shade. Six pairs of numbers share one (1 and 10, 2
//! and 50, 3 and 90, 4 and 130, 5 and 170, 6 and 210): the lower one is used.
//! A colour no number has is a true colour, which a table leaves as it is.

use std::collections::HashMap;
use std::sync::Arc;

use super::styles::{grey, StyleTable};
use crate::aci::aci_rgb;
use crate::plot_settings::flags;
use crate::PlotSettings;

/// What a pen does to the objects of its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PenStyle {
    /// The colour printed; the object's own when there is none.
    pub color: Option<[u8; 3]>,
    /// Print the grey of the colour's lightness.
    pub gray: bool,
    /// How much ink, from 0 (none) to 100 (the full colour).
    pub screen: u8,
    /// The line width in millimetres; the object's own when there is none.
    pub width: Option<f64>,
}

impl PenStyle {
    /// Everything as the object has it.
    pub const OBJECT: Self = Self {
        color: None,
        gray: false,
        screen: 100,
        width: None,
    };
}

/// The styles of a `.ctb` file.
#[derive(Clone, Debug, PartialEq)]
pub struct PenTable {
    /// Pen 1 first.
    pens: Arc<[PenStyle]>,
    /// The table also sets something a plot does not apply (a linetype, line
    /// ends or joins, a fill pattern).
    pub partly_applied: bool,
}

impl PenTable {
    /// The table with `pens`, pen 1 first; one that is missing changes nothing.
    pub fn new(pens: Vec<PenStyle>, partly_applied: bool) -> Self {
        Self {
            pens: pens.into(),
            partly_applied,
        }
    }

    pub fn pen(&self, number: u8) -> PenStyle {
        let index = usize::from(number).wrapping_sub(1);
        self.pens.get(index).copied().unwrap_or(PenStyle::OBJECT)
    }

    /// The built-in table this one is, when nothing in it was changed: every
    /// AutoCAD comes with its own copy of these.
    pub fn same_as_built_in(&self) -> Option<StyleTable> {
        let all = |style| !self.partly_applied && (1..=255).all(|n| self.pen(n) == style);
        let object = PenStyle::OBJECT;
        [
            (StyleTable::Acad, object),
            (
                StyleTable::Monochrome,
                PenStyle {
                    color: Some([0; 3]),
                    ..object
                },
            ),
            (
                StyleTable::Grayscale,
                PenStyle {
                    gray: true,
                    ..object
                },
            ),
        ]
        .into_iter()
        .find_map(|(table, style)| all(style).then_some(table))
    }
}

/// The table a plot uses, ready to look pens up by shade.
pub(super) struct Pens<'a> {
    table: &'a PenTable,
    numbers: HashMap<[u8; 3], u8>,
}

impl<'a> Pens<'a> {
    /// None when the page setup is told not to use plot styles.
    pub(super) fn in_use(table: Option<&'a PenTable>, settings: &PlotSettings) -> Option<Self> {
        let table = table.filter(|_| settings.flags & flags::PLOT_PLOT_STYLES != 0)?;
        let mut numbers = HashMap::new();
        for number in (1..=255).filter(|n| *n != 7) {
            let (r, g, b) = aci_rgb(number);
            numbers.entry([r, g, b]).or_insert(number);
        }
        // Colour 7 is on the sheet as black.
        numbers.insert([0; 3], 7);
        Some(Self { table, numbers })
    }

    fn pen(&self, rgb: [u8; 3]) -> Option<PenStyle> {
        self.numbers.get(&rgb).map(|n| self.table.pen(*n))
    }

    /// The width the pen of `rgb` gives its lines, if it gives one.
    pub(super) fn width(&self, rgb: [u8; 3]) -> Option<f64> {
        self.pen(rgb)?.width
    }

    pub(super) fn ink(&self, rgb: [u8; 3]) -> [u8; 3] {
        let Some(pen) = self.pen(rgb) else {
            return rgb;
        };
        let mut out = pen.color.unwrap_or(rgb);
        if pen.gray {
            out = [grey(out); 3];
        }
        let screen = u32::from(pen.screen.min(100));
        // A half goes to the lighter shade, as in AutoCAD.
        out.map(|c| ((25_500 - (255 - u32::from(c)) * screen + 50) / 100) as u8)
    }

    /// What is behind words: left out where the pen makes it black, or the
    /// words would be black on black.
    pub(super) fn backdrop(&self, rgb: [u8; 3]) -> [u8; 3] {
        match self.ink(rgb) {
            [0, 0, 0] if rgb != [0; 3] => [255; 3],
            ink => ink,
        }
    }
}

#[cfg(test)]
#[path = "pens_tests.rs"]
mod tests;
