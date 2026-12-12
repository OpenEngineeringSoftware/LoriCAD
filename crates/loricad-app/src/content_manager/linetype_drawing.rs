//! The drawing's own linetypes, for This drawing in the Content Manager
//! (issue #324): its linetype table without BYLAYER, BYBLOCK and CONTINUOUS,
//! each as a library definition in the drawing's unit, with how many
//! objects and layers are set to it.
//!
//! A drawing keeps a linetype's dashes only: a complex linetype loaded from
//! the library has lost its text or shapes there, so it matches the
//! library's own (which keeps them) by its dashes.

use std::collections::HashMap;

use loricad_core::linetype::{Linetype, LinetypeDef, LinetypeId};
use loricad_core::LinetypeUse;
use loricad_core::{Document, StrokeElement};
use rust_i18n::t;

/// The drawing's linetypes by name, each with a line on what is set to it.
pub fn of_drawing(doc: &Document) -> Vec<(LinetypeDef, String)> {
    let metric = doc.units().metric();
    let mut uses: HashMap<LinetypeId, (usize, usize)> = HashMap::new();
    for (id, who) in doc.linetype_uses() {
        let (objects, layers) = uses.entry(id).or_default();
        match who {
            LinetypeUse::Object(_) | LinetypeUse::BlockObject(_) => *objects += 1,
            LinetypeUse::Layer(_) => *layers += 1,
            LinetypeUse::NewObjects | LinetypeUse::MLeaderStyle(_) => {}
        }
    }
    let mut found: Vec<(LinetypeDef, String)> = doc
        .linetypes()
        .records()
        .iter()
        .filter(|r| !r.id.is_special() && !r.is_continuous())
        .map(|r| {
            let (objects, layers) = uses.get(&r.id).copied().unwrap_or_default();
            let said = t!(
                "Objects set to it: %{objects}. Layers set to it: %{layers}.",
                objects = objects,
                layers = layers
            );
            (definition(r, metric), said.into_owned())
        })
        .collect();
    found.sort_by_key(|(d, _)| d.name.to_lowercase());
    found
}

/// A drawing's record as a library definition whose lengths are
/// millimetres when `metric`.
pub fn definition(record: &Linetype, metric: bool) -> LinetypeDef {
    let lengths: Vec<String> = record
        .elements
        .iter()
        .map(|e| e.to_dxf().to_string())
        .collect();
    LinetypeDef {
        name: record.name.clone(),
        description: record.description.clone(),
        source: format!("A,{}", lengths.join(",")),
        elements: record.elements.clone(),
        complex: false,
        metric,
    }
}

/// Whether two definitions draw the same dashes, whatever their units.
pub fn same(a: &LinetypeDef, b: &LinetypeDef) -> bool {
    let (a, b) = (a.for_drawing(true), b.for_drawing(true));
    let close = |x: f64, y: f64| (x - y).abs() <= 1e-6 * x.abs().max(y.abs()).max(1.0);
    a.len() == b.len()
        && a.iter().zip(&b).all(|pair| match pair {
            (StrokeElement::Dash(x), StrokeElement::Dash(y))
            | (StrokeElement::Gap(x), StrokeElement::Gap(y)) => close(*x, *y),
            (StrokeElement::Dot, StrokeElement::Dot) => true,
            _ => false,
        })
}

/// Why a `.lin` file, so the library, cannot hold `def`, if it cannot.
pub fn not_storable(def: &LinetypeDef) -> Option<String> {
    loricad_core::linetype::lin::pattern_problem(&def.elements)?;
    let said = if (2..=12).contains(&def.elements.len()) {
        t!("a .lin pattern cannot start with a gap")
    } else {
        t!("a .lin pattern has 2 to 12 elements")
    };
    Some(said.into_owned())
}

#[cfg(test)]
#[path = "linetype_drawing_tests.rs"]
mod tests;
