//! Plot style tables: what a colour becomes on paper.
//!
//! A page setup names its table as AutoCAD does (`monochrome.ctb`). The usual
//! ones are built in, worked out here rather than read from a file. The table
//! is applied to the finished sheet, so nothing drawn can miss it. Pictures
//! keep their colours.

use super::pens::Pens;
use super::PlotSheet;
use crate::plot_settings::flags;
use crate::PlotSettings;

/// What a fill is on the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillRole {
    /// Something drawn: text, a hatch, an arrowhead, a wide line.
    Ink,
    /// One shade of a gradient, which no pen of a table is for.
    Shade,
    /// The colour behind words (a text's background, a table cell's fill).
    Backdrop,
    /// The paper itself, hiding what is under it (a text's mask in the
    /// window's colour): white here, the background in a preview.
    Paper,
}

/// The plot style table a page setup names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleTable {
    /// No table: the drawing's colours.
    None,
    /// `acad.ctb`: the drawing's colours too.
    Acad,
    /// `monochrome.ctb`: everything black, true colours included (AutoCAD
    /// leaves those in colour).
    Monochrome,
    /// `grayscale.ctb`: each colour as the grey of its lightness.
    Grayscale,
    /// A table that is not built in: an office's own `.ctb`, applied from its
    /// file (`PenTable`) when there is one, or a `.stb`. Without a file, the
    /// drawing's colours. The name is kept.
    Unknown,
}

impl StyleTable {
    /// The tables LoriCAD has, in the order they are offered.
    pub const BUILT_IN: [Self; 3] = [Self::Acad, Self::Monochrome, Self::Grayscale];

    /// The table `name` stands for, in any case.
    pub fn named(name: &str) -> Self {
        let name = name.trim();
        if name.is_empty() {
            return Self::None;
        }
        (Self::BUILT_IN.into_iter())
            .find(|t| name.eq_ignore_ascii_case(t.file_name()))
            .unwrap_or(Self::Unknown)
    }

    /// The name a page setup keeps for it, AutoCAD's own; empty for no table
    /// and for one that is not built in.
    pub fn file_name(self) -> &'static str {
        match self {
            Self::None | Self::Unknown => "",
            Self::Acad => "acad.ctb",
            Self::Monochrome => "monochrome.ctb",
            Self::Grayscale => "grayscale.ctb",
        }
    }

    /// The table a plot with `settings` uses: none when it is told not to use
    /// plot styles, whatever name is stored.
    pub fn in_use(settings: &PlotSettings) -> Self {
        if settings.flags & flags::PLOT_PLOT_STYLES == 0 {
            Self::None
        } else {
            Self::named(&settings.style_sheet)
        }
    }

    fn ink(self, rgb: [u8; 3]) -> [u8; 3] {
        match self {
            Self::None | Self::Acad | Self::Unknown => rgb,
            Self::Monochrome => [0; 3],
            Self::Grayscale => [grey(rgb); 3],
        }
    }

    /// What is behind words: left out when all is black, or the words would
    /// be black on black.
    fn backdrop(self, rgb: [u8; 3]) -> [u8; 3] {
        match self {
            Self::Monochrome => [255; 3],
            _ => self.ink(rgb),
        }
    }
}

/// How light a colour looks, as a grey (Rec. 601 weights).
pub(super) fn grey([r, g, b]: [u8; 3]) -> u8 {
    let [r, g, b] = [r, g, b].map(u32::from);
    ((299 * r + 587 * g + 114 * b + 500) / 1000) as u8
}

/// The sheet with the colours the table of its page setup gives: the one read
/// from a file (`pens`), or else the built-in one.
pub(super) fn coloured(
    mut sheet: PlotSheet,
    settings: &PlotSettings,
    pens: Option<&Pens>,
) -> PlotSheet {
    let table = StyleTable::in_use(settings);
    let ink = |rgb| pens.map_or_else(|| table.ink(rgb), |p| p.ink(rgb));
    for path in &mut sheet.paths {
        path.rgb = ink(path.rgb);
    }
    for fill in &mut sheet.fills {
        fill.rgb = match fill.role {
            FillRole::Ink => ink(fill.rgb),
            FillRole::Shade if pens.is_some() => fill.rgb,
            FillRole::Shade => table.ink(fill.rgb),
            FillRole::Backdrop => {
                pens.map_or_else(|| table.backdrop(fill.rgb), |p| p.backdrop(fill.rgb))
            }
            FillRole::Paper => fill.rgb,
        };
    }
    sheet
}

#[cfg(test)]
#[path = "styles_tests.rs"]
mod tests;
