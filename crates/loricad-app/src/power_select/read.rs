//! What one object reads for a property of Power Select, and how it is shown.

use loricad_core::{Attr, Color, Document, Object, Units};
use loricad_ui::key;
use serde_json::Value;

use super::Prop;
use crate::plugins::{data_of, ObjectKind};
use crate::properties;

/// How one object reads for a property.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Reading {
    Number(f64),
    Text(String),
    /// A plugin's data without the field.
    Missing,
}

fn colour_text(color: &Attr<Color>) -> String {
    match color {
        Attr::ByLayer => key!("ByLayer").to_owned(),
        Attr::ByBlock => key!("ByBlock").to_owned(),
        Attr::Set(Color::Foreground) => key!("White/Black").to_owned(),
        Attr::Set(Color::Rgb(r, g, b)) => format!("{r},{g},{b}"),
    }
}

/// The field `at` of the data the plugin of `kind` keeps on the object.
fn field(document: &Document, object: &Object, kind: Option<&ObjectKind>, at: usize) -> Reading {
    let value = kind.and_then(|kind| {
        let key = &kind.decl.field.get(at)?.key;
        data_of(kind.on(document, object.id)?)?.remove(key)
    });
    match value {
        Some(Value::String(text)) => Reading::Text(text),
        Some(Value::Bool(true)) => Reading::Text(key!("Yes").to_owned()),
        Some(Value::Bool(false)) => Reading::Text(key!("No").to_owned()),
        Some(Value::Number(n)) => n.as_f64().map_or(Reading::Missing, Reading::Number),
        _ => Reading::Missing,
    }
}

/// `kind` is the plugin's type a `Prop::Data` is a field of.
pub(super) fn read(
    document: &Document,
    object: &Object,
    prop: Prop,
    kind: Option<&ObjectKind>,
) -> Reading {
    let attrs = &object.attrs;
    match prop {
        Prop::Layer => Reading::Text(
            document
                .layer(attrs.layer)
                .map(|l| l.name.clone())
                .unwrap_or_default(),
        ),
        Prop::Color => Reading::Text(colour_text(&attrs.color)),
        Prop::Linetype => Reading::Text(match &attrs.linetype {
            Attr::ByLayer => key!("ByLayer").to_owned(),
            Attr::ByBlock => key!("ByBlock").to_owned(),
            Attr::Set(id) => document
                .linetypes()
                .get(*id)
                .map_or_else(String::new, |r| r.name.clone()),
        }),
        Prop::Lineweight => Reading::Text(match &attrs.lineweight {
            Attr::ByLayer => key!("ByLayer").to_owned(),
            Attr::ByBlock => key!("ByBlock").to_owned(),
            Attr::Set(w) => format!("{:.2} mm", f64::from(w.0) / 100.0),
        }),
        Prop::Data(at, _) => field(document, object, kind, at),
        Prop::LinetypeScale => Reading::Number(attrs.linetype_scale),
        Prop::Field(f) => Reading::Number(
            properties::object_value(document, object, f)
                / properties::shown_per(document, object.layout, f.unit()),
        ),
    }
}

/// The reading as the dialog lists it; nothing for one that has no value.
pub(super) fn show(units: &Units, prop: Prop, reading: &Reading) -> Option<String> {
    Some(match (reading, prop.unit()) {
        (Reading::Missing, _) => return None,
        (Reading::Number(n), _) if n.is_nan() => return None,
        (Reading::Text(t), _) => t.clone(),
        (Reading::Number(n), Some(unit)) => properties::format(units, unit, *n),
        (Reading::Number(n), None) => n.to_string(),
    })
}
