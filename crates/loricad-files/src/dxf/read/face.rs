//! 3DFACE records, drawn as their outline seen from above.

use super::{Importer, Record};

impl Importer {
    /// A face as the visible edges of its plan view (see `loricad_core::face`).
    /// A face with no extent in plan, or all edges hidden, is counted as
    /// skipped so the drawing stays marked as not complete.
    pub(super) fn face(&mut self, record: &Record) {
        let mut corners = [[0.0; 2]; 4];
        let mut lifted = false;
        for i in 0..4 {
            let code = 10 + i as i32;
            match (record.number(code), record.number(code + 10)) {
                (Some(x), Some(y)) => corners[i] = [x, y],
                // A triangle leaves out the fourth corner (it is the third).
                _ if i == 3 => corners[3] = corners[2],
                _ => {
                    self.damaged += 1;
                    return;
                }
            }
            lifted |= Self::lifted(record, &[code + 20]);
        }
        let hidden = record.int(70).unwrap_or(0) as u8 & 15;
        match loricad_core::face::plan_outline(corners, hidden) {
            Some(entity) => {
                self.flattened += usize::from(lifted);
                self.add(record, entity);
            }
            None => self.skip("3DFACE (no outline from above)"),
        }
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::Entity;

    fn read(groups: &[(i32, &str)]) -> (Vec<Entity>, Vec<String>) {
        let mut text = String::from("0\nSECTION\n2\nENTITIES\n0\n3DFACE\n8\n0\n");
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

    #[test]
    fn a_raised_triangle_is_its_plan_outline_and_counts_as_flattened() {
        let (entities, warnings) = read(&[
            (10, "0"),
            (20, "0"),
            (30, "5"),
            (11, "4"),
            (21, "0"),
            (31, "6"),
            (12, "2"),
            (22, "3"),
            (32, "7"),
        ]);
        assert!(matches!(
            entities.as_slice(),
            [Entity::Polyline { points, closed: true, .. }] if points.len() == 3
        ));
        assert!(warnings[0].starts_with("Flattened 1 object"));
    }

    #[test]
    fn a_flat_quad_with_a_hidden_edge_is_an_open_polyline() {
        let (entities, _) = read(&[
            (10, "0"),
            (20, "0"),
            (11, "4"),
            (21, "0"),
            (12, "4"),
            (22, "3"),
            (13, "0"),
            (23, "3"),
            (70, "8"),
        ]);
        assert!(matches!(
            entities.as_slice(),
            [Entity::Polyline { points, closed: false, .. }] if points.len() == 4
        ));
    }

    #[test]
    fn a_face_with_no_outline_is_reported_as_skipped() {
        let (entities, warnings) = read(&[
            (10, "1"),
            (20, "1"),
            (11, "1"),
            (21, "1"),
            (12, "1"),
            (22, "1"),
        ]);
        assert!(entities.is_empty());
        assert_eq!(
            warnings,
            ["Skipped 1 unsupported object: 1 3DFACE (no outline from above)."]
        );
    }

    #[test]
    fn a_face_missing_its_corners_is_damaged() {
        let (entities, warnings) = read(&[(10, "1"), (20, "1")]);
        assert!(entities.is_empty());
        assert_eq!(warnings.len(), 1);
    }
}
