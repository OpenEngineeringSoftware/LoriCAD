//! The Properties rows of annotations a scale zone sized: the text's height as
//! it is on paper, and the scale a dimension or leader was drawn for. They
//! come from the object's attributes, where the other rows need only its
//! geometry. A picture's scale, which its definition counts from, is here for
//! the same reason.

use loricad_core::{is_annotation, Document, Entity, Object};
use loricad_ui::key;

use super::shared::shared_value;
use super::{common_rows, image, row, rows, value, with_value, Field, Row, Unit};

const HEIGHT: Row = row(
    Field::PaperHeight,
    key!("Paper height"),
    Unit::PaperLength,
    true,
);
const SCALE: Row = row(
    Field::AnnotationScale,
    key!("Annotation scale"),
    Unit::PaperScale,
    false,
);

/// How many drawing units make one unit of paper for `object`, when a zone
/// sized it. Nothing once it is on a sheet, where its size is the real one.
fn paper_unit(object: &Object) -> Option<f64> {
    object
        .attrs
        .annotation_scale
        .filter(|_| object.layout.is_none() && is_annotation(&object.entity))
}

fn is_text(entity: &Entity) -> bool {
    matches!(entity, Entity::Text(_) | Entity::MText(_))
}

/// The rows every one of `objects` has: those of their geometry, the height
/// on paper after the height, and the scale last (a text shows its height
/// instead).
pub fn object_rows(objects: &[&Object]) -> Vec<Row> {
    let entities: Vec<&Entity> = objects.iter().map(|o| &o.entity).collect();
    let mut found = common_rows(&entities);
    if objects.iter().any(|o| paper_unit(o).is_none()) {
        return found;
    }
    if let Some(at) = found.iter().position(|r| r.field == Field::Height) {
        found.insert(at + 1, HEIGHT);
    }
    if !objects.is_empty() && !entities.iter().any(|e| is_text(e)) {
        found.push(SCALE);
    }
    found
}

/// Current value of `field`, those of the paper included.
pub fn object_value(document: &Document, object: &Object, field: Field) -> f64 {
    let unit = paper_unit(object).unwrap_or(f64::NAN);
    if let (Entity::Image(i), Field::Scale) = (&object.entity, field) {
        return image::scale(document, i);
    }
    match field {
        Field::PaperHeight => value(&object.entity, Field::Height) / unit,
        Field::AnnotationScale => document.paper_scale(unit),
        _ => value(&object.entity, field),
    }
}

/// `field`'s value when `objects` agree on it.
pub fn shared_object_value(document: &Document, objects: &[&Object], field: Field) -> Option<f64> {
    shared_value(objects.iter().map(|o| object_value(document, o, field)))
}

/// Whether `object` has a row for `field` that can be typed over.
pub fn can_edit(object: &Object, field: Field) -> bool {
    let found = |field| {
        rows(&object.entity)
            .iter()
            .any(|r| r.field == field && r.editable)
    };
    match field {
        Field::PaperHeight => paper_unit(object).is_some() && found(Field::Height),
        _ => found(field),
    }
}

/// `object`'s entity with `field` changed; `None` when the value will not do.
pub fn with_object_value(
    document: &Document,
    object: &Object,
    field: Field,
    new: f64,
) -> Option<Entity> {
    if let (Entity::Image(i), Field::Scale) = (&object.entity, field) {
        let resized = image::resized(i, image::scale(document, i), new)?;
        return Some(Entity::Image(Box::new(resized)));
    }
    match field {
        Field::PaperHeight => with_value(&object.entity, Field::Height, new * paper_unit(object)?),
        _ => with_value(&object.entity, field, new),
    }
}

#[cfg(test)]
#[path = "paper_tests.rs"]
mod tests;
