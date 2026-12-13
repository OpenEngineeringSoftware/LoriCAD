//! Polyface meshes (`POLYLINE` with flag 64) and `MESH` objects, drawn as the
//! outlines of their faces seen from above, one object per face.

use loricad_core::face;

use super::{Importer, Record};

/// A polyface mesh being read: its vertices and the faces that name them.
pub(super) struct Polyface {
    header: Record,
    points: Vec<[f64; 3]>,
    /// Corner indices of each face: 1-based, negative when the edge that
    /// starts at that corner is hidden, 0 for an unused corner.
    faces: Vec<[i64; 4]>,
}

impl Polyface {
    pub(super) fn new(header: &Record) -> Self {
        Self {
            header: header.clone(),
            points: Vec::new(),
            faces: Vec::new(),
        }
    }

    /// A VERTEX record: a face record (flag 128 with 71 to 74, or 192 for a position) or a position.
    pub(super) fn vertex(&mut self, record: &Record) {
        let flags = record.int(70).unwrap_or(0);
        // A position is 192 (64 and 128); a face record is 128 alone.
        if flags & 192 == 128 {
            let index = |code| record.int(code).unwrap_or(0);
            self.faces
                .push([index(71), index(72), index(73), index(74)]);
        } else if let (Some(x), Some(y)) = (record.number(10), record.number(20)) {
            self.points.push([x, y, record.number(30).unwrap_or(0.0)]);
        }
    }
}

impl Importer {
    /// The mesh's faces, once its SEQEND arrives.
    pub(super) fn polyface_end(&mut self, mesh: Polyface) {
        for corners in &mesh.faces {
            let used: Vec<i64> = corners.iter().copied().filter(|&i| i != 0).collect();
            let mut at = Vec::with_capacity(4);
            let mut hidden = 0u8;
            for (n, index) in used.iter().enumerate() {
                let Some(point) = usize::try_from(index.unsigned_abs() - 1)
                    .ok()
                    .and_then(|i| mesh.points.get(i))
                else {
                    at.clear();
                    break;
                };
                at.push(*point);
                hidden |= u8::from(*index < 0) << n;
            }
            if at.len() < 3 {
                self.damaged += 1;
                continue;
            }
            if at.len() == 3 {
                at.push(at[2]);
                // The closing edge of a triangle is the fourth one.
                hidden = (hidden & 3) | (hidden & 4) << 1;
            }
            self.add_face(&mesh.header, &at, hidden);
        }
    }

    fn add_face(&mut self, record: &Record, corners: &[[f64; 3]], hidden: u8) {
        let plan = [0, 1, 2, 3].map(|i| [corners[i][0], corners[i][1]]);
        self.add_outline(record, corners, face::plan_outline(plan, hidden));
    }

    fn add_outline(
        &mut self,
        record: &Record,
        corners: &[[f64; 3]],
        outline: Option<loricad_core::Entity>,
    ) {
        match outline {
            Some(entity) => {
                self.flattened += usize::from(corners.iter().any(|c| c[2].abs() > 1e-9));
                self.add(record, entity);
            }
            None => self.skip("mesh face (no outline from above)"),
        }
    }

    /// A `MESH`: vertices (10/20/30 after 92), then a face list (90 after 93)
    /// of a corner count and that many vertex indices, face after face. Edges,
    /// creases and the subdivision level are not read: the faces are the cage
    /// before any smoothing.
    pub(super) fn mesh(&mut self, record: &Record) {
        let mut points: Vec<[f64; 3]> = Vec::new();
        let mut faces: Vec<i64> = Vec::new();
        let (mut reading_vertices, mut remaining) = (false, 0usize);
        for group in &record.groups {
            let value = group.value.trim();
            match group.code {
                92 => reading_vertices = true,
                93 => {
                    reading_vertices = false;
                    remaining = value.parse().unwrap_or(0);
                }
                94 | 95 | 91 => remaining = 0,
                10 if reading_vertices => {
                    points.push([value.parse().unwrap_or(f64::NAN), 0.0, 0.0]);
                }
                20 | 30 if reading_vertices => {
                    if let (Some(last), Ok(v)) = (points.last_mut(), value.parse::<f64>()) {
                        last[usize::from(group.code == 30) + 1] = v;
                    }
                }
                90 if remaining > 0 => {
                    remaining -= 1;
                    faces.push(value.parse().unwrap_or(-1));
                }
                _ => {}
            }
        }
        let mut rest = faces.as_slice();
        let mut any = false;
        while let Some((&count, tail)) = rest.split_first() {
            let Some(indices) = usize::try_from(count).ok().and_then(|n| tail.get(..n)) else {
                self.damaged += 1;
                return;
            };
            rest = &tail[indices.len()..];
            let corners: Option<Vec<[f64; 3]>> = indices
                .iter()
                .map(|&i| usize::try_from(i).ok().and_then(|i| points.get(i).copied()))
                .collect();
            let Some(corners) = corners.filter(|c| c.len() >= 3) else {
                self.damaged += 1;
                continue;
            };
            let plan: Vec<[f64; 2]> = corners.iter().map(|c| [c[0], c[1]]).collect();
            self.add_outline(record, &corners, face::plan_polygon(&plan));
            any = true;
        }
        if !any && points.is_empty() {
            self.damaged += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::Entity;

    fn read(entities: &str) -> (Vec<Entity>, Vec<String>) {
        let text = format!("0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n");
        let loaded = super::super::read(text.as_bytes()).unwrap();
        let found = loaded
            .document
            .objects()
            .iter()
            .map(|o| o.entity.clone())
            .collect();
        (found, loaded.warnings)
    }

    fn vertex(flags: i32, groups: &str) -> String {
        format!("0\nVERTEX\n8\n0\n70\n{flags}\n{groups}")
    }

    /// A polyface of two triangles sharing an edge, the first raised.
    fn polyface(first_face: &str) -> String {
        let mut text = String::from("0\nPOLYLINE\n8\n0\n70\n64\n71\n4\n72\n2\n");
        for (x, y, z) in [(0, 0, 5), (4, 0, 5), (4, 3, 5), (0, 3, 0)] {
            text += &vertex(192, &format!("10\n{x}\n20\n{y}\n30\n{z}\n"));
        }
        text += &vertex(128, first_face);
        text += &vertex(128, "71\n1\n72\n3\n73\n4\n");
        text + "0\nSEQEND\n8\n0\n"
    }

    #[test]
    fn a_polyface_is_one_outline_per_face() {
        let (entities, warnings) = read(&polyface("71\n1\n72\n2\n73\n3\n"));
        assert_eq!(entities.len(), 2);
        assert!(entities.iter().all(
            |e| matches!(e, Entity::Polyline { points, closed: true, .. } if points.len() == 3)
        ));
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].starts_with("Flattened 2 objects"));
    }

    #[test]
    fn a_negative_index_hides_the_edge_that_starts_there() {
        // The third corner is negative: the closing edge of the triangle is hidden.
        let (entities, _) = read(&polyface("71\n1\n72\n2\n73\n-3\n"));
        assert!(
            matches!(&entities[0], Entity::Polyline { points, closed: false, .. } if points.len() == 3)
        );
    }

    #[test]
    fn a_face_naming_a_missing_vertex_is_damaged() {
        let (entities, warnings) = read(&polyface("71\n1\n72\n2\n73\n9\n"));
        assert_eq!(entities.len(), 1);
        assert!(warnings.iter().any(|w| w.contains("damaged")));
    }

    #[test]
    fn a_mesh_is_the_outlines_of_its_faces() {
        // Four corners of a square at height 2, one quad face and one triangle.
        let (entities, warnings) = read(
            "0\nMESH\n8\n0\n71\n2\n91\n0\n92\n4\n10\n0\n20\n0\n30\n2\n10\n4\n20\n0\n30\n2\n\
             10\n4\n20\n4\n30\n2\n10\n0\n20\n4\n30\n2\n93\n9\n90\n4\n90\n0\n90\n1\n90\n2\n90\n3\n\
             90\n3\n90\n0\n90\n1\n90\n2\n94\n0\n95\n0\n90\n0\n",
        );
        assert_eq!(entities.len(), 2);
        assert!(
            matches!(&entities[0], Entity::Polyline { points, closed: true, .. } if points.len() == 4)
        );
        assert!(warnings[0].starts_with("Flattened 2 objects"));
    }
}
