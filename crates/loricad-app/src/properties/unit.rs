//! The kinds of value a Properties row holds, and how each is written and
//! read in the drawing's units.

use loricad_core::dimension::Arrow;
use loricad_core::hatch::HatchStyle;
use loricad_core::mleader::MLeaderLineType;
use loricad_core::units::{
    format_angle, format_area, format_length, format_turn, parse_angle, parse_length_in,
};
use loricad_core::{AngleFormat, Color, Document, LayoutId, Units};

use loricad_ui::i18n::tr;
use rust_i18n::t;

use super::Field;
use crate::dynamic_input::sweep_units;
use crate::hatch_gradient::{kind_named, packed, parse_rgb, unpacked, KINDS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Length,
    /// A direction, read from the drawing's base angle in its angle direction.
    Angle,
    /// An amount of turn, whatever the base angle and direction.
    Turn,
    Area,
    /// A plain count.
    Count,
    /// A plain number with decimals, such as a scale factor.
    Factor,
    /// A scale written as a ratio, such as 1:50.
    Ratio,
    /// A size on paper, a plain number in the paper's unit whatever the
    /// drawing's, and the scale it was drawn for, read only.
    PaperLength,
    PaperScale,
    /// Yes or no.
    Flag,
    /// A hatch's fill: pattern, solid or gradient.
    Fill,
    /// A hatch's island style: normal, outer or ignore.
    Style,
    /// A gradient's kind (an index into `hatch_gradient::KINDS`).
    Gradient,
    /// A colour packed as `0xRRGGBB` (`hatch_gradient::packed`).
    Rgb,
    /// A multileader's leader type, arrowhead and content kind.
    LeaderType,
    Arrowhead,
    Content,
}

impl Unit {
    /// What follows a value of this kind in the drawing's units, for tooltips.
    pub fn suffix(self, units: &Units) -> String {
        let name = units.insert.abbreviation();
        match self {
            Unit::Length => name.to_owned(),
            Unit::Turn => Unit::Angle.suffix(&sweep_units(units)),
            Unit::Angle => match units.angle {
                AngleFormat::DecimalDegrees => "\u{b0}".to_owned(),
                format => format.label().to_lowercase(),
            },
            Unit::Area if name.is_empty() => String::new(),
            Unit::Area => format!("{name}\u{b2}"),
            // See `unit_name`.
            Unit::PaperLength
            | Unit::Count
            | Unit::Factor
            | Unit::Ratio
            | Unit::PaperScale
            | Unit::Flag
            | Unit::Fill
            | Unit::Style
            | Unit::Gradient
            | Unit::Rgb
            | Unit::LeaderType
            | Unit::Arrowhead
            | Unit::Content => String::new(),
        }
    }
}

impl Field {
    /// What kind of value the field holds.
    pub fn unit(self) -> Unit {
        match self {
            Field::Angle
            | Field::StartAngle
            | Field::EndAngle
            | Field::StartParameter
            | Field::EndParameter => Unit::Angle,
            Field::TotalAngle => Unit::Turn,
            Field::Area => Unit::Area,
            Field::Vertices
            | Field::Lines
            | Field::Degree
            | Field::ControlVertices
            | Field::Knots
            | Field::Rows
            | Field::Columns
            | Field::FitPoints => Unit::Count,
            Field::Closed | Field::Periodic | Field::Rational => Unit::Flag,
            Field::Locked | Field::Shown | Field::Clipped => Unit::Flag,
            Field::ViewScale => Unit::Ratio,
            Field::PaperHeight => Unit::PaperLength,
            Field::AnnotationScale => Unit::PaperScale,
            Field::Double | Field::Associative | Field::Dogleg | Field::Frame => Unit::Flag,
            Field::Backward | Field::UpsideDown => Unit::Flag,
            Field::LeaderType => Unit::LeaderType,
            Field::Arrowhead => Unit::Arrowhead,
            Field::ContentKind => Unit::Content,
            Field::Loops => Unit::Count,
            Field::FillKind => Unit::Fill,
            Field::HatchStyle => Unit::Style,
            Field::GradientName => Unit::Gradient,
            Field::Color1 | Field::Color2 => Unit::Rgb,
            Field::Centered => Unit::Flag,
            Field::ScaleX | Field::ScaleY | Field::RadiusRatio | Field::Scale => Unit::Factor,
            _ => Unit::Length,
        }
    }
}

/// What follows a value of this kind in `document`: the paper's unit for a
/// size on paper, else the drawing's ([`Unit::suffix`]).
pub fn unit_name(document: &Document, unit: Unit) -> String {
    match unit {
        Unit::PaperLength if document.sheet_unit_mm() == 1.0 => "mm".to_owned(),
        Unit::PaperLength => "in".to_owned(),
        _ => unit.suffix(document.units()),
    }
}

/// What a stored value is divided by to be shown: a viewport's scale reads as
/// on the paper of its sheet `layout` (`Document::viewport_real_size`).
pub fn shown_per(document: &Document, layout: Option<LayoutId>, unit: Unit) -> f64 {
    match layout {
        Some(layout) if unit == Unit::Ratio => document.viewport_real_size(layout),
        _ => 1.0,
    }
}

/// A value as the panel shows and edits it, in the drawing's units.
pub fn format(units: &Units, unit: Unit, value: f64) -> String {
    match unit {
        Unit::Length => format_length(units, value),
        Unit::Angle => format_angle(units, value.to_radians()),
        Unit::Turn => format_turn(&sweep_units(units), value.to_radians()),
        Unit::Area => format_area(units, value),
        Unit::Count => format!("{value:.0}"),
        Unit::Factor => format!("{value:.p$}", p = usize::from(units.length_precision)),
        Unit::Ratio | Unit::PaperScale => loricad_core::scale_label(value),
        // To four decimals: a drawing in metres may show none.
        Unit::PaperLength => ((value * 1e4).round() / 1e4).to_string(),
        Unit::Flag if value != 0.0 => t!("Yes").into_owned(),
        Unit::Flag => t!("No").into_owned(),
        Unit::Fill => match value.round() as i64 {
            0 => t!("Pattern"),
            1 => t!("Solid"),
            _ => t!("Gradient"),
        }
        .into_owned(),
        Unit::Style => HatchStyle::from_code(value.round() as i64)
            .map_or("?".into(), |s| tr(s.label()))
            .into_owned(),
        Unit::Gradient => KINDS
            .get(value.round() as usize)
            .map_or("?".into(), |k| tr(k.2))
            .into_owned(),
        Unit::Rgb => unpacked(value).map_or("?".into(), |[r, g, b]| {
            crate::colour_ui::name(Color::Rgb(r, g, b))
        }),
        Unit::LeaderType => MLeaderLineType::ALL
            .get(value.round() as usize)
            .map_or("?".into(), |t| tr(t.label()))
            .into_owned(),
        Unit::Arrowhead => Arrow::from_code(value.round() as i64)
            .map_or("?".into(), |a| tr(a.label()))
            .into_owned(),
        Unit::Content if value != 0.0 => t!("MText").into_owned(),
        Unit::Content => t!("None").into_owned(),
    }
}

/// Parse what the user typed, in the drawing's units. Tolerates surrounding
/// space and the drawing's unit name after a length or area.
pub fn parse(units: &Units, unit: Unit, text: &str) -> Option<f64> {
    let text = text.trim();
    let name = units.insert.abbreviation();
    let without = |mark: &str| match text.strip_suffix(mark) {
        Some(rest) if !mark.is_empty() => rest.trim_end(),
        _ => text,
    };
    let plain = |text: &str| text.parse().ok().filter(|v: &f64| v.is_finite());
    match unit {
        Unit::Length => parse_length_in(units, without(name)),
        Unit::PaperLength => parse_length_in(units, without("mm")),
        Unit::Angle => parse_angle(units, text).map(f64::to_degrees),
        Unit::Turn => parse_angle(&sweep_units(units), text).map(f64::to_degrees),
        Unit::Area => plain(without(&format!("{name}\u{b2}"))),
        Unit::Count | Unit::Factor => plain(text),
        Unit::Ratio => loricad_core::read_scale(text),
        // The words shown are also understood in the interface's language.
        _ if unit == Unit::Flag && shown_as(text, "Yes") => Some(1.0),
        _ if unit == Unit::Flag && shown_as(text, "No") => Some(0.0),
        Unit::Flag => match text.to_ascii_lowercase().as_str() {
            "yes" | "y" | "1" => Some(1.0),
            "no" | "n" | "0" => Some(0.0),
            _ => None,
        },
        Unit::Style => match text.to_ascii_lowercase().as_str() {
            "normal" | "n" | "0" => Some(0.0),
            "outer" | "o" | "1" => Some(1.0),
            "ignore" | "i" | "2" => Some(2.0),
            _ => (0..3)
                .find(|&code| {
                    HatchStyle::from_code(code).is_some_and(|s| shown_as(text, s.label()))
                })
                .map(|code| code as f64),
        },
        Unit::Gradient => kind_named(text)
            .or_else(|| KINDS.iter().position(|k| shown_as(text, k.2)))
            .map(|k| k as f64),
        Unit::Rgb => parse_rgb(text).map(packed),
        Unit::LeaderType => MLeaderLineType::ALL
            .iter()
            .position(|t| t.label().eq_ignore_ascii_case(text) || shown_as(text, t.label()))
            .map(|i| i as f64)
            .or_else(|| plain(text)),
        Unit::Arrowhead => Arrow::ALL
            .iter()
            .find(|a| a.label().eq_ignore_ascii_case(text) || shown_as(text, a.label()))
            .map(|a| a.code() as f64)
            .or_else(|| match text.to_ascii_lowercase().as_str() {
                "closed" => Some(0.0),
                "open" => Some(1.0),
                "tick" => Some(2.0),
                _ => plain(text),
            }),
        // Chosen by HATCH or by the style, not typed.
        Unit::Fill | Unit::Content | Unit::PaperScale => None,
    }
}

/// Whether `text` is how the English word `english` is shown in the
/// interface's language, ignoring case.
fn shown_as(text: &str, english: &str) -> bool {
    tr(english).to_lowercase() == text.to_lowercase()
}
