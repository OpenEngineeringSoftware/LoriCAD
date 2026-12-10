//! Drop elevation from imported geometry, preserving its XY projection.

use crate::{Entity, Point};

/// The object at Z = 0, when it has elevation to remove.
pub fn to_xy(entity: &Entity) -> Option<Entity> {
    let xy = |point: Point| Point::new(point.x, point.y);
    match entity {
        Entity::Point { at } if at.z != 0.0 => Some(Entity::Point { at: xy(*at) }),
        Entity::Line { start, end } if start.z != 0.0 || end.z != 0.0 => Some(Entity::Line {
            start: xy(*start),
            end: xy(*end),
        }),
        Entity::Polyline {
            points,
            closed,
            bulges,
            widths,
        } if points.iter().any(|point| point.z != 0.0) => Some(Entity::Polyline {
            points: points.iter().copied().map(xy).collect(),
            closed: *closed,
            bulges: bulges.clone(),
            widths: widths.clone(),
        }),
        Entity::Text(text)
            if text.placement.position.z != 0.0
                || text
                    .alignment
                    .is_some_and(|alignment| alignment.second.z != 0.0) =>
        {
            let mut text = text.clone();
            text.placement.position.z = 0.0;
            if let Some(alignment) = &mut text.alignment {
                alignment.second.z = 0.0;
            }
            Some(Entity::Text(text))
        }
        Entity::MText(text) if text.insertion.z != 0.0 => {
            let mut text = text.clone();
            text.insertion.z = 0.0;
            Some(Entity::MText(text))
        }
        _ => None,
    }
}
