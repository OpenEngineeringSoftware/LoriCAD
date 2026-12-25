//! Reading a colour-dependent plot style table, AutoCAD's `.ctb` file.
//!
//! The file is a line of text, twelve bytes (a checksum, the length of the
//! text and the length compressed) and the text compressed with zlib. The
//! text is lines of `name=value` inside groups `name{` ... `}`: one group in
//! `plot_style` for each colour number, counted from 0, and the list of line
//! widths they choose from. Checked on files from AutoCAD 2018, 2021 and
//! LT 2027.

use std::collections::HashMap;

use loricad_core::plot::{PenStyle, PenTable};

const SIGNATURE: &[u8] = b"PIAFILEVERSION_2.0,CTBVER1,compress\r\npmzlibcodec";
/// The signature, then the checksum and the two lengths.
const HEADER: usize = SIGNATURE.len() + 12;
/// The most a file may hold: AutoCAD's are about 5 KB, and 90 KB of text.
pub(crate) const MAX_FILE: u64 = 1 << 20;
const MAX_TEXT: usize = 4 << 20;
const PENS: usize = 255;
/// The widest line taken, in millimetres.
const MAX_WIDTH: f64 = 100.0;

/// Bits of `color_policy`.
const GRAYSCALE: i64 = 2;
const OWN_COLOR: i64 = 4;

/// The values that leave a thing to the object or, for a fill, draw it solid.
const PLAIN: [(&str, &str); 4] = [
    ("linetype", "31"),
    ("end_style", "4"),
    ("join_style", "5"),
    ("fill_style", "73"),
];

/// Why a plot style table could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableError {
    /// The file cannot be opened.
    Unavailable,
    /// It is something else, whatever its name says.
    NotATable,
    /// It is one, but its contents cannot be read.
    Damaged,
}

/// The table in the bytes of a `.ctb` file.
pub fn read_ctb(bytes: &[u8]) -> Result<PenTable, TableError> {
    if !bytes.starts_with(SIGNATURE) {
        return Err(TableError::NotATable);
    }
    let packed = bytes.get(HEADER..).ok_or(TableError::Damaged)?;
    let text = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(packed, MAX_TEXT)
        .map_err(|_| TableError::Damaged)?;
    parse(&String::from_utf8_lossy(&text)).ok_or(TableError::Damaged)
}

fn parse(text: &str) -> Option<PenTable> {
    let mut groups: Vec<&str> = Vec::new();
    let mut pens: HashMap<usize, HashMap<&str, &str>> = HashMap::new();
    let mut widths: HashMap<usize, f64> = HashMap::new();
    for line in text.lines() {
        let line = line.trim_matches(|c: char| c.is_whitespace() || c == '\0');
        // A text value starts with a quote, and may hold anything after it.
        if let Some((name, value)) = line.split_once('=') {
            match groups[..] {
                ["plot_style", pen] => {
                    let pen: usize = pen.parse().ok()?;
                    pens.entry(pen).or_default().insert(name, value);
                }
                ["custom_lineweight_table"] => {
                    let width = value
                        .parse()
                        .ok()
                        .filter(|w| (0.0..=MAX_WIDTH).contains(w))?;
                    widths.insert(name.parse().ok()?, width);
                }
                _ => {}
            }
        } else if let Some(name) = line.strip_suffix('{') {
            groups.push(name);
        } else if line == "}" {
            groups.pop()?;
        }
    }
    // A file cut short leaves a group open.
    if !groups.is_empty() || pens.is_empty() || pens.keys().any(|pen| *pen >= PENS) {
        return None;
    }
    let partly = |pen: &HashMap<&str, &str>| {
        (PLAIN.iter()).any(|(name, plain)| pen.get(name).is_some_and(|v| v != plain))
    };
    let partly_applied = pens.values().any(partly);
    let styles = (0..PENS)
        .map(|i| match pens.get(&i) {
            Some(pen) => style(pen, &widths),
            None => Some(PenStyle::OBJECT),
        })
        .collect::<Option<Vec<_>>>()?;
    Some(PenTable::new(styles, partly_applied))
}

/// One pen; nothing when a value makes no sense.
fn style(pen: &HashMap<&str, &str>, widths: &HashMap<usize, f64>) -> Option<PenStyle> {
    let number = |name: &str, missing: i64| match pen.get(name) {
        Some(value) => value.parse::<i64>().ok(),
        None => Some(missing),
    };
    let policy = number("color_policy", 0)?;
    // Blue, green and red from the lowest byte; the highest says what kind
    // of colour it is.
    let color = number("color", -1)?;
    let channel = |shift: u32| ((color >> shift) & 0xff) as u8;
    let screen = number("screen", 100).filter(|s| (0..=100).contains(s))?;
    Some(PenStyle {
        color: (policy & OWN_COLOR != 0).then(|| [channel(16), channel(8), channel(0)]),
        gray: policy & GRAYSCALE != 0,
        screen: screen as u8,
        // 0 is the object's own width; the list starts at 1.
        width: match number("lineweight", 0)? {
            0 => None,
            n => Some(*widths.get(&usize::try_from(n - 1).ok()?)?),
        },
    })
}

#[cfg(test)]
#[path = "ctb_tests.rs"]
pub(crate) mod tests;
