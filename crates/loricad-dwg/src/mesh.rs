//! Polyface meshes (`POLYLINE` type 0x1D, with its position and face
//! vertices) and the `MESH` class, seen from above: one shape per face.

use crate::entities::{owned_vertices, Point3};
use crate::error::DwgError;
use crate::geometry::elevation_matters;
use crate::handles::DwgHandle;
use crate::limits::{check, DwgLimits};
use crate::lineweight::BY_LAYER;
use crate::object::ObjectStreams;
use crate::pass::Look;
use crate::report::{Degradation, ImportReport, Skipped};
use crate::shapes::{all_sane, Shape};
use crate::types::ObjectKind;

/// The header of a polyface mesh; its vertices are separate objects.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PolyfaceData {
    pub vertices: Vec<DwgHandle>,
}

/// POLYLINE (PFACE): the vertex and face counts, then the owned vertices.
pub(crate) fn read_polyface(
    s: &mut ObjectStreams<'_>,
    limits: &DwgLimits,
) -> Result<PolyfaceData, DwgError> {
    s.data.bs()?; // vertex count
    s.data.bs()?; // face count
    Ok(PolyfaceData {
        vertices: owned_vertices(s, limits)?,
    })
}

/// VERTEX (PFACE FACE): four 1-based vertex indices, negative for a hidden edge.
pub(crate) fn read_face_record(s: &mut ObjectStreams<'_>) -> Result<[i16; 4], DwgError> {
    let d = &mut s.data;
    Ok([
        d.bs()? as i16,
        d.bs()? as i16,
        d.bs()? as i16,
        d.bs()? as i16,
    ])
}

/// The faces of a polyface from its positions and face records.
pub(crate) fn polyface_faces(
    points: &[Point3],
    faces: &[[i16; 4]],
    report: &mut ImportReport,
) -> Vec<Result<Shape, Skipped>> {
    faces
        .iter()
        .map(|indices| {
            let mut corners = Vec::with_capacity(4);
            let mut hidden = 0u8;
            for (n, &index) in indices.iter().filter(|&&i| i != 0).enumerate() {
                let point = points
                    .get(usize::from(index.unsigned_abs()).wrapping_sub(1))
                    .ok_or(Skipped::InvalidGeometry)?;
                corners.push(*point);
                hidden |= u8::from(index < 0) << n;
            }
            if corners.len() < 3 {
                return Err(Skipped::InvalidGeometry);
            }
            if corners.len() == 3 {
                corners.push(corners[2]);
                // The closing edge of a triangle is the fourth.
                hidden = (hidden & 3) | ((hidden & 4) << 1);
            }
            face(&corners, hidden, report)
        })
        .collect()
}

fn face(corners: &[Point3], hidden: u8, report: &mut ImportReport) -> Result<Shape, Skipped> {
    let coords: Vec<f64> = corners.iter().flatten().copied().collect();
    if !all_sane(&coords) {
        return Err(Skipped::InvalidGeometry);
    }
    let scale = coords.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    if corners.iter().any(|c| elevation_matters(c[2], scale)) {
        report.degrade(Degradation::ElevationFlattened);
    }
    Ok(Shape::Face {
        corners: [0, 1, 2, 3].map(|i| [corners[i][0], corners[i][1]]),
        hidden,
    })
}

/// A `MESH`: its vertices and the face list (a corner count, then that many
/// vertex indices, face after face).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MeshData {
    pub vertices: Vec<Point3>,
    pub face_list: Vec<u32>,
}

pub(crate) fn read_mesh(
    s: &mut ObjectStreams<'_>,
    limits: &DwgLimits,
) -> Result<MeshData, DwgError> {
    let d = &mut s.data;
    d.bl()?; // version
    d.bit()?; // blend crease
    d.bl()?; // subdivision level
    let count = d.bl()?;
    check(
        d.stage(),
        "mesh vertices",
        u64::from(count),
        limits.max_collection_items,
    )?;
    let mut vertices = Vec::with_capacity(count as usize);
    for _ in 0..count {
        vertices.push(d.bd3()?);
    }
    let size = d.bl()?;
    check(
        d.stage(),
        "mesh faces",
        u64::from(size),
        limits.max_collection_items,
    )?;
    let mut face_list = Vec::with_capacity(size as usize);
    for _ in 0..size {
        face_list.push(d.bl()?);
    }
    Ok(MeshData {
        vertices,
        face_list,
    })
}

/// The faces of a mesh: a closed polyline for a face of five or more
/// corners, a face shape for three or four.
pub(crate) fn mesh_faces(d: &MeshData, report: &mut ImportReport) -> Vec<Result<Shape, Skipped>> {
    let mut out = Vec::new();
    let mut rest = d.face_list.as_slice();
    while let Some((&count, tail)) = rest.split_first() {
        let Some(indices) = tail.get(..count as usize) else {
            out.push(Err(Skipped::InvalidGeometry));
            break;
        };
        rest = &tail[indices.len()..];
        let corners: Option<Vec<Point3>> = indices
            .iter()
            .map(|&i| d.vertices.get(i as usize).copied())
            .collect();
        out.push(match corners {
            Some(c) if (3..=4).contains(&c.len()) => {
                let mut c = c;
                if c.len() == 3 {
                    c.push(c[2]);
                }
                face(&c, 0, report)
            }
            Some(c) if c.len() > 4 => polygon(&c, report),
            _ => Err(Skipped::InvalidGeometry),
        });
    }
    out
}

fn polygon(corners: &[Point3], report: &mut ImportReport) -> Result<Shape, Skipped> {
    let coords: Vec<f64> = corners.iter().flatten().copied().collect();
    if !all_sane(&coords) {
        return Err(Skipped::InvalidGeometry);
    }
    let scale = coords.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    if corners.iter().any(|c| elevation_matters(c[2], scale)) {
        report.degrade(Degradation::ElevationFlattened);
    }
    let mut points: Vec<[f64; 2]> = Vec::with_capacity(corners.len());
    for c in corners {
        if points.last() != Some(&[c[0], c[1]]) {
            points.push([c[0], c[1]]);
        }
    }
    if points.len() < 3 {
        return Err(Skipped::DegeneratePolyline);
    }
    Ok(Shape::Polyline {
        points,
        closed: true,
        bulges: Vec::new(),
        widths: Vec::new(),
    })
}

/// The faces of a polyface mesh or `MESH`, which is several shapes, or `None`
/// for any other entity.
pub(crate) fn faces_of(
    record: &crate::pass::Record,
    pass: &crate::pass::Pass,
    report: &mut ImportReport,
) -> Option<Vec<Result<Shape, Skipped>>> {
    match &record.stored {
        crate::pass::Stored::Mesh(mesh) => Some(crate::mesh::mesh_faces(mesh, report)),
        crate::pass::Stored::Polyface(header) => {
            let (mut points, mut faces) = (Vec::new(), Vec::new());
            for handle in &header.vertices {
                match pass.records.get(handle).map(|r| &r.stored) {
                    Some(crate::pass::Stored::Vertex3d(v)) => points.push(v.point),
                    Some(crate::pass::Stored::FaceRecord(f)) => faces.push(*f),
                    _ => {}
                }
            }
            Some(crate::mesh::polyface_faces(&points, &faces, report))
        }
        _ => None,
    }
}

pub(crate) fn look_of(
    common: &crate::common::CommonData,
    refs: &crate::common::CommonHandles,
) -> Look {
    let entity = common.entity;
    Look {
        layer: refs.layer,
        color_index: entity.map_or(256, |e| e.color.index),
        true_color: entity.and_then(|e| e.color.rgb),
        linetype_flags: entity.map_or(0, |e| e.linetype_flags),
        linetype: refs.linetype,
        linetype_scale: entity.map_or(1.0, |e| e.linetype_scale),
        lineweight: entity.map_or(BY_LAYER, |e| e.lineweight),
        invisible: entity.is_some_and(|e| e.invisible & 1 != 0),
    }
}
/// Reads a `MESH` object (a class, not a fixed type) into the pass. `false`
/// when `v` is not one.
pub(crate) fn store_class(
    v: &mut crate::database::Visit<'_, '_>,
    limits: &DwgLimits,
    pass: &mut crate::pass::Pass,
) -> bool {
    if !matches!(&v.kind, ObjectKind::Class { dxf_name, .. } if dxf_name == "MESH") {
        return false;
    }
    let (Some(common), Some(refs)) = (&v.common, &v.refs) else {
        return false;
    };
    let look = look_of(common, refs);
    match read_mesh(&mut *v.streams, limits) {
        Ok(mesh) => {
            let stored = crate::pass::Stored::Mesh(mesh);
            pass.records
                .insert(v.handle, crate::pass::Record { look, stored });
        }
        Err(_) => {
            pass.others.insert(v.handle, "MESH (unreadable)".into());
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::version::DwgVersion;

    fn report() -> ImportReport {
        ImportReport::new(DwgVersion::R2013)
    }

    const POINTS: [Point3; 4] = [
        [0.0, 0.0, 5.0],
        [4.0, 0.0, 5.0],
        [4.0, 3.0, 5.0],
        [0.0, 3.0, 0.0],
    ];

    #[test]
    fn polyface_faces_name_their_corners_and_hide_negative_edges() {
        let mut report = report();
        let shapes = polyface_faces(&POINTS, &[[1, 2, 3, 0], [1, 3, -4, 0]], &mut report);
        assert_eq!(
            shapes[0],
            Ok(Shape::Face {
                corners: [[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [4.0, 3.0]],
                hidden: 0
            })
        );
        // The third corner of the second triangle is negative: its closing edge is hidden.
        assert!(matches!(&shapes[1], Ok(Shape::Face { hidden: 8, .. })));
        assert!(report
            .degraded
            .contains_key(&Degradation::ElevationFlattened));
    }

    #[test]
    fn a_face_naming_a_missing_vertex_is_invalid() {
        let shapes = polyface_faces(&POINTS, &[[1, 2, 9, 0], [1, 2, 0, 0]], &mut report());
        assert_eq!(
            shapes,
            [Err(Skipped::InvalidGeometry), Err(Skipped::InvalidGeometry)]
        );
    }

    #[test]
    fn a_mesh_face_list_is_split_into_faces() {
        let mesh = MeshData {
            vertices: POINTS.to_vec(),
            face_list: vec![4, 0, 1, 2, 3, 3, 0, 1, 2],
        };
        let shapes = mesh_faces(&mesh, &mut report());
        assert_eq!(shapes.len(), 2);
        assert!(shapes.iter().all(Result::is_ok));
    }

    #[test]
    fn a_pentagon_is_a_closed_polyline_and_a_cut_list_is_invalid() {
        let mut vertices = POINTS.to_vec();
        vertices.push([2.0, 5.0, 0.0]);
        let mesh = MeshData {
            vertices,
            face_list: vec![5, 0, 1, 2, 4, 3, 9, 0],
        };
        let shapes = mesh_faces(&mesh, &mut report());
        assert!(
            matches!(&shapes[0], Ok(Shape::Polyline { points, closed: true, .. }) if points.len() == 5)
        );
        assert_eq!(shapes[1], Err(Skipped::InvalidGeometry));
    }
}
