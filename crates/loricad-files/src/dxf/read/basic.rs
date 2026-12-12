//! LINE, CIRCLE, ARC and POINT records.

use loricad_core::extrusion::{self, Plan};
use loricad_core::Entity;

use super::{Importer, Record};

impl Importer {
    pub(super) fn basic(&mut self, record: &Record) {
        match record.name.as_str() {
            "LINE" => self.line(record),
            "CIRCLE" => self.circle(record),
            "ARC" => self.arc(record),
            _ => self.point_entity(record),
        }
    }

    /// Whether any of the heights in `codes` is away from the drawing plane.
    pub(super) fn lifted(record: &Record, codes: &[i32]) -> bool {
        codes
            .iter()
            .filter_map(|c| record.number(*c))
            .any(|z| z.abs() > 1e-9)
    }

    fn point_entity(&mut self, record: &Record) {
        match Self::point(record, 10, 20) {
            Some(at) => {
                self.flattened += usize::from(Self::lifted(record, &[30]));
                self.add(record, Entity::Point { at });
            }
            None => self.damaged += 1,
        }
    }

    fn line(&mut self, record: &Record) {
        match (Self::point(record, 10, 20), Self::point(record, 11, 21)) {
            (Some(start), Some(end)) => {
                self.flattened += usize::from(Self::lifted(record, &[30, 31]));
                self.add(record, Entity::Line { start, end });
            }
            _ => self.damaged += 1,
        }
    }

    /// The extrusion (210/220/230), along +Z when the record has none.
    pub(super) fn extrusion(record: &Record) -> Option<[f64; 3]> {
        let part = |code: i32, default: f64| match record.text(code) {
            Some(_) => record.number(code),
            None => Some(default),
        };
        Some([part(210, 0.0)?, part(220, 0.0)?, part(230, 1.0)?])
    }

    /// A circle or arc as it looks from above: in LoriCAD's own kinds when
    /// its plane is flat (mirrored if the extrusion points down), an ellipse
    /// when the plane is tilted.
    fn plan_arc(&mut self, record: &Record, radius: f64, sweep: Option<(f64, f64)>) {
        let (Some(x), Some(y), Some(normal)) = (
            record.number(10),
            record.number(20),
            Self::extrusion(record),
        ) else {
            self.damaged += 1;
            return;
        };
        let z = record.number(30).unwrap_or(0.0);
        let lifted = !extrusion::is_flat(normal, z, x.abs().max(y.abs()).max(radius));
        match extrusion::plan_of_arc(normal, [x, y, z], radius, sweep) {
            Plan::Shape(entity) => {
                self.flattened += usize::from(lifted);
                self.add(record, entity);
            }
            Plan::EdgeOn => self.skip("circle or arc (its plane is seen edge-on)"),
            Plan::Invalid => self.damaged += 1,
        }
    }

    fn circle(&mut self, record: &Record) {
        match record.number(40) {
            Some(radius) if radius > 0.0 => self.plan_arc(record, radius, None),
            _ => self.damaged += 1,
        }
    }

    fn arc(&mut self, record: &Record) {
        match (record.number(40), record.number(50), record.number(51)) {
            (Some(radius), Some(start), Some(end)) if radius > 0.0 => {
                let sweep = (start.to_radians(), end.to_radians());
                self.plan_arc(record, radius, Some(sweep));
            }
            _ => self.damaged += 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::Entity;

    /// The entities and warnings from reading a DXF with one record made of `groups`.
    fn read(name: &str, groups: &[(i32, &str)]) -> (Vec<Entity>, Vec<String>) {
        let mut text = format!("0\nSECTION\n2\nENTITIES\n0\n{name}\n8\n0\n");
        for (code, value) in groups {
            text.push_str(&format!("{code}\n{value}\n"));
        }
        text.push_str("0\nENDSEC\n0\nEOF\n");
        let loaded = super::super::read(text.as_bytes()).unwrap();
        let entities = loaded
            .document
            .objects()
            .iter()
            .map(|o| o.entity.clone())
            .collect();
        (entities, loaded.warnings)
    }

    const DOWN: [(i32, &str); 3] = [(210, "0"), (220, "0"), (230, "-1")];

    #[test]
    fn a_circle_with_a_downward_extrusion_is_mirrored_in_x() {
        let mut groups = vec![(10, "3"), (20, "4"), (40, "2")];
        groups.extend(DOWN);
        let (entities, _) = read("CIRCLE", &groups);
        let [Entity::Circle { center, radius }] = entities.as_slice() else {
            panic!("{entities:?}");
        };
        assert_eq!((center.x, center.y, *radius), (-3.0, 4.0, 2.0));
    }

    #[test]
    fn an_arc_with_a_downward_extrusion_runs_the_other_way_round() {
        let mut groups = vec![(10, "0"), (20, "0"), (40, "1"), (50, "0"), (51, "90")];
        groups.extend(DOWN);
        let (entities, _) = read("ARC", &groups);
        let [Entity::Arc { start, end, .. }] = entities.as_slice() else {
            panic!("{entities:?}");
        };
        assert!((start - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        assert!((end - std::f64::consts::PI).abs() < 1e-9);
    }

    #[test]
    fn a_circle_in_a_tilted_plane_becomes_its_plan_view_ellipse() {
        let groups = [
            (10, "210"),
            (20, "44.14213562373094"),
            (30, "-7.071067811865479"),
            (40, "10"),
            (210, "0"),
            (220, "-0.7071067811865476"),
            (230, "0.7071067811865476"),
        ];
        let (entities, _) = read("CIRCLE", &groups);
        let [Entity::Ellipse(e)] = entities.as_slice() else {
            panic!("{entities:?}");
        };
        assert!((e.major_axis.x.hypot(e.major_axis.y) - 10.0).abs() < 1e-9);
        assert!((e.radius_ratio - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-9);
    }

    #[test]
    fn a_polyline_with_a_downward_extrusion_is_mirrored_and_its_arcs_turn_round() {
        let mut groups = vec![
            (90, "3"),
            (70, "0"),
            (10, "10"),
            (20, "0"),
            (42, "0.5"),
            (10, "20"),
            (20, "5"),
            (10, "30"),
            (20, "5"),
        ];
        groups.extend(DOWN);
        let (entities, _) = read("LWPOLYLINE", &groups);
        let [Entity::Polyline { points, bulges, .. }] = entities.as_slice() else {
            panic!("{entities:?}");
        };
        assert_eq!((points[0].x, points[2].x), (-10.0, -30.0));
        assert_eq!(bulges[0], -0.5);
    }

    #[test]
    fn straight_polyline_in_a_tilted_plane_is_seen_from_above_but_arcs_are_skipped() {
        let tilt = [
            (210, "0"),
            (220, "-0.7071067811865476"),
            (230, "0.7071067811865476"),
        ];
        let mut straight = vec![
            (90, "2"),
            (70, "0"),
            (10, "0"),
            (20, "10"),
            (10, "5"),
            (20, "10"),
        ];
        straight.extend(tilt);
        let (entities, warnings) = read("LWPOLYLINE", &straight);
        let [Entity::Line { start, end }] = entities.as_slice() else {
            panic!("{entities:?}");
        };
        // A distance along the plane's own Y shrinks by cos 45 degrees.
        assert!((start.y - 7.071067811865476).abs() < 1e-9 && (end.x - 5.0).abs() < 1e-9);
        assert!(
            warnings[0].starts_with("Flattened 1 object"),
            "{warnings:?}"
        );

        let mut arc = vec![
            (90, "2"),
            (70, "0"),
            (10, "0"),
            (20, "0"),
            (42, "1"),
            (10, "5"),
            (20, "0"),
        ];
        arc.extend(tilt);
        let (entities, warnings) = read("LWPOLYLINE", &arc);
        assert!(entities.is_empty());
        assert!(
            warnings[0].contains("arcs in a tilted plane"),
            "{warnings:?}"
        );
    }

    #[test]
    fn a_circle_in_an_edge_on_plane_is_reported() {
        let groups = [
            (10, "0"),
            (20, "0"),
            (40, "1"),
            (210, "0"),
            (220, "1"),
            (230, "0"),
        ];
        let (entities, warnings) = read("CIRCLE", &groups);
        assert!(entities.is_empty());
        assert!(
            warnings.iter().any(|w| w.contains("edge-on")),
            "{warnings:?}"
        );
    }

    #[test]
    fn objects_with_heights_are_counted_as_flattened() {
        let text = "0\nSECTION\n2\nENTITIES\n\
            0\nLINE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n1\n21\n0\n31\n0\n\
            0\nLINE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n1\n21\n0\n31\n2\n\
            0\nPOLYLINE\n8\n0\n66\n1\n70\n8\n\
            0\nVERTEX\n8\n0\n10\n0\n20\n0\n30\n0\n70\n32\n\
            0\nVERTEX\n8\n0\n10\n5\n20\n0\n30\n3\n70\n32\n\
            0\nSEQEND\n8\n0\n\
            0\nENDSEC\n0\nEOF\n";
        let loaded = super::super::read(text.as_bytes()).unwrap();
        assert_eq!(loaded.document.objects().len(), 3);
        assert_eq!(
            loaded.warnings,
            ["Flattened 2 objects that sat above, below or tilted off the drawing plane."]
        );
    }
}
