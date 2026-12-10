//! What the Properties panel shows for an entity and how editing a value
//! changes it. Pure functions over [`Entity`]; the panel and undo live
//! elsewhere.

mod ellipse;
mod hatch;
mod infinite;
mod mleader;
mod oblong;
mod polyline;
mod shared;
mod spline;
mod table;
mod text;
mod unit;

pub use shared::{common_rows, shared_value, title};
pub use unit::{format, parse, Unit};

use loricad_core::{arc, Entity, Point};
use loricad_ui::key;

/// One editable or derived value of an entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    /// First point: a line's start, a circle's center, a rectangle's corner.
    X1,
    Y1,
    Z1,
    /// Second point: a line's end, a rectangle's opposite corner.
    X2,
    Y2,
    Z2,
    MinZ,
    MaxZ,
    Length,
    Angle,
    Radius,
    Diameter,
    Circumference,
    /// Where an arc starts and ends, in degrees counter-clockwise from east.
    StartAngle,
    EndAngle,
    /// Number of vertices of a polyline.
    Vertices,
    Width,
    /// A rectangle's width, along its first side for a polyline that traces
    /// one (`Width` is a polyline's global width and a text's wrap width).
    RectWidth,
    /// The radius of a rectangular polyline's rounded corners.
    CornerRadius,
    /// How far a rectangular polyline's bevelled corners cut along each side.
    Chamfer,
    /// The distance between the centres of an oblong polyline's ends, and its
    /// width across.
    CenterDistance,
    OblongWidth,
    Height,
    Area,
    /// What a dimension measures, before its scale factor and rounding.
    Measurement,
    /// A block reference's scale along its own x and y axes.
    ScaleX,
    ScaleY,
    /// An ellipse's radii and their ratio.
    MajorRadius,
    MinorRadius,
    RadiusRatio,
    /// Where an elliptical arc starts and ends as parameters (eccentric
    /// anomaly, in degrees), which are not the angles seen from the centre.
    StartParameter,
    EndParameter,
    /// A spline's degree, counts, shape and fit tolerance.
    Degree,
    ControlVertices,
    Knots,
    FitPoints,
    Closed,
    Periodic,
    Rational,
    FitTolerance,
    /// A hatch's fill kind, island style, pattern scale or spacing, doubling,
    /// number of boundaries and whether it follows them.
    FillKind,
    HatchStyle,
    Scale,
    Spacing,
    Double,
    Loops,
    Associative,
    /// A multileader's leader type, arrowhead and size, number of leader
    /// lines, landing, content kind and text frame.
    LeaderType,
    Arrowhead,
    ArrowSize,
    Lines,
    Dogleg,
    DoglegLength,
    LandingGap,
    ContentKind,
    Frame,
    /// A table's row and column counts and its text height.
    Rows,
    Columns,
    TextHeight,
}

/// A row in the panel.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub field: Field,
    pub label: &'static str,
    pub unit: Unit,
    /// Derived values such as area can be read but not typed over.
    pub editable: bool,
}

const fn row(field: Field, label: &'static str, unit: Unit, editable: bool) -> Row {
    Row {
        field,
        label,
        unit,
        editable,
    }
}

const POINT: &[Row] = &[
    row(Field::X1, key!("Position X"), Unit::Length, true),
    row(Field::Y1, key!("Position Y"), Unit::Length, true),
    row(Field::Z1, key!("Position Z"), Unit::Length, false),
];

const LINE: &[Row] = &[
    row(Field::X1, key!("Start X"), Unit::Length, true),
    row(Field::Y1, key!("Start Y"), Unit::Length, true),
    row(Field::Z1, key!("Start Z"), Unit::Length, false),
    row(Field::X2, key!("End X"), Unit::Length, true),
    row(Field::Y2, key!("End Y"), Unit::Length, true),
    row(Field::Z2, key!("End Z"), Unit::Length, false),
    row(Field::Length, key!("Length"), Unit::Length, true),
    row(Field::Angle, key!("Angle"), Unit::Angle, true),
];

const CIRCLE: &[Row] = &[
    row(Field::X1, key!("Center X"), Unit::Length, true),
    row(Field::Y1, key!("Center Y"), Unit::Length, true),
    row(Field::Radius, key!("Radius"), Unit::Length, true),
    row(Field::Diameter, key!("Diameter"), Unit::Length, true),
    row(
        Field::Circumference,
        key!("Circumference"),
        Unit::Length,
        false,
    ),
    row(Field::Area, key!("Area"), Unit::Area, false),
];

const ARC: &[Row] = &[
    row(Field::X1, key!("Center X"), Unit::Length, true),
    row(Field::Y1, key!("Center Y"), Unit::Length, true),
    row(Field::Radius, key!("Radius"), Unit::Length, true),
    row(Field::StartAngle, key!("Start angle"), Unit::Angle, true),
    row(Field::EndAngle, key!("End angle"), Unit::Angle, true),
    row(Field::Length, key!("Length"), Unit::Length, false),
];

const RECTANGLE: &[Row] = &[
    row(Field::X1, key!("Corner 1 X"), Unit::Length, true),
    row(Field::Y1, key!("Corner 1 Y"), Unit::Length, true),
    row(Field::X2, key!("Corner 2 X"), Unit::Length, true),
    row(Field::Y2, key!("Corner 2 Y"), Unit::Length, true),
    row(Field::RectWidth, key!("Width"), Unit::Length, true),
    row(Field::Height, key!("Height"), Unit::Length, true),
    row(Field::Area, key!("Area"), Unit::Area, false),
];

const DIMENSION: &[Row] = &[row(
    Field::Measurement,
    key!("Measurement"),
    Unit::Length,
    false,
)];

const LEADER: &[Row] = &[row(Field::Vertices, key!("Vertices"), Unit::Count, false)];

const INSERT: &[Row] = &[
    row(Field::X1, key!("Position X"), Unit::Length, true),
    row(Field::Y1, key!("Position Y"), Unit::Length, true),
    row(Field::Angle, key!("Rotation"), Unit::Angle, true),
    row(Field::ScaleX, key!("Scale X"), Unit::Factor, true),
    row(Field::ScaleY, key!("Scale Y"), Unit::Factor, true),
];

/// The rows shown for an entity, in display order.
pub fn rows(entity: &Entity) -> &'static [Row] {
    match entity {
        Entity::Point { .. } => POINT,
        Entity::Xline { .. } | Entity::Ray { .. } => infinite::ROWS,
        Entity::Line { .. } => LINE,
        Entity::Circle { .. } => CIRCLE,
        Entity::Arc { .. } => ARC,
        Entity::Ellipse(e) => ellipse::rows(e),
        Entity::Spline(s) => spline::rows(s),
        Entity::Rectangle { .. } => RECTANGLE,
        Entity::Polyline { .. } => polyline::rows(entity),
        Entity::Dimension(_) => DIMENSION,
        Entity::MText(_) => text::MTEXT,
        Entity::Text(_) => text::TEXT,
        Entity::MLeader(m) => mleader::rows(m),
        Entity::Leader(_) => LEADER,
        Entity::Insert(_) => INSERT,
        Entity::AttributeDefinition(_) => text::ATTRIBUTE_DEFINITION,
        Entity::Hatch(h) => hatch::rows(h),
        // Its placement is edited with grips and the move, rotate and scale
        // commands; rows for its display settings come with its commands.
        Entity::Image(_) => &[],
        Entity::Table(_) => table::ROWS,
    }
}

/// Current value of `field`, in drawing units (degrees for angles).
pub fn value(entity: &Entity, field: Field) -> f64 {
    match entity {
        Entity::Dimension(d) => match field {
            Field::Measurement => d.measurement().unwrap_or(f64::NAN),
            _ => f64::NAN,
        },
        Entity::Leader(l) => match field {
            Field::Vertices => l.vertices.len() as f64,
            _ => f64::NAN,
        },
        Entity::MLeader(m) => mleader::value(m, field),
        Entity::Ellipse(e) => ellipse::value(e, field),
        Entity::Spline(s) => spline::value(s, field),
        Entity::Hatch(h) => hatch::value(h, field),
        Entity::Table(t) => table::value(t, field),
        Entity::Image(_) => f64::NAN,
        Entity::AttributeDefinition(d) => match field {
            Field::X1 => d.text.position.x,
            Field::Y1 => d.text.position.y,
            Field::Angle => d.text.rotation.to_degrees(),
            Field::Height => d.text.height,
            _ => f64::NAN,
        },
        Entity::Insert(i) => match field {
            Field::X1 => i.insertion.x,
            Field::Y1 => i.insertion.y,
            Field::Angle => i.rotation.to_degrees(),
            Field::ScaleX => i.scale_x,
            Field::ScaleY => i.scale_y,
            _ => f64::NAN,
        },
        Entity::MText(m) => match field {
            Field::X1 => m.insertion.x,
            Field::Y1 => m.insertion.y,
            Field::Z1 => m.insertion.z,
            Field::Angle => m.direction.y.atan2(m.direction.x).to_degrees(),
            Field::Height => m.nominal_height,
            Field::Width => m.reference_width,
            _ => f64::NAN,
        },
        Entity::Text(t) => match field {
            Field::X1 => t.placement.position.x,
            Field::Y1 => t.placement.position.y,
            Field::Z1 => t.placement.position.z,
            Field::Angle => t.placement.rotation.to_degrees(),
            Field::Height => t.placement.height,
            _ => f64::NAN,
        },
        Entity::Xline { origin, direction } | Entity::Ray { origin, direction } => {
            infinite::value(*origin, *direction, field)
        }
        Entity::Point { at } => match field {
            Field::X1 => at.x,
            Field::Y1 => at.y,
            Field::Z1 => at.z,
            _ => f64::NAN,
        },
        Entity::Line { start, end } => {
            let (dx, dy) = (end.x - start.x, end.y - start.y);
            match field {
                Field::X1 => start.x,
                Field::Y1 => start.y,
                Field::Z1 => start.z,
                Field::X2 => end.x,
                Field::Y2 => end.y,
                Field::Z2 => end.z,
                Field::Length => start.distance_3d(*end),
                Field::Angle => dy.atan2(dx).to_degrees(),
                _ => f64::NAN,
            }
        }
        Entity::Circle { center, radius } => {
            let r = radius.abs();
            match field {
                Field::X1 => center.x,
                Field::Y1 => center.y,
                Field::Radius => r,
                Field::Diameter => r * 2.0,
                Field::Circumference => std::f64::consts::TAU * r,
                Field::Area => std::f64::consts::PI * r * r,
                _ => f64::NAN,
            }
        }
        Entity::Arc {
            center,
            radius,
            start,
            end,
        } => match field {
            Field::X1 => center.x,
            Field::Y1 => center.y,
            Field::Radius => radius.abs(),
            Field::StartAngle => start.to_degrees(),
            Field::EndAngle => end.to_degrees(),
            Field::Length => radius.abs() * arc::sweep(*start, *end),
            _ => f64::NAN,
        },
        Entity::Rectangle { min, max } => {
            let (w, h) = ((max.x - min.x).abs(), (max.y - min.y).abs());
            match field {
                Field::X1 => min.x,
                Field::Y1 => min.y,
                Field::X2 => max.x,
                Field::Y2 => max.y,
                Field::RectWidth => w,
                Field::Height => h,
                Field::Area => w * h,
                _ => f64::NAN,
            }
        }
        Entity::Polyline { .. } => polyline::value(entity, field),
    }
}

/// The entity with `field` set to `new`, or `None` when the value is not
/// allowed (not a number, a size of zero or less) or the field is derived.
/// Resizing keeps the first point fixed.
pub fn with_value(entity: &Entity, field: Field, new: f64) -> Option<Entity> {
    if !new.is_finite() {
        return None;
    }
    let positive = new > 0.0;
    let mut out = entity.clone();
    match &mut out {
        // Their points and text are edited with grips and the text editor.
        Entity::Leader(_) => return None,
        Entity::MLeader(m) => **m = mleader::with_value(m, field, new)?,
        Entity::Xline { .. } | Entity::Ray { .. } => {
            return infinite::with_value(entity, field, new)
        }
        Entity::Point { at } => match field {
            Field::X1 => at.x = new,
            Field::Y1 => at.y = new,
            _ => return None,
        },
        Entity::Line { start, end } => {
            let (dx, dy) = (end.x - start.x, end.y - start.y);
            let (length, angle) = (dx.hypot(dy), dy.atan2(dx));
            let along = |len: f64, ang: f64| {
                Point::xyz(start.x + len * ang.cos(), start.y + len * ang.sin(), end.z)
            };
            match field {
                Field::X1 => start.x = new,
                Field::Y1 => start.y = new,
                Field::X2 => end.x = new,
                Field::Y2 => end.y = new,
                Field::Length if positive && new >= (end.z - start.z).abs() => {
                    let slope = (end.z - start.z) / new;
                    *end = along(new * (1.0 - slope * slope).sqrt(), angle);
                }
                Field::Angle => *end = along(length, new.to_radians()),
                _ => return None,
            }
        }
        Entity::Circle { center, radius } => match field {
            Field::X1 => center.x = new,
            Field::Y1 => center.y = new,
            Field::Radius if positive => *radius = new,
            Field::Diameter if positive => *radius = new / 2.0,
            _ => return None,
        },
        Entity::Arc {
            center,
            radius,
            start,
            end,
        } => match field {
            Field::X1 => center.x = new,
            Field::Y1 => center.y = new,
            Field::Radius if positive => *radius = new,
            Field::StartAngle => *start = arc::normalize(new.to_radians()),
            Field::EndAngle => *end = arc::normalize(new.to_radians()),
            _ => return None,
        },
        Entity::Rectangle { min, max } => {
            let sign = |from: f64, to: f64| if to < from { -1.0 } else { 1.0 };
            match field {
                Field::X1 => min.x = new,
                Field::Y1 => min.y = new,
                Field::X2 => max.x = new,
                Field::Y2 => max.y = new,
                Field::RectWidth if positive => max.x = min.x + sign(min.x, max.x) * new,
                Field::Height if positive => max.y = min.y + sign(min.y, max.y) * new,
                _ => return None,
            }
        }
        Entity::MText(m) => match field {
            Field::X1 => m.insertion.x = new,
            Field::Y1 => m.insertion.y = new,
            Field::Angle => {
                let angle = new.to_radians();
                m.direction = Point::new(angle.cos(), angle.sin());
            }
            Field::Height if positive => m.nominal_height = new,
            // Zero turns wrapping off.
            Field::Width if new >= 0.0 => m.reference_width = new,
            _ => return None,
        },
        Entity::AttributeDefinition(d) => match field {
            Field::X1 => d.text.position.x = new,
            Field::Y1 => d.text.position.y = new,
            Field::Angle => d.text.rotation = arc::normalize(new.to_radians()),
            Field::Height if positive => d.text.height = new,
            _ => return None,
        },
        Entity::Text(t) => text::with_value(t, field, new, positive)?,
        Entity::Insert(i) => match field {
            Field::X1 => i.insertion.x = new,
            Field::Y1 => i.insertion.y = new,
            Field::Angle => i.rotation = arc::normalize(new.to_radians()),
            // Negative mirrors; zero would flatten the block.
            Field::ScaleX if new != 0.0 => i.scale_x = new,
            Field::ScaleY if new != 0.0 => i.scale_y = new,
            _ => return None,
        },
        Entity::Ellipse(e) => *e = ellipse::with_value(e, field, new)?,
        Entity::Hatch(h) => **h = hatch::with_value(h, field, new)?,
        Entity::Table(t) => return table::with_value(t, field, new),
        Entity::Polyline { .. } => return polyline::with_value(entity, field, new),
        Entity::Dimension(_) | Entity::Spline(_) | Entity::Image(_) => return None,
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::{EntityKind, Units};

    fn line(x1: f64, y1: f64, x2: f64, y2: f64) -> Entity {
        Entity::Line {
            start: Point::new(x1, y1),
            end: Point::new(x2, y2),
        }
    }

    fn rect(x1: f64, y1: f64, x2: f64, y2: f64) -> Entity {
        Entity::Rectangle {
            min: Point::new(x1, y1),
            max: Point::new(x2, y2),
        }
    }

    fn circle(r: f64) -> Entity {
        Entity::Circle {
            center: Point::new(1.0, 2.0),
            radius: r,
        }
    }

    #[test]
    fn an_arc_shows_its_angles_in_degrees_and_edits_them_into_range() {
        let a = Entity::Arc {
            center: Point::new(1.0, 2.0),
            radius: 5.0,
            start: 0.0,
            end: std::f64::consts::FRAC_PI_2,
        };
        assert!((value(&a, Field::EndAngle) - 90.0).abs() < 1e-9);
        let length = value(&a, Field::Length);
        assert!((length - 5.0 * std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        let Some(Entity::Arc { start, end, .. }) = with_value(&a, Field::StartAngle, -90.0) else {
            panic!("start angle is editable");
        };
        assert!(
            (start - 3.0 * std::f64::consts::FRAC_PI_2).abs() < 1e-9,
            "wrapped into range"
        );
        assert!((end - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        assert!(with_value(&a, Field::Radius, 0.0).is_none());
        assert!(
            with_value(&a, Field::Length, 3.0).is_none(),
            "length is derived"
        );
    }

    #[test]
    fn common_rows_keep_only_what_every_kind_has() {
        let (l, c, r) = (
            line(0.0, 0.0, 1.0, 1.0),
            circle(1.0),
            rect(0.0, 0.0, 1.0, 1.0),
        );
        assert!(common_rows(&[&l, &c]).is_empty());
        let shared: Vec<_> = common_rows(&[&c, &r]).iter().map(|r| r.field).collect();
        assert_eq!(shared, [Field::Area]);
        assert_eq!(common_rows(&[&c, &c]).len(), rows(&c).len());
        assert!(common_rows(&[]).is_empty());
    }

    #[test]
    fn polyline_reports_vertices_length_and_area() {
        let square = Entity::Polyline {
            points: vec![
                Point::new(0.0, 0.0),
                Point::new(2.0, 0.0),
                Point::new(2.0, 2.0),
                Point::new(0.0, 2.0),
            ],
            closed: true,
            bulges: Vec::new(),
            widths: Vec::new(),
        };
        assert_eq!(value(&square, Field::Vertices), 4.0);
        assert_eq!(value(&square, Field::Length), 8.0);
        assert_eq!(value(&square, Field::Area), 4.0);
        assert!(
            with_value(&square, Field::Length, 3.0).is_none(),
            "read-only"
        );
    }

    #[test]
    fn line_reports_length_and_angle() {
        let e = line(0.0, 0.0, 3.0, 4.0);
        assert!((value(&e, Field::Length) - 5.0).abs() < 1e-12);
        assert!((value(&e, Field::Angle) - 53.130102).abs() < 1e-5);
    }

    #[test]
    fn circle_reports_diameter_and_area() {
        let e = circle(4.0);
        assert_eq!(value(&e, Field::Diameter), 8.0);
        assert!((value(&e, Field::Area) - 50.265482).abs() < 1e-5);
    }

    fn polyline(points: &[(f64, f64)], closed: bool) -> Entity {
        Entity::Polyline {
            points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
            closed,
            bulges: Vec::new(),
            widths: Vec::new(),
        }
    }

    #[test]
    fn polylines_are_called_rectangular_only_when_every_one_traces_a_rectangle() {
        let square = polyline(&[(0.0, 0.0), (2.0, 0.0), (2.0, 1.0), (0.0, 1.0)], true);
        let open = polyline(&[(0.0, 0.0), (2.0, 0.0), (2.0, 1.0)], false);
        let other = line(0.0, 0.0, 1.0, 1.0);
        let kind = EntityKind::Polyline;
        assert_eq!(title(kind, &[&square]), "Rectangular polyline");
        assert_eq!(title(kind, &[&square, &other]), "Rectangular polyline");
        assert_eq!(title(kind, &[&square, &open]), "Polyline");
        assert_eq!(title(EntityKind::Line, &[&other]), "Line");
        let labels =
            |es: &[&Entity]| -> Vec<&str> { common_rows(es).iter().map(|r| r.label).collect() };
        assert!(!labels(&[&square, &open]).contains(&"Height"));
        assert_eq!(
            labels(&[&rect(0.0, 0.0, 2.0, 1.0), &square]),
            ["Width", "Height", "Area"],
            "a Rectangle and a rectangular polyline share their sizes"
        );
    }

    #[test]
    fn rectangle_size_ignores_corner_order() {
        let e = rect(10.0, 10.0, 4.0, 2.0);
        assert_eq!(value(&e, Field::RectWidth), 6.0);
        assert_eq!(value(&e, Field::Height), 8.0);
    }

    #[test]
    fn line_length_keeps_start_and_direction() {
        let e = with_value(&line(1.0, 1.0, 4.0, 5.0), Field::Length, 10.0).unwrap();
        let Entity::Line { start, end } = e else {
            panic!()
        };
        assert_eq!(start, Point::new(1.0, 1.0));
        assert!((end.x - 7.0).abs() < 1e-9 && (end.y - 9.0).abs() < 1e-9);
    }

    #[test]
    fn line_angle_keeps_length() {
        let e = with_value(&line(0.0, 0.0, 5.0, 0.0), Field::Angle, 90.0).unwrap();
        assert!((value(&e, Field::Length) - 5.0).abs() < 1e-9);
        assert!((value(&e, Field::Y2) - 5.0).abs() < 1e-9);
    }

    #[test]
    fn circle_diameter_sets_radius() {
        let e = with_value(&circle(1.0), Field::Diameter, 10.0).unwrap();
        assert_eq!(value(&e, Field::Radius), 5.0);
    }

    #[test]
    fn rectangle_width_keeps_corner_and_direction() {
        let e = with_value(&rect(10.0, 0.0, 4.0, 3.0), Field::RectWidth, 2.0).unwrap();
        assert_eq!(value(&e, Field::X2), 8.0);
        assert_eq!(value(&e, Field::X1), 10.0);
    }

    #[test]
    fn sizes_must_be_positive_and_derived_fields_are_read_only() {
        assert!(with_value(&circle(1.0), Field::Radius, 0.0).is_none());
        assert!(with_value(&circle(1.0), Field::Radius, -3.0).is_none());
        assert!(with_value(&rect(0.0, 0.0, 1.0, 1.0), Field::RectWidth, 0.0).is_none());
        assert!(with_value(&circle(1.0), Field::Area, 5.0).is_none());
        assert!(with_value(&circle(1.0), Field::X1, f64::NAN).is_none());
    }

    #[test]
    fn parse_accepts_units_and_rejects_text() {
        let units = Units::default();
        let length = |text| parse(&units, Unit::Length, text);
        assert_eq!(length(" 12.5 "), Some(12.5));
        assert_eq!(length("abc"), None);
        assert_eq!(length(""), None);
        assert_eq!(parse(&units, Unit::Angle, "-45\u{b0}"), Some(-45.0));
        let mm = Units {
            insert: loricad_core::InsertUnits::from_code(4).unwrap(),
            ..units
        };
        assert_eq!(parse(&mm, Unit::Length, "12.5 mm"), Some(12.5));
        assert_eq!(parse(&mm, Unit::Area, "12.5mm\u{b2}"), Some(12.5));
    }

    #[test]
    fn shared_value_is_none_when_entities_differ() {
        let (a, b, c) = (circle(1.0), circle(1.0), circle(2.0));
        assert_eq!(shared_value(&[&a, &b], Field::Radius), Some(1.0));
        assert_eq!(shared_value(&[&a, &c], Field::Radius), None);
        assert_eq!(shared_value(&[&a, &c], Field::X1), Some(1.0));
    }
}
